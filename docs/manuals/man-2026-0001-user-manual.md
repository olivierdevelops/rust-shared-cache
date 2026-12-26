# Manual — rust-shared-cache v0.9.0

**Version:** 0.9.0 (`enable --c` turns on C caching with one command; v0.8.0: opt-in caching of your own crates and of C compiled by build scripts; v0.7.0: macOS; Rust 1.100; v0.6.1: `doctor` shows whether access times are updated; trim says why a file could not be removed; no panic in a closed pipe; v0.6.0: `trim` removes superseded build outputs, old incremental data and old test scratch from target directories, by hand and daily; v0.5.3: going back to a checkout no longer re-runs build scripts another checkout's build disturbed; v0.5.2: a build in one checkout no longer makes other checkouts rebuild their dependencies; v0.5.0: target directories that existed before Cargo ran now share, and `stats` reports what the cache has saved; v0.4.0: one-command `enable`/`disable`, a panic fallback to plain `rustc`, automatic background `gc` with closure-record deletion; observer + invocation cache + link materialization, link ingest with integrity checking, a tunable store threshold, automatic path remapping, freshness-correct restored dep-info, exact keying of caller remaps, dependency classification by the Cargo home, a module-layout guard, per-project resolution of generated build-script files with safe `OUT_DIR` sharing, `why`/`align` explanations of duplicated crates, and garbage collection). Sections not marked otherwise describe v0.3.0 behaviour; later releases are described in their release notes (`docs/releases/`).

v0.1 measured duplication. **v0.2 caches compiler output and makes builds faster.**

## Turning the cache on and off (v0.4.0)

```bash
cargo install --path . --locked    # from a clone of the repository (not on crates.io yet)
cargo shared-cache enable          # sets build.rustc-wrapper in ~/.cargo/config.toml
cargo shared-cache disable         # removes it again; the cache is kept
cargo shared-cache enable --c      # the same, and also caches C from build scripts (v0.9.0)
```

`enable` edits `$CARGO_HOME/config.toml` (default `~/.cargo/config.toml`; the legacy `config` file if
only that exists). It keeps every other byte, writes the previous file to
`config.toml.rust-shared-cache.bak`, and replaces the file atomically.

| Situation | `enable` | `disable` |
|---|---|---|
| Nothing configured | sets `build.rustc-wrapper` to the installed `rust-cache-rustc`; prints `enabled: …` and `undo with: cargo shared-cache disable` | `not enabled in <path>`, exit 0 |
| Already this wrapper | `already enabled in <path>`, nothing written | removes the key (and `[build]` if it becomes empty) |
| An older install of this tool (file name `rust-cache-rustc`) | replaced, `replaced previous value "…"` | removes the key |
| Another program (e.g. `sccache`) | **refused**, exit 1, unless `--force` | **refused**, exit 1 |
| Unparsable config, or `build` not a table | refused, exit 1, file unchanged | same |

`RUSTC_WRAPPER` or `CARGO_BUILD_RUSTC_WRAPPER` in the environment override the file, as in Cargo; both
commands then print a `warning:` naming the variable. Project-level `.cargo/config.toml` files are never
edited. What `--c` adds is under *Caching C and C++ compiled by build scripts*; plain `disable` removes
that too.

Setting the variable yourself still works:

```bash
export RUSTC_WRAPPER=/path/to/rust-cache-rustc
cargo build                       # dependencies are cached and restored
```

**The cache never fails a build (v0.4.0).** If the wrapper's own code panics, it prints one line,
`rust-cache-rustc: internal error (<message>); compiling without the cache`, and runs plain `rustc` with
the arguments Cargo gave. Nothing is stored for that compilation. `RUST_CACHE_DISABLE=1` is the kill
switch: the wrapper then performs no cache I/O at all.

## Caching builds (v0.2)

| Environment variable | Effect |
|---|---|
| `RUST_CACHE_VERBOSE=1` | Report each `hit`, `miss` and `uncacheable` decision, and (v0.5.0) `remap unavailable <crate>` when no target directory was found, so nothing can be shared |
| `RUST_CACHE_VERIFY=1` | Recompile every hit and byte-compare it; fail loudly on divergence |
| `RUST_CACHE_WORKSPACE=1` | (v0.8.0) Also cache your own crates in non-incremental builds; see *Caching your own crates*. Off by default; empty or `0` is off |
| `RUST_CACHE_C=1` | (v0.8.0) Also cache the C and C++ files build scripts compile, once they are routed to the wrapper; `cargo shared-cache enable --c` does both (v0.9.0); see *Caching C and C++ compiled by build scripts*. Off by default; empty or `0` is off |
| `RUST_CACHE_READ_ONLY=1` | Consume the cache but never write to it (for CI) |
| `RUST_CACHE_DISABLE=1` | **Kill switch.** Bypass the cache entirely; behave as bare rustc. `doctor` shows `cache  DISABLED` |
| `RUST_CACHE_NO_AUTO_GC=1` | Never start `gc` automatically (v0.4.0). Any non-empty value |
| `RUST_CACHE_NO_AUTO_TRIM=1` | The automatic `gc` does not trim target directories (v0.6.0). Any non-empty value |
| `RUST_CACHE_TRIM_AFTER_DAYS=<N>` | Days a replaced unit, an old incremental directory or a `target/tmp` entry must stay unused before `trim` removes it, 2–3650 (v0.6.0; default 2; an invalid value warns and uses 2) |
| `RUST_CACHE_MAX_SIZE=<size>` | Default `--max-size` for automatic and manual `gc` (v0.4.0); e.g. `20GB`, `0` disables. Default `30GB`. An invalid value is reported as a `warning:` and ignored |
| `RUST_CACHE_MAX_AGE_DAYS=<n>` | Default `--older-than-days` (v0.4.0); whole number ≥ 0, `0` disables. Default `90`. An invalid value is reported and ignored |
| `RUST_CACHE_FAULT_INJECT=panic` | Test hook (v0.4.0): makes the wrapper panic so the fallback above can be tested. Any other value is ignored |
| `RUST_CACHE_NO_AUTO_REMAP=1` | Do not add the automatic `--remap-path-prefix` (see *Cross-project sharing*). Any value, including empty, disables it. Projects then stop sharing dependency entries unless you remap yourself |
| `RUST_CACHE_MIN_COMPILE_MS=<n>` | Do not store a compilation that took fewer than `n` milliseconds. Whole number 0–600000; **default 0** (store everything cacheable). `250` restores the pre-v0.3.6 behaviour. An invalid value is ignored, reported under `RUST_CACHE_VERBOSE=1` and as a `doctor` warning, and never fails a build |
| `RUST_CACHE_MATERIALIZE=` | Force `hardlink`, `reflink` or `copy` instead of automatic selection. Since v0.3.5 this governs **storing** as well as restoring: `copy` makes the cache keep its own separate file for every artifact |

### Disk sharing (v0.3, extended in v0.3.5)

Artifacts are placed by **hard link** where possible, so the bytes exist once on disk no matter how
many projects use them. Since v0.3.5 this applies to **storing** too: when a crate is compiled and
stored, the cache entry is a hard link to the file the build just wrote into `target/`, not a second
copy. Before v0.3.5 every stored artifact existed twice until a second project reused it, which is why
the cache could cost disk at low dependency overlap.

Selection is automatic and probed, never assumed:

| Order | Strategy | When |
|---|---|---|
| 1 | hard link | cache and `target/` are on one device — consumes no extra blocks |
| 2 | reflink | filesystem supports copy-on-write (btrfs, XFS) |
| 3 | copy | always available |

**Integrity checking (v0.3.5).** Each stored file's BLAKE3 digest is recorded in the entry's manifest,
and every hit re-hashes the files before restoring them. If a file no longer matches — a tool rewrote
a hard-linked artifact in place, or the entry was damaged — the wrapper prints

```
rust-cache-rustc: rejected serde (integrity-mismatch: libserde-1a2b3c4d5e6f7a8b.rlib)
```

discards the entry, compiles the crate normally and stores a fresh entry. The build still succeeds.

**A consequence to know about.** A hard-linked artifact shares an inode with the cache file, and cache
files are **not** read-only. A tool that rewrites an artifact *in place* therefore changes the cached
copy too. The digest check turns that into a refused entry rather than a wrong artifact being served
to another project, but the entry is lost. If your pipeline rewrites artifacts in place, use
`RUST_CACHE_MATERIALIZE=copy`. `cargo shared-cache doctor` explains this whenever hard links are
active. (Versions before 0.3.5 documented the objects as read-only; that was never true.)

**Upgrade note.** v0.3.5 changes the manifest format (schema 5). Entries written by earlier versions
are ignored and rebuilt on first use — expect one cold build.

### Several checkouts and worktrees (v0.5.2, v0.5.3)

Cargo decides whether a crate is up to date by comparing file modification times. A crate is rebuilt
when one of its dependencies' compiled files is newer than its own, or when its build script ran more
recently than it was compiled. A hard-linked file has **one** modification time, shared by the cache and
by every target directory that holds it.

So a restored file must be at least as new as this build's inputs. Since v0.5.2 the wrapper raises it
exactly that far, and only if it is older. Up to v0.5.1 it set every restored file to "now". That moved
the file in every other checkout too, and their next build recompiled the dependencies that use it. On
fd, that could re-run jemalloc's build script, close to a full rebuild.

What still happens with hard links: after building checkout B, the next build of checkout A recompiles
**A's own crates** that depend on files B's build had to make newer, and crates that are never cached
(for example `tikv-jemalloc-sys`). On fd that is 3 crates in about half a second, against 28–37 s with
v0.5.1.

**Build scripts (v0.5.3).** A build script's own dependencies can include a crate with a build script
(bat: `libz-sys` → `cc` → `jobserver` → `libc`). Up to v0.5.2, B's build then had to make those shared
files newer, and A re-ran the build script once, including any C it compiles. B's next build recompiled
the few crates that depend on it.

Since v0.5.3 the wrapper remembers which cache entries a build script uses: it records them whenever it
sees a build script being compiled. When B's build needs such a file newer, B gets **its own copy**, and
the file A shares with the cache keeps its time. A re-runs nothing. All other files stay hard links. Measured
cost in a second checkout: bat 136 MB (15% of what it shares), runcluster 174 MB (7%), xllm 2 MB, fd and
mini-redis nothing.

The first build after upgrading cannot use this yet for entries stored by older versions. They are
recorded the first time a build script that uses them is compiled, so expect one more re-run per project.

One shared file still cannot have two modification times, so A's own crates rebuild once as described
above. To remove that too, give each target directory its own files:

```bash
export RUST_CACHE_MATERIALIZE=copy
```

This costs the disk sharing: every target directory holds its own copy of each restored file. On btrfs
or XFS, reflinks would give each target directory its own file with shared blocks, avoiding both the
rebuild and the disk cost. The wrapper does not prefer them over hard links yet (PROP-2026-0013,
alternative A1).

**Reading `RUST_CACHE_VERBOSE` output.** When Cargo finds a crate up to date, it replays the messages
the compiler printed last time, including the wrapper's `rust-cache-rustc: hit …` lines. A build that
compiled nothing can therefore still show hit lines. Count Cargo's `Compiling` lines to see what a build
actually did.

### Bounding the cache

```bash
cargo shared-cache gc --dry-run                      # report only, deletes nothing
cargo shared-cache gc --max-size 20GB
cargo shared-cache gc --older-than-days 30
```

**Automatic gc (v0.4.0).** After a build stores a new entry, the wrapper starts
`cargo-shared-cache gc --auto` in the background if the last automatic run started more than 24 hours
ago (`<cache>/gc/last-run`). The build does not wait for it. `--auto` runs one at a time (lock
`<cache>/gc/lock`; a lock older than an hour is taken over), writes its report to
`<cache>/gc/last-run.log` instead of the terminal, and always exits 0. Its limits are the defaults below.
Turn it off with `RUST_CACHE_NO_AUTO_GC=1`.

**Limits.** `--max-size` defaults to `RUST_CACHE_MAX_SIZE`, else `30GB`; `--older-than-days` defaults to
`RUST_CACHE_MAX_AGE_DAYS`, else `90`. A flag always wins.

Collection removes unreachable entries first, then entries older than the age limit, then the
least-recently-used until the size cap is met — and stops as soon as it is, so nothing is discarded
that did not have to be. `--dry-run` produces the identical plan without deleting anything.

**What `--max-size` bounds (v0.3.5).** The cap applies to the bytes held **only by the cache**: files
with a single hard link. A cache file that is also linked from a project's `target/` stays on disk
when the cache removes it, so counting it would let `gc` report space as freed that the disk never
regained. Consequences:

- the size pass never evicts an entry whose files are all still linked from projects — it would free
  nothing and lose a hit;
- the directory can be larger than the cap while projects still link its files; run `cargo clean` in
  those projects to release the bytes;
- the output reports both figures:

```
garbage collection: scanned 812 entries, removed 140 (1.9 GiB apparent, 1.2 GiB freed on disk)
closure records: scanned 412, scrubbed environment values from 37
```

A third line (v0.4.0) appears when the age limit is above 0:

```
closure records: deleted 5 unused for more than 90 days
```

It counts closure records no build has used within the age limit. A hit marks the record that served it
as used (at most once a day). Deleting a record costs one recompile of that crate the next time it is
built; then it hits again. `--dry-run` prints `would delete`.

*Apparent* is what the cache stopped holding (allocated blocks); *freed on disk* is what the disk
actually regained.

The second line (v0.3.11) is about **closure records**, the cache's memory of which files and
environment variables each compilation read. Up to v0.3.10 they also stored the **values** of those
variables in plain text, including anything a dependency read with `env!`/`option_env!`. From v0.3.11
they store names only, and `gc` rewrites older records the same way (`--dry-run` only counts them,
`would scrub …`). A record that cannot be read or rewritten is counted as `failed` and left alone. The
values were never used, so nothing is rebuilt. The cache cannot remove values a crate compiled into its
own artifacts, or the `# env-dep:` lines Cargo keeps in `target/**/*.d`.

### Trimming target directories (v0.6.0)

Cargo never removes old build outputs from a `target/` directory. Every change of features, flags or code
builds a new *unit* (`deps/<name>-<hash>`, or `build/<crate>/<hash>/` from Rust 1.100) and leaves the old one; tests leave scratch folders in
`target/tmp`. A project's `target/` grows until someone runs `cargo clean`, which also throws away the
current build. `trim` removes only what has been replaced and left unused:

```bash
cargo shared-cache trim --dry-run           # every target dir the cache has served: what would go
cargo shared-cache trim                     # remove it
cargo shared-cache trim ~/code/app          # one project (its target/), or a target dir itself
cargo shared-cache trim --older-than-days 7 # keep unused variants for a week
cargo shared-cache trim --json              # machine-readable report
```

```
~/code/app/target: removed 828 superseded units, 20 incremental dirs, 993 tmp entries (30.6 GiB freed on disk)
~/code/lib/target: nothing to trim
trim: freed 30.6 GiB in 2 target dirs (0 profiles skipped; units unused for 2 days)
```

What goes, in each profile directory (`debug`, `release`, `<triple>/debug`, …):

| What | Removed when | Always kept |
|---|---|---|
| A unit: up to Rust 1.99 its `.fingerprint/<pkg>-<hash>`, `deps/*-<hash>*`, `examples/*-<hash>*`, `build/<pkg>-<hash>`; from Rust 1.100 its directory `build/<crate>/<hash>/` (fingerprint first). A target dir used by both is read in both layouts | another unit of the same package and kind exists, and no build used this one for N days | the unit of each package and kind used last, however old: the current configuration never recompiles |
| `incremental/<crate>-<hash>` | another one of the same crate exists, and nothing in it changed for N days | the newest per crate |
| an entry of `target/tmp` (`CARGO_TARGET_TMPDIR`) | nothing under it changed for N days | — |

N is 2 days unless `--older-than-days` (2–3650) or `RUST_CACHE_TRIM_AFTER_DAYS` says otherwise.
"Used" means a build looked at the unit: every build, even one that compiles nothing, reads each unit's
fingerprint, which updates its access time (at most once a day on the usual `relatime` mounts). Files in
the profile directory itself (`target/debug/app`), `doc/` and anything else are never touched, and
symlinks are never followed.

**Which directories count.** A path is trimmed only if Cargo marked it: it holds `.rustc_info.json`, or a
profile directory with `.fingerprint/` (or, from Rust 1.100, `build/<crate>/<hash>/fingerprint/`). A `CACHEDIR.TAG` alone is not enough, because other tools (uv,
virtualenv) write the same tag. Anything else is refused with exit 2. A target directory nested inside
another one (a test project's own `target/`) is trimmed on its own, never as part of the outer one.

**While a build runs.** Before reading a profile, `trim` takes Cargo's build lock
(`<profile>/.cargo-lock`) without waiting. If Cargo holds it, that profile and `target/tmp` are skipped
(`skipped debug (build running)`) and retried next time. While `trim` holds the lock, a build that starts
waits for it ("Blocking waiting for file lock"), usually for a second or two.

**Automatic (on by default).** The wrapper records every target directory it serves
(`<cache>/targets/`). The daily automatic `gc` then trims all of them and appends the report to
`<cache>/gc/last-run.log`. `RUST_CACHE_NO_AUTO_TRIM=1` turns that off (`RUST_CACHE_NO_AUTO_GC=1` turns
off both). `doctor` shows `auto trim  on, units unused for 2 days, <n> target dirs recorded`. Records of
deleted directories are forgotten. The exit code is 0, 1 when a file could not be removed (listed as
`failed to remove <path>: <reason>`, since v0.6.1; `--json` lists them under `failures` with `path` and
`error`), and 2 for a path that is not a target directory (nothing is removed then).

**What it costs.** Switching back to a configuration unused for more than N days recompiles your own
crates once; dependencies come back from the cache. On a mount with `noatime`, a build does not update
access times, so "used" falls back to "built", and such a switch can cost a rebuild more often.
`doctor` says which applies (v0.6.1): `access times        updated`, or `not updated (noatime) — trim
judges use by build time`, for the filesystem of the current project's `target/` (else the cache's). A test
run outside Cargo (from an IDE or a debugger) that keeps using a `target/tmp` entry older than N days can
lose it.

**Freed bytes** count only files with one link. A dependency's `.rlib` restored from the cache is a hard
link to the cache's copy, so removing it frees nothing until `gc` drops the entry.

**Smaller test binaries.** Most of a large test executable is debug information. If you do not debug
your tests, `[profile.dev] debug = "line-tables-only"` (or `split-debuginfo = "unpacked"`) in the
project's `Cargo.toml` shrinks every one of them. That is a project setting, not something `trim` does.

### Diagnosing

```bash
cargo shared-cache doctor
```

```
version             rust-shared-cache 0.4.0
wrapper             enabled in /home/you/.cargo/config.toml
auto gc             last run 2026-11-14 08:05 UTC, limits 27.9 GiB / 90 days
cache directory     /home/you/.cache/rust-cache
filesystem          same-device=true hardlink=true reflink=false
materialization     hardlink
entries             3 (39.6 MiB apparent, 12.1 MiB only in the cache)
store policy        min-compile-ms=0 (default)
auto-remap          on — /home/you/p/app/target => /__rust_cache_target__ (dependency crates only)
debugger            gdb: set substitute-path /__rust_cache_target__ /home/you/p/app/target
                    lldb: settings set target.source-map /__rust_cache_target__ /home/you/p/app/target
```

The first lines are what a bug report needs first: the version, whether Cargo will run the
wrapper and where that is configured (`not enabled — run \`cargo shared-cache enable\``, `enabled by
RUSTC_WRAPPER=…`, or `another wrapper is configured: "…" in …`), and the automatic gc state (`never run`,
`last run …`, or `off (RUST_CACHE_NO_AUTO_GC is set)`). With `RUST_CACHE_DISABLE` set, a
`cache               DISABLED …` line follows. The `C caching` line (v0.9.0) is explained under
*Caching C and C++ compiled by build scripts*.

`store policy` shows the effective store threshold and whether it is the default or came from
`RUST_CACHE_MIN_COMPILE_MS`. A rejected override appears as a `warning:` line.

`apparent` is the space the cache's files occupy; `only in the cache` is the part no project also
links, which is what `gc` can return.

### Explaining sharing — `why` and `align` (v0.3.10)

A crate stored more than once is stored in several **variants**: its key ingredients differ. From
v0.3.10 every newly stored entry records those ingredients in `explain.json` (crate version, features,
codegen flags, edition, target, compiler, the content digests of its dependencies, and the names of
the environment variables it read with a digest of each value; never the values), and which target
directories use it (`consumers/`). Entries stored by earlier versions have no record and are shown as
*unexplained*.

```bash
cargo shared-cache why <CRATE> [--json] [--limit <N>]
cargo shared-cache align [--json] [--min-variants <N>]
```

| Command | Flag / argument | Default | Allowed | Meaning |
|---|---|---|---|---|
| `why` | `CRATE` | required | 1–64 of `[A-Za-z0-9_-]`; `-` is read as `_` | the crate to explain |
| `why` | `--limit` | 20 | 1–1000 | variants printed (the reference is always first) |
| `align` | `--min-variants` | 2 | 2–1000 | only crates with at least this many variants |
| both | `--json` | off | — | one JSON document instead of text (`why`: an array, one report per unit) |

Variants are compared only within one **unit**: one package at one version. Two versions of a crate
that coexist in a build (because different dependents need them) are not duplicates and are never
compared; every build script is labelled with its package (`naga/build_script_build@26.0.0`). `why`
prints one block per unit; within it, the most-used variant comes first as the **reference** (most
target directories, then most recent use), and every other variant lists the fields that differ: `+x`
added, `-x` removed, `~x` changed (a dependency or variable whose digest differs), `old → new` for
single values. `why <name>` matches the crate name or the package name.

```
$ cargo shared-cache why bitflags
bitflags@1.3.2: 1 variants, 1 entries, 108.0 KiB allocated
  [1] 1.3.2  features=[default]  used by 2 target dirs  last used 2026-11-14
bitflags@2.13.0: 2 variants, 2 entries, 1.4 MiB allocated
  [1] 2.13.0  features=[serde,serde_core]  used by 1 target dir  last used 2026-11-14
  [2] 2.13.0  features=[serde,serde_core,std]  used by 1 target dir  last used 2026-11-14
      differs from [1]: features (+std)
```

`align` ranks every crate with several variants by the bytes its extra variants hold. A variant that
differs **only in its dependencies** is traced to the dependency variant behind it, transitively, so a
single difference deep in the graph is reported once, as a **root cause**:

```
$ cargo shared-cache align                  # xllm and a second checkout, measured 2026-11-14
root causes
  bitflags@2.13.0     features (+std)                                                          13 dependents  306.8 MiB
  miniz_oxide@0.8.9   codegen (--C debuginfo=2), externs (~simd_adler32), features (-default)  1 dependents   3.0 MiB
  simd_adler32@0.3.9  codegen (--C debuginfo=2), features (-const-generics, -default, -std)    0 dependents   900.0 KiB
crate              variants  reclaimable  differs in  cause
naga@26.0.0        2         92.1 MiB     externs     follows bitflags@2.13.0
wgpu_core@26.0.1   2         62.6 MiB     externs     follows bitflags@2.13.0
…
17 crates, 310.7 MiB held by non-majority variants (advice only; nothing was changed)
```

(`--C debuginfo=2` reads "removed `-C debuginfo=2`": Cargo compiles a crate used only by a build
script without debug info, so such a crate is legitimately stored twice.)

Make the root crate's features match in every project (for example, enable the same feature where it
is pulled in) and the dependents share again. Both commands only read; they exit 0 (`2` for an invalid
argument). A missing cache prints `cache is empty`; an unknown crate prints `<crate>: not in the cache`.

