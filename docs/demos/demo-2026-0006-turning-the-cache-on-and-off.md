---
document_id: DEMO-2026-0006
title: Demo — turning the cache on and off, and never failing a build (v0.4.0)
document_type: demo
status: completed
created_date: 2026-11-28
last_updated: 2026-11-28
document_revision: 1
authors:
  - Claude
owner: Oliver Luo
reviewers:
  - Oliver Luo
systems:
  - rust-shared-cache
components:
  - setup
  - gc
  - doctor
affected_versions:
  from: "0.4.0"
  to: "0.5.1"
verified_against_version: "0.5.1 (tag v0.5.1, ad90110, installed with cargo install --path . --locked)"
verification_record: Executed 2026-11-28, offline, ext4, rustc 1.96.0, by docs/demos/data/demo-2026-0006/run.sh. The output is verbatim from docs/demos/data/demo-2026-0006/output.txt, except that the scratch directory reads <tmp> and the home directory ~.
scope: The v0.4.0 features of PROP-2026-0009: enable/disable, the fallback to plain rustc, doctor lines, and gc limits from the environment.
reason: The release rule in AGENTS.md requires a demo of the features each release adds. v0.4.0 shipped without one.
strategic_alignment:
  status: aligned
  mappings:
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-002
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 14
      roadmap_item_id: RM-007
      relationship: documents
      contribution: Shows a new user turning the cache on, off and trusting it.
      local_ids: [W1, W2, W3, W4]
use_case_alignment:
  status: aligned
  mappings:
    - document_id: USECASE-2026-0005
      document_revision: 1
      scenario_ids: [SC-01, SC-02, SC-03, SC-04]
      relationship: demonstrates
      local_ids: [W1, W2, W3, W4]
      contribution: Shows a new user turning the cache on, off and trusting it.
related_documents: [PROP-2026-0009, REL-0.4.0, USECASE-2026-0005, MAN-2026-0001]
confidentiality: public
review_cycle: on-release
next_review_date: 2026-12-28
---

# Demo — turning the cache on and off, and never failing a build (v0.4.0)

> **Status:** Completed · **Verified against:** v0.5.1 (these v0.4.0 features are unchanged since) · **Owner:** Oliver Luo

## Purpose

Show, with real output, what a new user sees with the features v0.4.0 added: one command to turn the cache
on and off, an internal failure that never fails the build, and the `doctor` and `gc` lines that say what
the cache is doing.

## Verified Against Version

0.5.1 (tag `v0.5.1`, `ad90110`). The v0.4.0 features shown here have not changed since v0.4.0.

## Prerequisites

`cargo install --path . --locked`; rustc 1.96.0; `itoa` in the local registry (the demo runs offline).

## Setup

```bash
docs/demos/data/demo-2026-0006/run.sh <empty-scratch-dir>
```

Everything runs in the scratch directory. `enable`/`disable` get their own `CARGO_HOME`, so your real
`~/.cargo/config.toml` is never touched. In the output, `~` stands for the home directory: the real file
holds the absolute path.

## Proposal Implementation Coverage

| Approved Proposal / Revision | Requirement / Change | Canonical Use Case / Revision / Scenario | Released Update | Walkthrough / Step | Observed Result / Evidence | Manual Deep Dive |
|---|---|---|---|---|---|---|
| PROP-2026-0009 r1 | enable / disable | USECASE-2026-0005 r1 | v0.4.0 | W1 | sets, reports "already enabled", refuses another wrapper (exit 1) unless `--force`, removes | MAN-2026-0001 "Turning the cache on and off" |
| PROP-2026-0009 r1 | panic fallback | USECASE-2026-0005 r1 | v0.4.0 | W2 | one line per crate, build exit 0, binary runs | MAN-2026-0001 |
| PROP-2026-0009 r1 | doctor version / wrapper / auto gc | USECASE-2026-0003 r4 SC-07 | v0.4.0 | W3 | the three lines | MAN-2026-0001 "Diagnosing" |
| PROP-2026-0009 r1 | gc limits from the environment | USECASE-2026-0002 r3 | v0.4.0 | W4 | valid value used; invalid one reported and ignored | MAN-2026-0001 "Bounding the cache" |

## W1 — One command on, one command off

`enable` writes `build.rustc-wrapper` and keeps the rest of the file. Running it twice changes nothing.
It refuses to replace another wrapper (here sccache) unless you pass `--force`. `disable` removes it
again and keeps the cache.

