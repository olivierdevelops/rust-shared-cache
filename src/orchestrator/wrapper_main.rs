use rust_shared_cache::orchestrator;

/// Entry point for the `RUSTC_WRAPPER` binary.
///
/// Cargo invokes this as `rust-cache-rustc <rustc> <args...>` once per
/// compilation, so it must start fast and get out of the way when it cannot help.
fn main() {
    let argv: Vec<String> = std::env::args().collect();
    std::process::exit(orchestrator::run_wrapper(&argv));
}
