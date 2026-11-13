---
document_id: REL-0.3.4
title: Release Notes — rust-shared-cache v0.3.4
document_type: release-notes
status: released
created_date: 2026-08-17
last_updated: 2026-08-18
document_revision: 2
authors:
  - Oliver Luo
owner: Oliver Luo
reviewers:
  - Oliver Luo
systems:
  - rust-shared-cache
components:
  - invocation-key
  - closure
  - doctor
affected_versions:
  from: "0.3.3"
  to: "0.3.4"
applicable_environments:
  - development
audience:
  - users
  - reviewer
scope: The compile-time environment closure (PLAN-2026-0007 N2b) and the first volume verification of the build key since v0.3.0 (N2c). Closes the last defect in the cache key.
reason: A crate reading env!("X") was keyed identically whichever value it read, while producing different artifact bytes — measured. Separately, the key's evidence base was 29 verified hits recorded before the key changed three times.
related_documents:
  - PROPOSAL-2026-0003
  - PLAN-2026-0007
  - REL-0.3.3
  - RPT-2026-0006
  - RPT-2026-0007
supersedes: null
superseded_by: null
tags:
  - release
  - cache-key
  - correctness
  - environment
confidentiality: public
review_cycle: on-release
next_review_date: 2026-09-17
---

# Release Notes — v0.3.4

> **Date:** 2026-08-17
> **Previous:** [REL-0.3.3](rel-0.3.3-release-notes.md)
> **Plan:** PLAN-2026-0007
> **Owner:** Oliver Luo

## Release Identity

| Field | Value |
|---|---|
| Version | 0.3.4 |
| Git tag | `v0.3.4` |
| Commit | `eb287cf3ed9e3afec5aa73448574df2f76f4d189` |
| Toolchain | rustc 1.96.0 (pinned) |
| Key schema | 4 (was 3) |

## TL;DR

**A crate reading `env!("X")` is now keyed on the value it read.** This closes the last defect in
the cache key. Everything remaining in the programme is storage, defaults, or benchmarking.

The defect, measured before writing a line of the fix:

```
MY_SETTING=alpha → 6469ec7c10c160ba6985d3077f2e0e72  libenvtest.rmeta
MY_SETTING=beta  → f0519b17a3eb946d18b25b9c9889c9bb  libenvtest.rmeta
```

Different bytes. Up to v0.3.3, the same key.

## How it is fixed

rustc already reports this. Its dep-info output — the same output v0.3.2 consumes for source files —
carries the environment a compilation read:

```
# env-dep:MY_SETTING=alpha     read, with that value
# env-dep:MAYBE_UNSET          read, and found unset
```

So the closure mechanism extends rather than being duplicated. `SourceClosure` gains an environment
section; `fold_full_key` folds it after the source digests.

**Coverage, each case verified against real rustc output:**

| Case | Covered |
|---|---|
| `env!("X")` | ✅ value is keyed |
| `option_env!("X")` with `X` unset | ✅ keyed *distinctly from* empty |
| `cargo:rustc-env=X=v` from a build script | ✅ |
| A proc macro calling `std::env::var` while expanding | ❌ — see *Known gaps* |

**The record names which variables matter; the values are read live.** This is the subtle part, and
getting it wrong once is how the fix nearly shipped as a no-op — see below.

## The defect this release nearly shipped

The first working version recorded the environment correctly and still let `beta` **hit**.

The cause: the key folded the *recorded* values — what the previous build read — rather than the
current ones. So a build with `MY_SETTING=beta` looked up under `alpha`'s recorded value and found
it. The defect was not fixed, merely relocated into the record.

It was caught by an end-to-end check, not by the unit tests, which all passed:

```
alpha (cold): miss
alpha (warm): hit
beta        : hit     ← wrong
```

The closure record is a prediction of *which* inputs matter, exactly as its path list is. Both are
re-evaluated against the world as it is now: paths are re-digested, variables are re-read. After the
fix:

```
alpha (cold): miss
alpha (warm): hit
beta        : miss    ← correct
alpha again : hit
manifests: 2          ← keyed apart
```

Two regression tests now pin it, including one that names the failure mode explicitly.

## Correction to REL-0.3.3 and the README

Both warned that `CARGO_FEATURE_*` could produce a wrong hit. **That was wrong.** Cargo passes
feature selection as `--cfg 'feature="x"'`:

```
$ cargo build -v                    → (no feature cfg)
$ cargo build -v --features extra   → --cfg 'feature="extra"'
```

`--cfg` is classified `Set` by the v0.3.1 registry and has been in the key since v0.2. The real gap
was narrower than advertised. Both documents are corrected, because an overstated warning trains a
reader to discount the accurate ones.

