use crate::domain::{
    Consumer, Difference, ExplainedEntry, Explanation, Unexplained, Variant, VariantReport,
};
use std::collections::{BTreeMap, BTreeSet};

// vhco:usecase explain.compare_variants(crate_name: String, entries: Vec<ExplainedEntry>) -> Vec<VariantReport>
// vhco:label Explain the variants of one crate, per package version
// vhco:about Groups a crate's entries by package version and key ingredients and names, for every variant but the most-used one, exactly which ingredients differ. This is the answer to "why is this crate stored twice?". Coexisting versions are separate units, never variants of each other (PROP-2026-0006 R19).
// vhco:example crate_name="serde" entries=[…] => [{"crate":"serde","label":"serde@1.0.228","variants":[{"index":1,…},{"index":2,"differs":[{"field":"features","added":["derive"],"removed":[]}]}]}]
pub fn compare_variants(crate_name: &str, entries: &[ExplainedEntry]) -> Vec<VariantReport> {
    // vhco:todo select-the-crate -- keep entries whose crate name, or package name with '-' read as '_', matches; entries without an explanation record are counted in one extra unexplained report labelled <name>@?, never guessed
    let selected: Vec<&ExplainedEntry> = entries
        .iter()
        .filter(|entry| {
            entry.crate_name == crate_name
                || entry
                    .explanation
                    .as_ref()
                    .and_then(|e| e.package.as_deref())
                    .is_some_and(|package| package.replace('-', "_") == crate_name)
        })
        .collect();
    let mut reports = unit_reports(&selected);
    let unexplained: Vec<&&ExplainedEntry> = selected
        .iter()
        .filter(|entry| entry.explanation.is_none())
        .collect();
    if !unexplained.is_empty() {
        reports.push(VariantReport {
            crate_name: crate_name.to_string(),
            label: format!("{crate_name}@?"),
            package: None,
            version: None,
            entries: unexplained.len() as u32,
            allocated_bytes: unexplained.iter().map(|e| e.allocated_bytes).sum(),
            variants: Vec::new(),
            unexplained: Unexplained {
                entries: unexplained.len() as u32,
                allocated_bytes: unexplained.iter().map(|e| e.allocated_bytes).sum(),
            },
        });
    }
    reports
}

/// The identity of a unit: (package or crate name, version, crate name).
type Unit = (String, Option<String>, String);

fn unit_of(explanation: &Explanation) -> Unit {
    (
        explanation
            .package
            .clone()
            .unwrap_or_else(|| explanation.crate_name.clone()),
        explanation.crate_version.clone(),
        explanation.crate_name.clone(),
    )
}

/// `<crate>@<version>`, or `<package>/<crate>@<version>` when the package name
/// (with `-` read as `_`) is not the crate name.
pub fn unit_label(explanation: &Explanation) -> String {
    let version = explanation.crate_version.as_deref().unwrap_or("?");
    match &explanation.package {
        Some(package) if package.replace('-', "_") != explanation.crate_name => {
            format!("{package}/{}@{version}", explanation.crate_name)
        }
        _ => format!("{}@{version}", explanation.crate_name),
    }
}

/// One report per unit among the explained entries, sorted by label.
pub fn unit_reports(entries: &[&ExplainedEntry]) -> Vec<VariantReport> {
    // vhco:todo split-into-units -- a unit is one package (else the crate name) at one version and crate name; coexisting versions and different packages' build scripts are never compared with each other (R19). One report per unit, sorted by label <crate>@<version> or <package>/<crate>@<version>
    let mut units: BTreeMap<Unit, Vec<&ExplainedEntry>> = BTreeMap::new();
    for entry in entries {
        if let Some(explanation) = &entry.explanation {
            units.entry(unit_of(explanation)).or_default().push(entry);
        }
    }
    let mut reports: Vec<VariantReport> = units
        .into_values()
        .map(|members| unit_report(&members))
        .collect();
    reports.sort_by(|a, b| a.label.cmp(&b.label));
    reports
}

/// The variants of one unit, reference first.
fn unit_report(members: &[&ExplainedEntry]) -> VariantReport {
    let first = members[0].explanation.as_ref().expect("explained");
    let mut groups: Vec<(Explanation, Vec<&ExplainedEntry>)> = Vec::new();
    for entry in members {
        let Some(explanation) = &entry.explanation else {
            continue;
        };
        // vhco:todo group-identical-explanations -- within a unit, entries whose explanations are equal ignoring recorded_at form one variant; its consumers are the union by target dir (latest last_used), its bytes the sum
        let identity = explanation.identity();
        match groups.iter_mut().find(|(known, _)| *known == identity) {
            Some((_, group)) => group.push(entry),
            None => groups.push((identity, vec![entry])),
        }
    }

    let mut variants: Vec<Variant> = groups
        .into_iter()
        .map(|(identity, group)| variant_of(identity, &group))
        .collect();

    // vhco:todo order-reference-first -- the reference variant has the most consumers, then the latest last_used, then the smallest key; the rest follow in the same order, indexed from 1
    variants.sort_by(|a, b| {
        b.consumers
            .len()
            .cmp(&a.consumers.len())
            .then_with(|| b.last_used.cmp(&a.last_used))
            .then_with(|| a.keys.first().cmp(&b.keys.first()))
    });
    for (position, variant) in variants.iter_mut().enumerate() {
        variant.index = position as u32 + 1;
    }

    // vhco:todo diff-against-reference -- each non-reference variant lists exactly the fields that differ from the reference, in the order version, features, codegen, edition, target, compiler, externs, env, other; list fields carry added/removed members, scalar fields the single values
    if let Some(reference) = variants.first().map(|v| v.explanation.clone()) {
        for variant in variants.iter_mut().skip(1) {
            variant.differs = differences(&reference, &variant.explanation);
        }
    }

    VariantReport {
        crate_name: first.crate_name.clone(),
        label: unit_label(first),
        package: first.package.clone(),
        version: first.crate_version.clone(),
        entries: members.len() as u32,
        allocated_bytes: members.iter().map(|entry| entry.allocated_bytes).sum(),
        variants,
        unexplained: Unexplained::default(),
    }
}

