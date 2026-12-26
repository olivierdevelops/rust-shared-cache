use rust_shared_cache::orchestrator;

/// Entry point for `rust-cache-cc`, the stand-in C compiler (PROP-2026-0022).
///
/// The `cc` crate starts it as an ordinary compiler, through `HOST_CC`. It runs the user's
/// `CC`, or `cc`, through the C cache.
fn main() {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    std::process::exit(orchestrator::run_c_stand_in(&args, "CC", "cc"));
}
