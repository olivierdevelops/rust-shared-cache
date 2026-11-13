---
document_id: DEMO-2026-0004
title: Demo — link ingest, integrity refusal, honest doctor and gc (v0.3.5)
document_type: demo
status: draft
created_date: 2026-11-13
last_updated: 2026-11-13
document_revision: 3
authors:
  - Oliver Luo
owner: Oliver Luo
reviewers:
  - Oliver Luo
systems:
  - rust-shared-cache
components:
  - cache
  - gc
  - doctor
affected_versions:
  from: "0.3.5"
  to: "0.3.5"
verified_against_version: "0.3.7 (working tree, uncommitted)"
verification_record: Walkthroughs 1–3 were captured, and re-captured after the probe fix, from the release build on 2026-11-13, offline, ext4; walkthroughs 4 and 5 are from the same build.
reason: Show the user-visible effect of PROP-2026-0004 Phase 1 with real output, so the manual's claims are checkable.
strategic_alignment:
  status: aligned
  mappings:
    - goal_document: GOALS-2026-0001
      goal_revision: 1
      goal_id: GOAL-001
      roadmap_document: ROADMAP-2026-0001
      roadmap_revision: 1
      roadmap_item_id: RM-001
      relationship: documents
      contribution: Demonstrates one inode shared by cache and projects, and the integrity refusal.
      local_ids: [UC-01, UC-02, UC-06, UC-07]
use_case_alignment:
  status: aligned
  mappings:
    - document_id: USECASE-2026-0001
      document_revision: 1
      scenario_ids: [SC-01, SC-05]
      relationship: demonstrates
      local_ids: [UC-01, UC-02]
      contribution: Shared inode on a hit; rejection of a modified entry.
    - document_id: USECASE-2026-0002
      document_revision: 1
      scenario_ids: [SC-02]
      relationship: demonstrates
      local_ids: [UC-06]
      contribution: Dry-run gc output.
    - document_id: USECASE-2026-0003
      document_revision: 1
      scenario_ids: [SC-01]
      relationship: demonstrates
      local_ids: [UC-07]
      contribution: Doctor output.
related_documents:
  - PROP-2026-0004
  - TEST-2026-0001
  - MAN-2026-0001
confidentiality: public
review_cycle: on-release
next_review_date: 2026-12-13
---

# Demo — link ingest and integrity (v0.3.5)

> **Status:** Draft · **Verified against:** 0.3.5 working tree · **Owner:** Oliver Luo

## Purpose

See one set of bytes shared by the cache and two projects, a damaged entry refused without failing the
build, and `doctor` / `gc` reporting what is true.

## Verified Against Version

0.3.5 (uncommitted working tree), 2026-11-13.

## Prerequisites

`cargo build --release`; a Linux filesystem where the cache and projects share a device;
`export CARGO_NET_OFFLINE=true` if the network is unavailable (the `regex` crate must be in Cargo's
registry cache).

## Setup

```bash
D=$(mktemp -d); export XDG_CACHE_HOME=$D/cache RUSTC_WRAPPER=$PWD/target/release/rust-cache-rustc
for p in a b; do mkdir -p $D/$p/src
  printf '[package]\nname="app-%s"\nversion="0.1.0"\nedition="2021"\n\n[dependencies]\nregex = "=1.13.0"\n' $p > $D/$p/Cargo.toml
  echo 'fn main(){}' > $D/$p/src/main.rs; done
```

(Since v0.3.7 no `RUSTFLAGS` is needed; walkthroughs 1 and 2 below were captured at v0.3.5 with a hand-written remap and behave the same without it — see walkthrough 5.)

## Proposal Implementation Coverage

| Scenario | Coverage |
|---|---|
| USECASE-2026-0001 SC-01 (hit shares an inode) | walkthrough 1 |
| USECASE-2026-0001 SC-05 (integrity mismatch) | walkthrough 2 |
| USECASE-2026-0002 SC-02 (gc dry run) | walkthrough 3 |
| USECASE-2026-0003 SC-01 (doctor) | walkthrough 3 |
| USECASE-2026-0001 SC-06 (threshold override) | walkthrough 4 |
| USECASE-2026-0001 SC-01 (no RUSTFLAGS), SC-07 (opt-out) | walkthrough 5 |
| USECASE-2026-0003 SC-01 (auto-remap and debugger lines) | walkthrough 5 |
| SC-02, SC-03, SC-04, SC-08 | **not demonstrated here** — covered by tests (TEST-2026-0003) |

## Feature Walkthroughs

### 1. Two projects share one inode

#### Exact Actions
```bash
(cd $D/a && RUSTFLAGS="--remap-path-prefix=$D/a=/build" RUST_CACHE_VERBOSE=1 cargo build)
(cd $D/b && RUSTFLAGS="--remap-path-prefix=$D/b=/build" RUST_CACHE_VERBOSE=1 cargo build)
stat -c '%h %n' $D/b/target/debug/deps/libregex_automata-*.rlib
```

#### Actual Observed Output
```text
app-a:  miss regex_syntax / miss regex_automata / miss regex      (and one uncacheable (incremental))
app-b:  hit  regex_syntax / hit  regex_automata / hit  regex
3 b/target/debug/deps/libregex_automata-728692e368898619.rlib
```

#### Result
Link count 3: the cache entry, app-a's file and app-b's file are one inode. After the probe fix every cached file in this run had 3 links (10 of 10); before it, some stores intermittently copied (INC-2026-0003).

