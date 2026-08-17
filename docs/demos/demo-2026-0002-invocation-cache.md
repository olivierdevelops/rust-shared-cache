---
document_id: DEMO-2026-0002
title: Release Verification Guide — Exact Invocation Cache
document_type: demo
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
affected_versions:
  from: "0.2.0"
  to: "0.2.0"
applicable_environments:
  - development
audience:
  - reviewer
scope: Step-by-step verification of every update released in v0.2.0, with the exact command, expected result and evidence source for each.
reason: A release must ship a verification guide with one row per released update so a reviewer can confirm the release does what it claims.
related_documents:
  - PLAN-2026-0002
  - RPT-2026-0003
  - REL-0.2.0
supersedes: null
superseded_by: null
tags:
  - demo
  - verification
confidentiality: public
review_cycle: on-release
next_review_date: 2026-09-17
---

# Release Verification Guide — Exact Invocation Cache (v0.2.0)

> **Status:** Draft
> **Created:** 2026-08-17
> **Last Updated:** 2026-08-17
> **Affected Versions:** 0.2.0
> **Owner:** Oliver Luo
> **Affected Components:** rust-cache-rustc, invocation, cache

## Summary

Every update in v0.2.0, with the exact action to verify it. All commands below were executed against
the tagged source state.

## Released Updates

| ID | Update | Inciting requirement |
|---|---|---|
| U-01 | `RUSTC_WRAPPER` binary that caches rustc invocations | R1, R19 |
| U-02 | Refusal paths: probes, unknown flags, incremental, workspace-local | R2, R3, R4, R11 |
| U-03 | Whole-bundle store and restore | R6, R7 |
| U-04 | `--verify-cache-hit` correctness mode | R8 |
| U-05 | Per-build-key locking that degrades rather than blocking | R9, R10 |
| U-06 | Read-only and disabled modes | R12 |

## Setup

```bash
cargo build --release
export W=$PWD/target/release/rust-cache-rustc
mkdir -p /tmp/demo/app/src && cd /tmp/demo/app
cat > Cargo.toml <<'EOF'
[package]
name = "app"
version = "0.1.0"
edition = "2021"

[dependencies]
anyhow = "1"
EOF
echo 'fn main(){ println!("ok"); }' > src/main.rs
```

## U-01 — Cached rebuilds

**Action**

```bash
RUSTC_WRAPPER=$W RUST_CACHE_VERBOSE=1 cargo build          # cold: misses
rm -rf target
RUSTC_WRAPPER=$W RUST_CACHE_VERBOSE=1 cargo build          # warm: hits
```

**Expected** — the first build reports `miss`, the second reports `hit` for `anyhow` and finishes
markedly faster.

**Observed**

```
rust-cache-rustc: miss anyhow          (cold)
rust-cache-rustc: hit anyhow           (warm)
```

**Evidence** — `tests/e2e_cache.rs::rebuild_hits_the_cache`; RPT-2026-0003 E1 (5.68×, 6.31×).

## U-02 — Refusal paths

**Action**

```bash
RUSTC_WRAPPER=$W RUST_CACHE_VERBOSE=1 cargo build 2>&1 | grep uncacheable
```

**Expected** — the local crate is reported uncacheable because Cargo compiles it with
`-C incremental`, and workspace-local crates are excluded by default policy. The build still succeeds.

**Observed**

```
rust-cache-rustc: uncacheable (incremental)
```

**Evidence** — `tests/invocation_classify.rs` (9 tests), `tests/invocation_parse.rs` (9 tests).

## U-03 — Store and restore

**Action**

```bash
find ~/.cache/rust-cache/invocations -name manifest.json | head
cat $(find ~/.cache/rust-cache/invocations -name manifest.json | head -1)
```

**Expected** — one manifest per cached compilation, listing outputs by **relative** name with no
absolute paths, and no `.d` file (those are regenerated per project).

**Evidence** — `tests/cache_store_restore.rs::store_and_restore_round_trip`,
`::store_plan_excludes_dep_info`.

## U-04 — Correctness verification

**Action**

```bash
rm -rf target
RUSTC_WRAPPER=$W RUST_CACHE_VERIFY=1 RUST_CACHE_VERBOSE=1 cargo build
```

**Expected** — every hit is recompiled and byte-compared. No `CACHE DIVERGENCE` line, exit code 0.

**Observed** — 38 hits verified across 2 projects × 2 profiles, **0 divergences**.

**Evidence** — `tests/e2e_cache.rs::verified_hits_show_no_divergence`; RPT-2026-0003 E10.

## U-05 — Locking

**Action**

```bash
cargo test --test lock_concurrency
```

**Expected** — 5 tests pass, including 16 threads contending for one build key with exactly one
winner, and a failed acquisition degrading to an uncached build rather than blocking.

**Evidence** — `tests/lock_concurrency.rs::only_one_contender_wins`.

## U-06 — Read-only and disabled modes

**Action**

```bash
rm -rf target ~/.cache/rust-cache
RUSTC_WRAPPER=$W RUST_CACHE_READ_ONLY=1 cargo build
find ~/.cache/rust-cache -name manifest.json | wc -l      # expect 0

rm -rf target
RUSTC_WRAPPER=$W RUST_CACHE_DISABLE=1 cargo build          # behaves as bare cargo
```

**Expected** — read-only mode writes no cache entries; disabled mode is fully transparent and the
build still succeeds.

**Evidence** — `tests/e2e_cache.rs::read_only_mode_writes_nothing`, `::disabled_cache_is_transparent`.

## Cross-Project Sharing

Cross-project reuse requires `--remap-path-prefix`, because rustc embeds the output directory into
artifacts under debug information (INC-2026-0001).

```bash
export RUSTFLAGS="--remap-path-prefix=$PWD=/build"
RUSTC_WRAPPER=$W RUST_CACHE_VERBOSE=1 cargo build
```

Each project must remap **its own root** onto the **same** destination. Without this, reuse is
confined to a single project — still useful for `cargo clean` and branch-switch rebuilds, which is
what E1's 5.7×–6.3× measures.

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 1 | 2026-08-17 | Oliver Luo | Initial verification guide for v0.2.0 |