```text
$ env CARGO_HOME=<tmp>/home cargo shared-cache enable
enabled: build.rustc-wrapper = "~/.cargo/bin/rust-cache-rustc" in <tmp>/home/config.toml
undo with: cargo shared-cache disable
[exit 0]

$ cat home/config.toml
[build]
rustc-wrapper = "~/.cargo/bin/rust-cache-rustc"
[exit 0]

$ env CARGO_HOME=<tmp>/home cargo shared-cache enable
already enabled in <tmp>/home/config.toml
[exit 0]

$ env CARGO_HOME=<tmp>/home cargo shared-cache enable
error: build.rustc-wrapper is already set to "sccache" in <tmp>/home/config.toml; rerun with --force to replace it
[exit 1]

$ env CARGO_HOME=<tmp>/home cargo shared-cache enable --force
enabled: build.rustc-wrapper = "~/.cargo/bin/rust-cache-rustc" in <tmp>/home/config.toml
replaced previous value "sccache"
undo with: cargo shared-cache disable
[exit 0]

$ env CARGO_HOME=<tmp>/home cargo shared-cache disable
disabled: removed build.rustc-wrapper from <tmp>/home/config.toml
the cache in ~/.cache/rust-cache was kept; remove it with: rm -rf ~/.cache/rust-cache
[exit 0]

$ cat home/config.toml
[exit 0]
```

## W2 — An internal failure never fails the build

`RUST_CACHE_FAULT_INJECT=panic` makes the wrapper panic on purpose. Each crate prints one line and is
compiled by plain `rustc`. The build succeeds and the program runs.

```text
$ env RUSTC_WRAPPER=~/.cargo/bin/rust-cache-rustc XDG_CACHE_HOME=<tmp>/cache RUST_CACHE_FAULT_INJECT=panic cargo build -q
rust-cache-rustc: internal error (fault injected (RUST_CACHE_FAULT_INJECT=panic)); compiling without the cache
rust-cache-rustc: internal error (fault injected (RUST_CACHE_FAULT_INJECT=panic)); compiling without the cache
[exit 0]

$ ./target/debug/app
Hello, world!
[exit 0]
```

## W3 — `doctor` says what is running

The first three lines are the version, where the wrapper is enabled, and the automatic gc state with its
limits.

```text
$ env -u RUST_CACHE_NO_AUTO_GC XDG_CACHE_HOME=<tmp>/cache cargo shared-cache doctor
version             rust-shared-cache 0.5.1
wrapper             enabled in ~/.cargo/config.toml
auto gc             never run, limits 27.9 GiB / 90 days
cache directory     <tmp>/cache/rust-cache
filesystem          same-device=true hardlink=true reflink=false
materialization     hardlink
entries             0 (0 B apparent, 0 B only in the cache)
closure records     0 (none hold environment values)
store policy        min-compile-ms=0 (default)
auto-remap          unavailable (no Cargo target directory found under the working directory)

warning: hard-linked artifacts share an inode with the cache: a tool that rewrites one in place changes the cached copy too. Restore checks every file's digest and refuses a changed entry, so the change is detected, never served. Set RUST_CACHE_MATERIALIZE=copy if your pipeline rewrites artifacts

warning: compile-time environment is keyed from what rustc reports (env!, option_env!, and build-script cargo:rustc-env). A proc macro that calls std::env::var while expanding is NOT reported and therefore not keyed: add such variables to extra_env_keys
observation store   <tmp>/cache/rust-cache/observations.sqlite
store               ok (0 project(s) observed)
cargo               ~/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo
[exit 0]
```

## W4 — gc limits from the environment

```text
$ env XDG_CACHE_HOME=<tmp>/cache RUST_CACHE_MAX_SIZE=1MB cargo shared-cache gc --dry-run
garbage collection: scanned 0 entries, would remove 0 (0 B apparent, 0 B freed on disk) — dry run, nothing was deleted
closure records: scanned 0, would scrub environment values from 0
closure records: would delete 0 unused for more than 90 days
[exit 0]

$ env XDG_CACHE_HOME=<tmp>/cache RUST_CACHE_MAX_SIZE=lots cargo shared-cache gc --dry-run
warning: ignoring invalid RUST_CACHE_MAX_SIZE "lots"
garbage collection: scanned 0 entries, would remove 0 (0 B apparent, 0 B freed on disk) — dry run, nothing was deleted
closure records: scanned 0, would scrub environment values from 0
closure records: would delete 0 unused for more than 90 days
[exit 0]
```

An invalid value prints one warning and the default is kept; it never fails anything.

## Reproduce

```bash
cargo install --path . --locked
docs/demos/data/demo-2026-0006/run.sh "$(mktemp -d)"
```

## Related Documents

- PROP-2026-0009 — the features shown
- [REL-0.4.0](../releases/rel-0.4.0-release-notes.md) — the release they shipped in
- [MAN-2026-0001](../manuals/man-2026-0001-user-manual.md) — the manual sections linked above

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 1 | 2026-11-28 | Claude | Created; run against v0.5.1 |
