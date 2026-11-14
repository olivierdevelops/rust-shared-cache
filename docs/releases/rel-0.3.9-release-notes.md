---
document_id: REL-0.3.9
title: Release Notes — rust-shared-cache v0.3.9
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
  - closure
  - cache
  - wrapper
affected_versions:
  from: "0.3.8"
  to: "0.3.9"
version: "0.3.9"
git_tag: v0.3.9
commit_sha: ae4d85f613daf3879b66552b6a51079307443bbd
release_date: 2026-11-14
source_branch: master
previous_version: "0.3.8 (tag v0.3.8)"
applicable_environments:
  - development
audience:
  - users
  - reviewer
scope: PROP-2026-0007 / PLAN-2026-0011 — fix INC-2026-0005 and share OUT_DIR-reading crates safely; key schema 7.
reason: v0.3.7 and v0.3.8 could serve a wrong artifact when two projects shared a dependency whose build script regenerates an OUT_DIR file.
strategic_alignment:
  status: aligned
  mappings:
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-003
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 8
      roadmap_item_id: RM-005
      relationship: restores
      contribution: Fixes INC-2026-0005.
      local_ids: [U-01]
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-001
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 8
      roadmap_item_id: RM-005
      relationship: advances
      contribution: OUT_DIR readers share across projects.
      local_ids: [U-02]
use_case_alignment:
  status: aligned
  mappings:
    - document_id: USECASE-2026-0001
      document_revision: 4
      scenario_ids: [SC-15, SC-16]
      relationship: implements
      local_ids: [U-01, U-02]
      contribution: The scenarios approved in revision 4.
related_documents:
  - PROP-2026-0007
  - PLAN-2026-0011
  - TEST-2026-0005
  - RPT-2026-0016
  - INC-2026-0005
  - REL-0.3.8
supersedes: null
superseded_by: null
confidentiality: public
review_cycle: on-release
next_review_date: 2026-12-14
---

# Release Notes — v0.3.9

> **Status:** Released — annotated tag `v0.3.9` on `ae4d85f`
> **Previous:** [REL-0.3.8](rel-0.3.8-release-notes.md) · **Plan:** PLAN-2026-0011
> **Owner:** Oliver Luo

## Release Identity

| Field | Value |
|---|---|
| Version | 0.3.9 (`Cargo.toml`, `Cargo.lock`) |
| Git tag | `v0.3.9` (annotated: "Fix cross-project closure leakage (INC-2026-0005) and share OUT_DIR readers safely") |
| Commit | `ae4d85f` |
| Owner approval | PROP-2026-0007 r1, ROADMAP r8 (RM-005), USECASE-2026-0001 r4 — 2026-11-14 |
| Key schema | **7** (was 6) |

## Upgrade

Nothing to do. The first build after upgrading is cold (schema 7). No `cargo clean` is needed from
v0.3.8. From v0.3.7 or earlier, follow REL-0.3.8's one-time `cargo clean`.

## Plan

PLAN-2026-0011 phases 1–3.

## Project Goals and Roadmap Alignment

GOAL-003 restored and GOAL-001 advanced through RM-005 (front matter).

## Use-Case Alignment

USECASE-2026-0001 r4 SC-15 (U-01), SC-16 (U-02).

## Project Standards Baseline

`docs/standards/index.md` r1; `vhco` gates not run (TEST-2026-0005).

## User Requirements

PROP-2026-0007 UQ-01, UQ-02.

## Added

- **U-02:** dependencies that read `OUT_DIR` (`serde`, `serde_core`, `thiserror`, `rustversion` and
  similar) share across projects. Before storing, the wrapper proves that the stored files do not
  contain the absolute target path. A new refusal label, `embeds-target-path`, marks a crate that
  embeds it.

## Changed

- Closure records save target-directory members relative to the target directory.
- Key schema 6 → 7.

## Fixed

- **U-01 (INC-2026-0005):** after another project built the same dependency, a changed build-script
  input could be served the old build. Each project now digests and reports only its own generated
  files. The regression test (T-01) failed on v0.3.8.

## Removed

Nothing.

## Released Updates and Verification

| ID | Update | Verification |
|---|---|---|
| U-01 | per-project resolution of closure members | T-01, T-02 |
| U-02 | `OUT_DIR` keyed relative to the target dir, embedded-path guard | T-03..T-07, T-10 |

## Tests

255 passing (TEST-2026-0005).

## Validation

Substitute contract sync clean; `vhco` not run.

## Measured Results

| Measure | Result |
|---|---|
| xllm second project | **249 / 263 hits** (v0.3.8: 245) |
| xllm union disk | **−20.0%** (v0.3.8: −19.7%) |
| Verified hits on ten public repos | **1,096, 0 divergences** |
| Hit / miss cost vs v0.3.8 | −0.1% / −0.3% |

## Incidents

INC-2026-0005 resolved.

## Troubleshooting

`uncacheable (embeds-target-path)` under `RUST_CACHE_VERBOSE=1` is expected for a crate that bakes its
`OUT_DIR` path into its code. It is compiled per project, which is correct.

## Release Verification Guide and Demo

`cargo test --release --test e2e_cache cross_project_build_script_change_rebuilds` (TEST-2026-0005).

## Manual

MAN-2026-0001: *Upgrading to v0.3.9*, the `OUT_DIR` row and the `embeds-target-path` label.

## System

SYS-2026-0001: closure records relative to the target directory; schema 7.

## Documentation Impact

README, manual, system layout, INC-2026-0005, TEST-2026-0005, RPT-2026-0016.

## Source Changes

`src/features/closure/relocate.rs`, `src/features/cache/check_path_free.rs`, `src/infra/byte_search.rs`,
`src/domain/relocation.rs` (new); `setup_wrapper.rs`, `cache_key.rs`, `ports.rs`, module exports.

## Known Issues

- A target path hidden in *compressed* metadata would escape the guard. None was found on the corpus;
  `RUST_CACHE_VERIFY=1` remains the backstop.
- Proc-macro environment reads are still not keyed (`RUST_CACHE_EXTRA_ENV_KEYS`).

## Limitations

Linux; sharing between unrelated projects stays modest (−4.5% disk on the corpus).

## Follow-up Work

PROP-2026-0006 r4 `why`/`align` with root tracing (v0.3.10).

## Related Documents

PROP-2026-0007 ·
TEST-2026-0005 ·
RPT-2026-0016 ·
INC-2026-0005

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 2 | 2026-11-14 | Oliver Luo | Released: tag `v0.3.9` on `ae4d85f` at the owner's request ("continue") |
| 1 | 2026-11-14 | Claude | Draft release note |