The bookkeeping costs nothing measurable: a consumer record is rewritten at most once an hour per
project and entry.

### What is cached, and what is not

| Kind | Cached | Why |
|---|---|---|
| Registry and git dependencies | **Yes** | Stable, expensive, shared between projects. A crate counts as a dependency only when **every** crate root lies under `<CARGO_HOME>/registry/src` or `<CARGO_HOME>/git/checkouts` of the Cargo home Cargo reports (it exports `CARGO_HOME` to rustc even when you never set it) |
| Path dependencies, including ones in a directory merely *named* like a registry | No | They are your own editable code. Before v0.3.8 a path-name fallback cached them (C-06) |
| Crates where both `foo.rs` and `foo/mod.rs` exist beside a recorded module, or either cannot be inspected | No (`module-layout-unverified`) | rustc rejects the ambiguity (E0761) but a remembered closure cannot see a newly added file; the guard checks both spellings before reuse. It is conservative: a valid `#[path]` layout with the other spelling present compiles but is not cached |
| Workspace-local crates | No, unless `RUST_CACHE_WORKSPACE=1` (v0.8.0) | They change constantly; Cargo's incremental mode already covers them in dev builds |
| C and C++ files compiled by build scripts | No, unless turned on with `cargo shared-cache enable --c` (v0.9.0) | See *Caching C and C++ compiled by build scripts* |
| Units built with `-C incremental` | No | Mutable per-project compiler state |
| Capability probes (`-vV`, `--print`) | No | Not compilations |
| Invocations with an unrecognised flag | No | A flag we cannot interpret may change the output, so we refuse to guess |
| Compilations faster than `RUST_CACHE_MIN_COMPILE_MS` | No (default threshold 0, so none are refused) | Before v0.3.6 the threshold was a fixed 250 ms; it was the reason fast crates were never shared. Storing is now a hard link plus a hash, so the default stores everything |
| `.d` dependency-info files | No | They record absolute paths; regenerated per project on restore |
| Dependencies that read `OUT_DIR` (generated code from a build script, e.g. `serde`, `thiserror`) | **Yes**, shared across projects since v0.3.9 | `OUT_DIR` is keyed relative to the target directory. Before storing, the wrapper proves the stored files do not contain the absolute target path; a crate that embeds it (for example `const D: &str = env!("OUT_DIR")`) is refused with `embeds-target-path` and compiled per project |

