---
document_id: REL-0.3.8
title: Release Notes — rust-shared-cache v0.3.8
document_type: release
status: released
created_date: 2026-11-14
last_updated: 2026-11-14
document_revision: 2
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
  from: "0.3.7"
  to: "0.3.8"
version: "0.3.8"
git_tag: v0.3.8
commit_sha: b05c9c4b4225aa5fae39ae8c17a24f5547767ab9
release_date: 2026-11-14
source_branch: master
previous_version: "0.3.7 (tag v0.3.7)"
applicable_environments:
  - development
audience:
  - users
  - reviewer
scope: PROP-2026-0005 / PLAN-2026-0009 phases 1–5 — four corrections to when the cache may reuse an artifact, and the key schema bump that goes with them.
reason: v0.3.7 could keep or serve an artifact that no longer matched its inputs in four situations; v0.3.8 fixes them, with a regression test that failed before each fix.
strategic_alignment:
  status: aligned
  mappings:
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-003
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 4
      roadmap_item_id: RM-002
      relationship: advances
      contribution: Fixes F-01..F-03 and the dependency classification (C-06).
      local_ids: [U-01, U-02, U-03, U-04]
use_case_alignment:
  status: aligned
  mappings:
    - document_id: USECASE-2026-0001
      document_revision: 3
      scenario_ids: [SC-03, SC-09, SC-10, SC-11, SC-12, SC-13, SC-14]
      relationship: implements
      local_ids: [U-01, U-02, U-03, U-04]
      contribution: The corrective scenarios approved in revision 3.
related_documents:
  - PROP-2026-0005
  - PLAN-2026-0009
  - TEST-2026-0004
  - RPT-2026-0014
  - INC-2026-0004
  - DEMO-2026-0005
  - REL-0.3.7
supersedes: null
superseded_by: null
confidentiality: public
review_cycle: on-release
next_review_date: 2026-12-14
---

# Release Notes — v0.3.8

> **Status:** Released — annotated tag `v0.3.8` on `b05c9c4`
> **Previous:** [REL-0.3.7](rel-0.3.7-release-notes.md) · **Plan:** PLAN-2026-0009
> **Owner:** Oliver Luo

## Release Identity

| Field | Value |
|---|---|
| Version | 0.3.8 (`Cargo.toml`, `Cargo.lock` updated) |
| Git tag | `v0.3.8` (annotated: "Fix cache reuse freshness and guard unsafe input transitions") |
| Commit | `b05c9c4` (phase 5); phases 1–4 are `3dfaf67`, `d6dbd36`, `e5f0633`, `7b4cd4f` on `master` |
| Owner approval | PROP-2026-0005 r2, ROADMAP r4 (RM-002), USECASE-2026-0001 r3 — 2026-11-13 |
| Key schema | **6** (was 5) |

## Upgrade first — one `cargo clean` per project

The cache starts cold (schema 6 never reads v0.3.5–v0.3.7 entries). **Each project also needs one
`cargo clean`:** Cargo judges freshness from the `.d` files in `target/`, and the ones written by earlier
wrappers lack environment records, so Cargo never asks the new wrapper about them. Details: manual,
*Upgrading to v0.3.8*. Without the clean, F-01 stays hidden in that project.

## Plan

PLAN-2026-0009 phases 1–5.

## Project Goals and Roadmap Alignment

GOAL-003 advances; GOAL-001 and GOAL-002 constrain (front matter).

## Use-Case Alignment

USECASE-2026-0001 r3 SC-03 (amended), SC-09..SC-14.

## Project Standards Baseline

`docs/standards/index.md` rev 1. GATE-003 (`vhco validate/sync`) **not run**; substitute mini-sync passed.

## User Requirements

PROP-2026-0005 R1..R13.

## Added

