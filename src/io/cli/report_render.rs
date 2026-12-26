use crate::domain::{DuplicationReport, MachineSummary, ReuseSummary};

/// Human-readable byte sizes. The report is read by people deciding whether a
/// cache is worth building, so raw byte counts would be the wrong output.
pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} {}", bytes, UNITS[unit])
    } else {
        format!("{:.1} {}", value, UNITS[unit])
    }
}

pub fn render_report(project: &str, report: &DuplicationReport) -> String {
    let mut out = String::new();
    out.push_str(&format!("Artifact observation for {project}\n"));
    out.push_str(&format!(
        "  artifacts          {:>8} files   {:>12}\n",
        report.total_files,
        human_bytes(report.total_bytes)
    ));
    out.push_str(&format!(
        "  unique content     {:>8} files   {:>12}\n",
        report.unique_files,
        human_bytes(report.unique_bytes)
    ));
    out.push_str(&format!(
        "  duplication ratio  {:>8}          {:>11.1}%\n",
        "",
        report.duplication_ratio * 100.0
    ));
    out.push_str(&format!(
        "  potential saving   {:>8}          {:>12}\n",
        "",
        human_bytes(report.wasted_bytes())
    ));
    if report.skipped_missing > 0 {
        out.push_str(&format!(
            "  skipped (missing)  {:>8} files\n",
            report.skipped_missing
        ));
    }

    if !report.by_kind.is_empty() {
        out.push_str("\nBy artifact kind:\n");
        for kind in &report.by_kind {
            let ratio = if kind.total_bytes == 0 {
                0.0
            } else {
                (kind.total_bytes - kind.unique_bytes) as f64 / kind.total_bytes as f64
            };
            out.push_str(&format!(
                "  {:<8} {:>5} files  {:>12} total  {:>12} unique  {:>5.1}% dup\n",
                kind.kind.label(),
                kind.file_count,
                human_bytes(kind.total_bytes),
                human_bytes(kind.unique_bytes),
                ratio * 100.0
            ));
        }
    }

    let wasteful: Vec<_> = report
        .by_package
        .iter()
        .filter(|p| p.wasted_bytes > 0)
        .take(20)
        .collect();
    if !wasteful.is_empty() {
        out.push_str("\nLargest duplicated packages:\n");
        for package in wasteful {
            out.push_str(&format!(
                "  {:<28} {:>12} wasted  ({} copies)\n",
                package.package_name,
                human_bytes(package.wasted_bytes),
                package.copies
            ));
        }
    }

    out
}

/// The Cache reuse section of `stats` (PROP-2026-0010 API-03, CMD-01). Every
/// figure is a lower bound and says so.
pub fn render_reuse_summary(summary: &ReuseSummary) -> String {
    let mut out = String::from("Cache reuse (from the cache; all projects):\n");
    if summary.entries == 0 {
        out.push_str("  no entries yet — build a project with the cache enabled\n");
        return out;
    }
    out.push_str(&format!(
        "  entries                  {}  ({})\n",
        summary.entries,
        human_bytes(summary.entry_bytes)
    ));
    if summary.own_crate_entries > 0 {
        out.push_str(&format!(
            "  of them own crates       {}  ({})\n",
            summary.own_crate_entries,
            human_bytes(summary.own_crate_bytes)
        ));
    }
    out.push_str(&format!(
        "  used by ≥ 2 target dirs  {}  ({})\n",
        summary.reused_entries,
        human_bytes(summary.reused_bytes)
    ));
    out.push_str(&format!(
        "  restores elsewhere       {}  (at least; counted once per target directory)\n",
        summary.restores
    ));
    out.push_str(&format!(
        "  restored, not compiled   {}\n",
        human_bytes(summary.restored_bytes)
    ));
    if summary.timed_reused_entries == 0 {
        out.push_str(
            "  compile time avoided     unknown (recorded for entries stored by v0.5.0 or later)\n",
        );
    } else {
        out.push_str(&format!(
            "  compile time avoided     at least {}  (known for {} of {} reused entries)\n",
            human_duration(summary.avoided_ms),
            summary.timed_reused_entries,
            summary.reused_entries
        ));
    }
    out
}