## Verification

### Plants — each demonstrated failing on v0.3.3 first

| Test | v0.3.3 | v0.3.4 |
|---|---|---|
| `env_value_changes_the_key` | **FAIL** | pass |
| `unset_env_differs_from_empty` | — | pass |
| `read_but_unset_differs_from_never_read` | — | pass |
| `env_order_is_the_recorded_order` | — | pass |
| `record_without_environment_is_stale` | — | pass |
| `folding_uses_the_supplied_values_not_a_recorded_snapshot` | — | pass (the near-miss above) |
| `set_then_unset_changes_the_key` | — | pass |
| `unread_env_does_not_change_the_key` | pass | pass (regression guard) |
| dep-info parser: 6 cases incl. unset, empty, and `=` in values | — | pass |

On v0.3.3 the plant cannot even be expressed: the closure type carries paths only, so both builds
key identically by construction. That is recorded in the plant's own comment.

### Volume — the first `RUST_CACHE_VERIFY=1` run since v0.3.0

`RUST_CACHE_VERIFY=1` recompiles every hit and byte-compares it against what the cache served. It is
the project's only exact oracle for keying, and it had not been run across three changes to the key.

| Measure | v0.3.0 | v0.3.4 |
|---|---:|---:|
| Verified hits | 29 | **1,466** |
| Divergences | 0 | **0** |

A 50× increase in the byte-comparison evidence base, across four projects, two profiles and twelve
passes. **It is short of the ≥2,000 target** PROPOSAL-2026-0003 set — the default
`minimum_compile_time_ms` excludes most crates from caching at all, so verifiable hits per pass are
bounded by how many slow dependencies the corpus holds. Reported rather than rounded away: the
correctness score moves to **3.5/5, not 4/5**, until the threshold is met.

Full method, limits and scorecard impact: RPT-2026-0006.

Gates: **152 tests green**, clippy clean, `vhco validate .` green, `vhco sync .` **0**,
`vhco scan .` green, `cargo fmt` clean.

## Measured cost

On a corpus that reads no compile-time environment — which is nearly every dependency — the fold is
a no-op and hit counts track v0.3.0 (3–5 vs 3–7 across runs, overlapping ranges). That matches the
forecast: PROPOSAL-2026-0003 predicted 90–92% hit rate and flagged **any increase** as a red flag,
since adding inputs to a key cannot create hits.

**Warm-build A/B against v0.3.3 — n=30 interleaved per version:**

| Measure | v0.3.3 | v0.3.4 |
|---|---:|---:|
| Cross-project warm build, median | 1832 ms | **1804 ms** |
| Range | 1573–2154 | 1582–2230 |

**−1.6%, and not statistically significant** (rank-sum z=0.67). The honest reading is *no detectable
change*, not a speed-up — nothing in this release makes anything faster, and the ranges overlap
almost entirely. Level with v0.3.3's own 1802 ms cross-project figure to within 2 ms.

This closes the one PLAN-2026-0007 claim that shipped unverified: the plan cited RPT-2026-0006 for a
warm-build number, but that report is a correctness document and carries no timing data. Full method,
the hit-count red flag it surfaced, and the limits: RPT-2026-0007.

## Upgrade notes

- **One cold build.** Key schema 3 → 4. A v3 entry could be served for a compilation that read a
  different environment value, so v3 entries are ignored rather than reused.
- **New refusal reason:** `environment-unavailable`. A passthrough — the build still succeeds.
- **`RUST_CACHE_EXTRA_ENV_KEYS=A,B`** declares variables rustc does not report, for the proc-macro
  case below.
- `doctor` now states the residual gap explicitly rather than leaving it to be discovered.

## Known gaps

**A proc macro calling `std::env::var` while expanding is not keyed.** That read happens in the
macro's own process; rustc never sees it and therefore never reports it. Declare such variables in
`RUST_CACHE_EXTRA_ENV_KEYS`. Closing this properly needs either a sandbox or rustc cooperation, and
this release does not claim to have done it.

Unchanged from v0.3.3, and now the whole remaining list:

- **Default disk saving is still +0.1%.** The −22.1% requires `--remap-path-prefix`.
- **GC still over-reports freed bytes** when artifacts are hardlinked into live targets; cache
  objects are still writable; there is still no content-addressed store.
- **No `sccache` comparison has been run.**

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 2 | 2026-08-18 | Oliver Luo | Record the warm-build A/B against v0.3.3 (RPT-2026-0007) — the last unverified PLAN-2026-0007 claim; −1.6%, not significant |
| 1 | 2026-08-17 | Oliver Luo | Initial release notes for v0.3.4 (PLAN-2026-0007 N2b and N2c) |
