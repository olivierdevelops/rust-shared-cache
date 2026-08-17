use crate::domain::{FlagArity, FlagSpec};
use crate::features::invocation::FlagRegistry;
use std::collections::HashMap;

// vhco:infra RustcFlagRegistry -- the set of rustc flags this cache understands
// vhco:about Deliberately an allowlist. A flag missing from it makes an invocation uncacheable, which costs a recompile; guessing could cost correctness.
pub struct RustcFlagRegistry {
    flags: HashMap<&'static str, bool>,
}

impl Default for RustcFlagRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl RustcFlagRegistry {
    pub fn new() -> Self {
        // (flag, takes a separate value)
        const FLAGS: &[(&str, bool)] = &[
            ("--crate-name", true),
            ("--crate-type", true),
            ("--edition", true),
            ("--emit", true),
            ("--out-dir", true),
            ("--target", true),
            ("--extern", true),
            ("--cfg", true),
            ("--check-cfg", true),
            ("--cap-lints", true),
            ("--error-format", true),
            ("--json", true),
            ("--diagnostic-width", true),
            ("--color", true),
            ("--sysroot", true),
            ("--remap-path-prefix", true),
            ("--explain", true),
            ("--test", false),
            ("-C", true),
            ("--codegen", true),
            ("-L", true),
            ("-l", true),
            ("-W", true),
            ("--warn", true),
            ("-A", true),
            ("--allow", true),
            ("-D", true),
            ("--deny", true),
            ("-F", true),
            ("--forbid", true),
            ("-O", false),
            ("-g", false),
            ("-v", false),
            ("--verbose", false),
        ];
        RustcFlagRegistry {
            flags: FLAGS.iter().copied().collect(),
        }
    }
}

impl FlagRegistry for RustcFlagRegistry {
    fn lookup(&self, flag: &str) -> Option<FlagSpec> {
        // `-Wunused` and `-Cdebuginfo=2` attach their value directly to a short flag.
        let resolved = self.flags.get(flag).copied().or_else(|| {
            if flag.len() > 2 && flag.starts_with('-') && !flag.starts_with("--") {
                self.flags.get(&flag[..2]).map(|_| false)
            } else {
                None
            }
        })?;
        Some(FlagSpec {
            name: flag.to_string(),
            arity: FlagArity {
                takes_value: resolved,
            },
        })
    }
}