Every refusal is reported with a typed reason under `RUST_CACHE_VERBOSE=1`. v0.3.8 added two labels
and v0.3.9 one more
(`rust-cache-rustc: uncacheable (<label>)`, no values or paths in the message):

| Label | Meaning |
|---|---|
| `dep-info-unavailable` | this project's `.d` file could not be rendered or written (for example the output path contains `:`, `#`, `$`, a tab or a backslash, which dep-info cannot express); the wrapper compiled for real instead of restoring |
| `module-layout-unverified` | see the table above |
| `embeds-target-path` | (v0.3.9) the crate read a value naming the target directory (normally `OUT_DIR`) and a file to be stored contains the absolute target path, or could not be read; storing it would carry this project's path into another, so nothing is stored |

### Caching your own crates (v0.8.0, off by default)

```bash
RUST_CACHE_WORKSPACE=1 cargo build --release
```

Unchanged crates of your own workspace, path dependencies and binaries are then restored after
`cargo clean`, like dependencies. The compiler's warnings are stored with the crate and printed again on
a hit, so a restored build shows the same messages as a compiled one.

| Situation | Own crates |
|---|---|
| Release builds, and any build with `CARGO_INCREMENTAL=0` | cached |
| Ordinary dev builds | not cached: `uncacheable (incremental)`. Cargo compiles them incrementally, and that output is not reproducible |
| The same project in another directory | missed: your own crates' output names the directory it was built in. Dependencies still hit |
| Own binaries, `cdylib`s and proc-macros on macOS and Windows | not cached: `uncacheable (linked-output-unreproducible)` |
| Own `cdylib`s and `staticlib`s on Rust 1.89–1.99 | not cached: `uncacheable (no-output-suffix)`. From Rust 1.100 they are |

