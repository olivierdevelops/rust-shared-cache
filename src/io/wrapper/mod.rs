//! The `RUSTC_WRAPPER` surface.
//!
//! Cargo invokes this as `rust-cache-rustc <path-to-rustc> <args...>`. The
//! contract with Cargo is strict: stdout, stderr and the exit code must be
//! forwarded exactly, because Cargo parses all three.

/// A wrapper invocation as Cargo presents it.
pub struct WrapperInvocation {
    pub rustc: String,
    pub args: Vec<String>,
}

impl WrapperInvocation {
    /// argv is `[wrapper, rustc, args...]`.
    pub fn from_argv(argv: &[String]) -> Option<Self> {
        let rustc = argv.get(1)?.clone();
        Some(WrapperInvocation {
            rustc,
            args: argv[2..].to_vec(),
        })
    }
}