| ID | Update |
|---|---|
| U-01 | **Environment records in restored dep-info (F-01).** A restored hit writes this project's `.d` with rustc's `# env-dep:` lines (escaped as rustc escapes them) from the current environment, atomically, before any artifact is placed. Changing a variable a dependency reads with `env!`/`option_env!` now rebuilds it |
| U-02 | **Module-layout guard (F-03).** Before a remembered closure is used or stored, both spellings of every recorded `.rs` module (`foo.rs`, `foo/mod.rs`) must be provably absent; otherwise `uncacheable (module-layout-unverified)` and the compiler runs |
| U-03 | **`dep-info-unavailable` refusal.** If the `.d` cannot be rendered (a path with `:`, `#`, `$`, tab, backslash …) or written, the hit is declined and the compiler runs |
| U-04 | New pure use cases `closure.render_dep_info`, `closure.guard_module_layout`; ports `DepInfoWriter` (`FsDepInfoWriter`) and `PathProbe` (`FsPathProbe`); types `DepInfoError`, `PathPresence`, `ModuleLayoutReason`, `ModuleLayoutVerdict` |

## Changed

- **Caller remaps are keyed exactly (F-02).** A `--remap-path-prefix` you write yourself — directly or in
  `RUSTFLAGS` — enters the key as written, source side included, and `--out-dir` stays in the key.
  **Behaviour change:** such builds reuse within one project and **no longer share across projects**.
  Cross-project sharing is the wrapper's automatic remap. Only that remap, proven to be the wrapper's own
  (absolute source, `/__rust_cache_target__` destination, output dir below it, the only remap in argv),
  takes `--out-dir` out of the key. `normalize_arguments` gained an `owned_remap` parameter.
- **Dependencies are classified by the reported Cargo home (C-06).** A crate is cached only when every
  crate root is under `<CARGO_HOME>/registry/src` or `<CARGO_HOME>/git/checkouts` (by path components).
  The path-name fallback is deleted: a path dependency in a directory merely named like a registry is
  your own code and is no longer cached. An empty `CARGO_HOME` classifies nothing as a dependency.
- **Key schema 5 → 6.** Entries from v0.3.5–v0.3.7 are never reused.
- `parse_dep_info` returns `Option` and decodes rustc's escapes; a malformed record makes the whole file
  unusable instead of partly read. `SourceClosure` documentation now states what a closure cannot see.
- `scripts/compare-versions.sh` measures the default configuration (no hand-written remaps).

## Fixed

F-01, F-02, F-03 and C-06 (INC-2026-0004).

## Removed

The cross-project sharing of hand-written `RUSTFLAGS` remaps (it was the F-02 collision); the
path-name dependency fallback; `remap_destination` and `paths_are_remapped` in `normalize_arguments`.

## Released Updates and Verification

| Update | Verified by (test failed before the fix) |
|---|---|
| U-01 | TEST-2026-0004 T-01 (yes), T-02..T-04, T-12, T-13; DEMO-2026-0005 §1, §4, §5 |
| U-02 | T-09..T-11 (T-11 yes); DEMO-2026-0005 §3 |
| U-03 | T-08, T-12; DEMO-2026-0005 §4 |
| Changed: caller remaps | T-05..T-07 (T-07 yes); DEMO-2026-0005 §2; RPT-2026-0014 remap arm |
| Changed: classification | T-20 (yes); DEMO-2026-0005 §6 |

## Tests

TEST-2026-0004: **PARTIAL** — suite **243 passed, 0 failed** (194 at v0.3.7); clippy `-D warnings` and
`cargo fmt --check` clean; `vhco` gates not run.

## Validation

Implemented from the PROP-2026-0005 r2 inventory: CMD-01, API-02..API-09, TYPE-01..TYPE-03, IO-01..IO-08.
Not implemented by design: API-01 and F-08 (withdrawn in r2), F-58..F-66 (deferred documentation indexes).
`vhco`-based comparison was not possible; a substitute contract-vs-code check passed after every phase.

## Measured Results

RPT-2026-0014: union disk in the default configuration unchanged in eight cells (worst **+1.3%**, best
**−76.0%**); hand-written remaps +0.5% to +0.7% with no cross-project hits; all-hit rebuild **+0.4%**
(n=30) against v0.3.7, ≈ 10× faster than stock; miss overhead **+2.4%**; cross-project warm **6.88×**
stock; **2,064 verified hits, 0 divergences**. Neither new refusal label appeared on the verification
corpus.

