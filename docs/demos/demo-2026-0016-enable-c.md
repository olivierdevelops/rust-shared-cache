---
document_id: DEMO-2026-0016
title: Demo — C caching with one command (v0.9.0)
document_type: demo
status: completed
created_date: 2026-12-27
last_updated: 2026-12-27
document_revision: 1
authors:
  - Claude
owner: Oliver Luo
reviewers:
  - Oliver Luo
systems:
  - rust-shared-cache
components:
  - setup
  - doctor
  - invocation
affected_versions:
  from: "0.8.0"
  to: "0.9.0"
verified_against_version: "0.9.0 candidate, commit 0bb8b33 (cargo-shared-cache sha256 3d65f98f83fa41e3…, rust-cache-cc cd12ad1f2e2577dd…)"
verification_record: Executed 2026-12-27 +08:00, Linux, ext4, gcc, cargo/rustc 1.101.0, offline; script and output in docs/demos/data/demo-2026-0016/ (scratch directory shown as <demo>).
scope: enable --c, doctor, two fd checkouts, fd with an old cc crate, disable --c, and a refused setting.
reason: The release rule in AGENTS.md requires a demo; PLAN-2026-0029 P-T7.
strategic_alignment:
  status: aligned
  mappings:
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-002
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 20
      roadmap_item_id: RM-014
      relationship: documents
      contribution: Shows C from build scripts restored after one command.
      local_ids: [W1..W3]
use_case_alignment:
  status: aligned
  mappings:
    - document_id: USECASE-2026-0001
      document_revision: 10
      scenario_ids: [SC-21, SC-22]
      relationship: demonstrates
      local_ids: [W1..W3]
      contribution: one-command C caching.
related_documents: [PROP-2026-0022, PLAN-2026-0029, TEST-2026-0028]
confidentiality: public
---

# Demo — C caching with one command

> **Status:** Completed (revision 1, 2026-12-27). **Owner:** Oliver Luo

Shortened from [`transcript.txt`](data/demo-2026-0016/transcript.txt). No compiler variable is set anywhere.
Times are from one run and only show the effect.

## W1 — turn it on

```text
$ cargo shared-cache enable --c
enabled: build.rustc-wrapper = "…/bin/rust-cache-rustc" in …/config.toml
enabled: C caching, with env.HOST_CC, env.HOST_CXX and env.RUST_CACHE_C in the same file
undo with: cargo shared-cache disable

$ cargo shared-cache doctor
wrapper             enabled in …/config.toml
C caching           on (HOST_CC in …/config.toml)
```

The user's own lines in the file stay as they were. Below them:

```toml
[env]
HOST_CC = "…/bin/rust-cache-cc"
HOST_CXX = "…/bin/rust-cache-cxx"
RUST_CACHE_C = "1"
```

## W2 — a second checkout reuses fd's C

fd's build script compiles jemalloc, about 200 C files.

```text
$ cd fd-one && cargo build        # empty cache
    Finished `dev` profile … in 32.08s      201 miss c:
$ cd fd-two && cargo build        # another checkout
    Finished `dev` profile … in 10.46s      198 hit c:, no miss

$ cargo clean -q && RUST_CACHE_VERIFY=1 cargo build     # compile every hit again and compare
exit 0, 0 divergences
```

fd with the old `cc` 1.0.83, which failed to build when `CC` named the wrapper, builds and is cached:

```text
$ cd fd-old-cc && cargo build
    Finished `dev` profile … in 33.01s      200 miss c:
```

## W3 — turn it off, and your own setting is safe

```text
$ cargo shared-cache disable --c
disabled: C caching; removed env.HOST_CC, env.HOST_CXX and env.RUST_CACHE_C from …/config.toml

$ cargo shared-cache enable --c   # with HOST_CC = "clang" already in the file
error: env.HOST_CC is already set to "clang" in …/config.toml; rerun with --force to replace it
exit 1
```

## Related Documents

- PROP-2026-0022: the design
- TEST-2026-0028: the measured results

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 1 | 2026-12-27 | Claude | Recorded on Rust 1.101.0 |
