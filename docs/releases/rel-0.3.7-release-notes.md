---
document_id: REL-0.3.7
title: Release Notes — rust-shared-cache v0.3.7
document_type: release
status: released
created_date: 2026-11-13
last_updated: 2026-11-13
document_revision: 2
authors:
  - Oliver Luo
owner: Oliver Luo
reviewers:
  - Oliver Luo
systems:
  - rust-shared-cache
components:
  - invocation
  - cache
  - doctor
affected_versions:
  from: "0.3.6"
  to: "0.3.7"
version: "0.3.7"
git_tag: v0.3.7
commit_sha: fe02cc0b0214a1564c54e1cfe1a5291de1958e38
release_date: 2026-11-13
source_branch: master
previous_version: "0.3.6 (no tag; see REL-0.3.6)"
applicable_environments:
  - development
audience:
  - users
  - reviewer
scope: PROP-2026-0004 / PLAN-2026-0008 Phase 3 (N5): the wrapper appends a remap of the Cargo target directory to every cacheable compilation, so projects share dependency entries with no RUSTFLAGS; doctor reports it.
reason: Without a remap, rustc embedded the target directory into some artifacts, so projects in different directories never shared cache entries unless the user wrote RUSTFLAGS by hand; the default configuration shared nothing.
strategic_alignment:
  status: aligned
  mappings:
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-001
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 1
      roadmap_item_id: RM-001
      relationship: advances
      contribution: Sharing is the default: union disk equals a hand-written remap in every measured cell, worst +1.4%.
      local_ids: [U-01]
use_case_alignment:
  status: aligned
  mappings:
    - document_id: USECASE-2026-0001
      document_revision: 1
      scenario_ids: [SC-01, SC-03, SC-04, SC-07, SC-08]
      relationship: implements
      local_ids: [U-01, U-02]
      contribution: Zero-configuration sharing, caller remap respected, opt-out, verification under remap.
    - document_id: USECASE-2026-0003
      document_revision: 1
      scenario_ids: [SC-01]
      relationship: implements
      local_ids: [U-03]
      contribution: Doctor auto-remap and debugger lines.
related_documents:
  - PROP-2026-0004
  - PLAN-2026-0008
  - TEST-2026-0003
  - RPT-2026-0013
  - INC-2026-0001
  - DEMO-2026-0004
  - REL-0.3.6
supersedes: null
superseded_by: null
confidentiality: public
review_cycle: on-release
next_review_date: 2026-12-13
---

# Release Notes — v0.3.7

> **Status:** Released — tag `v0.3.7` (also carries the v0.3.5 and v0.3.6 changes, which were never tagged separately)
> **Previous:** [REL-0.3.6](rel-0.3.6-release-notes.md) · **Plan:** PLAN-2026-0008
> **Owner:** Oliver Luo

## Release Identity

| Field | Value |
|---|---|
| Version | 0.3.7 (`Cargo.toml`, `Cargo.lock` updated) |
| Git tag | `v0.3.7` |
| Commit | `fe02cc0b0214a1564c54e1cfe1a5291de1958e38` |
| Owner approval of PROP-2026-0004 | **approved at r5, 2026-11-13** |

## Plan

PLAN-2026-0008 Phase 3.

## Project Goals and Roadmap Alignment

GOAL-001 advances; GOAL-002 constrains; GOAL-003 maintained (front matter).

## Use-Case Alignment

USECASE-2026-0001 SC-01, SC-03, SC-04, SC-07, SC-08; USECASE-2026-0003 SC-01.

## Project Standards Baseline

`docs/standards/index.md` rev 1 (confirmation still open). GATE-003 (`vhco validate/sync`) **not run**.

## User Requirements

PROP-2026-0004 R7, R8, R9, R10, R11 (remap lines), R14.

## Added

| ID | Update |
|---|---|
| U-01 | **Automatic remap**: for each cacheable compilation the wrapper appends `--remap-path-prefix=<target dir>=/__rust_cache_target__`, so any project yields the same bytes and key for the same dependency. No `RUSTFLAGS` needed |
| U-02 | **`RUST_CACHE_NO_AUTO_REMAP`** opts out (any value). A remap the caller supplies is respected and nothing is added |
| U-03 | **`doctor`** prints `auto-remap` (on / off / unavailable) and, when on, the exact `gdb` and `lldb` settings that map the placeholder back |

## Changed