## Incidents

INC-2026-0004 (resolved by this release).

## Troubleshooting

- **A dependency no longer hits after upgrading:** run `cargo clean` once, then build twice.
  `RUST_CACHE_VERBOSE=1` prints `uncacheable (<label>)` for a crate that is not cached.
- **`module-layout-unverified` on a crate that builds fine:** the crate has a `#[path]` module (or a
  crate root) whose alternative spelling also exists; it is compiled each time. Expected and conservative.
- **Your own remap no longer shares between projects:** remove it and let the wrapper remap (default).
- **Changed an `env!` value and nothing rebuilt:** the project's `target/` predates v0.3.8; `cargo clean`.

## Release Verification Guide and Demo

DEMO-2026-0005 walkthroughs 1–6.

## Manual

MAN-2026-0001: version 0.3.8; *Cross-project sharing and path remapping*; *What is cached, and what is
not*; new refusal labels; *Upgrading to v0.3.8*.

## System

SYS-2026-0001: schema 6; dep-info grammar and atomic write.

## Documentation Impact

README, manual, system layout, architecture overview, TEST-2026-0004, RPT-2026-0014, DEMO-2026-0005,
INC-2026-0004, PLAN-2026-0009, this note.

## Source Changes

`src/domain/{dep_info,module_layout,cache_key,closure,mod}.rs`;
`src/features/closure/{render_dep_info,guard_module_layout,ports,mod}.rs`;
`src/features/invocation/{normalize_arguments,classify_invocation}.rs`;
`src/infra/{dep_info_reader,dep_info_writer,path_probe,mod}.rs`; `src/orchestrator/setup_wrapper.rs`;
tests (`dep_info`, `module_layout` new; `e2e_cache`, `invocation_*`, `cache_store_restore`,
`source_closure` updated); `vhco-contract.json`.

## Known Issues

- **A proc macro that reads `std::env::var` while expanding is still not keyed** (rustc reports nothing
  about it). Declare such variables in `RUST_CACHE_EXTRA_ENV_KEYS`.
- **The module guard is not complete negative-lookup tracking.** It covers the two module spellings only;
  other inputs that can appear and change a compile (a new `include!` target shadowing another, a file a
  build script reads) are outside the key. RES-2026-0001 Q-01..Q-05 stay open.
- **Conservative refusals.** A valid `#[path]` layout with the alternative spelling present is compiled,
  not cached.
- **`vhco` gates not run** (tool not installed; no waiver recorded).
- **Build-script `OUT_DIR` sharing, git dependencies and build scripts that write absolute paths** are not
  in the measured corpus. A dependency artifact path under the target directory reads
  `/__rust_cache_target__/...` in debug information.
- **RPT-2026-0013's two 50%-overlap cells (−54.6%, −64.1%) did not reproduce** with v0.3.7 or v0.3.8
  today (−52.6%, −63.1%); not a regression, cause unidentified.
- The debugger settings printed by `doctor` were not verified against a real debugger session.

## Limitations

Linux/ext4, one machine, generated corpora of ≤ 44 small crates, N ≤ 8; no real-project corpus; speed from
one project shape each; the 2,064 verified hits are 344 entries re-verified six times.

## Follow-up Work

Tag `v0.3.8` (owner's call); real-project corpus (PROP-2026-0006 E-00); the PROP-2026-0006 phases.

## Related Documents

PROP-2026-0005 ·
TEST-2026-0004 ·
RPT-2026-0014 ·
INC-2026-0004 ·
[DEMO-2026-0005](../demos/demo-2026-0005-cache-reuse-correctness.md)

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 2 | 2026-11-14 | Oliver Luo | Released: annotated tag `v0.3.8` on `b05c9c4` at the owner's request |
| 1 | 2026-11-14 | Claude | Draft release note, phases 1–5 |
