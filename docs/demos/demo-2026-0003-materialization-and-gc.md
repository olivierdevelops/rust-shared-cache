---
document_id: DEMO-2026-0003
title: Release Verification Guide — Materialization, GC and Diagnostics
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
  - materialize
  - gc
  - doctor
affected_versions:
  from: "0.3.0"
  to: "0.3.0"
applicable_environments:
  - development
audience:
  - reviewer
scope: Step-by-step verification of every update released in v0.3.0, with the exact command, expected result and evidence source for each.
reason: A release must ship a verification guide with one row per released update so a reviewer can confirm the release does what it claims.
related_documents:
  - PLAN-2026-0004
  - RPT-2026-0004
  - REL-0.3.0
supersedes: null
superseded_by: null
tags:
  - demo
  - verification
confidentiality: public
review_cycle: on-release
next_review_date: 2026-09-17
---

# Release Verification Guide — Materialization, GC and Diagnostics (v0.3.0)

> **Status:** Draft
> **Created:** 2026-08-17
> **Last Updated:** 2026-08-17
> **Affected Versions:** 0.3.0
> **Owner:** Oliver Luo
> **Affected Components:** materialize, gc, doctor

## Released Updates

| ID | Update | Inciting requirement |
|---|---|---|
| U-07 | Hard-link / reflink / copy materialization with probed selection | R1–R4 |
| U-08 | Measurable reduction in total physical disk | R6 |
| U-09 | Trace-based garbage collection with size and age limits | R7–R10 |
| U-10 | `doctor` reporting filesystem capabilities and the read-only caveat | R13 |
| U-11 | Cross-project entry sharing under path remapping | R6, D4 fix |

## Setup

```bash
cargo build
export W=$PWD/target/debug/rust-cache-rustc
export C=$PWD/target/debug/cargo-shared-cache
export XDG_CACHE_HOME=/tmp/v3demo/cache
rm -rf /tmp/v3demo && mkdir -p /tmp/v3demo
for n in a b c; do
  mkdir -p /tmp/v3demo/$n/src
  printf '[package]\nname="%s"\nversion="0.1.0"\nedition="2021"\n\n[dependencies]\nclap={version="4",features=["derive"]}\n' $n > /tmp/v3demo/$n/Cargo.toml
  echo 'fn main(){}' > /tmp/v3demo/$n/src/main.rs
done
```

## U-07 / U-11 — Materialization and cross-project sharing

**Action**

```bash
for n in a b c; do
  ( cd /tmp/v3demo/$n \
    && RUSTFLAGS="--remap-path-prefix=/tmp/v3demo/$n=/build" \
       RUSTC_WRAPPER=$W RUST_CACHE_VERBOSE=1 cargo build 2>&1 | grep -c ': hit' )
done
find $XDG_CACHE_HOME -name manifest.json | wc -l
```

**Expected** — project `a` reports 0 hits (it populates the cache); `b` and `c` report hits. The
entry count stays at one set, **not one set per project**.

**Observed** — `a` 0 hits, `b` 3 hits, `c` 3 hits; 3 entries total.

**Evidence** — `tests/e2e_cache.rs::remapped_projects_share_one_cache_entry`.

Each project must remap **its own root** onto the **same** destination string; see INC-2026-0001.

## U-07 — The artifact really is a hard link

**Action**

```bash
RL=$(ls /tmp/v3demo/b/target/debug/deps/libclap_builder*.rlib | head -1)
CO=$(find $XDG_CACHE_HOME -name "libclap_builder*.rlib" | head -1)
stat -c '%i links=%h' "$RL" "$CO"
```

**Expected** — identical inode numbers and a link count above 1: the artifact in `target/` and the
cache object are the same bytes on disk.

**Observed** — `30814106 links=2` for both.

**Evidence** — `tests/materialize_strategy.rs::real_hardlink_shares_the_inode`.

## U-08 — Disk actually drops

**Action**

```bash
du -sc /tmp/v3demo/{a,b,c}/target $XDG_CACHE_HOME | tail -1     # cached
# compare against the same three projects built with stock cargo
```

**Expected** — the cached union, *including the global cache*, is smaller than three stock
`target/` directories.

**Observed** — stock 178.7 MiB → cached 139.1 MiB, **−22.1%**.

**Evidence** — RPT-2026-0004 E6.

## U-09 — Garbage collection

**Action**

```bash
$C gc --dry-run --max-size 1                 # reports, deletes nothing
find $XDG_CACHE_HOME -name manifest.json | wc -l
$C gc --max-size 1 --older-than-days 0       # actually evicts
find $XDG_CACHE_HOME -name manifest.json | wc -l
```

**Expected** — the dry run prints what it *would* remove and the entry count is unchanged; the real
run brings the cache under the cap.

**Evidence** — `tests/e2e_cache.rs::gc_dry_run_deletes_nothing`, `::gc_evicts_to_meet_the_cap`.

## U-10 — Doctor

**Action**

```bash
$C doctor
```

**Expected**

```
cache directory     /tmp/v3demo/cache/rust-cache
filesystem          same-device=true hardlink=true reflink=false
materialization     hardlink
entries             3 (39.6 MiB)

warning: hard-linked artifacts share an inode with a read-only cache object: a tool that
         rewrites an artifact in place will get a permission error rather than corrupting
         the shared copy. Use --materialize copy if your pipeline rewrites artifacts
```

**Evidence** — `tests/e2e_cache.rs::doctor_reports_the_environment`; 3 unit tests.

## Correctness under materialization

```bash
rm -rf /tmp/v3demo/b/target
( cd /tmp/v3demo/b && RUSTFLAGS="--remap-path-prefix=/tmp/v3demo/b=/build" \
  RUSTC_WRAPPER=$W RUST_CACHE_VERIFY=1 cargo build )
```

**Expected** — no `CACHE DIVERGENCE`, exit 0. **Observed** — 3 hits, 0 divergences.

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 1 | 2026-08-17 | Oliver Luo | Initial verification guide for v0.3.0 |
