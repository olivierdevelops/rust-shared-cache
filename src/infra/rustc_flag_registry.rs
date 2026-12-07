use crate::domain::{FlagArity, FlagOrdering, FlagSpec};
use crate::features::invocation::FlagRegistry;
use std::collections::HashMap;

/// One registry row: does the flag take a separate value, and does repeating it
/// in a different order change what rustc produces?
type FlagRow = (bool, FlagOrdering);

// vhco:infra RustcFlagRegistry -- the set of rustc flags this cache understands
// vhco:about Deliberately an allowlist, on two axes. A flag missing from it makes an invocation uncacheable, which costs a recompile; guessing could cost correctness. A flag present but classified Unclassified is refused for the same reason — we know how to parse it but not whether reordering it is safe.
pub struct RustcFlagRegistry {
    flags: HashMap<&'static str, FlagRow>,
}

impl Default for RustcFlagRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl RustcFlagRegistry {
    pub fn new() -> Self {
        use FlagOrdering::{LastWins, Sequence, Set};

        // (flag, takes a separate value, ordering class)
        //
        // The ordering column is the N1 addition. Each classification is a claim
        // about rustc's behaviour that a test in tests/invocation_ordering.rs
        // holds us to:
        //
        //   Set       reordering is provably irrelevant — the flag denotes membership
        //   Sequence  the compiler or linker consumes occurrences in order
        //   LastWins  a later occurrence overrides an earlier one entirely
        //
        // When in doubt the honest classification is Sequence: it costs a hit
        // when two orderings were in fact equivalent, whereas a wrong Set costs
        // correctness.
        const FLAGS: &[(&str, bool, FlagOrdering)] = &[
            // Identity of the compilation — appear once; order cannot matter.
            ("--crate-name", true, LastWins),
            ("--crate-type", true, Set),
            ("--edition", true, LastWins),
            ("--emit", true, Set),
            ("--out-dir", true, LastWins),
            ("--target", true, LastWins),
            ("--test", false, Set),
            // `--extern name=path` is captured as a typed field and sorted by
            // NAME during normalization, so the argv order is irrelevant.
            ("--extern", true, Set),
            // cfg is set membership: `--cfg a --cfg b` == `--cfg b --cfg a`.
            ("--cfg", true, Set),
            ("--check-cfg", true, Set),
            // Native library search paths: rustc searches them IN ORDER, so the
            // first match wins and reordering can select a different library.
            ("-L", true, Sequence),
            ("-l", true, Sequence),
            // Codegen options. `-C link-arg` reaches the linker in sequence and
            // is the reason this whole classification exists; the rest are
            // last-wins, but a single class must cover the flag, and Sequence is
            // the safe side of that choice.
            ("-C", true, Sequence),
            ("--codegen", true, Sequence),
            // Lint flags: rustc gives a later flag precedence for the same lint,
            // so ordering decides whether the compile succeeds at all.
            ("-W", true, Sequence),
            ("--warn", true, Sequence),
            ("-A", true, Sequence),
            ("--allow", true, Sequence),
            ("-D", true, Sequence),
            ("--deny", true, Sequence),
            ("-F", true, Sequence),
            ("--forbid", true, Sequence),
            // Cargo 1.100 passes --force-warn=unused_crate_dependencies on every call
            // (PROP-2026-0019 C-01); a lint level, so keyed in order like the others.
            ("--force-warn", true, Sequence),
            ("--cap-lints", true, LastWins),
            // Remap rules are applied in order with last-match semantics, so
            // overlapping prefixes are not interchangeable.
            ("--remap-path-prefix", true, Sequence),
            // Sysroot is captured as a typed field; a single value.
            ("--sysroot", true, LastWins),
            // Diagnostics only — dropped during normalization, so their class is
            // never consulted. Set is recorded for completeness.
            ("--error-format", true, Set),
            ("--json", true, Set),
            ("--diagnostic-width", true, Set),
            ("--color", true, Set),
            ("--explain", true, Set),
            ("-v", false, Set),
            ("--verbose", false, Set),
            // Shorthand codegen switches: presence, not position.
            ("-O", false, Set),
            ("-g", false, Set),
        ];
        RustcFlagRegistry {
            flags: FLAGS
                .iter()
                .map(|(name, takes_value, ordering)| (*name, (*takes_value, *ordering)))
                .collect(),
        }
    }
}

impl FlagRegistry for RustcFlagRegistry {
    fn lookup(&self, flag: &str) -> Option<FlagSpec> {
        // `-Wunused` and `-Cdebuginfo=2` attach their value directly to a short
        // flag. The glued form inherits the ordering class of the short flag it
        // resolves to — `-Clink-arg=…` is as order-sensitive as `-C link-arg=…`.
        let (takes_value, ordering) = self.flags.get(flag).copied().or_else(|| {
            if flag.len() > 2 && flag.starts_with('-') && !flag.starts_with("--") {
                self.flags
                    .get(&flag[..2])
                    .map(|(_, ordering)| (false, *ordering))
            } else {
                None
            }
        })?;
        Some(FlagSpec {
            name: flag.to_string(),
            arity: FlagArity { takes_value },
            ordering,
        })
    }
}
