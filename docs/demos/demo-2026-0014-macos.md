---
document_id: DEMO-2026-0014
title: Demo — rust-shared-cache on macOS (a restored crate keeps its debug info, access times, doctor, three real projects)
document_type: demo
status: completed
created_date: 2026-12-07
last_updated: 2026-12-07
document_revision: 1
authors:
  - Claude
owner: Oliver Luo
reviewers:
  - Oliver Luo
systems:
  - rust-shared-cache
components:
  - materialize
  - doctor
  - trim
affected_versions:
  from: "0.6.1"
  to: "0.7.0"
verified_against_version: "export cec9516 (= master content of the v0.7.0 platform code), GitHub Actions run 47766569631"
verification_record: Executed 2026-12-07 on GitHub's macos-latest runner (image macos-26-arm64, Apple silicon, APFS) by the CI jobs `macOS` (scripts/ci/macos-experiments.sh) and `T-14 (macos-latest)` (scripts/ci/t14.py); output verbatim in docs/demos/data/demo-2026-0014/ (runner temp directory shown as <tmp>). No Mac is available on this machine, so the CI transcript is the demo.
scope: PROP-2026-0017 phase A on a Mac — E-01, E-02, doctor's platform lines, T-14.
reason: The release rule in AGENTS.md requires a demo for v0.7.0.
strategic_alignment:
  status: aligned
  mappings:
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-001
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 19
      roadmap_item_id: RM-012
      relationship: documents
      contribution: Shows the cache working on macOS.
      local_ids: [W1, W2, W3]
use_case_alignment:
  status: aligned
  mappings:
    - document_id: USECASE-2026-0001
      document_revision: 7
      scenario_ids: [SC-20]
      relationship: demonstrates
      local_ids: [W1, W3]
      contribution: restore by clone on APFS; a second location hits.
related_documents: [PROP-2026-0017, PLAN-2026-0022, TEST-2026-0019, REL-0.7.0]
confidentiality: public
---

# Demo — rust-shared-cache on macOS

> **Status:** Completed (revision 1, 2026-12-07). **Owner:** Oliver Luo

## W1 — a restored crate keeps its debug info; access times work; doctor

Excerpt of [`macos-experiments.txt`](data/demo-2026-0014/macos-experiments.txt) (the `uncacheable` lines for the app itself left out), once per toolchain. A project
depending on `memchr` is built into target dir `t1` (miss: stored), then into `t2` (hit: restored by
clone). lldb then looks up an address in the `t2` binary that belongs to code compiled into the restored
rlib, and must find memchr's compile unit and a line entry:

```text
=== experiments with cargo 1.96.0 (30a34c682 2026-05-25)
rust-cache-rustc: miss memchr
E-01 PASS: memchr restored from the cache (1 hit); lldb resolves __ZN6memchr4arch7aarch644neon6memchr3One8find_raw28_$u7b$$u7b$closure$u7d$$u7d$17h1ba80e72f059c8c0E to  in compile unit memchr-2.8.4/src/lib.rs/@/memchr.5e56d5050d1d0852-cgu.0
E-02 before: atime Jan  1 00:00:00 2020  mtime Dec  7 06:52:35 2026
rust-cache-rustc: hit memchr
E-02 after:  atime Dec  7 06:52:40 2026  mtime Dec  7 06:52:35 2026
E-02 PASS: a no-change build refreshed lib-memchr's access time (root mounted noatime: 0)
platform            macos aarch64
filesystem          same-device=true hardlink=true reflink=true clonefile=true
access times        updated
materialization     reflink
```

On Cargo 1.100.1 the same passes; there the address found is a `core` generic instantiated in memchr's
codegen unit, so the compile unit is memchr's and the line is in `core`. (The `LLVM ERROR: … Broken pipe`
line in that part of the transcript is `nm` writing into an `awk` that had already found its symbol.)

E-02: the fingerprint was aged to 2020; a build with nothing to do read it, and APFS recorded the read.
trim uses that to tell a unit in use from an old one.

## W2 — what is not cached on macOS

Linked binaries and build-script executables are compiled every time: ld64 writes object-file time
stamps into the debug map, so they never match a restored copy (`linked_outputs_reproducible() == false`;
TEST-2026-0019). Libraries (rlib, rmeta, proc-macro dylibs) are restored.

## W3 — three real projects

[`t14-macos.txt`](data/demo-2026-0014/t14-macos.txt), the job summary, means of three repeats:

```text
| Project | Situation | Stock | rust-shared-cache | Speed-up | Hits / misses |
| fd | clean | 14.0 s | 4.6 s | ×3.06 | 57 / 0 |
| fd | moved | 16.9 s | 5.8 s | ×2.89 | 56 / 1 |
| bat | clean | 64.6 s | 36.8 s | ×1.76 | 160 / 5 |
| bat | moved | 71.1 s | 44.8 s | ×1.59 | 145 / 20 |
| ripgrep | clean | 12.1 s | 6.2 s | ×1.94 | 25 / 0 |
| ripgrep | moved | 11.1 s | 6.1 s | ×1.82 | 25 / 0 |

Verify pass: 468 verified hits, 0 divergences.
```

Disk for two copies, as the drop in free space (clones are not visible to a per-file count): fd 0.29 →
0.18 GiB, bat 1.29 → 0.99, ripgrep 0.37 → 0.25.

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 1 | 2026-12-07 | Claude | From the CI transcripts of run 47766569631 |