/// `<h>h <m>m <s>s`, leading zero units dropped; `0s` for under a second.
fn human_duration(ms: u64) -> String {
    let seconds = ms / 1000;
    let (h, m, s) = (seconds / 3600, (seconds / 60) % 60, seconds % 60);
    if h > 0 {
        format!("{h}h {m}m {s}s")
    } else if m > 0 {
        format!("{m}m {s}s")
    } else {
        format!("{s}s")
    }
}

pub fn render_machine_summary(summary: &MachineSummary) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "\nMachine-wide ({} observed project(s)):\n",
        summary.project_count
    ));
    out.push_str(&format!(
        "  total artifact bytes  {:>14}\n",
        human_bytes(summary.total_bytes)
    ));
    out.push_str(&format!(
        "  unique content bytes  {:>14}\n",
        human_bytes(summary.unique_bytes)
    ));
    out.push_str(&format!(
        "  potential saving      {:>14}  ({:.1}%)\n",
        human_bytes(summary.potential_saving_bytes),
        summary.duplication_ratio * 100.0
    ));
    out
}

use crate::domain::{DoctorReport, GcReport};

/// Parse a human size such as `20GB`, `512MiB` or a bare byte count.
pub fn parse_size(text: &str) -> Option<u64> {
    let trimmed = text.trim();
    let split = trimmed
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(trimmed.len());
    let (number, unit) = trimmed.split_at(split);
    let value: f64 = number.parse().ok()?;
    let multiplier = match unit.trim().to_ascii_lowercase().as_str() {
        "" | "b" => 1.0,
        "kb" => 1_000.0,
        "kib" | "k" => 1024.0,
        "mb" => 1_000_000.0,
        "mib" | "m" => 1024.0 * 1024.0,
        "gb" => 1_000_000_000.0,
        "gib" | "g" => 1024.0 * 1024.0 * 1024.0,
        "tb" => 1_000_000_000_000.0,
        "tib" | "t" => 1024.0_f64.powi(4),
        _ => return None,
    };
    Some((value * multiplier) as u64)
}

pub fn render_gc(report: &GcReport) -> String {
    let verb = if report.dry_run {
        "would remove"
    } else {
        "removed"
    };
    format!(
        "garbage collection: scanned {} entries, {verb} {} ({} apparent, {} freed on disk){}\n",
        report.scanned,
        report.evicted,
        human_bytes(report.freed_bytes),
        human_bytes(report.reclaimed_bytes),
        if report.dry_run {
            " — dry run, nothing was deleted"
        } else {
            ""
        }
    )
}