It helps when you rebuild the same checkout without incremental compilation: release builds after
`cargo clean`, or a CI machine that keeps its cache and checkout path between jobs. It does nothing for
the usual edit–build loop.

`cargo shared-cache doctor` shows `own crates: on (RUST_CACHE_WORKSPACE)`, and `stats` counts these
entries as `of them own crates`. To turn it off, unset the variable; `gc` removes unused entries.

### Caching C and C++ compiled by build scripts (v0.8.0, off by default)

Crates such as `tikv-jemalloc-sys`, `libgit2-sys` or `onig_sys` compile C in their build script, usually
through the `cc` crate. One command turns caching of that C on for every project (v0.9.0, Linux and macOS):

```bash
cargo shared-cache enable --c      # also turns the cache itself on, if it was off
cargo shared-cache disable --c     # turns only the C part off again
```

It adds three entries to the `[env]` table of your Cargo config, in one write with one backup:

| Entry | Value |
|---|---|
| `HOST_CC` | the installed `rust-cache-cc` |
| `HOST_CXX` | the installed `rust-cache-cxx` |
| `RUST_CACHE_C` | `1` |

The two programs stand in for your C and C++ compiler. They run the compiler named by `CC` or `CXX`, or
`cc` and `c++` when those are not set, and answer from the cache when they can. The `cc` crate reads
`HOST_CC` only when it builds for this machine, so a cross build keeps its own compiler and its C is not
cached.

