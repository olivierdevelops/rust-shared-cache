use crate::domain::{DuplicationReport, MachineSummary};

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
    let mut out = String::new();
    out.push_str(&format!(
        "cache directory     {}\n",
        report.cache_dir.display()
    ));
    out.push_str(&format!(
        "filesystem          same-device={} hardlink={} reflink={}\n",
        report.capabilities.same_device, report.capabilities.hardlink, report.capabilities.reflink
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
    let source = match report.policy.threshold_source {
        crate::domain::PolicySource::Default => "default",
        crate::domain::PolicySource::Environment => "RUST_CACHE_MIN_COMPILE_MS",
    };
    out.push_str(&format!(
        "store policy        min-compile-ms={} ({source})\n",
        report.policy.policy.minimum_compile_time_ms
    ));
    // vhco:todo report-remap -- automatic remapping changes what a dependency's artifacts contain, so the report states whether it is active and, when it is, the exact debugger setting that maps the placeholder back to the real target directory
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
