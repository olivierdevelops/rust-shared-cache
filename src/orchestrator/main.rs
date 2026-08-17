use clap::Parser;
use rust_shared_cache::io::cli::Cli;
use rust_shared_cache::orchestrator;

/// Entry point for the `cargo shared-cache` subcommand.
///
/// This is the composition root's outermost shell: it does no work of its own
/// beyond argument handling, delegating immediately to the orchestrator.
fn main() {
    // Invoked as `cargo shared-cache …`, Cargo passes "shared-cache" as argv[1];
    // strip it so clap sees the same arguments either way.
    let mut args: Vec<String> = std::env::args().collect();
    if args.get(1).map(|a| a == "shared-cache").unwrap_or(false) {
        args.remove(1);
    }

    let cli = Cli::parse_from(args);
    match orchestrator::run(cli) {
        Ok(code) => std::process::exit(code),
        Err(error) => {
            eprintln!("cargo-shared-cache: {error}");
            std::process::exit(1);
        }
    }
}