| Situation | What happens |
|---|---|
| One of the entries already has another value | refused, exit 1, nothing written; `--force` replaces it |
| Already set up | `C caching already enabled in <path>`, nothing written |
| `HOST_CC` or `CC_<target>` set in the shell for a build | that compiler is used, and its C is not cached |
| `RUST_CACHE_C=0` in the shell | the compiler runs, nothing is cached |
| Windows | `--c` is refused |

**If you use another compiler, such as `CC=clang`:**

- Some packages, jemalloc for one, run their own `configure` and tell it that the compiler is
  `rust-cache-cc`. That hides your `CC`, so the package is compiled with `cc`, without a warning. Set
  `HOST_CC=clang` (and `HOST_CXX=clang++`) for that build; its C is then compiled by clang and not cached.
- Changing `CC` later does not make Cargo run a build script again, because the `cc` crate looks no
  further than `HOST_CC`. Run `cargo clean -p <package>` after changing it.

`cargo shared-cache doctor` shows the state:

| `C caching` line | Meaning |
|---|---|
| `on (HOST_CC in <path>)` | set up by `enable --c` |
| `on (<variable> in this shell)` | set up by hand, in this shell |
| `off` | not turned on |
| `not routed (RUST_CACHE_C is set; …)` | the setting is on, but no compile reaches the cache: run `enable --c` |
| `routed, but RUST_CACHE_C is off` | the compiler runs through the wrapper, which caches nothing |

