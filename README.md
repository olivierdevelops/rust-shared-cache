# rust-shared-cache

**Global compilation caching and content deduplication for Cargo.**

Cargo shares crate *sources* globally (`~/.cargo/registry`) but not compiled *outputs*. Every project
on your machine recompiles and re-stores the same dependency artifacts, so N projects sharing a
dependency set pay N times in both compile time and disk.

This project is building the missing layer. It is being developed in measured increments, and each
increment ships only what has been demonstrated.

---

## Status: v0.3.11 — sharing is the default, correct across projects, explains itself, and keeps no secrets

**v0.2 makes builds faster; v0.3 makes the bytes exist once; v0.3.1–v0.3.4 make the key trustworthy; v0.3.5–v0.3.7 stop the cache costing disk, share more, and need no configuration; v0.3.8 closes three wrong-reuse bugs found afterwards; v0.3.9 closes a fourth that needed two projects (INC-2026-0005) and shares `OUT_DIR`-reading crates; v0.3.10 says why a crate is stored twice (`why`, `align`); v0.3.11 stops keeping plaintext `env!` values in the cache.** Upgrading from v0.3.10 or earlier: run `cargo shared-cache gc` once. The latest tag is `v0.3.9`; upgrading from v0.3.8 needs nothing, from v0.3.7 or earlier one `cargo clean` per project (see below).
v0.1's observer is still present and still measures duplication.

| Measured on release | Result | Measured at |
|---|---|---|
| Rebuild speedup after `cargo clean` | **6.83× / 6.75×** (two projects, n=5 median) | v0.3.4 |
| Overhead when nothing hits | **+3.5% / +4.1%** (threshold: ≤5%) | v0.2.0 |
| Cache hits recompiled and byte-compared | **1,466 verified, 0 divergences** | v0.3.4 |
| Warm build vs v0.3.3 | **−1.6%, not significant** (n=30 interleaved) | v0.3.4 |
| **Project dir size, 3rd project onward** (remapped) | **28 MB vs 89 MB — −69%** | v0.3.4 |
| **Marginal disk per additional project** (remapped) | **24 MB vs 91 MB — −74%** | v0.3.4 |
| Union disk, 3 projects + cache — **only with `--remap-path-prefix` set** | −2.7% (−22.1% at v0.3.0, different corpus) | v0.3.4 |
| Union disk, **default configuration** (no remap) | **+84.2%** — nothing is shared | v0.3.4 |
| Rebuild speedup after `cargo clean` | **7.97× / 8.51×** (n=8 median; stock builds were faster in that session, so the ratio is not a same-session improvement over 6.83× / 6.75×) | v0.3.7 |
| Miss overhead (cold build, empty cache) | **+1.5%** (threshold ≤5%) | v0.3.6 |
| Cache hits recompiled and byte-compared | **2,064 verified, 0 divergences** (344 hits × 6 passes — re-verification of the same entries, not 2,064 distinct ones) | v0.3.7 |
| Union disk, 16 generated corpora (N=4,8; overlap 0–100%), **default configuration, no `RUSTFLAGS`** | **+1.2% to +1.4% at 0% overlap, −46% to −76% at 25–100% overlap** — identical to a hand-written remap in every cell (v0.3.4 default: +22% to +78%) | v0.3.7 |
| Dependency artifacts byte-identical across two project locations | **56 of 56** (50 of 56 without the remap) | v0.3.7 |
| Union disk, same 8 cells re-run on the correctness build, default configuration | **+1.2% / +1.3% at 0% overlap, −46% to −76% at 25–100%**; the two 50% cells read −52.6% / −63.1% for v0.3.7 and v0.3.8 alike (RPT-2026-0013 had −54.6% / −64.1%) | v0.3.8 |
| Union disk with a **hand-written** `--remap-path-prefix` | **+0.5% to +0.7%, 0 cross-project hits** — such builds now reuse within one project only | v0.3.8 |
| All-hit rebuild vs v0.3.7, same session | **+0.4%** (n=30 interleaved); rebuild ≈ 10× stock; miss overhead +2.4%; cross-project warm **6.88×** stock | v0.3.8 |
| Cache hits recompiled and byte-compared | **2,064 verified, 0 divergences** (again 344 entries × 6 passes) | v0.3.8 |
| **Real projects:** xllm and a second checkout of it | **−20.0% union disk; 249 of 263 dependencies hit in the second project; rebuild 2.2×** (v0.3.8: −19.7%, 245) | v0.3.9 |
| **Real projects:** ten public repos (ripgrep, fd, bat, mdbook, …) built in sequence | **−4.5% union disk; 126 of 1,097 dependency builds shared** — unrelated projects share little | v0.3.9 |
| Cache hits recompiled and byte-compared, **ten public repos** | **1,096 verified, 0 divergences** | v0.3.9 |
| Hit / miss cost vs v0.3.8 | **−0.1% / −0.3%** (n=30 / n=20 interleaved); rebuild 9.4× stock | v0.3.9 |
| **`align` on xllm and a second checkout** | **one root cause — `bitflags@2.13.0` features (+std) — behind 13 duplicated crates, 306.8 MiB**; bookkeeping cost −0.1% (n=30) | v0.3.10 |

