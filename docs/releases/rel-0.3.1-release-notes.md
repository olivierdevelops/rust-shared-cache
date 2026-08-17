---
document_id: REL-0.3.1
title: Release Notes — rust-shared-cache v0.3.1
document_type: release-notes
status: released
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
  - invocation-key
affected_versions:
  from: "0.3.0"
  to: "0.3.1"
applicable_environments:
  - development
audience:
  - users
  - reviewer
scope: The semantic argument model (PLAN-2026-0006 N1) — per-flag ordering classification, typed path inputs, and the refusal for unclassifiable flags. No new user-facing capability.
reason: A code audit of v0.3.0 found the cache key sorted the entire rustc command line, dropped `-L` and `--sysroot` without digesting them, and discarded `--extern` crate names. Each could give two different compilations one key.
related_documents:
  - PROPOSAL-2026-0002
  - PLAN-2026-0006
  - RPT-2026-0005
  - REL-0.3.0
supersedes: null
superseded_by: null
tags:
  - release
  - cache-key
  - correctness
confidentiality: public
review_cycle: on-release
next_review_date: 2026-09-17
---

# Release Notes — v0.3.1

> **Date:** 2026-08-17
> **Previous:** [REL-0.3.0](rel-0.3.0-release-notes.md)
> **Plan:** PLAN-2026-0006 increment N1
> **Owner:** Oliver Luo

## Release Identity

| Field | Value |
|---|---|
| Version | 0.3.1 |
| Git tag | `v0.3.1` |
| Commit | `8b21d8c8fc5e857ce0f1743cd771a2b8c00df3d6` |
| Toolchain | rustc 1.96.0 (pinned) |
| Key schema | 2 (was 1) |

## TL;DR

**This release makes the cache key trustworthy in four ways it was not. It adds no feature.**

v0.3.0's key could give two different compilations the same identity. That is the failure class
PROPOSAL-2026-0001 §65.1 names as the top technical risk, and it was found by reading the code, not
by a divergence in the field. Four of the eleven audited defects close here; the other seven are
scheduled in PLAN-2026-0006.

**Existing cache entries are invalidated** (key schema 1 → 2). Old entries were keyed by rules that
could collide, so they are ignored rather than reused. Expect one cold build.

## What changed

| # | Defect in v0.3.0 | Consequence | v0.3.1 |
|---|---|---|---|
| K1 | `normalize_arguments` ended in a blanket `tokens.sort()` | Reversed `-C link-arg` occurrences shared a key while linking a different binary; reversed lint flags shared a key while differing in whether the compile succeeds | Every flag is classified `Set` (sorts), `Sequence` (keeps argv order) or `LastWins` (final occurrence only) |
| K3 | `-L` and `--sysroot` were stripped from the token list and never digested | A changed `.a` under a vendored search path, or a swapped standard library, was invisible to the key | Native/framework/crate search paths and the sysroot are digested |
| K4 | `--extern` kept only the path, and digests sorted by hash | Two externs with swapped crate names hashed identically | The crate name is part of the key, and digests sort by name |
| — | A recognised flag with no proven ordering was sorted on a guess | — | Refuses to cache (`unclassified-flag-ordering`) |

### The `-L` rule, stated precisely

Only `native=`, `framework=` and `crate=` search paths are digested. Cargo's own
`-L dependency=<project>/target/debug/deps` is **deliberately excluded**, for a reason measured
during implementation rather than assumed: that directory is project-specific *and* its contents
grow as unrelated crates in the same build finish, so digesting it both split the key across
projects — defeating the sharing `--remap-path-prefix` exists to enable — and made one project's key
depend on how far its own build had progressed. The crates actually consumed from it already reach
the key through `--extern`.

A `native=` directory with more than 256 entries, or one that cannot be read, refuses to cache
rather than keying on a subset.

## Verification

Every ordering rule is held by a test that was **demonstrated failing against the preserved v0.3.0
tree before being trusted**. A test that passes on both the broken and the fixed code is not a gate
(PLAN-2026-0006 risk 9), so this demonstration is a required artifact of the increment.

| Test | v0.3.0 | v0.3.1 |
|---|---|---|
| `link_arg_order_changes_the_key` | **FAIL** | pass |
| `lint_flag_order_changes_the_key` | **FAIL** | pass |
| `remap_rule_order_changes_the_key` | **FAIL** | pass |
| `cfg_order_does_not_change_the_key` | pass | pass (regression guard — reordering `--cfg` must still hit) |
| `link_arg_values_still_change_the_key` | pass | pass (regression guard) |
| `unclassified_flag_ordering_refuses_the_cache` | pass | pass (regression guard) |

Gates: **118 tests green** (112 inherited + 6 new), `cargo clippy --all-targets` clean,
`vhco validate .` green, `vhco sync .` **0**, `vhco scan .` green, `cargo fmt` clean.

## Measured against the preserved v0.3.0 baseline

Both wrappers were run on the same machine, in the same session, over the same two-project corpus
(`clap` with `derive`), n=8 each, medians reported. This is a direct A/B rather than a comparison
against numbers recorded in an earlier report.

| Measure | v0.3.0 | v0.3.1 | Reading |
|---|---:|---:|---|
| Warm cross-project build | 1718 ms | 1575 ms | −8%, **but the ranges overlap** (1525–1892 vs 1533–1747). Not a speed claim |
| Hits | 7 | 8 | Within overlap (5–8 vs 5–9) |
| Misses | 12 | 11 | Within overlap |
| Cache entries | 8 | 8 | Unchanged |
| **Duplicate artifacts** | **0** | **0** | **No key splitting** — the invariant this release turns on |

### The forecast said hits would fall. They did not. Why.

PROPOSAL-2026-0002 forecast the hit rate at 88–92%, down from ~92%, on the reasoning that N1 can
only remove hits — and flagged **any increase as a result requiring investigation**. The measured
hit count did not fall.

The investigation: the refusal path never fires on this corpus, because every flag Cargo emits is
classified, so `unclassified-flag-ordering` produces no misses. And the ordering split only
separates keys that were *genuinely different compilations*, which by definition were never
legitimate hits. So the forecast's premise — that N1 removes hits — held for false hits and was
simply not exercised for real ones on a corpus this small.

This is not evidence that the fix is free. A corpus using repeated `-C link-arg` or lint overrides
would lose the hits it should lose. It is evidence that the common path is unaffected.

## Upgrade notes

- **One cold build.** The key schema bump invalidates the existing cache. Run
  `cargo shared-cache gc` to reclaim the old entries.
- **New refusal reasons** appear in verbose output: `unclassified-flag-ordering` and
  `lib-path-unenumerable`. Both are passthroughs — the build still succeeds.
- No configuration changes. No command-line changes.

## Known gaps, unchanged by this release

Stated so this release is not read as more than it is:

- **A non-root module edit can still serve a stale artifact.** Only the crate root is digested.
  This is the most severe outstanding defect and closes in v0.3.2.
- **Default disk saving is still +0.1%.** The −22.1% requires `--remap-path-prefix`. Closes in v0.3.5.
- **GC still over-reports freed bytes** when artifacts are hardlinked into live targets, and restore
  still takes no lock against GC. Close in v0.3.3 / v0.3.4.
- **No `sccache` comparison has been run.** Scheduled last, deliberately: benchmarking a cache whose
  key is unsound measures nothing.

Full list: PROPOSAL-2026-0002.

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 1 | 2026-08-17 | Oliver Luo | Initial release notes for v0.3.1 (PLAN-2026-0006 N1) |