### 2. A modified entry is refused

#### Exact Actions
```bash
F=$(ls $D/cache/rust-cache/invocations/*/*/files/libregex_automata-*.rlib | head -1)
printf 'TAMPERED' | dd of=$F conv=notrunc          # rewrite the cached file IN PLACE
rm -rf $D/b/target; (cd $D/b && RUSTFLAGS="--remap-path-prefix=$D/b=/build" cargo build); echo "exit: $?"
```

#### Actual Observed Output
```text
rust-cache-rustc: rejected regex_automata (integrity-mismatch: libregex_automata-728692e368898619.rlib)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.20s
exit: 0
```

#### Failure and Recovery in Action
The entry was discarded, the crate recompiled and a fresh entry stored; the build succeeded.

### 3. Honest `doctor` and `gc`

#### Actual Observed Output
```text
$ cargo shared-cache doctor
filesystem          same-device=true hardlink=true reflink=false
materialization     hardlink
entries             5 (54.5 MiB apparent, 20.0 KiB only in the cache)

warning: hard-linked artifacts share an inode with the cache: a tool that rewrites one in place changes the cached copy too. Restore checks every file's digest and refuses a changed entry, so the change is detected, never served. Set RUST_CACHE_MATERIALIZE=copy if your pipeline rewrites artifacts

$ cargo shared-cache gc --max-size 1GB --dry-run
garbage collection: scanned 5 entries, would remove 0 (0 B apparent, 0 B freed on disk) — dry run, nothing was deleted
```

#### Result
54.5 MiB of cache files, but only 20 KiB held solely by the cache — the rest is the projects' own
files. That is the saving, and why `gc` has nothing it could free.

### 4. The store threshold and its override

#### Exact Actions
```bash
cargo build                                        # default
RUST_CACHE_MIN_COMPILE_MS=250 cargo build           # pre-v0.3.6 behaviour
RUST_CACHE_MIN_COMPILE_MS=abc cargo build           # unusable value
RUST_CACHE_MIN_COMPILE_MS=abc cargo shared-cache doctor
```
(each with `RUST_CACHE_VERBOSE=1` and the cache fresh; `cfg-if`, a trivially fast crate, as the dependency)

#### Actual Observed Output
```text
default:   rust-cache-rustc: miss cfg_if
250:       rust-cache-rustc: miss cfg_if
           rust-cache-rustc: uncacheable (below-threshold)
abc:       rust-cache-rustc: ignoring RUST_CACHE_MIN_COMPILE_MS="abc": expected a whole number of milliseconds from 0 to 600000
           rust-cache-rustc: miss cfg_if
doctor:    store policy        min-compile-ms=0 (default)
           warning: ignoring RUST_CACHE_MIN_COMPILE_MS="abc": expected a whole number of milliseconds from 0 to 600000
```

#### Result
A fast crate is stored by default; `250` refuses it; a bad value is reported and ignored, the build proceeds, and `doctor` shows the default that was used.

### 5. Sharing with no configuration (v0.3.7)

#### Exact Actions
Two copies of one project in directories of different depth, `RUSTFLAGS` unset:
```bash
(cd $A && RUST_CACHE_VERBOSE=1 cargo build)      # $A = .../a/nested/app
(cd $B && RUST_CACHE_VERBOSE=1 cargo build)      # $B = .../some-quite-different-longer-directory-name/deeper/app
stat -c '%h %n' $B/target/debug/deps/libregex_automata-*.rlib
(cd $B && cargo shared-cache doctor)
RUST_CACHE_NO_AUTO_REMAP=1 cargo shared-cache doctor
```

#### Actual Observed Output
```text
$ echo "$RUSTFLAGS"
[]
project A:  miss regex_syntax / miss regex_automata / miss regex
project B:  hit  regex_syntax / hit  regex_automata / hit  regex
3 <B>/target/debug/deps/libregex_automata-5ca6e512664788f9.rlib
auto-remap          on — <B>/target => /__rust_cache_target__ (dependency crates only)
debugger            gdb: set substitute-path /__rust_cache_target__ <B>/target
                    lldb: settings set target.source-map /__rust_cache_target__ <B>/target
auto-remap          off (RUST_CACHE_NO_AUTO_REMAP is set)
```
With `RUST_CACHE_NO_AUTO_REMAP=1` on a fresh cache and the same two projects, project B reported
`miss` for all three crates.

#### Result
No `RUSTFLAGS`, two different directories, and the second project hits what the first stored (link
count 3). The opt-out restores per-project keys. (`<B>` replaces the temporary directory path.)

## Release Updates

REL-0.3.5.

## Cleanup

`rm -rf $D`

## Verification Record

Captured 2026-11-13 from the working tree. The long `doctor` lines for observation store, cargo path
and the second warning were omitted.

## Known Caveats

The demo uses a fresh cache. It does not exercise the cold-cache `schema 5` invalidation.

## Related Documents

PROP-2026-0004 ·
TEST-2026-0001

## Change History

| Revision | Date | Author | Change |
|---|---|---|---|
| 3 | 2026-11-13 | Oliver Luo | Added walkthrough 5 (zero-configuration sharing, v0.3.7) |
| 2 | 2026-11-13 | Oliver Luo | Re-captured on the fixed binary; added the threshold walkthrough |
| 1 | 2026-11-13 | Oliver Luo | Initial, v0.3.5 |
