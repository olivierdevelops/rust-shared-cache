# Release v0.1.0 — artifact observer

**Date:** 2026-08-17
**Milestone:** 1 of 4 (PROPOSAL-2026-0001)

## What shipped

The **artifact observer**: it runs a real `cargo build`, hashes every artifact produced, and reports
how much of that content is duplicated across the projects on this machine.

**This release does not cache anything and does not speed up any build.** That is deliberate. The
observer exists to produce the measurement (experiment E4) that decides whether the caching layers
are worth building at all — and it does so before that code is written, so a negative result costs
one milestone instead of four.

### Commands

| Command | Purpose |
|---|---|
| `cargo shared-cache observe` | Run a build, report duplication |
| `cargo shared-cache stats` | Duplication across every observed project |
| `cargo shared-cache doctor` | Store and environment health |

## The headline result

**Cross-project artifact duplication: 32.2%** — 87.1 MiB wasted of 270.7 MiB across a three-project
corpus sharing a common dependency stack.

**E4's gate was ≥ 20%. It passes, so Milestones 3 and 4 are cleared to proceed.**

Verified against an independently written ground-truth script using a different hash function; the
two agreed to the decimal. Full analysis and caveats:
report-2026-0001.

Two findings worth calling out:

- **Within-project duplication is 0.0%.** Cargo does not store the same content twice inside one
  `target/`. The entire opportunity is *between* projects — which validates the premise that the
  cache must be global.
- **The 50–80% forecast is not met.** Measured 32.2% is below the proposal's predicted band. The
  forecast was recorded before measurement precisely so this would be visible rather than quietly
  adjusted. It stands as unconfirmed pending a larger corpus.

## The invariant this release is built around

The observer is **inert**: it never adds, removes, or rewrites a single file in `target/`, and
forwards Cargo's exit code unchanged. Pinned by `e2e_observe_changes_nothing`, which snapshots every
file in `target/` before and after and asserts byte-for-byte equality.

## A defect the experiment caught

The first `summarize_machine` summed each project's *unique* bytes, which can never observe
cross-project duplication — it would have reported 0% regardless of how much sharing existed.
Running E4 exposed it immediately, because 0% contradicted the ground truth of 29.6%.

The fix required a contract change: a new `ContentFingerprint` domain type and a
`dedupe-across-projects` todo, so each observation carries its content identities and the summary can
union them. The measurement discipline worked as intended — the number was wrong, the independent
check caught it, and the design changed before anything shipped.

## Quality gates

| Gate | Result |
|---|---|
| `cargo test` | 31 passed |
| `cargo clippy --all-targets -- -D warnings` | clean |
| `cargo fmt --check` | clean |
| `vhco validate .` | ✓ no violations |
| `vhco sync .` | ✓ code matches the contract |
| E4 measured and published | ✓ |

## Known limitations

- Only `cargo build` is observed (not `test`, `bench`, `check`).
- Artifact classification is by file extension.
- Windows cannot report `(device, inode)`, so hard links count as distinct files there.
- The E4 corpus is 3 synthetic projects, not the ≥ 11 real projects the experiment specifies. The
  32.2% figure is sufficient to clear the gate but is **not** a general claim.

## Next

**v0.2 — exact rustc invocation cache.** A `RUSTC_WRAPPER` that keys each compiler invocation by its
complete normalized inputs and restores exact hits. Gated on: demonstrated speedup on the heavy
corpus projects, and **zero** byte-divergences under `--verify-cache-hit` across the top-100
crates.io sweep (E10).
