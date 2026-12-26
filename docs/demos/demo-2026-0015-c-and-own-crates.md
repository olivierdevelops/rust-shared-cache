---
document_id: DEMO-2026-0015
title: Demo — v0.8.0's two opt-in settings (C compiled by build scripts, and your own crates)
document_type: demo
status: completed
created_date: 2026-12-26
last_updated: 2026-12-26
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
  - cache
affected_versions:
  from: "0.7.0"
  to: "0.8.0"
verified_against_version: "master 3033ab4 (release build; cargo-shared-cache sha256 5727216d390e296f…, rust-cache-rustc 7dcdfaa21890a987…)"
verification_record: Executed 2026-12-26 +08:00, Linux, ext4, gcc, cargo/rustc 1.101.0, offline; output in docs/demos/data/demo-2026-0015/ (scratch directory shown as <demo>).
scope: RUST_CACHE_C on fd 10.5.2 in two checkouts; RUST_CACHE_WORKSPACE on a two-crate project.
reason: The release rule in AGENTS.md requires a demo; PLAN-2026-0028 P3-T3.
strategic_alignment:
  status: aligned
  mappings:
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-002
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 19
      roadmap_item_id: RM-011
      relationship: documents
      contribution: Shows build scripts' C restored in a second checkout.
      local_ids: [W1]
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-002
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 19
      roadmap_item_id: RM-010
      relationship: documents
      contribution: Shows own crates restored in a release rebuild.
      local_ids: [W2]
use_case_alignment:
  status: aligned
  mappings:
    - document_id: USECASE-2026-0001
      document_revision: 9
      scenario_ids: [SC-19, SC-21]
      relationship: demonstrates
      local_ids: [W1, W2]
      contribution: both opt-in journeys.
related_documents: [PROP-2026-0012, PROP-2026-0020, PLAN-2026-0028, TEST-2026-0023, TEST-2026-0025]
confidentiality: public
---

# Demo — C from build scripts, and your own crates

> **Status:** Completed (revision 1, 2026-12-26). **Owner:** Oliver Luo

The times below come from one run on a busy laptop on battery. They show the effect; the measured figures
are in the changelog.

## W1 — a second checkout reuses fd's C

fd's build script compiles jemalloc, about 200 C files. Full output:
[`w1-c.txt`](data/demo-2026-0015/w1-c.txt).

```text
$ export CC="rust-cache-rustc cc" CXX="rust-cache-rustc c++" CC_KNOWN_WRAPPER_CUSTOM=rust-cache-rustc RUST_CACHE_C=1

fd-one, empty cache:     Finished `dev` profile … in 50.04s      200 miss c:
fd-two, first build:     Finished `dev` profile … in 12.88s      195 hit c:, no miss
```

The second count is a little low because jemalloc's parallel `make` can run two messages together on one
line. The check below counts all 200.

**Every hit compared with a real compile** ([`w1-verify.txt`](data/demo-2026-0015/w1-verify.txt)):

```text
$ cd fd-two && cargo clean -q && RUST_CACHE_VERIFY=1 RUST_CACHE_VERBOSE=1 cargo build --locked -vv …
exit 0
    200 rust-cache-rustc: hit c:
divergences: 0
```

## W2 — a release rebuild restores your own crates, warnings included

`app` (a binary) uses `corelib` (a library in the same workspace). Each has an unused variable. Full
output: [`w2-own.txt`](data/demo-2026-0015/w2-own.txt); shortened here.

```text
$ cargo build --release                            # setting off
rust-cache-rustc: uncacheable (workspace-local)    # corelib, and the same for app

$ export RUST_CACHE_WORKSPACE=1
$ cargo clean -q && cargo build --release          # stores them
rust-cache-rustc: miss corelib
rust-cache-rustc: miss app

$ cargo clean -q && cargo build --release          # restores them, and prints the same warnings
warning: unused variable: `x`
rust-cache-rustc: hit corelib
warning: unused variable: `unused`
rust-cache-rustc: hit app
```

Where it does not apply:

```text
$ cargo build                                      # a dev build is incremental
rust-cache-rustc: uncacheable (incremental)

$ cp -r app elsewhere && cd elsewhere && …         # another directory: only the dependency hits
rust-cache-rustc: hit itoa
rust-cache-rustc: miss corelib
rust-cache-rustc: miss app
```

A rebuild with `RUST_CACHE_VERIFY=1` exits 0 with no divergence, and `cargo shared-cache doctor` shows
`own crates: on (RUST_CACHE_WORKSPACE)`.

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 1 | 2026-12-26 | Claude | Recorded on Rust 1.101.0 |
