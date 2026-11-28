---
document_id: DEMO-2026-0007
title: Demo — pre-existing target directories share, and stats shows what was saved (v0.5.0)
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
  - invocation
  - explain
  - cli
affected_versions:
  from: "0.5.0"
  to: "0.5.1"
verified_against_version: "0.5.1 (tag v0.5.1, ad90110, installed with cargo install --path . --locked); contrast runs use a v0.4.0 wrapper built from tag v0.4.0"
verification_record: Executed 2026-11-28, offline, ext4, rustc 1.96.0, by docs/demos/data/demo-2026-0007/run.sh. The output is verbatim from docs/demos/data/demo-2026-0007/output.txt, except that the scratch directory reads <tmp> and the home directory ~.
scope: The v0.5.0 features of PROP-2026-0010: sharing in a target directory that existed before Cargo ran, the verbose reason line, and the Cache reuse section of stats.
reason: The release rule in AGENTS.md requires a demo of the features each release adds. v0.5.0 shipped without one.
strategic_alignment:
  status: aligned
  mappings:
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-001
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 16
      roadmap_item_id: RM-008
      relationship: documents
      contribution: Shows the INC-2026-0006 fix and the savings report end to end.
      local_ids: [W1, W2, W3]
use_case_alignment:
  status: aligned
  mappings:
    - document_id: USECASE-2026-0001
      document_revision: 5
      scenario_ids: [SC-17, SC-04]
      relationship: demonstrates
      local_ids: [W1, W2, W3]
      contribution: Shows the INC-2026-0006 fix and the savings report end to end.
    - document_id: USECASE-2026-0003
      document_revision: 5
      scenario_ids: [SC-08]
      relationship: demonstrates
      local_ids: [W3]
      contribution: The Cache reuse section of stats.
related_documents: [PROP-2026-0010, INC-2026-0006, REL-0.5.0, USECASE-2026-0001, USECASE-2026-0003, MAN-2026-0001]
confidentiality: public
review_cycle: on-release
next_review_date: 2026-12-28
---

# Demo — pre-existing target directories share, and `stats` shows what was saved (v0.5.0)

> **Status:** Completed · **Verified against:** v0.5.1, with a v0.4.0 wrapper for contrast · **Owner:** Oliver Luo

## Purpose

Show, with real output, the two things v0.5.0 added:

- a target directory that existed before Cargo ran, which is what a CI cache restore produces, now shares;
- `cargo shared-cache stats` reports what the cache has served.

## Verified Against Version

0.5.1 (tag `v0.5.1`). The v0.5.0 behaviour shown is unchanged in v0.5.1. Contrast runs use a v0.4.0
`rust-cache-rustc` built from tag `v0.4.0`.

## Prerequisites

`cargo install --path . --locked`; a v0.4.0 wrapper for the contrast step; `itoa` and `memchr` in the
local registry.

## Setup

```bash
docs/demos/data/demo-2026-0007/run.sh <empty-scratch-dir> <dir-holding-v0.4.0-rust-cache-rustc>
```

The demo uses a scratch cache. The v0.4.0 contrast run is read-only, so it adds nothing to that cache.
Counts come from `RUST_CACHE_VERBOSE=1`.

## Proposal Implementation Coverage

| Approved Proposal / Revision | Requirement / Change | Canonical Use Case / Revision / Scenario | Released Update | Walkthrough / Step | Observed Result / Evidence | Manual Deep Dive |
|---|---|---|---|---|---|---|
| PROP-2026-0010 r1 | C-01 second marker | USECASE-2026-0001 r5 SC-17 | v0.5.0 U-01 | W1 | v0.4.0: 2 miss; v0.5.x: 2 hit, in a `mkdir`-made `target/` with no `CACHEDIR.TAG` | MAN-2026-0001 "Cross-project sharing and path remapping" |
| PROP-2026-0010 r1 | C-02 reason line | USECASE-2026-0001 r5 SC-04 | v0.5.0 U-02 | W2 | `remap unavailable demo (…)` before `miss demo` | MAN-2026-0001 env vars |
| PROP-2026-0010 r1 | C-03, C-04 Cache reuse | USECASE-2026-0003 r5 SC-08 | v0.5.0 U-03 | W3 | 2 entries, both reused, 4 restores, compile time known | MAN-2026-0001 "`stats`" |

## W1 — A target directory that already existed

`first` stores `itoa` and `memchr`. `second` gets a `target/` made with `mkdir` before Cargo runs, as a CI
cache restore or a volume mount would leave it. The v0.4.0 wrapper misses both crates there. v0.5.x
finds the target directory through Cargo's `.rustc_info.json` and hits both. Cargo never writes a
`CACHEDIR.TAG` into a directory it did not create.

```text
$ (cd first && cargo build)                 # stores the dependencies
      2 rust-cache-rustc: miss
      1 rust-cache-rustc: uncacheable

$ mkdir second/target && (cd second && cargo build)   # v0.4.0 wrapper
      2 rust-cache-rustc: miss
      1 rust-cache-rustc: uncacheable

$ rm -rf second/target && mkdir second/target && (cd second && cargo build)   # v0.5.x wrapper
      2 rust-cache-rustc: hit
      1 rust-cache-rustc: uncacheable

$ ls second/target/CACHEDIR.TAG second/target/.rustc_info.json
ls: cannot access 'second/target/CACHEDIR.TAG': No such file or directory
second/target/.rustc_info.json
```

## W2 — When there is no target directory, verbose output says why

The wrapper is called directly for a registry crate whose `--out-dir` has no Cargo marker in any
ancestor. Nothing can be shared, and the reason is printed before the miss.

```text
$ env CARGO_HOME=<tmp>/ch XDG_CACHE_HOME=<tmp>/cache RUST_CACHE_VERBOSE=1 ~/.cargo/bin/rust-cache-rustc rustc --crate-name demo --edition=2021 --crate-type lib <tmp>/ch/registry/src/index.example-0000/demo-0.1.0/src/lib.rs --emit=dep-info,metadata,link --out-dir <tmp>/loose
rust-cache-rustc: remap unavailable demo (no Cargo target directory found above --out-dir)
rust-cache-rustc: miss demo
[exit 0]
```

## W3 — What the cache saved

After `first`, `second` and a third project built the same two crates:

```text
$ env XDG_CACHE_HOME=<tmp>/cache cargo shared-cache stats
Cache reuse (from the cache; all projects):
  entries                  3  (4.0 MiB)
  used by ≥ 2 target dirs  2  (4.0 MiB)
  restores elsewhere       4  (at least; counted once per target directory)
  restored, not compiled   8.0 MiB
  compile time avoided     at least 1s  (known for 2 of 2 reused entries)

Machine-wide (0 observed project(s)):
  total artifact bytes             0 B
  unique content bytes             0 B
  potential saving                 0 B  (0.0%)
[exit 0]
```

Each figure is a lower bound: a target directory counts once per entry, however often it rebuilds.

## Reproduce

```bash
cargo install --path . --locked
git worktree add /tmp/v040 v0.4.0 && (cd /tmp/v040 && RUSTC_WRAPPER= cargo build --release)
docs/demos/data/demo-2026-0007/run.sh "$(mktemp -d)" /tmp/v040/target/release
```

## Related Documents

- PROP-2026-0010 — the features shown
- INC-2026-0006 — the defect W1 shows fixed
- [REL-0.5.0](../releases/rel-0.5.0-release-notes.md) — the release
- [MAN-2026-0001](../manuals/man-2026-0001-user-manual.md) — the manual sections linked above

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 1 | 2026-11-28 | Claude | Created; run against v0.5.1 with a v0.4.0 contrast |
