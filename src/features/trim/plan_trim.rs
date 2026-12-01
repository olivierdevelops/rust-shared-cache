use crate::domain::{TargetSnapshot, TrimAction, TrimPlan, UnitRecord};
use std::collections::BTreeMap;

// vhco:usecase trim.plan_trim(snapshot: TargetSnapshot, now: i64, older_than_secs: i64) -> TrimPlan
// vhco:label Plan what to remove from one target directory
// vhco:about Inside one Cargo target directory, chooses the units a newer unit of the same package and kind replaced and no build used for N days, older incremental directories of a crate, and target/tmp entries unchanged for N days. The newest unit of every group always stays, and a profile Cargo is building in is skipped (PROP-2026-0016 C-01).
// vhco:example snapshot={profiles:[{dir:"t/debug",units:[{package:"app",kinds:["test-bin-app"],hash:"a",last_use:0,paths:["t/debug/deps/app-a"]},{package:"app",kinds:["test-bin-app"],hash:"b",last_use:900000}]}]} now=1000000 older_than_secs=172800 => {actions:[{kind:"unit",path:"t/debug/deps/app-a"}]}
pub fn plan_trim(snapshot: &TargetSnapshot, now: i64, older_than_secs: i64) -> TrimPlan {
    let unused = |time: i64| now.saturating_sub(time) > older_than_secs;
    let mut actions: Vec<TrimAction> = Vec::new();
    let mut skipped = Vec::new();

    for profile in &snapshot.profiles {
        // vhco:todo skip-busy-profiles -- a profile in which Cargo holds the build lock is skipped entirely, and target/tmp with it, because a running build or test may be using exactly those files
        // vhco:step skip profile.locked -- a busy profile is listed as skipped and nothing in it is planned
        if profile.locked {
            skipped.push(profile.dir.clone());
            continue;
        }

        // vhco:todo keep-the-newest -- in every group of units with the same package and kind set in one profile, the unit used last is never removed, however old, so the current configuration of an idle project still builds with nothing compiled
        // vhco:step group package+kinds -- units of one package and kind set compete; the one used last stays
        let mut groups: BTreeMap<(&str, &[String]), Vec<&UnitRecord>> = BTreeMap::new();
        for unit in &profile.units {
            groups
                .entry((unit.package.as_str(), unit.kinds.as_slice()))
                .or_default()
                .push(unit);
        }
        for units in groups.values() {
            let newest = units
                .iter()
                .max_by(|a, b| (a.last_use, &a.hash).cmp(&(b.last_use, &b.hash)))
                .map(|unit| unit.hash.as_str());
            // vhco:todo age-by-last-use -- any other unit is removed only when its last use (the latest access or modification time of its fingerprint files, which a fresh build reads) is more than N days old; a variant still in use stays
            // vhco:step age last_use -- an older variant goes only once unused for more than N days
            for unit in units {
                if Some(unit.hash.as_str()) == newest || !unused(unit.last_use) {
                    continue;
                }
                // vhco:todo honest-bytes -- the plan frees only the bytes the snapshot counted, which are single-link files; a hard link shared with the cache frees nothing and is not claimed
                // vhco:step bytes first-path -- the unit's bytes ride on its first path (the fingerprint directory), so they count once
                for (index, path) in unit.paths.iter().enumerate() {
                    actions.push(TrimAction {
                        kind: "unit".to_string(),
                        path: path.clone(),
                        bytes: if index == 0 { unit.bytes } else { 0 },
                    });
                }
            }
        }

        // vhco:todo incremental-by-crate -- incremental directories are grouped by crate name; the newest stays and the others go once every session in them is more than N days old
        // vhco:step incremental group -- per crate, the newest incremental directory stays
        let mut by_crate: BTreeMap<&str, Vec<&crate::domain::AgedEntry>> = BTreeMap::new();
        for entry in &profile.incremental {
            by_crate
                .entry(entry.group.as_str())
                .or_default()
                .push(entry);
        }
        for entries in by_crate.values() {
            let newest = entries
                .iter()
                .max_by(|a, b| (a.newest, &a.path).cmp(&(b.newest, &b.path)))
                .map(|entry| entry.path.as_str());
            for entry in entries {
                if Some(entry.path.as_str()) != newest && unused(entry.newest) {
                    actions.push(TrimAction {
                        kind: "incremental".to_string(),
                        path: entry.path.clone(),
                        bytes: entry.bytes,
                    });
                }
            }
        }
    }

    // vhco:todo scratch-by-age -- a target/tmp entry goes when nothing under it changed for N days
    // vhco:step tmp age -- skipped as a whole while any profile is busy
    if snapshot.tmp_locked {
        skipped.push(format!("{}/tmp", snapshot.target_dir));
    } else {
        for entry in &snapshot.tmp {
            if unused(entry.newest) {
                actions.push(TrimAction {
                    kind: "tmp".to_string(),
                    path: entry.path.clone(),
                    bytes: entry.bytes,
                });
            }
        }
    }

    // vhco:step sort path -- one action per path, in path order
    actions.sort_by(|a, b| a.path.cmp(&b.path).then(b.bytes.cmp(&a.bytes)));
    actions.dedup_by(|later, earlier| later.path == earlier.path);
    let freed_bytes = actions.iter().map(|action| action.bytes).sum();
    TrimPlan {
        target_dir: snapshot.target_dir.clone(),
        actions,
        skipped,
        freed_bytes,
    }
}
