---
document_id: DEMO-2026-0005
title: Demo — cache reuse correctness (v0.3.8)
document_type: demo
status: draft
created_date: 2026-11-14
last_updated: 2026-11-14
document_revision: 1
authors:
  - Claude
owner: Oliver Luo
reviewers:
  - Oliver Luo
systems:
  - rust-shared-cache
components:
  - cache
  - closure
  - invocation
affected_versions:
  from: "0.3.8"
  to: "0.3.8"
verified_against_version: "0.3.8 (master, commit 5d5c622, release build, working tree with documentation edits only)"
verification_record: Executed 2026-11-14, offline, ext4, rustc 1.96.0, from the release build; output below is verbatim except that the scratch directory is shown as <tmp> and the repository as <repo>.
reason: Show with real output that each transition corrected by PROP-2026-0005 behaves as the manual says, and that the upgrade needs one cargo clean.
strategic_alignment:
  status: aligned
  mappings:
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-003
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 4
      roadmap_item_id: RM-002
      relationship: documents
      contribution: Demonstrates the corrected transitions end to end.
      local_ids: [UC-01, UC-02, UC-03, UC-04, UC-05, UC-07]
use_case_alignment:
  status: aligned
  mappings:
    - document_id: USECASE-2026-0001
      document_revision: 3
      scenario_ids: [SC-03, SC-09, SC-10, SC-11, SC-12, SC-13, SC-14]
      relationship: demonstrates
      local_ids: [UC-01, UC-02, UC-03, UC-04, UC-05, UC-07]
      contribution: One walkthrough per corrected transition.
related_documents:
  - PROP-2026-0005
  - TEST-2026-0004
  - INC-2026-0004
  - MAN-2026-0001
confidentiality: public
review_cycle: on-release
next_review_date: 2026-12-14
---

# Demo — cache reuse correctness (v0.3.8)

> **Status:** Draft · **Verified against:** `master` at `5d5c622` · **Owner:** Oliver Luo

## Setup

Every walkthrough uses a private `CARGO_HOME` and cache so nothing touches your own. A dependency that
lives under `<CARGO_HOME>/registry/src/...` is classified exactly as a crates.io dependency would be,
which lets the demo run offline. The executable used is the release build of `rust-cache-rustc`.
Output lines `[exit N]` are the command's real exit status. A dependency's compilations are shown as `miss`/`hit <crate>`; the application crate itself prints `uncacheable (workspace-local)`, which is expected.

## Walkthrough 1 — A changed environment value reaches a restored dependency (UC-01, F-01)

`RESEARCH_SETTING` is read by the dependency with `env!`. After a **restored hit** (second command) the value changes to `beta` and `cargo run` rebuilds the dependency and prints `beta`. v0.3.7 printed `alpha`. The last line shows the environment record now present in the dependency's `.d` file.

```text
$ RESEARCH_SETTING=alpha RUST_CACHE_VERBOSE=1 cargo run -q
rust-cache-rustc: miss research_dep
rust-cache-rustc: uncacheable (workspace-local)
alpha
[exit 0]
$ cargo clean -q
[exit 0]
$ RESEARCH_SETTING=alpha RUST_CACHE_VERBOSE=1 cargo run -q
rust-cache-rustc: hit research_dep
rust-cache-rustc: uncacheable (workspace-local)
alpha
[exit 0]
$ RESEARCH_SETTING=beta  RUST_CACHE_VERBOSE=1 cargo run -q
rust-cache-rustc: miss research_dep
rust-cache-rustc: uncacheable (workspace-local)
beta
[exit 0]
-- the restored .d now carries the environment record:
$ grep -h 'env-dep' target/debug/deps/research_dep-*.d
# env-dep:RESEARCH_SETTING=beta
[exit 0]
```

## Walkthrough 2 — A caller-written remap is keyed exactly (UC-02, F-02)

The same project built with `RUSTFLAGS` remaps, each run after `cargo clean`, with `RUST_CACHE_VERIFY=1`: the first run misses, the same remap hits, a different remap source misses. No `CACHE DIVERGENCE`, every exit 0. (v0.3.7 hit on the third run and exited 101.)

```text
$ cargo clean -q
[exit 0]
$ RESEARCH_SETTING=alpha RUST_CACHE_VERBOSE=1 RUST_CACHE_VERIFY=1 RUSTFLAGS='--remap-path-prefix=/unused=/mapped' cargo build -q
rust-cache-rustc: miss research_dep
rust-cache-rustc: uncacheable (workspace-local)
[exit 0]
$ cargo clean -q
[exit 0]
$ RESEARCH_SETTING=alpha RUST_CACHE_VERBOSE=1 RUST_CACHE_VERIFY=1 RUSTFLAGS='--remap-path-prefix=/unused=/mapped' cargo build -q
rust-cache-rustc: hit research_dep
rust-cache-rustc: uncacheable (workspace-local)
[exit 0]
$ cargo clean -q
[exit 0]
$ RESEARCH_SETTING=alpha RUST_CACHE_VERBOSE=1 RUST_CACHE_VERIFY=1 RUSTFLAGS='--remap-path-prefix=/other=/mapped' cargo build -q
rust-cache-rustc: miss research_dep
rust-cache-rustc: uncacheable (workspace-local)
[exit 0]
```

## Walkthrough 3 — A newly ambiguous module layout is not served from the cache (UC-03, F-03)

`lib.rs` declares `mod foo;`. With only `foo.rs` the crate is stored and then hit. After `foo/mod.rs` is added, the wrapper refuses to reuse the entry (`module-layout-unverified`), compiles for real, and rustc's own E0761 error and exit status 1 come through unchanged — identical to compiling without the wrapper.

