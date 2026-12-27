---
document_id: REL-0.9.0
title: Release Notes — rust-shared-cache v0.9.0
document_type: release
status: released
created_date: 2026-12-27
last_updated: 2026-12-27
document_revision: 4
authors:
  - Claude
owner: Oliver Luo
reviewers:
  - Oliver Luo
systems:
  - rust-shared-cache
components:
  - setup
  - invocation
  - doctor
affected_versions:
  from: "0.8.0"
  to: "0.9.0"
version: "0.9.0"
git_tag: v0.9.0
commit_sha: df56ac87366670b0aeade71bcc705ce86ed1ca83
release_date: 2026-12-27
source_branch: master
previous_version: "0.8.0"
applicable_environments:
  - development
audience:
  - users
  - maintainers
scope: PROP-2026-0022 (one-command C caching, PLAN-2026-0029).
reason: The owner approved PROP-2026-0022 r1 for v0.9.0 (2026-12-27).
strategic_alignment:
  status: aligned
  mappings:
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-002
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 20
      roadmap_item_id: RM-014
      relationship: delivers
      contribution: One command turns C caching on for every project.
      local_ids: [A-01]
use_case_alignment:
  status: aligned
  mappings:
    - document_id: USECASE-2026-0001
      document_revision: 10
      scenario_ids: [SC-21, SC-22]
      relationship: delivers
      local_ids: [A-01]
      contribution: one-command C caching.
related_documents: [PROP-2026-0022, PLAN-2026-0029, TEST-2026-0028, DEMO-2026-0016, REL-0.8.0]
confidentiality: public
review_cycle: on-release
next_review_date: 2027-01-31
---

# Release Notes — v0.9.0

> **Status:** Released: annotated tag `v0.9.0` on `df56ac8`, on the owner's request (2026-12-27). Published on GitHub from export `f8f8271`.
> **Previous:** [REL-0.8.0](rel-0.8.0-release-notes.md)
> **Owner:** Oliver Luo

## Release Identity

| Field | Value |
|---|---|
| Version | 0.9.0 |
| Git tag | `v0.9.0` (annotated) on `df56ac8`; public export `f8f8271` |
| Published | [GitHub release](https://github.com/olivierdevelops/rust-shared-cache/releases/tag/v0.9.0), run 52093966786: Linux x86_64 (sha256 089393ae…), macOS Apple silicon (63578ff4…) |
| Owner approval | PROP-2026-0022 r1 (2026-12-27); tag and publication (2026-12-27) |
| Key schema | 7 (unchanged) |
| Minimum Rust | 1.89 |

## Upgrade — nothing to do

Existing entries stay valid, C objects included. The four variables of v0.8.0 still work.

## Added

- **A-01 `cargo shared-cache enable --c`** (Linux, macOS): the C and C++ that build scripts compile is cached in
  every project, with no environment variables. `disable --c` turns it off again.
- **Two programs,** `rust-cache-cc` and `rust-cache-cxx`, installed beside the wrapper.
- **`doctor`** shows whether C caching is on.

## Fixed

- **C caching on macOS** (also affects v0.8.0): a line in one of Apple's system headers made the cache refuse nearly
  every C file. Builds were correct, but C was compiled again each time. On bat, 24 of 247 C files were
  restored before the fix and all 247 after it.
- **False differences in verify mode** (since v0.2.0): two builds with `RUST_CACHE_VERIFY=1` at the same time could
  report a `CACHE DIVERGENCE` that was not real and fail. Normal builds were not affected.

## Tests and Validation

385 passed, 0 failed on Linux with each of Rust 1.89, 1.96.0, 1.100.1 and 1.101.0; fmt, clippy, `vhco
validate` and `vhco sync` clean. TEST-2026-0028: ten corpus checkouts and
fd with three `cc` versions build with it, 0 divergences. On macOS (Apple silicon): 385 passed, and bat's C
is restored with 0 divergences. CI passed on Linux, macOS and Windows on the released commit (export f8f8271, run
52093040012). Both published archives were tried on their platform: C and C++ stored, restored after a clean,
0 divergences.

## Measured Results

No speed gain over v0.8.0's manual setup is claimed. fd rebuilt after `cargo clean`: 10.0 s with
`enable --c`, 10.5 s with v0.8.0 set up by hand; 0.4 ms more per uncached compiler call.

## Release Verification Guide and Demo

[DEMO-2026-0016](../demos/demo-2026-0016-enable-c.md).

## Known Issues

- **With your own `CC`** (such as clang), packages that run their own `configure`, like jemalloc, are
  compiled with `cc`, without a warning. `HOST_CC=clang` for that build avoids it.
- Changing `CC` does not rerun a build script by itself; run `cargo clean -p <package>`.
- C of cross builds is not cached this way; the manual shows how to set it up by hand.
- Windows is not supported yet (PLAN-2026-0023 W-1). Intel Macs are untested.

## Related Documents

PROP-2026-0022,
PLAN-2026-0029.

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 4 | 2026-12-27 | Claude | Released; identity, publication and CI on the released commit recorded |
| 3 | 2026-12-27 | Claude | Verify fix; results |
| 2 | 2026-12-27 | Claude | macOS fix and results |
| 1 | 2026-12-27 | Claude | Draft |
