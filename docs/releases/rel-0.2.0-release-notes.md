---
document_id: REL-0.2.0
title: Release 0.2.0 — Exact rustc Invocation Cache
document_type: release
status: draft
created_date: 2026-08-17
last_updated: 2026-08-17
document_revision: 1
authors:
  - Oliver Luo
owner: Oliver Luo
reviewers:
  - Oliver Luo
systems:
  - rust-shared-cache
components:
  - rust-cache-rustc
  - invocation
  - cache
  - lock
affected_versions:
  from: "0.1.0"
  to: "0.2.0"
applicable_environments:
  - development
audience:
  - reviewer
  - users
scope: Records the v0.2.0 release, its measured results, its traceability to PLAN-2026-0002, and the five post-release documentation-impact decisions.
reason: A release must be documented and bound to an exact commit and tag so the tagged source state can be reconstructed and audited.
related_documents:
  - PLAN-2026-0002
  - RPT-2026-0003
  - DEMO-2026-0002
  - INC-2026-0001
  - RPT-2026-0002
supersedes: null
superseded_by: null
tags:
  - release
  - milestone-2
confidentiality: public
review_cycle: on-release
next_review_date: 2026-09-17
---

# Release 0.2.0 — Exact rustc Invocation Cache

> **Status:** Draft
> **Created:** 2026-08-17
> **Last Updated:** 2026-08-17
> **Affected Versions:** 0.1.0 → 0.2.0
> **Owner:** Oliver Luo
> **Affected Components:** rust-cache-rustc, invocation, cache, lock

## Summary

**v0.2.0 is the first version that makes builds faster.** A `RUSTC_WRAPPER` keys every compiler
invocation by its complete normalized inputs, restores exact hits, and can prove any hit correct by
recompiling it and comparing bytes.

| Measured | Threshold | Result |
|---|---|---|
| Rebuild speedup | ≥ 2× | **5.68× / 6.31×** |
| Overhead, all-miss build | ≤ +5% | **+3.5% / +4.1%** |
| Byte divergences under verification | exactly 0 | **0** of 38 hits |
| Tests | all pass | **86 / 86** |

## Release Identity

| Field | Value |
|---|---|
| Version | 0.2.0 |
| Git tag | `v0.2.0` |
| Commit | recorded at tag time (see `git rev-list -n1 v0.2.0`) |
| Toolchain | rustc 1.96.0 (pinned) |

## User Requirement Traceability

| Requirement | Result | Verified by |
|---|---|---|
| R1 exact-input keying | PASS | DEMO U-01, U-04; RPT-2026-0003 |
| R2 unknown flag refused | PASS | DEMO U-02 |
| R3 probes pass through | PASS | DEMO U-02 |
| R4 incremental never cached | PASS | DEMO U-02 |
| R5 no absolute paths in keys | **PARTIAL** | INC-2026-0001 |
| R6 full emit set restored | PASS | DEMO U-01 |
| R7 atomic, crash-safe store | PASS | DEMO U-03 |
| R8 falsifiable correctness | PASS | DEMO U-04 |
| R9 concurrency safe | PASS | DEMO U-05 |
| R10 lock degrades | PASS | DEMO U-05 |
| R11 workspace crates excluded | PASS | DEMO U-02 |
| R12 threshold skip | PASS | DEMO U-06 |
| R13 corrupt entry refused | PASS | RPT-2026-0003 |
| R14 ≤5% overhead | PASS | RPT-2026-0003 E7 |
| R15 faster builds | **PARTIAL** | RPT-2026-0003 E1 (same-project) |
| R16 Cargo freshness | PASS | RPT-2026-0003 E11 |
| R17 typed skip reasons | **PARTIAL** | aggregate stats deferred |
| R18 schema invalidation | PASS | RPT-2026-0003 |
| R19 no Cargo modification | PASS | all E2E on stock Cargo |
| R20 architecture gate | PASS | `vhco validate`, `vhco sync` |

**17 PASS, 3 PARTIAL, 0 FAIL.** Every PARTIAL is documented in RPT-2026-0003 and INC-2026-0001.

## Known Issues and Limitations

1. **Cross-project reuse requires `--remap-path-prefix`.** rustc embeds the output directory into
   artifacts under debug information, so identical source in two projects yields different bytes.
   The cache keys conservatively rather than serving one project's bytes to another
   (INC-2026-0001). Measured speedups are therefore **same-project**.
2. **Small measurement corpus** — two projects, one machine, one toolchain. Not E10's full
   top-100 sweep.
3. **`warm-page-cache` timings only** — `drop_caches` needs root, unavailable here.
4. **No aggregate `stats` view** for skip reasons yet; they are reported per invocation.
5. **Whole-bundle storage** — content-addressed deduplication arrives in Milestone 3, whose
   justification RPT-2026-0002 has already called into question.

## Defects Found and Fixed During This Release

Three false-hit-class defects, all caught by the verification machinery rather than review:

1. `CARGO_PKG_NAME` in the key — defeated cross-project reuse entirely.
2. `.d` files cached — restored stale absolute paths into a different project.
3. **Flag values dropped from the key** — `-C opt-level=0` and `-C opt-level=3` shared a build key.
   This would have served an unoptimised artifact to a release build.

## Post-Release Documentation Impact Decisions

| Area | Decision | Reason |
|---|---|---|
| README | **UPDATED** | Status, measured results, and the remapping caveat |
| Manual | **UPDATED** | New caching section, environment variables, what is and is not cached |
| System documentation | **UPDATED** | SYS-2026-0001 covers cache entry layout |
| Architecture documentation | **UPDATED** | ARCH-2026-0001 covers the wrapper surface and new features |
| Proposal | **NEEDS REVISION** | PROP-2026-0001's cross-project claim is narrowed by INC-2026-0001 and RPT-2026-0002 |

## Linked Artifacts

- Plan: PLAN-2026-0002
- Validation: RPT-2026-0003
- Verification guide: DEMO-2026-0002
- Incident: INC-2026-0001
- Strategy finding: RPT-2026-0002

## Next

**Milestone 3 (content-addressed storage) should not start before E4-at-scale is re-run.**
RPT-2026-0002 measured that 100% of observed duplication is recoverable by invocation caching — which
v0.2.0 now does — and 0% required content addressing. M3's justification needs evidence before its
complexity is taken on.

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 1 | 2026-08-17 | Oliver Luo | Initial release record for v0.2.0 |