```bash
export RUSTC_WRAPPER=/path/to/rust-cache-rustc
cargo build
```

### Versus `sccache`

The first head-to-head, five projects sharing a dependency set, three repetitions
(RPT-2026-0009):

| | Warm build (median) | vs stock | Union disk, N=5 |
|---|---:|---:|---:|
| Stock Cargo | 6573 ms | 1.00× | 444 MB |
| `sccache` 0.17.0 | 4999 ms | 1.31× | 470 MB (**+5.8%**) |
| **rust-shared-cache** | **4018 ms** | **1.64×** | **329 MB (−26.0%)** |

**1.24× faster than sccache, and 141 MB smaller — on this workload.** The disk gap comes from
hardlinked materialization: sccache writes a full unshared copy of every artifact it serves
(`links=1` on every restored `.rlib`), while this project hardlinks into the cache so the bytes exist
once. The *speed* gap is a separate mechanism — serving a hit without starting a compiler process
(4.3× on same-project all-hit rebuilds). Note sccache achieves a **higher hit rate**; this project
refuses anything compiling faster than 250 ms.

**The disk result is highly sensitive to dependency overlap** and the table above is a favourable
case (near-identical projects). Measured across five corpora at N=4
(RPT-2026-0010):

| Dependency overlap | Union disk vs stock |
|---|---:|
| ~100% (clones, worktrees, CI checkouts) | **−21.2%** |
| ~80% (same workspace family) | +1.3% |
| ~50% (typical same developer) | +46.1% |
| ~5% (unrelated projects) | +75.4% |

**Enable this when you have many projects that share most of their dependencies** — multiple
worktrees or branches of one tree, or CI checkouts of one repository. For a handful of unrelated Rust
projects it currently costs disk rather than saving it.

That comparison is local-disk only — **sccache also does remote and distributed caching (S3, GCS,
Azure, Redis, Memcached, WebDAV) and C/C++/CUDA, none of which this does.** For a CI fleet, sccache is
the right tool. This one is for a developer with many checkouts on one disk.

**The two disk views measure different things.** The *marginal* rows are the design goal — a Go-like
model where the first project pays for a library and later projects link what exists. Measured across
five projects, each additional one costs a flat ~24 MB instead of ~91 MB. The *union* rows measure
what the cache costs the whole machine, including the cache itself; that view is negative below three
projects and strongly positive above (−52% at ten, approaching −73%). Quoting a union figure without
the project count is meaningless — see
REF-2026-0001.

**Two caveats applied to v0.3.4 and are resolved in v0.3.7.** At v0.3.4, **without
`--remap-path-prefix` nothing was shared at all** (rustc embeds the output directory under debug
info; see
INC-2026-0001), and
`minimum_compile_time_ms` was a fixed 250 so fast crates were never cached (14.4 MB across 191 files
per project in that corpus). The wrapper now adds the remap itself (v0.3.7) and the threshold is 0 by
default (v0.3.6). The v0.3.4 measurements are in
RPT-2026-0008.

### What v0.3.11 changed — no plaintext environment values

The cache remembers which environment variables each compilation read. Up to v0.3.10 it also kept their
**values** in plain text, including anything a dependency read with `env!` (a token, say). The values
were never used. v0.3.11 stores names only; `cargo shared-cache gc` scrubs records written by older
versions, and `doctor` tells you if any remain. Details: [REL-0.3.11](docs/releases/rel-0.3.11-release-notes.md).

### What v0.3.10 adds — why is this crate stored twice?

```bash
cargo shared-cache why bitflags     # every variant per version, and exactly what differs
cargo shared-cache align            # duplicated crates by size, traced to their root cause
```

A crate is stored twice when its key ingredients differ between projects. Often the difference is not
in the crate itself but deep in its dependencies: on xllm, `bitflags` gets the extra feature `std` in
one checkout, and 13 crates built on top of it (`naga`, `wgpu`, `tokenizers`, …, 306.8 MiB) are therefore
built twice. `align` reports that as **one** root cause instead of 13 unrelated duplicates. Both commands
only read. Details: [manual](docs/manuals/man-2026-0001-user-manual.md) ·
[REL-0.3.10](docs/releases/rel-0.3.10-release-notes.md).

