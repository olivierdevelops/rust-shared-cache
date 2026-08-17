# rust-shared-cache

**Global compilation caching and content deduplication for Cargo.**

Cargo shares crate *sources* globally (`~/.cargo/registry`) but not compiled *outputs*. Every project
on your machine recompiles and re-stores the same dependency artifacts, so N projects sharing a
dependency set pay N times in both compile time and disk.

This project is building the missing layer. It is being developed in measured increments, and each
increment ships only what has been demonstrated.

---

## Status: v0.3.4 — the environment closure

**v0.2 makes builds faster; v0.3 makes the bytes exist once; v0.3.1–v0.3.4 make the key trustworthy.**
v0.1's observer is still present and still measures duplication.

| Measured on release | Result |
|---|---|
| Rebuild speedup after `cargo clean` | **5.68× / 6.31×** (two projects, n=5 median) |
| Overhead when nothing hits | **+3.5% / +4.1%** (threshold: ≤5%) |
| Cache hits recompiled and byte-compared | **1,466 verified, 0 divergences** (v0.3.4) |
| Total physical disk, 3 projects sharing a dependency — **only with `--remap-path-prefix` set** | **−22.1%** vs stock Cargo |
| Total physical disk, **default configuration** | **+0.1%** — effectively no saving |

```bash
export RUSTC_WRAPPER=/path/to/rust-cache-rustc
cargo build
```

The two disk rows are the honest pair. **By default there is no disk saving.** Cross-project
sharing — and with it the −22.1% — requires mapping every project root onto a common destination
with `--remap-path-prefix`, because rustc embeds the output directory into artifacts under debug
info. See INC-2026-0001
and RPT-2026-0005. Making that
the default is PROPOSAL-2026-0002 N5;
it has not shipped.

### What v0.3.4 changed — the environment closure

**A crate reading `env!("X")` is now keyed on the value it read.** Measured: the same source built
with `MY_SETTING=alpha` and `MY_SETTING=beta` produces different `.rmeta` bytes
(`6469ec7c…` vs `f0519b17…`) — and up to v0.3.3 produced the *same key*.

rustc already reports this. Its dep-info output carries `# env-dep:NAME=VALUE` lines, so the same
mechanism v0.3.2 built for source files extends to environment. The record names *which* variables
matter; their values are re-read on every build, exactly as source paths are re-digested.

Covered: `env!`, `option_env!` (including the unset case, which keys distinctly from empty), and
values injected by a build script via `cargo:rustc-env`. **Not** covered: a proc macro calling
`std::env::var` while expanding — see *Known correctness gap*.

**Correction.** v0.3.3's notes and an earlier version of this README warned that `CARGO_FEATURE_*`
could produce a wrong hit. That was wrong: Cargo passes feature selection as `--cfg 'feature="x"'`,
which has been keyed since v0.2. The real gap was narrower than advertised, and an overstated
warning trains readers to discount the accurate ones.

**Existing cache entries are invalidated** (key schema 3 → 4).

### What v0.3.3 changed — cost and lifecycle

No keying rule moves, so **existing cache entries stay valid** — the one increment here that costs
no cold build.

| Defect in v0.3.2 | v0.3.3 |
|---|---|
| The compiler identity was re-derived every invocation (a binary hash *and* a `rustc -vV` spawn), including on all-hit builds | Memoized on disk, bound to the binary's `(mtime, size)` |
| Parallel jobs deleted each other's filesystem-capability probe files | Probe paths uniquified per process |
| GC could delete an entry mid-restore | A restoring build registers a GC root; collection spares it |
| A killed build left an ownerless lock, making that key permanently unstorable | Locks record pid, host and timestamp, and are reclaimed when the owner is gone |

Measured on an all-hit rebuild, n=27 interleaved: **669 ms → 616 ms (−7.9%)**.

Two corrections worth recording. The audit that motivated this claimed the probe hashed
"~150–200 MB" of rustc; measured, the binary is **646 KB** and hashing costs 0.72 ms — the real cost
is the **16.8 ms process spawn**. And the first lock implementation introduced a race the existing
concurrency test caught; see [REL-0.3.3](docs/releases/rel-0.3.3-release-notes.md).

### What v0.3.2 changed — the source closure

**Editing a module no longer serves a stale artifact.** Cargo names only the crate root on the
command line, but a crate compiles every file its `mod` declarations reach. Up to v0.3.1 the key
covered the root alone, so editing `src/parser.rs` while `src/lib.rs` was untouched produced the
same key — and the cache served an artifact built from the *old* module. This was the most severe
of the eleven audited defects, and it is now demonstrated by a test that fails against v0.3.0.

The closure cannot be known before compiling, so it is read from rustc's own dependency-info
output, remembered per fast key, and re-validated on the next build:

```
fast key = compiler + arguments + externs + environment + crate root
              │
   recorded closure?
      ├── no  → compile, record what rustc read, key on that
      └── yes → digest every recorded file → full key → look up
```

A stale record can only cause a **false miss**, never a false hit: the files it lists still digest,
but the resulting key has no manifest, so the build recompiles and re-records. A closure that
cannot be established at all refuses to cache rather than falling back to the crate root.

**Cost:** each cached crate's sources are digested on every build. Measured on a two-project `clap`
corpus, cross-project hits stayed in the same 7–8 range as v0.3.1.

### What v0.3.1 changed

v0.3.1 closed the first four of eleven defects. It adds no feature — it makes the cache key cover
inputs it previously ignored:

| Defect | v0.3.0 behaviour | v0.3.1 |
|---|---|---|
| Argument ordering | The whole command line was sorted, so reversed `-C link-arg` occurrences shared a key despite linking a different binary | Each flag is classified `Set` / `Sequence` / `LastWins`; only `Set` sorts |
| `--extern` names | Only the path was kept, so two externs with swapped names collided | The crate name is part of the key |
| `-L` search paths | Dropped entirely and never digested | Native/framework/crate search paths are digested |
| `--sysroot` | Dropped entirely | Digested, so a swapped stdlib changes the key |
| Unclassifiable flags | Sorted on a guess | Refuse to cache |

**Existing cache entries are invalidated** (key schema 1 → 2 → 3). Entries keyed by the old rules
could collide two different compilations, so they are ignored rather than reused. You will see one
cold build.

The three ordering rules are held by tests that were **demonstrated failing against v0.3.0** before
being trusted — see `tests/invocation_ordering.rs`.

### Known correctness gap

**A proc macro that reads `std::env::var` while expanding is not keyed.** That read happens in the
macro's own process, so rustc never reports it and the wrapper cannot see it. Declare such variables
in `extra_env_keys`. This is the one input rustc reports nothing about, and it is stated rather than
papered over.

Everything rustc *does* report is keyed as of v0.3.4 — see below.

The remaining three storage defects — GC over-reporting freed bytes when artifacts are hardlinked,
cache objects not being read-only, and no content-addressed storage — are scheduled in
PLAN-2026-0006.

### The observer (v0.1, still available)

The observer measures duplication without changing any build.

The observer runs a real `cargo build`, hashes every artifact it produces, and reports how much of
that content is duplicated across the projects on your machine. That measurement is what decides
whether the caching layers are worth building — see
the E4 report.

The observer is **inert by design**: it never adds, removes, or rewrites a single file in `target/`,
and forwards Cargo's exit code unchanged. That invariant is pinned by a test
(`e2e_observe_changes_nothing`).

### What has been measured

| Measure | Result |
|---|---|
| Cross-project artifact duplication (3-project corpus) | **32.2%** (87.1 MiB of 270.7 MiB) |
| Within-project duplication | **0.0%** — the entire opportunity is *between* projects |
| Verified against an independent implementation | Yes — agreed to the decimal |

That 32.2% is measured on a three-project synthetic corpus, not yet on a large real-world one. It
clears the ≥ 20% gate for building the caching layers; it is **not** a general claim about your
machine.

## Install

```bash
cargo install --path .
```

## Use

```bash
# Observe a project: runs a real build, then reports duplication
cargo shared-cache observe
cargo shared-cache observe --path ../other-project
cargo shared-cache observe -- --release      # extra args go to cargo build

# Duplication across every project observed on this machine
cargo shared-cache stats

# Environment and store health
cargo shared-cache doctor
```

Example:

```
Artifact observation for my-app
  artifacts               112 files      228.8 MiB
  unique content          112 files      228.8 MiB
  duplication ratio                            0.0%
  potential saving                              0 B

By artifact kind:
  rlib        48 files      91.5 MiB total      91.5 MiB unique    0.0% dup
  rmeta       48 files      35.0 MiB total      35.0 MiB unique    0.0% dup

Machine-wide (3 observed project(s)):
  total artifact bytes       270.7 MiB
  unique content bytes       183.6 MiB
  potential saving            87.1 MiB  (32.2%)
```

Observations are stored in `~/.cache/rust-cache/observations.sqlite`. The store is an index, not
authority — deleting it loses history, never correctness.

## What is coming

Each milestone is gated on a measured result, not on green tests:

| Version | Milestone | Gate |
|---|---|---|
| v0.1 | Artifact observer | E4: duplication ≥ 20% — **passed at 32.2%** |
| v0.2 | Exact rustc invocation cache | Speedup 5.7–6.3×; 0 divergences — **passed** |
| v0.3 | Link materialization, GC, doctor | Union disk −22.1% (remapped) — **passed** |
| v0.3.1 | Semantic argument model, typed path inputs | Ordering tests fail on v0.3.0, pass here — **passed** |
| v0.3.2 | Source closure via dep-info | A non-root module edit must miss — **passed** |
| v0.3.3 | Hot-path memos, lock reclaim, GC roots | All-hit rebuild −7.9%; keys unchanged — **passed** |
| **v0.3.4** | **Environment closure** | **`env!` value change must miss — test fails on v0.3.3, passes here** |
| v0.3.4 | Content-addressed store, honest GC accounting | A planted corruption must be detected |
| v0.3.5 | Automatic path remapping | No path leak; default union disk ≤ −15% |
| v0.4.0 | Head-to-head against `sccache` | Published either way |

Full design: PROPOSAL-2026-0001
and PROPOSAL-2026-0002.

## Documentation

- [Manual](docs/manuals/man-2026-0001-user-manual.md) — commands and configuration
- Architecture — layers and the VHCO structure
- File layout — on-disk formats
- PROPOSAL-2026-0001 — the original design and its 14 experiments
- PROPOSAL-2026-0002 — the eleven audited defects and how they close
- PLAN-2026-0006 — the implementation plan for v0.4.0
- RPT-2026-0005 — honest product assessment against `sccache` and Cargo
- [Release notes](docs/releases/rel-0.3.0-release-notes.md) · [Demo](docs/demos/demo-2026-0003-materialization-and-gc.md)

## Development

```bash
cargo test                  # 152 tests
cargo clippy --all-targets -- -D warnings
vhco validate .             # architecture gate
vhco sync .                 # code matches the design contract
```

This is a VHCO project: the design lives in `vhco-contract.json` and is approved before
code is written. `src/` holds the five VHCO folders — `domain/`, `features/`, `io/`, `infra/`,
`orchestrator/`.

## License

MIT OR Apache-2.0
