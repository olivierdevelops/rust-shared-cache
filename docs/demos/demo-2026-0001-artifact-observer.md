# Demo — v0.1.0 artifact observer

A five-minute walkthrough of what this release does, reproducing the E4 measurement.

## 1. Install

```bash
cargo install --path .
```

## 2. Observe one project

```bash
cd ~/dev/my-app
cargo shared-cache observe
```

```
   Compiling my-app v0.1.0
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.74s

Artifact observation for my-app
  artifacts               112 files      228.8 MiB
  unique content          112 files      228.8 MiB
  duplication ratio                            0.0%
  potential saving                              0 B

By artifact kind:
  rlib        48 files      91.5 MiB total      91.5 MiB unique    0.0% dup
  rmeta       48 files      35.0 MiB total      35.0 MiB unique    0.0% dup
  dylib        3 files      25.7 MiB total      25.7 MiB unique    0.0% dup
  binary      13 files      76.7 MiB total      76.7 MiB unique    0.0% dup
```

**0.0% is the expected answer here**, and it is worth understanding why: Cargo does not store the
same content twice inside a single `target/`. Nothing is wrong — the duplication this project targets
is *between* projects.

## 3. Observe several projects sharing dependencies

Three projects that each depend on some of `clap`, `serde`, `anyhow`, `serde_json`, `thiserror`:

```bash
cargo shared-cache observe --path ~/dev/p1
cargo shared-cache observe --path ~/dev/p2
cargo shared-cache observe --path ~/dev/p3
```

Each build compiles `serde` from scratch — the waste this project exists to remove.

## 4. See the cross-project figure

```bash
cargo shared-cache stats
```

```
Machine-wide (3 observed project(s)):
  total artifact bytes       270.7 MiB
  unique content bytes       183.6 MiB
  potential saving            87.1 MiB  (32.2%)
```

**32.2% of compiled artifact bytes on this machine are redundant copies.** That is the number
experiment E4 gates Milestones 3 and 4 on, and it passes the ≥ 20% bar.

## 5. Confirm the observer changed nothing

The central claim of this release:

```bash
find target -type f -printf '%p %s\n' | sort > /tmp/before
cargo shared-cache observe
find target -type f -printf '%p %s\n' | sort > /tmp/after
diff /tmp/before /tmp/after && echo "target/ is untouched"
```

```
target/ is untouched
```

This is enforced by `e2e_observe_changes_nothing`, which does exactly this comparison including
modification times.

## 6. Check the store

```bash
cargo shared-cache doctor
```

```
observation store   /home/you/.cache/rust-cache/observations.sqlite
store               ok (3 project(s) observed)
cargo               cargo (from PATH)
mode                observe-only — this version never modifies a build
```

Deleting that file loses history but never correctness — it is an index, not authority:

```bash
rm ~/.cache/rust-cache/observations.sqlite
cargo shared-cache doctor     # recreates it, reports 0 projects
```

## What this release does not do

It does not cache, and it does not make any build faster. v0.2 adds the `RUSTC_WRAPPER` that turns
this measured opportunity into actual reuse.