### What v0.3.9 changed — a cross-project wrong-artifact bug closed

When two projects shared the cache and a dependency's build script regenerated a file in `OUT_DIR`,
v0.3.7 and v0.3.8 could serve the build made from the **other** project's older generated file
(INC-2026-0005).
The list of files a compilation read is now saved relative to the target directory, so each project
checks only its own. `OUT_DIR` is keyed relative to the target directory too, so `serde`, `thiserror`
and similar crates now share across projects. A crate that bakes its `OUT_DIR` path into its code is
never shared (`uncacheable (embeds-target-path)`). Key schema 7: the first build after upgrading is
cold. Details: [REL-0.3.9](docs/releases/rel-0.3.9-release-notes.md).

### What v0.3.8 changed — three wrong-reuse bugs closed

Found after v0.3.7 by research (RES-2026-0001), reproduced, fixed, and each guarded by a test that
**failed on the previous code** (TEST-2026-0004,
INC-2026-0004):

- **Environment changes now reach restored dependencies.** A restored hit writes rustc's `# env-dep:`
  records into the project's `.d` file before it places any artifact, so changing a variable a dependency
  reads with `env!`/`option_env!` rebuilds it.
- **A remap you write yourself is keyed exactly.** It reuses within one project and no longer shares
  across projects; the wrapper's own remap still does. Only the wrapper's own, proven-owned remap removes
  `--out-dir` from the key.
- **Newly ambiguous modules are not served from the cache.** `foo.rs` plus `foo/mod.rs` makes rustc fail
  with E0761; a guard now checks both spellings before reuse (conservative: a valid `#[path]` layout with
  the other spelling present is compiled, not cached).
- **Only real registry/git dependencies are cached.** Classification uses the Cargo home Cargo reports;
  a path dependency in a directory merely *named* like a registry is your own code.

**Upgrade:** the cache key schema is now 6 and **each project needs one `cargo clean`**, because Cargo
judges freshness from the `.d` files already in `target/`. See the manual's *Upgrading to v0.3.8*. The
measured cost of all this is within noise (RPT-2026-0014).
The release record is [REL-0.3.8](docs/releases/rel-0.3.8-release-notes.md).

### What v0.3.7 changed — no configuration

The wrapper now appends `--remap-path-prefix=<target dir>=/__rust_cache_target__` to every compilation
it would cache, so a dependency compiled in any project has the same bytes and the same key. You no
longer set `RUSTFLAGS`. It touches only cacheable dependency compiles; your own crates keep real paths,
and dependency *source* paths are unchanged (a dependency compiles from its own source directory).
A remap you supply yourself is not touched; since v0.3.8 it is keyed exactly and reused within one project only. `RUST_CACHE_NO_AUTO_REMAP=1` turns it off, and
`cargo shared-cache doctor` prints the active remap with the exact `gdb` / `lldb` setting that maps
the placeholder back.

Two things worth knowing about how this was designed: the original plan (remap the compiler's working
directory) was wrong — for a registry dependency that directory is the dependency's own source
directory — and was corrected after an experiment before any code was written; and the totality test
(dependency artifacts byte-identical across two locations) **fails when the remap is disabled**, so it
is a real gate. The 2,064 verified hits are repeated passes over 344 entries in same-project rebuilds;
cross-project verification is covered by an end-to-end test, not by that volume run.

### What v0.3.5 and v0.3.6 changed — the cache stops costing disk

Before v0.3.5, storing a compiled crate **copied** it into the cache, so every cached artifact existed
twice until a second project reused it. At low dependency overlap nothing is reused, so the cache was
pure extra disk (+31% at 0% overlap). Now:

- **Link ingest (v0.3.5).** On one device the cache entry is a hard link to the file the build just
  wrote, so the bytes exist once. (`RUST_CACHE_MATERIALIZE=copy` restores the old behaviour.)
- **Integrity checking (v0.3.5).** Each stored file's BLAKE3 digest is recorded and re-checked before
  every restore. A file changed after storing — including by a tool rewriting a linked artifact in
  place — is refused, the entry discarded and the crate recompiled. The build still succeeds.
- **Honest `gc` (v0.3.5).** The size cap bounds the bytes held *only* by the cache, and the output
  reports bytes the cache stopped holding and bytes the disk regained as separate figures.
- **Fast crates are cached (v0.3.6).** The store threshold, a fixed 250 ms, is now 0 by default and
  tunable with `RUST_CACHE_MIN_COMPILE_MS`. On the measured corpora the old threshold lost a quarter of
  the hits at 50% overlap.