pub fn render_doctor(report: &DoctorReport) -> String {
    use crate::domain::{AutoGcStatus, CRouteStatus, WrapperStatus};
    let mut out = String::new();
    // PROP-2026-0009 CMD-04: what a bug report from another machine needs first.
    out.push_str(&format!(
        "version             rust-shared-cache {}\n",
        report.version
    ));
    if !report.platform.is_empty() {
        out.push_str(&format!("platform            {}\n", report.platform));
    }
    let wrapper = match &report.wrapper {
        WrapperStatus::EnabledInFile { path } => format!("enabled in {}", path.display()),
        WrapperStatus::EnabledByEnv { value } => format!("enabled by RUSTC_WRAPPER={value}"),
        WrapperStatus::NotEnabled => {
            "not enabled \u{2014} run `cargo shared-cache enable`".to_string()
        }
        WrapperStatus::Foreign { value, path } => format!(
            "another wrapper is configured: \"{value}\" in {}",
            path.display()
        ),
    };
    out.push_str(&format!("wrapper             {wrapper}\n"));
    let c_route = match &report.c_route {
        CRouteStatus::OnInFile { path } => format!("on (HOST_CC in {})", path.display()),
        CRouteStatus::OnByEnv { variable } => format!("on ({variable} in this shell)"),
        CRouteStatus::Off => "off".to_string(),
        CRouteStatus::NotRouted => {
            "not routed (RUST_CACHE_C is set; run: cargo shared-cache enable --c)".to_string()
        }
        CRouteStatus::RoutedButOff => "routed, but RUST_CACHE_C is off".to_string(),
    };
    out.push_str(&format!("C caching           {c_route}\n"));
    let limits = |max_bytes: u64, days: i64| {
        let size = if max_bytes == 0 {
            "no size limit".to_string()
        } else {
            human_bytes(max_bytes)
        };
        let age = if days == 0 {
            "no age limit".to_string()
        } else {
            format!("{days} days")
        };
        format!("limits {size} / {age}")
    };
    let auto_gc = match &report.auto_gc {
        AutoGcStatus::Off => "off (RUST_CACHE_NO_AUTO_GC is set)".to_string(),
        AutoGcStatus::NeverRun { max_bytes, days } => {
            format!("never run, {}", limits(*max_bytes, *days))
        }
        AutoGcStatus::LastRun {
            at,
            max_bytes,
            days,
        } => format!(
            "last run {} {:02}:{:02} UTC, {}",
            civil_date(*at),
            at.rem_euclid(86_400) / 3600,
            at.rem_euclid(3600) / 60,
            limits(*max_bytes, *days)
        ),
    };
    out.push_str(&format!("auto gc             {auto_gc}\n"));
    if report.disabled {
        out.push_str(
            "cache               DISABLED (RUST_CACHE_DISABLE is set) \u{2014} builds bypass the cache\n",
        );
    }
    out.push_str(&format!(
        "cache directory     {}\n",
        report.cache_dir.display()
    ));
    out.push_str(&format!(
        "filesystem          same-device={} hardlink={} reflink={}{}\n",
        report.capabilities.same_device,
        report.capabilities.hardlink,
        report.capabilities.reflink,
        // PROP-2026-0017 CMD-01: shown where it applies (macOS).
        if report.capabilities.clonefile {
            " clonefile=true"
        } else {
            ""
        }
    ));
    out.push_str(&format!(
        "materialization     {}\n",
        report.strategy.label()
    ));
    out.push_str(&format!(
        "entries             {} ({} apparent, {} only in the cache)\n",
        report.entry_count,
        human_bytes(report.total_bytes),
        human_bytes(report.reclaimable_bytes)
    ));
    if report.closures.holding > 0 {
        out.push_str(&format!(
            "closure records     {} ({} still hold environment values \u{2014} run `cargo shared-cache gc`)\n",
            report.closures.scanned, report.closures.holding
        ));
    } else {
        out.push_str(&format!(
            "closure records     {} (none hold environment values)\n",
            report.closures.scanned
        ));
    }
    let source = match report.policy.threshold_source {
        crate::domain::PolicySource::Default => "default",
        crate::domain::PolicySource::Environment => "RUST_CACHE_MIN_COMPILE_MS",
    };
    let own_crates = if report.policy.policy.cache_project_crates {
        "on (RUST_CACHE_WORKSPACE)"
    } else {
        "off"
    };
    out.push_str(&format!(
        "store policy        min-compile-ms={} ({source}), own crates: {own_crates}\n",
        report.policy.policy.minimum_compile_time_ms
    ));
    // invariant report-remap (PROP-2026-0011) -- automatic remapping changes what a dependency's artifacts contain, so the report states whether it is active and, when it is, the exact debugger setting that maps the placeholder back to the real target directory
    match (report.remap.status, report.remap.rules.first()) {
        (crate::domain::RemapStatus::Injected, Some(rule)) => {
            out.push_str(&format!(
                "auto-remap          on — {} => {} (dependency crates only)\n",
                rule.from, rule.to
            ));
            out.push_str(&format!(
                "debugger            gdb: set substitute-path {} {}\n                    lldb: settings set target.source-map {} {}\n",
                rule.to, rule.from, rule.to, rule.from
            ));
        }
        (crate::domain::RemapStatus::Disabled, _) => {
            out.push_str("auto-remap          off (RUST_CACHE_NO_AUTO_REMAP is set)\n");
        }
        _ => out.push_str(
            "auto-remap          unavailable (no Cargo target directory found under the working directory)\n",
        ),
    }
    for warning in &report.warnings {
        out.push_str(&format!("\nwarning: {warning}\n"));
    }
    out
}

