use crate::domain::ObserveError;
use crate::features::observe;
use crate::infra::{Blake3Hasher, CargoRunner, FsArtifactLister, ObservationDb, SystemClock};
use crate::io::cli::{render_machine_summary, render_report, Cli, Command};
use std::path::{Path, PathBuf};

// vhco:surface cli kind cli calls observe.collect_artifacts, observe.hash_artifacts, observe.analyze_duplication, observe.record_observation, observe.summarize_machine
// vhco:about The Cargo subcommand. Composition happens here and only here: adapters are built and passed into the pure use cases as ports.

// vhco:trigger cli observe/collect_artifacts = cargo shared-cache observe
// vhco:trigger cli observe/hash_artifacts = cargo shared-cache observe
// vhco:trigger cli observe/analyze_duplication = cargo shared-cache observe
// vhco:trigger cli observe/record_observation = cargo shared-cache observe
// vhco:trigger cli observe/summarize_machine = cargo shared-cache stats
pub fn run(cli: Cli) -> Result<i32, ObserveError> {
    match cli.command {
        Command::Observe { path, cargo_args } => observe_project(Path::new(&path), &cargo_args),
        Command::Stats => {
            let store =
                ObservationDb::open(&ObservationDb::default_path()).map_err(ObserveError::Store)?;
            let summary = observe::summarize_machine(&store).map_err(ObserveError::Store)?;
            print!("{}", render_machine_summary(&summary));
            Ok(0)
        }
        Command::Doctor => {
            doctor();
            Ok(0)
        }
    }
}

/// Observe one project: run the real build, hash what it produced, report duplication.
fn observe_project(path: &Path, cargo_args: &[String]) -> Result<i32, ObserveError> {
    // Composition root: build every adapter, then hand them to pure use cases.
    let runner = CargoRunner;
    let lister = FsArtifactLister;
    let hasher = Blake3Hasher;
    let clock = SystemClock;

    let (messages, exit_code) = runner.run(path, cargo_args)?;

    // The observer is inert: a failing build is still reported faithfully and its
    // exit code forwarded, rather than being masked by our own analysis.
    if exit_code != 0 {
        return Ok(exit_code);
    }

    let collected = observe::collect_artifacts(&messages, &lister);
    let hashed = observe::hash_artifacts(&collected.artifacts, &hasher);
    let report = observe::analyze_duplication(&hashed, collected.skipped_missing);

    let project = project_name(path);
    print!("\n{}", render_report(&project, &report));

    match ObservationDb::open(&ObservationDb::default_path()) {
        Ok(store) => {
            observe::record_observation(&project, &report, &store, &clock)
                .map_err(ObserveError::Store)?;
            if let Ok(summary) = observe::summarize_machine(&store) {
                if summary.project_count > 1 {
                    print!("{}", render_machine_summary(&summary));
                }
            }
        }
        // Losing the store must never fail a build — it is an index, not authority.
        Err(error) => eprintln!("shared-cache: observation store unavailable: {error}"),
    }

    Ok(exit_code)
}

fn project_name(path: &Path) -> String {
    std::fs::canonicalize(path)
        .unwrap_or_else(|_| PathBuf::from(path))
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "unknown".to_string())
}

fn doctor() {
    let db_path = ObservationDb::default_path();
    println!("observation store   {}", db_path.display());
    match ObservationDb::open(&db_path) {
        Ok(store) => match observe::summarize_machine(&store) {
            Ok(summary) => println!(
                "store               ok ({} project(s) observed)",
                summary.project_count
            ),
            Err(error) => println!("store               degraded: {error}"),
        },
        Err(error) => println!("store               unavailable: {error}"),
    }
    println!(
        "cargo               {}",
        std::env::var("CARGO").unwrap_or_else(|_| "cargo (from PATH)".to_string())
    );
    println!("mode                observe-only — this version never modifies a build");
}