#### Setting it up by hand

Without changing your Cargo config, or to cache the C of a cross build, name the wrapper as the compiler:

```bash
export RUST_CACHE_C=1
export CC="rust-cache-rustc cc" CXX="rust-cache-rustc c++"
export CC_KNOWN_WRAPPER_CUSTOM=rust-cache-rustc
cargo build
```

- `rust-cache-rustc` must be on `PATH` (`cargo install` puts it in `~/.cargo/bin`); otherwise give its
  full path. Replace `cc` and `c++` with the compilers you use.
- Set these for Cargo builds only, for example in the shell or script that runs Cargo. Other build tools
  read `CC` too. They still work, because the wrapper passes on what it does not cache.
- For cross-compiling, use the target's own variables instead, such as
  `CC_aarch64_unknown_linux_gnu="rust-cache-rustc aarch64-linux-gnu-gcc"`.
- The project's `cc` crate must know `CC_KNOWN_WRAPPER_CUSTOM`: 1.1.13 and later do, 1.0.83 does not
  (`cargo tree -i cc` shows the version). `cargo update -p cc` brings a newer one.
- Changing `CC` makes Cargo run the affected build scripts again once.

**What is cached.** One gcc or clang compile of one C or C++ file to one object (`-c`, one `-o`), with
flags the wrapper knows. The object is restored in any checkout or target directory when the compiler,
arguments, source and every header it read are unchanged. A header that newly appears earlier in the
include path is noticed too. The build script itself still runs, including `configure` and `make`.

**What is not.** Linking, archives (`ar`), assembler files and MSVC are run unchanged. With
`RUST_CACHE_VERBOSE=1` each refusal has a reason; the compile runs normally in every case:

| Label | Meaning |
|---|---|
| `c-unknown-flag` | a flag the wrapper does not know, or an input that is not C or C++ |
| `c-link` | the call has `-c` but does not write one object (for example `-E`, `-S`, or no `-o`) |
| `c-multiple-sources` | no source file, or more than one |
| `c-unknown-compiler` | not recognised as gcc or clang (includes MSVC) |
| `c-dependency-file` | the compile writes its own dependency file (`-MD`, `-MF`, …, or `DEPENDENCIES_OUTPUT`) |
| `c-compiler-environment` | a `GCC_…`, `CLANG_…` or `CCC_…` variable the wrapper does not know is set |
| `c-time-macro` | a file read contains `__DATE__`, `__TIME__` or `__TIMESTAMP__` |
| `c-dynamic-include-probe` | a `__has_include` whose operand is not a plain file name |
| `c-input-changed` | a file changed while it was being compiled |
| `c-embeds-target-path` | the object contains the target directory's path |
| `c-deps-unavailable` | the list of headers, or a file on it, could not be read |

Build scripts' output is hidden by Cargo. To see the `hit c:<file>` and `miss c:<file>` lines:

```bash
RUST_CACHE_VERBOSE=1 cargo build -vv 2>&1 | grep "rust-cache-rustc: .* c:"
```

The first build is slightly slower, because every C file is compiled and stored (fd: 1.7 s). Objects are
restored by reflink or copy, never by hard link, because some compilers rewrite an existing object in
place. Correctness and speed were measured on Linux with gcc; on macOS the feature's tests pass, but
its speed has not been measured.

### macOS (v0.7.0)

The cache runs on macOS (tested on Apple silicon, APFS). What differs from Linux:

| | Linux | macOS |
|---|---|---|
| Restored files | hard link (one copy on disk) | APFS clone (copy-on-write: no extra disk until a file changes) |
| Linked binaries, build-script executables | cached | **not cached**: the linker writes time stamps into the debug map, so a restored binary would never be identical |
| Debug info of a restored crate | in the rlib | the binary's debug map points to the object files inside the restored rlib; lldb reads them there |
| trim's "last use" | access times, unless mounted `noatime` | access times (APFS updates them) |

`cargo shared-cache doctor` shows `materialization     reflink` (APFS `clonefile`) and `access times        updated`. Install and `enable` as on Linux.
Windows builds and passes the tests but is not supported yet (one known problem: returning to a checkout
after building another can recompile proc-macros and the crates that use them).

### Upgrading to v0.9.0 — nothing to do

No change to the cache or its keys. If you set `CC`, `CXX`, `CC_KNOWN_WRAPPER_CUSTOM` and `RUST_CACHE_C` by
hand for v0.8.0, that still works. To switch, remove them from your shell and run
`cargo shared-cache enable --c`; the affected build scripts run once more, and the C already stored is reused.

### Upgrading to v0.8.0 — nothing to do

No change to the cache key schema. Both new settings are off unless you set them.

### Upgrading to v0.7.0 — nothing to do

