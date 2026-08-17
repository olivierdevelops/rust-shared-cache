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