- **A race fixed.** The filesystem probe used fixed scratch file names, so concurrent Cargo jobs
  intermittently made the wrapper copy instead of link — in every version since v0.3.0
  (INC-2026-0003).
  v0.3.4's own savings were therefore understated.
- **Corrected claims.** `doctor` and the manual said cache objects were read-only. They never were; the
  text now says what is true.

Measured on 16 generated corpora (RPT-2026-0011,
RPT-2026-0012): union
disk was within +1.4% of stock in **every** cell. Caveats: the corpora are 44 small pinned crates from
the offline registry, one machine, ext4, and N ≤ 8; overlap percentages are nominal; the hit rate the
threshold affects depends on how long crates take to compile, which these small crates do not exercise.
**Upgrade:** the manifest format changed, so existing cache entries are rebuilt once.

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

### Known correctness gaps

**Three wrong-reuse bugs found after v0.3.7 are fixed in v0.3.8** (see above and
INC-2026-0004). If you are still on
`v0.3.7` they remain: after a restored hit Cargo misses `env!` value changes (run `cargo clean -p <crate>`),
a caller-written remap can collide with another (leave remapping to the wrapper), and `foo.rs` beside
`foo/mod.rs` can be hidden by an earlier hit (keep one). The first also exists in v0.3.4 and earlier.

**A proc macro that reads `std::env::var` while expanding is not keyed.** That read happens in the
macro's own process, so rustc never reports it and the wrapper cannot see it. Declare such variables
in `extra_env_keys`. This is the one input rustc reports nothing about, and it is stated rather than
papered over.

Everything rustc *does* report is keyed as of v0.3.4 — see below.

Of the three storage defects scheduled in
PLAN-2026-0006: GC
over-reporting freed bytes is **fixed in v0.3.5**; cache objects are deliberately **not** made
read-only (a hard link would make the producer's own file read-only) — a digest check replaces that
protection; a content-addressed store is not planned.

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
| **v0.3.5** | **Link ingest, integrity checking, honest GC accounting** | **Union disk ≤ stock + 5% at every measured overlap; planted corruption detected — passed** |
| **v0.3.6** | **Store threshold 250 → 0 ms, `RUST_CACHE_MIN_COMPILE_MS`** | **Miss overhead ≤ +5% — passed (+1.5%)** |
| **v0.3.7** | **Automatic path remapping** | **Artifacts byte-identical from two locations — passed (56 of 56)** |
| **v0.3.8** | **Reuse correctness (F-01–F-03, C-06; PROP-2026-0005)** | **Each fix's test fails on the code before it, passes after; union ≤ stock + 5% in every cell; 0 divergences — passed (tag `v0.3.8`)** |
| **v0.3.9** | **Target-directory inputs (INC-2026-0005; PROP-2026-0007)** | **T-01 fails on v0.3.8, passes after; 0 divergences on ten public repos; cost ≤ +1% — passed (tag `v0.3.9`)** |
| **v0.3.11** | **Closure-record privacy (PROP-2026-0008)** | **no `env!` value in any cache file outside artifacts — test failed on v0.3.10, passes; cost +0.3%** |
| **v0.3.10** | **`why` / `align` with root-cause tracing (PROP-2026-0006 r6)** | **names the crate behind a chain of duplicates — passed: `bitflags@2.13.0` (+std), 13 dependents, 306.8 MiB on xllm; cost −0.1%** |
| v0.4.0 | Head-to-head against `sccache` | Published either way |

Full design: PROPOSAL-2026-0001
and PROPOSAL-2026-0002.

## Documentation

- PROP-2026-0005 — the approved correctness design behind v0.3.8 · [REL-0.3.8](docs/releases/rel-0.3.8-release-notes.md) · [Demo](docs/demos/demo-2026-0005-cache-reuse-correctness.md)
- PROP-2026-0007 (v0.3.9: target-directory inputs) · [REL-0.3.9](docs/releases/rel-0.3.9-release-notes.md) · RPT-2026-0016 · PROP-2026-0008 — closure-record privacy, v0.3.11 · [REL-0.3.11](docs/releases/rel-0.3.11-release-notes.md)
- PROP-2026-0006 r6 — `why`/`align` with root-cause tracing, delivered in v0.3.10 · [REL-0.3.10](docs/releases/rel-0.3.10-release-notes.md) · RPT-2026-0017; `scan`/`sweep`/`dedupe` deferred
- Documentation index · Correctness and upstream research — reproduced v0.3.7 gaps and candidate improvements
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
