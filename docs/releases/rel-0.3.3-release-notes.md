---
document_id: REL-0.3.3
title: Release Notes — rust-shared-cache v0.3.3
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
  - compiler-probe
  - file-lock
  - gc
affected_versions:
  from: "0.3.2"
  to: "0.3.3"
applicable_environments:
  - development
audience:
  - users
  - reviewer
scope: Hot-path memoization, lock reclaim and garbage-collection roots (PLAN-2026-0006 N3). Removes per-invocation cost and closes two lifecycle defects. The build key is unchanged.
reason: Identifying the compiler cost ~16.8 ms on every invocation including hits; a build killed while holding a lock made its key permanently unstorable; and garbage collection could delete an entry a running build was restoring.
related_documents:
  - PROPOSAL-2026-0002
  - PLAN-2026-0006
  - REL-0.3.2
supersedes: null
superseded_by: null
tags:
  - release
  - performance
  - concurrency
  - garbage-collection
confidentiality: public
review_cycle: on-release
next_review_date: 2026-09-17
---

# Release Notes — v0.3.3

> **Date:** 2026-08-17
> **Previous:** [REL-0.3.2](rel-0.3.2-release-notes.md)
> **Plan:** PLAN-2026-0006 increment N3
> **Owner:** Oliver Luo

## Release Identity

| Field | Value |
|---|---|
| Version | 0.3.3 |
| Git tag | `v0.3.3` |
| Commit | `5c43e334175fda478f4d76d396b8e53a0685c857` |
| Toolchain | rustc 1.96.0 (pinned) |
| Key schema | **3 — unchanged** |

**The key schema does not move.** N3 changes no keying rule, so existing entries stay valid. This is
the one increment in PLAN-2026-0006 that costs no cold build.

## What changed

| # | Defect in v0.3.2 | v0.3.3 |
|---|---|---|
| P1 | The compiler identity was re-derived on every invocation — a full binary hash *and* a `rustc -vV` process spawn — including on builds that were entirely cache hits | Memoized on disk, bound to the binary's `(mtime, size)` |
| P2 | The filesystem capability probe wrote three fixed-name files, so parallel jobs deleted each other's probes | Probe paths are uniquified per process |
| S3 | Garbage collection pinned nothing; it could delete an entry between a build's manifest load and its restore | A restoring build registers a GC root; collection spares it |
| S4 | A lock file carried no owner, so a build killed while holding one left a lock nothing could ever judge — that key became permanently unstorable, silently | The lock records pid, host and timestamp, and is reclaimed when its owner is gone or its TTL expires |
| — | `acquire_key_lock` spun 50 times with no pause, elapsing in microseconds | Exponential backoff, 1 ms doubling to 100 ms |

## A correction to the audit that motivated P1

PROPOSAL-2026-0002 described the compiler probe as hashing "~150–200 MB" of rustc binary and called
that the dominant cost. **Measured, that is wrong on the premise and right on the conclusion.**

The rustc driver binary on this toolchain is **646 KB**, not 150 MB. Hashing it takes **0.72 ms**.
The `rustc -vV` process spawn takes **16.8 ms** — so the probe does cost ~16.8 ms per invocation, but
**96% of it is the process spawn, not the hash**.

The fix is the same either way, and the memo removes both. The correction is recorded because a
proposal that misstates why a cost exists will misprioritise the next one.

## The lock race this release introduced, and how it was caught

The first implementation of the owner-recording lock created the file and *then* wrote the record.
That leaves a window in which the lock is observably **empty** — and an empty body is precisely how
an abandoned lock is recognised, so every racing contender concluded the lock was free and took it.
The existing `only_one_contender_wins` test caught it: 4 winners, then 2 after a partial fix.

The lock is now published atomically. The record is written to a private temp file and linked into
place with `hard_link`, which fails if the destination exists — so the lock path either does not
exist or names a complete record, never a half-written one. Reclaiming an abandoned lock is
arbitrated the same way, through an exclusive claim file, because several processes can correctly
agree that a dead owner's lock is free.

Two regression tests now pin this, and both **fail against v0.3.2**:

- `a_held_lock_always_carries_its_owner` — a held lock is never observable empty
- `an_abandoned_lock_is_reclaimed` — a dead owner's lock does not block its key forever