/// One variant from the entries sharing an explanation.
fn variant_of(identity: Explanation, members: &[&ExplainedEntry]) -> Variant {
    let mut keys: Vec<String> = members.iter().map(|entry| entry.key.clone()).collect();
    keys.sort();
    let mut by_dir: BTreeMap<String, i64> = BTreeMap::new();
    for consumer in members.iter().flat_map(|entry| entry.consumers.iter()) {
        let latest = by_dir
            .entry(consumer.target_dir.clone())
            .or_insert(i64::MIN);
        *latest = (*latest).max(consumer.last_used);
    }
    let consumers: Vec<Consumer> = by_dir
        .into_iter()
        .map(|(target_dir, last_used)| Consumer {
            target_dir,
            last_used,
        })
        .collect();
    let last_used = consumers.iter().map(|consumer| consumer.last_used).max();
    let recorded_at = members
        .iter()
        .filter_map(|entry| entry.explanation.as_ref())
        .map(|explanation| explanation.recorded_at)
        .max()
        .unwrap_or(0);
    Variant {
        index: 0,
        keys,
        allocated_bytes: members.iter().map(|entry| entry.allocated_bytes).sum(),
        explanation: Explanation {
            recorded_at,
            ..identity
        },
        consumers,
        last_used,
        differs: Vec::new(),
    }
}

/// The fields in which `variant` differs from `reference`, in canonical order.
pub fn differences(reference: &Explanation, variant: &Explanation) -> Vec<Difference> {
    let mut out = Vec::new();
    scalar(
        &mut out,
        "version",
        &reference.crate_version,
        &variant.crate_version,
    );
    list(&mut out, "features", &reference.features, &variant.features);
    list(&mut out, "codegen", &reference.codegen, &variant.codegen);
    scalar(&mut out, "edition", &reference.edition, &variant.edition);
    scalar(&mut out, "target", &reference.target, &variant.target);
    scalar(
        &mut out,
        "compiler",
        &Some(reference.compiler.clone()),
        &Some(variant.compiler.clone()),
    );
    let externs = |e: &Explanation| -> Vec<(String, String)> {
        e.externs
            .iter()
            .map(|x| (x.name.clone(), x.digest.clone()))
            .collect()
    };
    named(&mut out, "externs", &externs(reference), &externs(variant));
    named(
        &mut out,
        "env",
        &reference
            .env
            .iter()
            .map(|e| (e.name.clone(), e.value_digest.clone().unwrap_or_default()))
            .collect::<Vec<_>>(),
        &variant
            .env
            .iter()
            .map(|e| (e.name.clone(), e.value_digest.clone().unwrap_or_default()))
            .collect::<Vec<_>>(),
    );
    list(&mut out, "other", &reference.other, &variant.other);
    out
}

fn scalar(
    out: &mut Vec<Difference>,
    field: &str,
    reference: &Option<String>,
    mine: &Option<String>,
) {
    if reference != mine {
        out.push(Difference {
            field: field.to_string(),
            added: mine.iter().cloned().collect(),
            removed: reference.iter().cloned().collect(),
        });
    }
}

fn list(out: &mut Vec<Difference>, field: &str, reference: &[String], mine: &[String]) {
    if reference == mine {
        return;
    }
    let theirs: BTreeSet<&String> = reference.iter().collect();
    let ours: BTreeSet<&String> = mine.iter().collect();
    out.push(Difference {
        field: field.to_string(),
        added: ours.difference(&theirs).map(|s| s.to_string()).collect(),
        removed: theirs.difference(&ours).map(|s| s.to_string()).collect(),
    });
}

/// (name, digest) pairs: a name is added when its pair is new, removed when the
/// reference's pair is gone; a changed digest lists the name in both.
fn named(
    out: &mut Vec<Difference>,
    field: &str,
    reference: &[(String, String)],
    mine: &[(String, String)],
) {
    let theirs: BTreeSet<&(String, String)> = reference.iter().collect();
    let ours: BTreeSet<&(String, String)> = mine.iter().collect();
    if theirs == ours {
        return;
    }
    let added: BTreeSet<String> = ours.difference(&theirs).map(|(n, _)| n.clone()).collect();
    let removed: BTreeSet<String> = theirs.difference(&ours).map(|(n, _)| n.clone()).collect();
    out.push(Difference {
        field: field.to_string(),
        added: added.into_iter().collect(),
        removed: removed.into_iter().collect(),
    });
}