No change to the cache key schema or to what trim removes. On Rust 1.100 the first build after upgrading
stores dependencies again (v0.6.1 refused every compile there, INC-2026-0009).

### Upgrading to v0.6.1 — nothing to do

No change to the cache or to what trim removes. `trim --json` gains a `failures` list (the existing
`failed` list of paths is unchanged), and `doctor` gains an `access times` line.

### Upgrading to v0.6.0 — automatic trim starts

Nothing to run. The cache key and entry format are unchanged. From the first build, the wrapper records
the target directory, and the next daily `gc` trims it: units replaced and unused for 2 days, old
incremental data and `target/tmp` entries older than 2 days go. Run `cargo shared-cache trim --dry-run`
first to see what that will be, and set `RUST_CACHE_NO_AUTO_TRIM=1` to keep everything. Target
directories built before the upgrade are trimmed once a build has run in them; `trim <path>` works on
them at once. Older versions ignore `<cache>/targets/`.

### Upgrading to v0.5.3 — nothing to do

The key and the entry format are unchanged, so the cache stays warm. The cache gains a small index
(`by-digest/`) and a marker file in entries that feed build scripts. Older versions ignore both, so
downgrading is safe. Entries are marked as build scripts that use them are compiled, so the first
build of each project may still re-run a build script once.

### Upgrading to v0.5.2 — nothing to do

The key and the entry format are unchanged, so the cache stays warm. Checkouts restored by an older
version keep their file times until their next restoring build.

### Upgrading to v0.5.0 — nothing to do

The key is unchanged, so the cache stays warm. Projects whose target directory existed before Cargo ran
start sharing. The entries they stored under per-project keys age out through automatic gc. `stats`
reports compile time only for entries stored by v0.5.0 or later, and says how many those are.

### Upgrading to v0.4.0 — nothing to do

The key is unchanged, so the cache stays warm. Run `cargo shared-cache enable` if you set
`RUSTC_WRAPPER` by hand and prefer the config file (both work). The first automatic gc may delete closure
records unused for more than 90 days; each costs at most one recompile.

### Upgrading to v0.3.11 — run `gc` once

Run `cargo shared-cache gc` once (add `--max-size 0 --older-than-days 0`, which disable both limits, if you do not want anything evicted) to remove
plaintext environment values that v0.3.4–v0.3.10 left in closure records. `doctor` shows how many
records still hold values (`closure records … still hold environment values`). Nothing else changes;
the cache stays warm.

### Upgrading to v0.3.9 — nothing to do

v0.3.9 fixes a wrong-artifact bug of v0.3.7 and v0.3.8 (INC-2026-0005): when two projects shared the
cache and a dependency's build script regenerated an `OUT_DIR` file, a project could be served the
build made from the other project's older generated file. The cache key schema is now 7, so the first
build after upgrading is a cold miss; no `cargo clean` is needed (the `.d` format is unchanged). If you
upgrade straight from v0.3.7 or earlier, do the one-time `cargo clean` described next.

### Upgrading to v0.3.8 — run `cargo clean` once per project

v0.3.8 fixes three wrong-reuse bugs found after v0.3.7 (RES-2026-0001). The cache key schema is now 6,
so v0.3.5–v0.3.7 entries are never reused and the first build is a cold miss. **Each project also
needs one `cargo clean`:** Cargo decides freshness from the `.d` files already in `target/`, and the
ones written by earlier wrappers lack the environment records, so Cargo keeps considering them fresh
and never asks the wrapper. After one clean, a changed `env!`/`option_env!` value rebuilds the crate as
expected. If correctness is in doubt, unset `RUSTC_WRAPPER`, `cargo clean` and rebuild with stock rustc;
do not roll back to v0.3.7 caching as a recovery.

What the three fixes mean in practice:

- **Environment changes** (F-01): after a restored hit, changing a variable a dependency reads with
  `env!`/`option_env!` rebuilds that dependency. The wrapper writes rustc's `# env-dep:` records into
  the restored `.d` file, before any artifact is placed.
- **Caller remaps** (F-02): see *Cross-project sharing and path remapping*.
- **Module layout** (F-03): see the table above.

A proc macro that reads an environment variable while expanding is still not keyed (rustc reports
nothing about it); declare such variables in `RUST_CACHE_EXTRA_ENV_KEYS`.

### Cross-project sharing and path remapping (automatic since v0.3.7)

With debug information enabled, rustc embeds the Cargo **target directory** into some compiled
artifacts, so two projects compiling identical source produce **different bytes** (see
INC-2026-0001) and could never share a cache entry. Before v0.3.7 you had to avoid that yourself with
`RUSTFLAGS="--remap-path-prefix=$PWD=/build"`, and without it nothing was shared across projects. (From v0.3.8 that hand-written remap no longer shares across projects either; leave remapping to the wrapper.)

**Now the wrapper does it.** For every compilation it would cache (a dependency from the registry or
git), it finds the Cargo target directory and appends

```
--remap-path-prefix=<target dir>=/__rust_cache_target__
```

The target directory is the nearest directory above `--out-dir` that holds Cargo's `CACHEDIR.TAG`.
If there is none, it is the nearest one that holds Cargo's `.rustc_info.json` (since v0.5.0). Cargo writes
`CACHEDIR.TAG` only into a directory it creates. A target directory that already existed has no tag: one
made with `mkdir target`, restored by a CI cache step, or mounted as a container volume. Up to v0.4.0 such a
project therefore shared nothing (INC-2026-0006). Cargo writes `.rustc_info.json` into every target
directory it uses before it compiles the first crate, so these projects now share like any other.

so the same dependency compiled in any project yields the same bytes and the same cache key. Measured:
all 56 dependency artifacts of a five-crate project were byte-identical between two different project
locations.

What it does **not** touch:

- your own crates and any other workspace crate (they are never cached, so their debug information
  keeps your real paths);
- dependency **source** paths — a dependency is compiled from its own source directory, which is the
  same for every project, so debuggers still find dependency sources;