```text
-- only foo.rs exists; first compile through the wrapper stores it, the second hits:
$ CARGO_HOME=$M/cargo-home XDG_CACHE_HOME=$M/cache RUST_CACHE_VERBOSE=1 $W rustc $COMMON
rust-cache-rustc: miss demo
[exit 0]
$ rm -rf $M/target/debug/deps/*; CARGO_HOME=$M/cargo-home XDG_CACHE_HOME=$M/cache RUST_CACHE_VERBOSE=1 $W rustc $COMMON
rust-cache-rustc: hit demo
[exit 0]
-- foo/mod.rs is now added next to foo.rs. Through the wrapper:
$ rm -rf $M/target/debug/deps/*; CARGO_HOME=$M/cargo-home XDG_CACHE_HOME=$M/cache RUST_CACHE_VERBOSE=1 $W rustc $COMMON
rust-cache-rustc: uncacheable (module-layout-unverified)
error[E0761]: file for module `foo` found at both "<tmp>/mod/cargo-home/registry/src/i/demo-0.1.0/src/foo.rs" and "<tmp>/mod/cargo-home/registry/src/i/demo-0.1.0/src/foo/mod.rs"
 --> <tmp>/mod/cargo-home/registry/src/i/demo-0.1.0/src/lib.rs:1:1
  |
1 | mod foo;
  | ^^^^^^^^
  |
  = help: delete or rename one of them to remove the ambiguity

error: aborting due to 1 previous error

For more information about this error, try `rustc --explain E0761`.
[exit 1]
-- the same compile with real rustc:
$ rm -rf $M/target/debug/deps/*; rustc $COMMON
error[E0761]: file for module `foo` found at both "<tmp>/mod/cargo-home/registry/src/i/demo-0.1.0/src/foo.rs" and "<tmp>/mod/cargo-home/registry/src/i/demo-0.1.0/src/foo/mod.rs"
 --> <tmp>/mod/cargo-home/registry/src/i/demo-0.1.0/src/lib.rs:1:1
  |
1 | mod foo;
  | ^^^^^^^^
  |
  = help: delete or rename one of them to remove the ambiguity

error: aborting due to 1 previous error

For more information about this error, try `rustc --explain E0761`.
[exit 1]
```

## Walkthrough 4 — Dep-info that cannot be written never claims a hit (UC-04)

A stored entry is hit from a second location. In a third location whose directory name contains `:` (not expressible in dep-info) the wrapper declines the hit (`dep-info-unavailable`), compiles for real, and the outputs are produced normally.

```text
$ CARGO_HOME=$L/cargo-home XDG_CACHE_HOME=$L/cache RUST_CACHE_VERBOSE=1 $W rustc $C4 $L/t1/debug/deps
rust-cache-rustc: miss d4
[exit 0]
$ CARGO_HOME=$L/cargo-home XDG_CACHE_HOME=$L/cache RUST_CACHE_VERBOSE=1 $W rustc $C4 $L/t2/debug/deps
rust-cache-rustc: hit d4
[exit 0]
-- an output directory whose name contains ':' cannot be written into dep-info:
$ CARGO_HOME=$L/cargo-home XDG_CACHE_HOME=$L/cache RUST_CACHE_VERBOSE=1 $W rustc $C4 $L/colon:dir/debug/deps; ls $L/colon:dir/debug/deps
rust-cache-rustc: uncacheable (dep-info-unavailable)
rust-cache-rustc: miss d4
d4-abc.d
libd4-abc.rlib
libd4-abc.rmeta
[exit 0]
```

## Walkthrough 5 — Upgrading: one `cargo clean` per project (UC-05)

`legacy.sh` stands in for a v0.3.7 wrapper: it strips the `env-dep` lines from the `.d` files it leaves behind. The new wrapper alone does **not** fix that target directory (it prints `alpha` after the variable changed to `beta`) because Cargo considers the old `.d` fresh and never calls the wrapper. After one `cargo clean` the values follow the environment.

```text
$ RESEARCH_SETTING=alpha RUSTC_WRAPPER=<tmp>/legacy.sh cargo build -q   # a v0.3.7-style target dir (no env-dep lines)
[exit 0]
$ RESEARCH_SETTING=beta cargo run -q   # new wrapper, old target dir
alpha
[exit 0]
$ cargo clean -q
[exit 0]
$ RESEARCH_SETTING=beta cargo run -q   # after the one-time clean
beta
[exit 0]
$ RESEARCH_SETTING=gamma cargo run -q
gamma
[exit 0]
```

## Walkthrough 6 — A path dependency named like a registry is not cached (UC-07, C-06)

The dependency lives in `vendor/registry/src/.../local-dep-0.1.0` outside the Cargo home. Both compilations are `workspace-local`; nothing is stored or looked up for it.

```text
$ RUST_CACHE_VERBOSE=1 cargo build -q
rust-cache-rustc: uncacheable (workspace-local)
rust-cache-rustc: uncacheable (workspace-local)
[exit 0]
```

## Reproduce

The walkthroughs are scripted in the automated tests, which also run them against the previous
behaviour: `restored_env_changes_rebuild`, `caller_remap_is_keyed_exactly`, `module_layout_transition`,
`dep_info_failure_runs_rustc`, `legacy_dep_info_migration`, `path_dep_named_registry_is_not_cached`
(`tests/e2e_cache.rs`).

## Related Documents

PROP-2026-0005 ·
TEST-2026-0004 ·
INC-2026-0004 ·
[Manual](../manuals/man-2026-0001-user-manual.md)

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 1 | 2026-11-14 | Claude | Initial walkthroughs 1–6, executed 2026-11-14 |
