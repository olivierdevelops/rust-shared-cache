---
document_id: REL-0.3.2
title: Release Notes — rust-shared-cache v0.3.2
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
  - closure
affected_versions:
  from: "0.3.1"
  to: "0.3.2"
applicable_environments:
  - development
audience:
  - users
  - reviewer
scope: The source closure (PLAN-2026-0006 N2) — a two-phase build key that covers every file a compilation reads, not just the crate root. No new user-facing capability.
reason: Up to v0.3.1 the key digested only the crate root, so editing a file reached through a `mod` declaration left the key unchanged and the cache served an artifact built from the old module. This is the most severe of the eleven defects a code audit found in v0.3.0.
related_documents:
  - PROPOSAL-2026-0002
  - PLAN-2026-0006
  - REL-0.3.1
  - RPT-2026-0005
supersedes: null
superseded_by: null
tags:
  - release
  - cache-key
  - correctness
  - source-closure
confidentiality: public
review_cycle: on-release
next_review_date: 2026-09-17
---

# Release Notes — v0.3.2

> **Date:** 2026-08-17
> **Previous:** [REL-0.3.1](rel-0.3.1-release-notes.md)
> **Plan:** PLAN-2026-0006 increment N2
> **Owner:** Oliver Luo

## Release Identity

| Field | Value |
|---|---|
| Version | 0.3.2 |
| Git tag | `v0.3.2` |
| Commit | `c6c5104cf0bb497b6533ecba9337e9997d330640` |
| Toolchain | rustc 1.96.0 (pinned) |
| Key schema | 3 (was 2) |

## TL;DR

**The cache no longer serves an artifact built from an old module.** This closes the most severe of
the eleven audited defects, and the one PROPOSAL-2026-0001 §65.1 names as the top technical risk.

Cargo names only the crate root on the rustc command line. A crate compiles every file its `mod`
declarations reach, and up to v0.3.1 none of those files entered the key. Editing `src/parser.rs`
while leaving `src/lib.rs` untouched therefore produced the *same key* for a *different
compilation*.

## The defect, demonstrated rather than argued

The plant was run against the preserved v0.3.0 tree, with the crate root byte-identical in both
builds and only the module differing:

```
assertion `left != right` failed: editing src/helper.rs must change the key;
if it does not, the cache serves an artifact built from the OLD module
```

That is a confirmed false-hit generator, not a theoretical risk. It stayed latent because the
default policy caches dependencies only and registry sources are immutable — it becomes live the
moment `cache_project_crates` is enabled or a git/patched dependency is used.

## How it is fixed — the two-phase key

The closure cannot be known before compiling, which is the whole difficulty. rustc already resolves
every `mod` declaration and reports the files it read through `--emit=dep-info`, so the wrapper
reads *its* answer rather than reimplementing module resolution — a reimplementation would drift
from the compiler at every edition change.

```
fast key = compiler + arguments + externs + lib paths + sysroot + environment + crate root
              │
   closures/<fast key>.json ?
      ├── ABSENT  → compile, record what rustc read, key on that, store
      └── PRESENT → digest every recorded file
                    full key = BLAKE3(fast key, closure digests)
                    └── look up the manifest
```

Four properties make this sound, each with its own test:

1. **A stale record can only cause a false MISS.** Adding a `mod` changes what rustc reports, so the
   stored list is stale — but the files it *does* list still digest, producing a full key with no
   manifest. The build recompiles and re-records. It can never produce a false hit.
2. **A closure naming a vanished file forces a recompile**, rather than digesting the survivors. A
   partial digest is precisely how a cache serves code it never compiled.
3. **The recorded order is part of the key**, so a re-recorded closure re-keys rather than colliding
   with an entry stored under the old shape.
4. **No closure means no store.** An entry keyed on the crate root alone would be unaddressable by
   any future build that *does* know its closure, so the wrapper declines to store and reports
   `closure-unavailable`.

### Cross-project sharing is preserved

Closure paths point into the shared `~/.cargo/registry`, so they are identical across projects.
Verified: a second project still reuses the first's entries.

## Verification

| Test | v0.3.0 | v0.3.2 |
|---|---|---|
| `module_edit_changes_the_key` | **FAIL** | pass |
| `unchanged_closure_keys_identically` | — | pass (the fix must not cost every hit) |
| `closure_order_is_the_recorded_order` | — | pass |
| `absent_closure_compiles_and_records` | — | pass |
| `recorded_closure_is_digested` | — | pass |
| `vanished_closure_member_forces_recompile` | — | pass |
| `reads_the_bare_dependency_lines` | — | pass (dep-info parser, against real rustc output) |
| `handles_escaped_spaces` | — | pass |

End-to-end: a cold build recorded 9 closures and stored 9 manifests; after `cargo clean`, all 9
hit — the recorded closures completed their keys before compiling.

Gates: **126 tests green**, clippy clean, `vhco validate .` green, `vhco sync .` **0**,
`vhco scan .` green, `cargo fmt` clean.

## Measured against the preserved v0.3.0 baseline

Same machine, same session, two-project `clap` corpus, n=6, medians.

| Measure | v0.3.0 | v0.3.2 | Reading |
|---|---:|---:|---|
| Warm cross-project build | 1608 ms | 1706 ms | **+6%** — the closure digest is not free |
| Hits | 8 | 7 | Within run-to-run variance (measured 6–8 across repeats) |
| Duplicate artifacts | 0 | 0 | No key splitting |

**This release costs time and buys correctness.** Every cached crate's sources are now digested on
each build, and the +6% is that cost. It is the expected direction: PROPOSAL-2026-0002 forecast the
hit rate would fall for exactly this reason, and unlike v0.3.1 — where it did not — here it did.

The cost is addressable and scheduled: N3's digest memo (R34) hashes each file once per build
rather than once per dependent crate, and N3's compiler memo removes a much larger per-invocation
cost (a full rustc-binary hash plus a process spawn, on every invocation including hits).

## Upgrade notes

- **One cold build.** Key schema 2 → 3 invalidates existing entries. A v2 entry could be served for
  a compilation whose modules had since changed, so they are ignored rather than reused. Run
  `cargo shared-cache gc` to reclaim them.
- **New refusal reason** in verbose output: `closure-unavailable`. It is a passthrough — the build
  still succeeds, the result is simply not cached.
- Closure records live under `<cache>/closures/`. Deleting them costs a recompile, never
  correctness.
- No configuration or command-line changes.

## Known gaps, unchanged by this release

- **The environment closure is still incomplete.** A crate calling `env!("X")` at compile time reads
  state the wrapper cannot enumerate. `CARGO_FEATURE_*`/`CARGO_CFG_*` coverage is N2's remaining
  half and has not shipped.
- **Default disk saving is still +0.1%.** The −22.1% requires `--remap-path-prefix`. Closes in v0.3.5.
- **GC still over-reports freed bytes** when artifacts are hardlinked into live targets; restore
  still takes no lock against GC; a killed build still leaks its lock; cache objects are still not
  read-only. Close in v0.3.3 / v0.3.4.
- **No `sccache` comparison has been run.** Scheduled last, deliberately.

Full list: PROPOSAL-2026-0002.

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 1 | 2026-08-17 | Oliver Luo | Initial release notes for v0.3.2 (PLAN-2026-0006 N2) |
