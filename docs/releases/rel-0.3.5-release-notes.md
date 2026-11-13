---
document_id: REL-0.3.5
title: Release Notes — rust-shared-cache v0.3.5
document_type: release
status: released
created_date: 2026-11-13
last_updated: 2026-11-13
document_revision: 3
authors:
  - Oliver Luo
owner: Oliver Luo
reviewers:
  - Oliver Luo
systems:
  - rust-shared-cache
components:
  - cache
  - gc
  - doctor
affected_versions:
  from: "0.3.4"
  to: "0.3.5"
version: "0.3.5"
git_tag: "none — shipped within tag v0.3.7"
commit_sha: "pending — working tree is uncommitted"
release_date: pending
source_branch: master
previous_version: "0.3.4 (tag v0.3.4)"
applicable_environments:
  - development
audience:
  - users
  - reviewer
scope: PROP-2026-0004 / PLAN-2026-0008 Phase 1 (N4a): link ingest, per-file digests with an integrity check on restore, and honest GC accounting.
reason: A stored miss was written to disk twice, so the cache cost disk wherever projects did not reuse each other's artifacts; and the documentation claimed cache objects were read-only when they were not.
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
      contribution: Union disk within +0.7% of stock in every measured cell; was +22% to +78%.
      local_ids: [U-01, U-02, U-03]
use_case_alignment:
  status: aligned
  mappings:
    - document_id: USECASE-2026-0001
      document_revision: 1
      scenario_ids: [SC-01, SC-05]
      relationship: implements
      local_ids: [U-01, U-02]
      contribution: Link ingest; integrity refusal.
    - document_id: USECASE-2026-0002
      document_revision: 1
      scenario_ids: [SC-01, SC-02, SC-03]
      relationship: implements
      local_ids: [U-03]
      contribution: GC accounting.
    - document_id: USECASE-2026-0003
      document_revision: 1
      scenario_ids: [SC-01]
      relationship: implements
      local_ids: [U-04]
      contribution: Doctor output.
related_documents:
  - PROP-2026-0004
  - PLAN-2026-0008
  - TEST-2026-0001
  - RPT-2026-0011
  - DEMO-2026-0004
  - INC-2026-0003
  - RPT-2026-0012
  - REL-0.3.4
supersedes: null
superseded_by: null
confidentiality: public
review_cycle: on-release
next_review_date: 2026-12-13
---

# Release Notes — v0.3.5

> **Status:** Released within tag `v0.3.7` — no separate tag (no build was shipped at this version)
> **Previous:** [REL-0.3.4](rel-0.3.4-release-notes.md) · **Plan:** PLAN-2026-0008
> **Owner:** Oliver Luo

## Release Identity

| Field | Value |
|---|---|
| Version | 0.3.5 (`Cargo.toml`, `Cargo.lock` updated) |
| Git tag | none — shipped within `v0.3.7` |
| Standalone build | **none** — the working tree also contains v0.3.6 (N7). The v0.3.5 behaviour was measured as the same tree with `RUST_CACHE_MIN_COMPILE_MS=250`, which is exactly the old threshold |
| Commit | the `v0.3.7` release commit (see REL-0.3.7) |
| Owner approval of PROP-2026-0004 | **approved at r5, 2026-11-13** |

## Plan

PLAN-2026-0008 Phase 1 (checklist items P1-T0 to P1-T6).

## Project Goals and Roadmap Alignment

GOAL-001 / RM-001 advances (front matter).

## Use-Case Alignment

USECASE-2026-0001 SC-01, SC-05; USECASE-2026-0002 SC-01..SC-03; USECASE-2026-0003 SC-01.

## Project Standards Baseline

`docs/standards/index.md` rev 1 (AGENTS.md GATE-001..005). GATE-003 (`vhco validate/sync`) was **not run**.

## User Requirements

PROP-2026-0004 UQ-01, UQ-02; R1–R4, R11 (partly), R16.

## Added

| ID | Update |
|---|---|
| U-01 | **Link ingest**: a stored miss is a hard link to the producer's file on one device (`RUST_CACHE_MATERIALIZE=copy` restores copying) |
| U-02 | **Integrity checking**: BLAKE3 digest per output in the manifest (schema 5), verified before every restore; a mismatch prints `rejected … (integrity-mismatch: …)`, discards the entry and recompiles |
| U-03 | **`gc` accounting** in allocated blocks; the size cap bounds bytes held only by the cache; output shows `apparent` and `freed on disk` |
| U-04 | **`doctor`** shows `apparent` and `only in the cache` bytes |

## Changed

- `BuildKey::SCHEMA_VERSION` 4 → 5: **every existing cache entry is ignored once** (one cold build).
- `gc --max-size` now bounds reclaimable bytes (previously apparent length).
- `BundleStore` port gains `digest_outputs` and `discard`.