- a remap you supplied yourself (through `RUSTFLAGS` or otherwise): nothing is added, and since v0.3.8 your remap is **keyed exactly as written** (source side included). Your builds therefore reuse entries within one project, but two projects with different remap sources no longer share — that sharing was a wrong-reuse bug (F-02). Cross-project sharing comes only from the wrapper's own remap.

**What changes for you.** A dependency artifact path that points *into the target directory* (for
example a build script's `OUT_DIR`) reads `/__rust_cache_target__/...` in debug information. To make a
debugger map it back, `cargo shared-cache doctor` prints the exact setting:

```
auto-remap          on — /home/you/p/app/target => /__rust_cache_target__ (dependency crates only)
debugger            gdb: set substitute-path /__rust_cache_target__ /home/you/p/app/target
                    lldb: settings set target.source-map /__rust_cache_target__ /home/you/p/app/target
```

**Opting out.** `RUST_CACHE_NO_AUTO_REMAP=1` restores per-project keys exactly. `doctor` then shows
`auto-remap          off (RUST_CACHE_NO_AUTO_REMAP is set)`. If no target directory can be found the
wrapper adds nothing, the build is unaffected, and the dependency simply keeps its per-project key. With
`RUST_CACHE_VERBOSE=1` it says so, once per crate, before the crate's `hit`/`miss` line:

```
rust-cache-rustc: remap unavailable itoa (no Cargo target directory found above --out-dir)
```

One case still shares less. With `--target <triple>`, Cargo tags `<target>/<triple>` when it creates that
subdirectory. If both `<target>` and `<target>/<triple>` existed before Cargo ran, the wrapper finds
`<target>` instead, and those builds miss against projects whose triple directory Cargo created. They are
never wrong, only unshared.
`doctor` looks in `<working directory>/target`; run it from a project that has been built.

### Verifying correctness

```bash
RUST_CACHE_VERIFY=1 cargo build
```

(Verification applies the same remap to its scratch recompile, so it reports no false divergence under
automatic remapping.)

This covers own crates and C objects too when their settings are on (v0.8.0). Every hit is recompiled into a scratch directory and compared byte for byte. A divergence means the
build key missed an input; the wrapper prints `CACHE DIVERGENCE` and exits non-zero. Measured on the
v0.2.0 release: **38 hits verified, 0 divergences.**

## Observation commands

### `cargo shared-cache observe`

Runs a real `cargo build`, then reports how much of the resulting artifact content is duplicated.

```bash
cargo shared-cache observe                       # current directory
cargo shared-cache observe --path ../other       # another project
cargo shared-cache observe -- --release          # forward args to cargo build
cargo shared-cache observe -- --features full
```

| Flag | Meaning |
|---|---|
| `--path <dir>` | Project to observe (default `.`) |
| `-- <args>` | Everything after `--` is passed to `cargo build` unchanged |

The build's stderr and exit code are forwarded untouched. If the build fails, the observer reports
nothing and returns the failing exit code — it never masks a build error.

### `cargo shared-cache stats`

Two sections. Since v0.5.0 the first is read from the cache itself and needs no setup:

```bash
cargo shared-cache stats
```

```
Cache reuse (from the cache; all projects):
  entries                  1173  (9.4 GiB)
  used by ≥ 2 target dirs   812  (6.1 GiB)
  restores elsewhere       2431  (at least; counted once per target directory)
  restored, not compiled   18.2 GiB
  compile time avoided     at least 41m 12s  (known for 640 of 812 reused entries)

Machine-wide (0 observed project(s)):
  total artifact bytes             0 B
  unique content bytes             0 B
  potential saving                 0 B  (0.0%)
```

(Figures illustrative.)

| Line | Meaning |
|---|---|
| `entries` | Cache entries, and the disk they hold (allocated blocks, as `why`/`align` report) |
| `used by ≥ 2 target dirs` | Entries some other target directory restored, and their size |
| `restores elsewhere` | For each entry, the target directories other than the one that stored it. A target directory counts once per entry, however often it rebuilt, so this is a lower bound |
| `restored, not compiled` | Size of each reused entry times its other target directories: bytes those projects got from the cache instead of compiling. With hard links or reflinks they also took no extra disk |
| `compile time avoided` | The stored compilation's time times its other target directories. Recorded since v0.5.0, so older entries are left out and the line says how many are known; `unknown` when none are |

An empty or missing cache prints `no entries yet — build a project with the cache enabled`.

The second section, `Machine-wide`, is unchanged: duplication aggregated across every project measured
with `cargo shared-cache observe`. Content identical in several projects is counted once. Re-observing a
project replaces its earlier entry rather than double-counting it. It stays at `0 observed project(s)`
until you run `observe`; that does not mean the cache is unused.

### `cargo shared-cache doctor`

Reports the observation store location, its health, and the active mode.

```bash
cargo shared-cache doctor
```

## Reading the report

| Line | Meaning |
|---|---|
| `artifacts` | Physical files produced, and their total size |
| `unique content` | Distinct content among them |
| `duplication ratio` | `(total - unique) / total` |
| `potential saving` | Bytes a perfect content-addressed store would recover |
| `skipped (missing)` | Paths Cargo named that were not on disk |

**Hard links are counted once.** Two paths sharing a `(device, inode)` are one physical file, so
content the filesystem already shares is never reported as a saving opportunity. Without this the
tool would inflate its own results.

**Within-project duplication is normally 0%.** Cargo does not store the same content twice in one
`target/` for a single profile. The opportunity is between projects, which is why `stats` is the
interesting command.

## Storage

```
~/.cache/rust-cache/observations.sqlite
```

Respects `XDG_CACHE_HOME`. The store is an **index, not authority**: deleting it loses history but
never correctness, and the observer recreates it on the next run.

## Limitations at v0.1

- No caching, no build acceleration — that is v0.2.
- Only `cargo build` is observed (not `test`, `bench`, `check`).
- Artifact classification is by file extension.
- On Windows, `(device, inode)` is unavailable, so hard links are counted as distinct files.