/// `YYYY-MM-DD` (UTC) for Unix seconds.
pub fn civil_date(secs: i64) -> String {
    // Howard Hinnant's days-to-civil algorithm.
    let days = secs.div_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// `field (detail)` as `why` and `align` print a difference: list members as
/// `+added`, `-removed` and `~changed` (in both); scalars as `old → new`.
pub fn render_difference(difference: &crate::domain::Difference) -> String {
    let scalar = matches!(
        difference.field.as_str(),
        "version" | "edition" | "target" | "compiler"
    );
    let detail = if scalar {
        let old = difference
            .removed
            .first()
            .map(String::as_str)
            .unwrap_or("?");
        let new = difference.added.first().map(String::as_str).unwrap_or("?");
        format!("{old} \u{2192} {new}")
    } else {
        let mut parts = Vec::new();
        for name in &difference.added {
            let sign = if difference.removed.contains(name) {
                '~'
            } else {
                '+'
            };
            parts.push(format!("{sign}{name}"));
        }
        for name in &difference.removed {
            if !difference.added.contains(name) {
                parts.push(format!("-{name}"));
            }
        }
        parts.join(", ")
    };
    if detail.is_empty() {
        difference.field.clone()
    } else {
        format!("{} ({detail})", difference.field)
    }
}

/// `why` text output (PROP-2026-0006 CMD-01, r6): one block per unit.
pub fn render_why(
    crate_name: &str,
    reports: &[crate::domain::VariantReport],
    limit: u32,
) -> String {
    if reports.iter().all(|report| report.entries == 0) {
        return format!("{crate_name}: not in the cache\n");
    }
    let mut out = String::new();
    for report in reports {
        if report.variants.is_empty() {
            out.push_str(&format!(
                "{}: {} entries, {} allocated\n",
                report.label,
                report.entries,
                human_bytes(report.allocated_bytes)
            ));
        } else {
            out.push_str(&format!(
                "{}: {} variants, {} entries, {} allocated\n",
                report.label,
                report.variants.len(),
                report.entries,
                human_bytes(report.allocated_bytes)
            ));
        }
        for variant in report.variants.iter().take(limit as usize) {
            let explanation = &variant.explanation;
            let users = variant.consumers.len();
            out.push_str(&format!(
                "  [{}] {}  features=[{}]  used by {} target {}  last used {}\n",
                variant.index,
                explanation.crate_version.as_deref().unwrap_or("?"),
                explanation.features.join(","),
                users,
                if users == 1 { "dir" } else { "dirs" },
                variant
                    .last_used
                    .map(civil_date)
                    .unwrap_or_else(|| "never".to_string())
            ));
            if !variant.differs.is_empty() {
                let fields: Vec<String> = variant.differs.iter().map(render_difference).collect();
                out.push_str(&format!("      differs from [1]: {}\n", fields.join(", ")));
            }
        }
        if report.unexplained.entries > 0 {
            out.push_str(&format!(
                "  [u] unexplained: {} entries stored before v0.3.10\n",
                report.unexplained.entries
            ));
        }
    }
    out
}

/// `align` text output (PROP-2026-0006 CMD-02, r4).
pub fn render_align(report: &crate::domain::AlignmentReport) -> String {
    if report.crates.is_empty() {
        return "nothing to align\n".to_string();
    }
    let mut out = String::new();
    if report.roots.is_empty() {
        out.push_str("root causes: none\n");
    } else {
        out.push_str("root causes\n");
        let rows: Vec<[String; 4]> = report
            .roots
            .iter()
            .map(|root| {
                let differences: Vec<String> =
                    root.differences.iter().map(render_difference).collect();
                [
                    root.crate_name.clone(),
                    differences.join(", "),
                    format!("{} dependents", root.dependents.len()),
                    human_bytes(root.attributed_bytes),
                ]
            })
            .collect();
        out.push_str(&table(&rows, "  "));
    }
    let mut rows = vec![[
        "crate".to_string(),
        "variants".to_string(),
        "reclaimable".to_string(),
        "differs in".to_string(),
        "cause".to_string(),
    ]];
    for aligned in &report.crates {
        rows.push([
            aligned.crate_name.clone(),
            aligned.variants.to_string(),
            human_bytes(aligned.reclaimable_bytes),
            aligned.fields.join(", "),
            if aligned.follows_from.is_empty() {
                "root".to_string()
            } else {
                format!("follows {}", aligned.follows_from.join(", "))
            },
        ]);
    }
    out.push_str(&table(&rows, ""));
    out.push_str(&format!(
        "{} crates, {} held by non-majority variants (advice only; nothing was changed)\n",
        report.crates.len(),
        human_bytes(report.total_reclaimable_bytes)
    ));
    out
}

/// Left-aligned columns separated by two spaces.
fn table<const N: usize>(rows: &[[String; N]], indent: &str) -> String {
    let mut widths = [0usize; N];
    for row in rows {
        for (column, cell) in row.iter().enumerate() {
            widths[column] = widths[column].max(cell.chars().count());
        }
    }
    let mut out = String::new();
    for row in rows {
        let mut line = indent.to_string();
        for (column, cell) in row.iter().enumerate() {
            if column + 1 == N {
                line.push_str(cell);
            } else {
                line.push_str(&format!("{cell:<width$}  ", width = widths[column]));
            }
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

/// The `gc` closure-record line (PROP-2026-0008 IO-02). No names or values.
pub fn render_scrub(report: &crate::domain::ScrubReport, dry_run: bool) -> String {
    let (verb, count) = if dry_run {
        ("would scrub", report.holding)
    } else {
        ("scrubbed", report.scrubbed)
    };
    let failed = if report.failed > 0 {
        format!(", {} failed", report.failed)
    } else {
        String::new()
    };
    format!(
        "closure records: scanned {}, {verb} environment values from {count}{failed}\n",
        report.scanned
    )
}

/// `gc`'s closure-record age pass (PROP-2026-0009 CMD-03).
pub fn render_closure_deletion(
    report: &crate::domain::DeleteReport,
    days: i64,
    dry_run: bool,
) -> String {
    let verb = if dry_run { "would delete" } else { "deleted" };
    let failed = if report.failed > 0 {
        format!(", {} failed", report.failed)
    } else {
        String::new()
    };
    format!(
        "closure records: {verb} {} unused for more than {days} days{failed}\n",
        report.deleted
    )
}

/// `enable`'s stdout (PROP-2026-0009 CMD-01). A conflict prints nothing here;
/// its error goes to stderr.
pub fn render_enable(decision: &crate::domain::EnableDecision, path: &std::path::Path) -> String {
    use crate::domain::EnableDecision;
    let enabled = |wrapper: &str| {
        format!(
            "enabled: build.rustc-wrapper = \"{wrapper}\" in {}\n",
            path.display()
        )
    };
    let undo = "undo with: cargo shared-cache disable\n";
    match decision {
        EnableDecision::Set { wrapper } => format!("{}{undo}", enabled(wrapper)),
        EnableDecision::Replace { previous, wrapper } => format!(
            "{}replaced previous value \"{previous}\"\n{undo}",
            enabled(wrapper)
        ),
        EnableDecision::AlreadyEnabled => format!("already enabled in {}\n", path.display()),
        EnableDecision::Conflict { .. } => String::new(),
    }
}

/// `enable`'s stdout with the C routing (PROP-2026-0022 CMD-01): `text` is `render_enable`'s, and
/// the undo line stays last. `written` is false when `--c` found nothing to change.
pub fn render_c_routed(text: &str, written: bool, path: &std::path::Path) -> String {
    let undo = "undo with: cargo shared-cache disable\n";
    if !written {
        let line = format!("C caching already enabled in {}\n", path.display());
        return match text.strip_suffix(undo) {
            Some(head) => format!("{head}{line}{undo}"),
            None => format!("{text}{line}"),
        };
    }
    format!(
        "{}enabled: C caching, with env.HOST_CC, env.HOST_CXX and env.RUST_CACHE_C in the same file\n{undo}",
        text.strip_suffix(undo).unwrap_or(text)
    )
}

/// `disable`'s C line (PROP-2026-0022 CMD-02). `keys` is what was removed.
pub fn render_c_unrouted(keys: &[String], path: &std::path::Path) -> String {
    let names: Vec<String> = keys.iter().map(|key| format!("env.{key}")).collect();
    match names.split_last() {
        None => format!("C caching not enabled in {}\n", path.display()),
        Some((last, [])) => format!(
            "disabled: C caching; removed {last} from {}\n",
            path.display()
        ),
        Some((last, head)) => format!(
            "disabled: C caching; removed {} and {last} from {}\n",
            head.join(", "),
            path.display()
        ),
    }
}

/// `disable`'s stdout (PROP-2026-0009 CMD-02). A foreign value prints nothing
/// here; its error goes to stderr.
pub fn render_disable(
    decision: &crate::domain::DisableDecision,
    path: &std::path::Path,
    cache_dir: &std::path::Path,
) -> String {
    use crate::domain::DisableDecision;
    match decision {
        DisableDecision::NotEnabled => format!("not enabled in {}\n", path.display()),
        DisableDecision::Remove => format!(
            "disabled: removed build.rustc-wrapper from {}\nthe cache in {dir} was kept; remove it with: rm -rf {dir}\n",
            path.display(),
            dir = cache_dir.display()
        ),
        DisableDecision::Foreign { .. } => String::new(),
    }
}

/// A unit's first path, its fingerprint directory: `<profile>/.fingerprint/<pkg>-<hash>`
/// (Cargo up to 1.99) or `<profile>/build/<crate>/<hash>/fingerprint` (Cargo 1.100,
/// PROP-2026-0019 C-03). Compared by path components.
fn is_unit_head(path: &str) -> bool {
    let parts: Vec<&std::ffi::OsStr> = std::path::Path::new(path)
        .components()
        .map(|component| component.as_os_str())
        .collect();
    let at = |back: usize| parts.len().checked_sub(back).map(|index| parts[index]);
    at(2) == Some(std::ffi::OsStr::new(".fingerprint"))
        || (at(1) == Some(std::ffi::OsStr::new("fingerprint"))
            && at(4) == Some(std::ffi::OsStr::new("build")))
}

/// One target directory's result, from its plan and the paths that could not be
/// removed (PROP-2026-0016 TYPE-03). A unit is counted by its fingerprint directory.
pub fn trim_target_report(
    plan: &crate::domain::TrimPlan,
    failures: Vec<crate::domain::TrimFailure>,
) -> crate::domain::TrimTargetReport {
    let failed: Vec<String> = failures
        .iter()
        .map(|failure| failure.path.clone())
        .collect();
    let count = |kind: &str| {
        plan.actions
            .iter()
            .filter(|action| action.kind == kind)
            .filter(|action| kind != "unit" || is_unit_head(&action.path))
            .count() as u32
    };
    let freed_bytes = plan
        .actions
        .iter()
        .filter(|action| !failed.contains(&action.path))
        .map(|action| action.bytes)
        .sum();
    crate::domain::TrimTargetReport {
        target_dir: plan.target_dir.clone(),
        units: count("unit"),
        incremental: count("incremental"),
        tmp: count("tmp"),
        freed_bytes,
        skipped: plan.skipped.clone(),
        failed,
        failures,
    }
}

/// `trim`'s text report (PROP-2026-0016 CMD-01). `home` is shown as `~`.
pub fn render_trim(report: &crate::domain::TrimReport, home: Option<&str>) -> String {
    let show = |path: &str| match home {
        Some(home) if !home.is_empty() && path.starts_with(home) => {
            format!("~{}", &path[home.len()..])
        }
        _ => path.to_string(),
    };
    let mut out = String::new();
    let mut skipped_profiles = 0usize;
    for target in &report.targets {
        let dir = show(&target.target_dir);
        let removed = target.units + target.incremental + target.tmp;
        if removed > 0 {
            out.push_str(&format!(
                "{dir}: {} {} superseded units, {} incremental dirs, {} tmp entries ({} freed on disk)\n",
                if report.dry_run { "would remove" } else { "removed" },
                target.units,
                target.incremental,
                target.tmp,
                human_bytes(target.freed_bytes)
            ));
        } else if target.skipped.is_empty() && target.failed.is_empty() {
            out.push_str(&format!("{dir}: nothing to trim\n"));
        }
        for skipped in &target.skipped {
            if !(skipped.ends_with("/tmp") || skipped.ends_with("\\tmp")) {
                skipped_profiles += 1;
            }
            // Either separator: a profile is joined with the platform's (`\` on Windows).
            let relative = skipped
                .strip_prefix(target.target_dir.as_str())
                .and_then(|rest| rest.strip_prefix(['/', '\\']))
                .unwrap_or(skipped);
            out.push_str(&format!("{dir}: skipped {relative} (build running)\n"));
        }
        for failure in &target.failures {
            out.push_str(&format!(
                "{dir}: failed to remove {}: {}\n",
                show(&failure.path),
                failure.error
            ));
        }
    }
    if report.targets.is_empty() {
        out.push_str("trim: no target directories recorded yet\n");
    } else {
        out.push_str(&format!(
            "trim: {} {} in {} target dirs ({} profiles skipped; units unused for {} days)\n",
            if report.dry_run {
                "would free"
            } else {
                "freed"
            },
            human_bytes(report.freed_bytes),
            report.targets.len(),
            skipped_profiles,
            report.older_than_days
        ));
    }
    out
}

/// `doctor`'s `auto trim` line (PROP-2026-0016 CMD-03). `off_reason` is the variable
/// that turns it off, if any.
pub fn render_trim_status(off_reason: Option<&str>, days: u32, recorded: usize) -> String {
    match off_reason {
        Some(variable) => format!("auto trim           off ({variable})\n"),
        None => format!(
            "auto trim           on, units unused for {days} days, {recorded} target dirs recorded\n"
        ),
    }
}

/// `doctor`'s `access times` line (PROP-2026-0018 CMD-02).
pub fn render_access_times(maintained: Option<bool>) -> String {
    match maintained {
        Some(true) => "access times        updated\n".to_string(),
        Some(false) => {
            let cause = if cfg!(windows) {
                "NTFS last-access updates off"
            } else {
                "noatime"
            };
            format!("access times        not updated ({cause}) \u{2014} trim judges use by build time\n")
        }
        None => "access times        unknown\n".to_string(),
    }
}

/// `text` with `line` inserted after the first line starting with `prefix`, or appended
/// when there is none. Used for `doctor` lines that are not part of `DoctorReport`.
pub fn insert_line_after(text: &str, prefix: &str, line: &str) -> String {
    let mut out = String::with_capacity(text.len() + line.len());
    let mut inserted = false;
    for piece in text.split_inclusive('\n') {
        out.push_str(piece);
        if !inserted && piece.starts_with(prefix) {
            out.push_str(line);
            inserted = true;
        }
    }
    if !inserted {
        out.push_str(line);
    }
    out
}