## Fixed

- `doctor` and the manual claimed hard-linked artifacts share an inode with a *read-only* cache object.
  Cache objects were never read-only; the warning now states what is true.
- **A race in the filesystem capability probe** made concurrent Cargo jobs intermittently pick `copy` instead of hard links, in every version since v0.3.0 (INC-2026-0003). Probe scratch files now carry the process id and a call counter.
- `doctor` no longer prints the stale line `mode observe-only — this version never modifies a build`.

## Removed

The two statements above. Nothing else.

## Released Updates and Verification

| Update | Verified by |
|---|---|
| U-01 | TEST-2026-0001 T-01, T-02; RPT-2026-0011 |
| U-02 | TEST-2026-0001 T-03, T-04u, T-04 (real rustc); DEMO-2026-0004 §2 |
| U-03 | TEST-2026-0001 T-05, T-06, T-15 |
| U-04 | TEST-2026-0001 T-14 |

## Tests

TEST-2026-0001: **PARTIAL** — all runnable tests pass; `vhco` gates not run.

## Validation

Compared against the approved baseline PROP-2026-0004 r3 contract inventory. Implemented: API-02, API-03,
API-04, API-05, API-11, TYPE-01, TYPE-02, TYPE-05, TYPE-06, IO-05, IO-06, IO-11 (rejected line), IO-12/13
(entries and gc lines), IO-03 (governs ingest). **Not yet implemented (later phases):** API-01, API-06
signature extension, API-07–09, TYPE-03/04/07/08, IO-01, IO-02, IO-07–IO-10, CMD-02's policy and remap lines.
`vhco`-based inventory comparison was not possible.

## Measured Results

RPT-2026-0011 (revision 2, corrected run on the fixed binary). Union disk vs stock, 16 generated
corpora with the N4a threshold: **+0.4% to +0.7%** in the default configuration (v0.3.4: +22% to +78%),
**+0.6% to +0.7%** at 0% overlap with remapping (v0.3.4: +22% to +31%), and **−40% to −73%** at 25–100%
overlap with remapping (v0.3.4: +11% to −46%). The first run, taken before the probe fix, understated
the high-overlap gains by about 15 points. Rebuild speedup is reported in RPT-2026-0012 for the final
binary (7.62× / 8.11×).

## Incidents

INC-2026-0003 (probe race), found and fixed during this work.

## Troubleshooting

Cargo/`vhco` not on the agent PATH and no network: see PLAN-2026-0008 §Prerequisites.

## Release Verification Guide and Demo

DEMO-2026-0004.

## Manual

MAN-2026-0001 updated (§Disk sharing, §Bounding the cache, §Diagnosing, env table).

## System

SYS-2026-0001 gained "Cache entries (schema 5)". ARCH-2026-0001 unchanged by this release.

## Documentation Impact

README (status, results, roadmap), manual, system layout, this release note, TEST, RPT, DEMO.

## Source Changes

`src/domain/{manifest,cache_key,gc,policy,mod}.rs`; `src/features/cache/{check_integrity,ports,mod}.rs`;
`src/features/gc/plan_eviction.rs`; `src/features/doctor/diagnose_cache.rs`;
`src/infra/{bundle_store_fs,entry_store,output_scanner,filesystem}.rs`; `src/orchestrator/{setup_wrapper,setup_cli}.rs`;
`src/io/cli/report_render.rs`; tests; `vhco-contract.json`; scripts.

## Known Issues

- Without `--remap-path-prefix`, nothing is shared across projects (v0.3.7).
- Compilations under 250 ms are not cached (v0.3.6).
- A tool that rewrites a linked artifact in place loses that cache entry (detected, not served).
- `rebuild_hits_the_cache` is timing-dependent.

## Limitations

Linux/ext4, one machine, generated corpora of ≤ 44 small crates, N ≤ 8, no same-session A/B speed
comparison against v0.3.4, `vhco` gates not run, owner approved PROP-2026-0004 r5 on 2026-11-13 (the standards-index confirmation is still open).

## Follow-up Work

PLAN-2026-0008 Phases 2 and 3.

## Related Documents

PROP-2026-0004 ·
TEST-2026-0001 ·
RPT-2026-0011 ·
[DEMO-2026-0004](../demos/demo-2026-0004-link-ingest-and-integrity.md)

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 3 | 2026-11-13 | Oliver Luo | Released within tag `v0.3.7`; no separate tag |
| 2 | 2026-11-13 | Oliver Luo | Corrected measurements after INC-2026-0003; no standalone build noted |
| 1 | 2026-11-13 | Oliver Luo | Draft release note for Phase 1 |
