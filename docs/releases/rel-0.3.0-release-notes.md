---
document_id: REL-0.3.0
title: Release 0.3.0 — Link Materialization, Garbage Collection and Diagnostics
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
  - materialize
  - gc
  - doctor
affected_versions:
  from: "0.2.0"
  to: "0.3.0"
applicable_environments:
  - development
audience:
  - reviewer
  - users
scope: Records the v0.3.0 release, its measured results, traceability to PLAN-2026-0004, and the five post-release documentation-impact decisions.
reason: A release must be documented and bound to an exact commit and tag so the tagged source state can be reconstructed and audited.
related_documents:
  - PLAN-2026-0004
  - RPT-2026-0004
  - DEMO-2026-0003
  - INC-2026-0002
  - RPT-2026-0002
supersedes: null
superseded_by: null
tags:
  - release
  - materialization
  - garbage-collection
confidentiality: public
review_cycle: on-release
next_review_date: 2026-09-17
---

# Release 0.3.0 — Link Materialization, Garbage Collection and Diagnostics

> **Status:** Draft
> **Created:** 2026-08-17
> **Last Updated:** 2026-08-17
> **Affected Versions:** 0.2.0 → 0.3.0
> **Owner:** Oliver Luo
> **Affected Components:** materialize, gc, doctor

## Summary

**v0.3.0 delivers the disk saving this project was started for.** Cached artifacts are placed into
`target/` by hard link, so one physical copy serves every project that uses it.

| Measured | Threshold | Result |
|---|---|---|
| Union physical disk, 3 projects | < 90% of stock | **77.9% (−22.1%)** |
| Speedup | ≥ 2× | **3.06×** |
| Byte divergences | exactly 0 | **0** |
| Tests | all pass | **112 / 112** |

## Release Identity

| Field | Value |
|---|---|
| Version | 0.3.0 |
| Git tag | `v0.3.0` |
| Commit | `0a2087bf6e753f7b14dcfe5c6def1b7425b6a1d6` |
| Toolchain | rustc 1.96.0 (pinned) |

## Why this implements Milestone 4, not Milestone 3

RPT-2026-0002 decomposed the duplication measurement and found **100% of observed duplication is
recoverable by invocation caching (already shipped in v0.2.0) and 0% requires content addressing**.
Milestone 3's stated rationale is therefore unsupported by measurement, while Milestone 4 carries the
project's remaining advantage over `sccache`.

Building M4 first puts the strongest differentiator in front of the least-evidenced component. M3
remains planned but should not begin until E4 is re-run across profiles, feature sets and toolchains.

## Requirement Traceability

**14 PASS, 2 PARTIAL, 0 FAIL** — full detail in RPT-2026-0004.

| Requirement | Result | Verified by |
|---|---|---|
| R1–R4 strategy selection and override | PASS | DEMO U-07 |
| R5 hard link cannot corrupt the cache object | PASS | DEMO U-10 warning; mode preserved |
| R6 disk drops measurably | PASS | DEMO U-08; **−22.1%** |
| R7–R10 GC correctness, limits, dry run | PASS | DEMO U-09 |
| R11 GC never deletes an in-use entry | PARTIAL | Pinning implemented and tested; CLI relies on per-key locks |
| R12 cache stays bounded | PARTIAL | Mechanism proven; 30-day soak not run |
| R13 doctor reports deciding facts | PASS | DEMO U-10 |
| R14 no regression | PASS | E1 3.06×, E10 0 divergences, 112 tests |
| R15 sccache comparison | NOT RUN | Deferred — see Known Issues |
| R16 architecture gate | PASS | fmt, clippy, tests |

## Defects Found and Fixed

Two defects, both of which left the cache **running, error-free and useless**:

1. **Per-project `RUSTFLAGS` split the key.** The `--remap-path-prefix` flag that enables
   cross-project sharing was hashed verbatim, so it destroyed the sharing it existed to enable. Three
   projects produced nine entries, zero hits, and disk **66.6% worse than stock**. Fixed by
   normalizing environment values with the same rule already applied to the command line.
2. **Hard links defeated Cargo's freshness check.** A hard link shares the cache object's mtime,
   which predates Cargo's fingerprint, so Cargo rebuilt every restored unit. The cache reported hits
   while delivering nothing. Fixed by touching restored artifacts.

Both are recorded in INC-2026-0002, whose lesson is that **the failure mode of a caching feature is
silence, not error** — every claimed benefit needs a test asserting the *effect*, not just that the
code ran.

## Known Issues and Limitations

1. **Reflink is implemented but never executed against a real copy-on-write filesystem.** This
   machine is ext4; `FICLONE` returns `EOPNOTSUPP`, and `mkfs.btrfs` and root are unavailable. The
   selection logic and fallback are unit-tested; the syscall path is not. Reported as a gap, not a
   pass.
2. **E9 (`sccache` head-to-head) not run.** RPT-2026-0002 identifies it as the comparison deciding
   whether this project has a reason to exist alongside `sccache`. It should be the next measurement.
3. **E14 (30-day soak) not started.** Gates the next release.
4. **Cross-project sharing requires `--remap-path-prefix`** (INC-2026-0001). The −22.1% was measured
   with remapping enabled.
5. **Small corpus** — three synthetic projects, one machine, one toolchain.

## Post-Release Documentation Impact Decisions

| Area | Decision | Reason |
|---|---|---|
| README | **UPDATED** | Status, disk measurement, milestone table |
| Manual | **UPDATED** | Materialization, GC, doctor, the read-only hard link caveat |
| System documentation | **NOT APPLICABLE** | SYS-2026-0001 covers on-disk layout, which is unchanged |
| Architecture documentation | **UPDATED** | ARCH-2026-0001 gains the materialize/gc/doctor features |
| Proposal | **NEEDS REVISION** | PROP-2026-0001's phase ordering assumed M3 before M4; measurement reversed it |

## Linked Artifacts

Plan PLAN-2026-0004 · Validation RPT-2026-0004 · Verification DEMO-2026-0003 · Incident
INC-2026-0002 · Strategy RPT-2026-0002

## Next

**Run E9 against `sccache`.** With v0.3.0 the disk claim is measured and the compile-time claim is
measured; what remains unmeasured is whether either beats the tool that already exists. RPT-2026-0002
committed to publishing that comparison either way.

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 1 | 2026-08-17 | Oliver Luo | Initial release record for v0.3.0 |
