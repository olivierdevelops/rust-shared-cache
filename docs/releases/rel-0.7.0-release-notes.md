---
document_id: REL-0.7.0
title: Release Notes — rust-shared-cache v0.7.0
document_type: release
status: released
created_date: 2026-12-07
last_updated: 2026-12-07
document_revision: 3
authors:
  - Claude
owner: Oliver Luo
reviewers:
  - Oliver Luo
systems:
  - rust-shared-cache
components:
  - platform
  - materialize
  - invocation
  - closure
  - trim
  - doctor
affected_versions:
  from: "0.6.1"
  to: "0.7.0"
version: "0.7.0"
git_tag: v0.7.0
commit_sha: 92e80c504769c2fb6f7748f125018c60fa619524
release_date: 2026-12-07
source_branch: master
previous_version: "0.6.1"
applicable_environments:
  - development
audience:
  - users
  - maintainers
scope: PROP-2026-0017 phase A (macOS) with the platform layer and Windows groundwork (PLAN-2026-0022, PLAN-2026-0023); PROP-2026-0019 (Rust 1.100, PLAN-2026-0024).
reason: The owner asked to tag v0.7.0 (2026-12-07) after the macOS gate was met.
strategic_alignment:
  status: aligned
  mappings:
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-001
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 19
      roadmap_item_id: RM-012
      relationship: delivers
      contribution: macOS (phase A).
      local_ids: [A-01]
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-001
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 19
      roadmap_item_id: RM-007
      relationship: maintains
      contribution: Works on current stable Rust (1.100).
      local_ids: [A-02]
use_case_alignment:
  status: aligned
  mappings:
    - document_id: USECASE-2026-0001
      document_revision: 7
      scenario_ids: [SC-20]
      relationship: delivers
      local_ids: [A-01]
      contribution: restore by APFS clone on macOS.
related_documents: [PROP-2026-0017, PROP-2026-0019, PLAN-2026-0022, PLAN-2026-0023, PLAN-2026-0024, TEST-2026-0019, TEST-2026-0020, TEST-2026-0021, DEMO-2026-0013, DEMO-2026-0014, INC-2026-0009, REL-0.6.1]
confidentiality: public
review_cycle: on-release
next_review_date: 2026-12-31
---

# Release Notes — v0.7.0

> **Status:** Released: annotated tag `v0.7.0` on `92e80c5`, on the owner's request (2026-12-07). Installed on this machine from the tag (`cargo-shared-cache` sha256 55040cc7…, `rust-cache-rustc` 992a55c3…). Tag pushed on the owner's request (2026-12-07) as export tag `400923f` on export commit `33ad8c7`; the Release workflow (run 47778456189) succeeded: GitHub release `v0.7.0` with `rust-shared-cache-v0.7.0-x86_64-unknown-linux-gnu.tar.gz` (sha256 e389ee7e…) and `rust-shared-cache-v0.7.0-aarch64-apple-darwin.tar.gz` (a122c0d5…) and `SHA256SUMS`; checksums verified after download, the Linux binary reports 0.7.0.
> **Previous:** [REL-0.6.1](rel-0.6.1-release-notes.md) · **Plans:** PLAN-2026-0022, PLAN-2026-0024
> **Owner:** Oliver Luo

## Release Identity

| Field | Value |
|---|---|
| Version | 0.7.0 |
| Git tag | `v0.7.0` (annotated) on `92e80c5` |
| Owner approval | PROP-2026-0017 r2 and PROP-2026-0019 r2 (2026-12-07); tag requested 2026-12-07 |
| Key schema | 7 (unchanged) |
| Minimum Rust | 1.89 |

## Upgrade — nothing to do

No change to the key schema or to what trim removes. On Rust 1.100 v0.6.1 cached nothing
(INC-2026-0009); the first build after upgrading stores dependencies.

## Added

- **A-01 macOS (Apple silicon).** Platform layer (`src/infra/platform/`): APFS clone as the restore
  method, cache under `~/Library/Caches`, access times read for trim. Linked outputs (binaries, build-script
  executables) are not cached where the linker makes them unreproducible (macOS: ld64's debug map; Windows:
  MSVC time stamp and PDB GUID). Release builds include `aarch64-apple-darwin`.
- **A-02 Rust 1.100.** `--force-warn` is keyed; restored crates with build scripts stay fresh in the
  new `build/<crate>/<hash>/` layout; trim handles that layout.
- Windows groundwork (not supported yet): dep-info with drive-letter and backslash paths, file times set
  with write-attribute access, NTFS last-access setting read by `doctor`.

## Tests

340 passed, 0 failed on Linux (Rust 1.96.0); fmt and clippy clean on Linux and for the macOS and Windows
targets; CI green on Linux (1.89, 1.96.0, stable 1.100.1) and macOS (run 47766569631).

## Validation

- TEST-2026-0019 r3: macOS phase A gate met — E-01 (lldb reads a
  restored crate's line tables), E-02 (APFS access times), T-01..T-14.
- TEST-2026-0021 r2: T-01..T-10 PASS.
- TEST-2026-0020 r2: Windows E-03..E-06 and T-14 pass; W-1 open.

## Measured Results

T-14 on GitHub's runners, fd / bat / ripgrep, three repeats, Rust 1.96:

| Platform | After `cargo clean` | New location | Disk, two copies | Verified hits |
|---|---|---|---|---|
| macOS (Apple silicon) | ×3.06 / ×1.76 / ×1.94 | ×2.89 / ×1.59 / ×1.82 | −23% to −38% | 468, 0 divergences |
| Windows (not supported yet) | ×3.30 / ×1.95 / ×2.27 | ×3.25 / ×1.94 / ×2.13 | −17% to −32% | 478, 0 divergences |

Linux on Rust 1.100 (corpus, autobench): after `cargo clean` ×1.78, new location ×1.72, two copies
7.05 GiB against 9.73 (TEST-2026-0021).

## Release Verification Guide and Demo

[DEMO-2026-0014](../demos/demo-2026-0014-macos.md) (macOS, from the CI transcripts) and
[DEMO-2026-0013](../demos/demo-2026-0013-rust-1100.md) (Rust 1.100).

## Known Issues

- Windows is not supported: returning to a checkout after building another recompiles proc-macros and
  their dependents (PLAN-2026-0023 W-1; fix approved as option a).
- Intel Macs are untested.
- A partly removed unit is counted as removed in trim's summary (TEST-2026-0018 O-1).

## Related Documents

PROP-2026-0017, PROP-2026-0019,
PLAN-2026-0023, INC-2026-0009.

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 3 | 2026-12-07 | Claude | Tag pushed; GitHub release published and verified |
| 2 | 2026-12-07 | Claude | Released; identity recorded |
| 1 | 2026-12-07 | Claude | Draft, ready to tag |