- `RUST_CACHE_VERIFY` applies the same remap to its scratch recompile, so it reports no false divergence.
- New pure use case `invocation.plan_remap` and port `TargetDirLocator` (finds the target directory through Cargo's `CACHEDIR.TAG`).
- `diagnose_cache` takes the remap plan.

## Fixed

Nothing new.

## Removed

The need for `RUSTFLAGS="--remap-path-prefix=..."` to share dependencies across projects.

## Released Updates and Verification

| Update | Verified by |
|---|---|
| U-01 | TEST-2026-0003 T-09, T-10, **T-11 (totality gate)**; RPT-2026-0013; DEMO-2026-0004 §5 |
| U-02 | TEST-2026-0003 T-09, T-12; DEMO-2026-0004 §5 |
| U-03 | TEST-2026-0003 T-14; DEMO-2026-0004 §5 |

## Tests

TEST-2026-0003: **PARTIAL** — all runnable tests pass (suite: 194 passed); `vhco` gates not run.

## Validation

Implemented from the PROP-2026-0004 r5 inventory: API-06 (remap parameter), API-07, API-08, API-09, TYPE-07
(remap field), TYPE-08, IO-02, IO-07, IO-08, IO-09 (doctor only), IO-10, and the `auto-remap` / `debugger`
lines of IO-12. All approved in-scope contract items are now implemented. `vhco`-based comparison was not possible.

## Measured Results

RPT-2026-0013. Dependency artifacts byte-identical across two project locations (56 of 56; the permanent
test fails when the remap is disabled). Default configuration equals a hand-written remap in all 16
corpora; worst cell +1.4%; −46% to −76% at 25–100% overlap. Rebuild speedup 7.97× / 8.51×.
Verification at volume: 2,064 verified hits (344 entries × 6 passes), 0 divergences.

## Incidents

None new (INC-2026-0003 in REL-0.3.5).

## Troubleshooting

If sharing stops after an upgrade: run `cargo shared-cache doctor` in the project; `auto-remap` should
read `on`. `unavailable` means no `CACHEDIR.TAG` was found under the working directory's `target/`.

## Release Verification Guide and Demo

DEMO-2026-0004 §5.

## Manual

MAN-2026-0001 rewritten: *Cross-project sharing and path remapping*; environment table; Diagnosing; Verifying.

## System

No change.

## Documentation Impact

README, manual, TEST-2026-0003, RPT-2026-0013, this note, DEMO-2026-0004.

## Source Changes

`src/domain/{remap,gc,mod}.rs`; `src/features/invocation/{plan_remap,ports,mod}.rs`;
`src/features/doctor/diagnose_cache.rs`; `src/infra/{target_dir_locator,mod}.rs`;
`src/orchestrator/{setup_wrapper,setup_cli}.rs`; `src/io/cli/report_render.rs`; tests; `vhco-contract.json`.

## Known Issues

**Correctness gaps found after implementation (RES-2026-0001; fix proposed in PROP-2026-0005, not yet
approved).** All three were reproduced on this tree; F-01 also exists in v0.3.4 and earlier.

- **F-01 — environment changes are missed after a restored hit.** The wrapper writes the dep-info file
  without rustc's `# env-dep:` records, so Cargo does not rebuild a crate when an environment variable
  it reads through `env!`/`option_env!` changes. **Workaround:** run `cargo clean -p <crate>` (or
  `cargo clean`) after changing such a variable.
- **F-02 — caller-supplied `--remap-path-prefix` can collide.** Two compilations that differ only in
  the source side of a caller-written remap share a key, so one can receive the other's artifacts;
  `RUST_CACHE_VERIFY=1` reports the divergence. **Workaround:**
  leave remapping to the wrapper, or set `RUST_CACHE_DISABLE=1` for builds with custom remaps.
- **F-03 — module-layout ambiguity is not detected.** If both `foo.rs` and `foo/mod.rs` exist, rustc
  fails with E0761, but a hit cached before the second file appeared still succeeds, which hides the
  error. **Workaround:** keep only one of the two files; `RUST_CACHE_DISABLE=1` shows the real error.

**Other known issues:**

- Dependencies with build scripts that write absolute paths, git dependencies and non-default target
  layouts were not part of the totality corpus.
- The debugger settings printed by `doctor` were not verified against a real debugger session.
- `doctor` inspects the working directory's own `target/`; it cannot see `CARGO_TARGET_DIR`.
- A dependency artifact path under the target directory (for example a build script's `OUT_DIR`) reads
  `/__rust_cache_target__/...` in debug information.

## Limitations

Linux/ext4, one machine, generated corpora of ≤ 44 small crates, N ≤ 8, speed not a same-session A/B
against v0.3.4, the verification volume is repeated passes over 344 same-project entries, `vhco` gates
not run (no waiver recorded).

## Follow-up Work

PROP-2026-0005 (F-01–F-03) for v0.3.8; git/build-script dependencies in the T-11
corpus; debugger verification; a larger real-project corpus.

## Related Documents

PROP-2026-0004 ·
TEST-2026-0003 ·
RPT-2026-0013

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 2 | 2026-11-13 | Oliver Luo | Released and tagged `v0.3.7`; added F-01–F-03 to known issues with workarounds |
| 1 | 2026-11-13 | Oliver Luo | Draft release note for Phase 3 |