## A second defect found while verifying the GC fix

Registering roots was not sufficient. `mark_reachable` adds pinned keys to the *reachable* set, but
reachability only guards the **first** eviction pass; the age and LRU passes then evicted pinned
entries anyway. Verified end-to-end: with a live root planted, `gc --max-size 1` deleted the pinned
entry.

`plan_eviction` now takes `pinned` explicitly and holds those keys out of the candidate set in every
pass, while still counting their bytes toward the total so the cap is computed against the cache
that actually exists. Two tests cover it, and the end-to-end check now passes both ways:

```
planted LIVE root  → gc removed 5 of 6 entries, pinned entry survived   ✅
planted DEAD owner → root ignored, entry collected                       ✅
```

The second case matters as much as the first: a root left by a crashed build must not pin an entry
forever, which is the failure mode a reference count would have had.

## Measured against the preserved v0.3.0 baseline

All-hit rebuild (`cargo clean` then rebuild entirely from cache) — the scenario the compiler memo
targets, because every invocation pays the probe and none pays a compile. **n=27 per version,
interleaved** so machine drift cancels.

| Measure | v0.3.0 | v0.3.3 |
|---|---:|---:|
| All-hit rebuild, median | 669 ms | **616 ms** |
| Range | 620–796 | 576–758 |

**−7.9%.** An earlier single run showed −19.5%; that was an artifact, and n=27 interleaved is the
figure to trust. The ranges still partly overlap, so this is a real but modest improvement, not a
step change.

Cross-project warm builds are level with v0.3.0 (1802 vs 1829 ms, medians) — meaning the memo has
absorbed the closure-digest cost N2 added, which showed as +6% at v0.3.2.

## Verification

| Test | v0.3.2 | v0.3.3 |
|---|---|---|
| `a_held_lock_always_carries_its_owner` | **FAIL** | pass |
| `an_abandoned_lock_is_reclaimed` | **FAIL** | pass |
| `dead_owner_lock_is_reclaimed` | — | pass |
| `expired_lock_is_reclaimed` | — | pass (pid reuse must not make a lock immortal) |
| `live_lock_is_respected` | — | pass |
| `foreign_host_lock_is_not_judged_by_local_pids` | — | pass |
| `a_pinned_entry_survives_the_size_cap` | — | pass (the second defect, above) |
| `a_pinned_entry_still_counts_toward_the_cap` | — | pass |
| `live_root_pins_its_entry` / `dead_root_does_not_pin` | — | pass |
| `compiler_memo_is_bound_to_the_binary_it_recorded` | — | pass |
| `only_one_contender_wins` | pass | pass (6 consecutive runs) |

Gates: **138 tests green**, clippy clean, `vhco validate .` green, `vhco sync .` **0**,
`vhco scan .` green, `cargo fmt` clean.

## Upgrade notes

- **No cold build.** The key schema is unchanged.
- **New cache subdirectories:** `memo/compiler/` and `roots/`. Deleting either costs a probe or a
  spared entry, never correctness.
- **`RUST_CACHE_NO_COMPILER_MEMO=1`** disables the compiler memo for a verification run.
- Locks now carry a body. A v0.3.2 empty lock is treated as abandoned and reclaimed, which is the
  intended migration.

## Known gaps, unchanged by this release

- **The environment closure is still incomplete** — `env!()` reads are not in the key. This is N2's
  unshipped half and remains the largest open correctness gap. **Corrected 2026-08-17:** this note
  originally also named `CARGO_FEATURE_*` and `CARGO_CFG_*`. That was wrong — Cargo passes feature
  selection as `--cfg`, which has been keyed since v0.2. Closed in v0.3.4; see
  [REL-0.3.4](rel-0.3.4-release-notes.md).
- **Default disk saving is still +0.1%.** Closes in v0.3.5.
- **GC still over-reports freed bytes** when artifacts are hardlinked into live targets; cache
  objects are still writable; there is still no content-addressed store. Close in v0.3.4.
- **No `sccache` comparison has been run.**

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 1 | 2026-08-17 | Oliver Luo | Initial release notes for v0.3.3 (PLAN-2026-0006 N3) |
