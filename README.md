# rust-shared-cache

**Compile each dependency once per machine, not once per project.**

Cargo shares crate *sources* across projects (`~/.cargo/registry`) but not the compiled *outputs*: every
project, checkout and worktree compiles `serde`, `tokio` or `regex` again and keeps its own copy in
`target/`. rust-shared-cache is a `rustc` wrapper that stores each compiled dependency once in
`~/.cache/rust-cache` and hard-links it into every project that needs the same build.

> **Status: beta (v0.9.0), for Linux and macOS.** It is tested on every change, but few people outside the
> project have used it yet. If a build misbehaves, `RUST_CACHE_DISABLE=1` turns the cache off for that
> build; please [open an issue](https://github.com/olivierdevelops/rust-shared-cache/issues).

## Who it is for

- You build **several checkouts, worktrees or projects on one Linux or macOS machine** that share dependencies.
- You run `cargo clean`, switch branches, or move `CARGO_TARGET_DIR`, and are tired of recompiling
  dependencies that did not change.
- You are short on disk and have many `target/` directories.

It is **not** for CI fleets or shared remote caches. Use [sccache](https://github.com/mozilla/sccache)
there.

## What to expect

Measured on eight public Rust projects in ten checkouts (ripgrep 15.0.0 and 15.2.0, fd, bat 0.25.0 and
0.26.1, hyperfine, just, tokei, mdbook, mini-redis), rustc 1.96 on Linux, debug builds without
incremental compilation (`CARGO_INCREMENTAL=0`), each tool with its own empty local cache. Seconds are
totals over the ten, the mean of two runs in opposite tool order on 2026-12-27 (TEST-2026-0029).
"Both settings" is `RUST_CACHE_C=1` and `RUST_CACHE_WORKSPACE=1`, which are off by default:

| Situation (all ten checkouts) | Stock Cargo | rust-shared-cache 0.9.0 | rust-shared-cache 0.9.0, both settings | sccache 0.21 | sccache 0.21, `SCCACHE_BASEDIRS` | kache 2.5.1 |
|---|---:|---:|---:|---:|---:|---:|
| Rebuild after `cargo clean` | 107 s | 58 s (1.8×) | 23 s (4.7×) | 33 s (3.3×) | 35 s (3.1×) | **6.6 s (16×)** |
| Second checkout, at another path | 106 s¹ | 62 s (1.7×) | 38 s (2.8×) | 86 s (1.2×) | 42 s (2.5×) | **14 s (7.8×)** |
| Same checkout, new target directory | 106 s | 61 s (1.8×) | 23 s (4.6×) | 86 s (1.2×) | 39 s (2.7×) | **13 s (8.0×)** |
| First build, empty cache | 107 s | 106 s | 113 s | 125 s | 124 s² | 116 s |
| Disk for two target directories of all ten | 9.28 GiB | 6.71 GiB | **6.57 GiB** | 10.26 GiB | 10.06 GiB | 11.55 GiB |

¹ Stock Cargo's time for a new target directory: it reuses nothing in either case.
² One run; another program was using the machine during the other (155 s).

Every build succeeded. In an ordinary incremental dev build your own crates are not cached, so there
`RUST_CACHE_WORKSPACE` adds nothing. On Rust 1.101 the cache restores the same dependency compiles as on
1.96.

On macOS (GitHub's Apple-silicon runner, Rust 1.96, mean of three runs; TEST-2026-0019 in the project's records):

| Project | Rebuild after `cargo clean` | New location | Disk for two copies (free space used) |
|---|---:|---:|---:|
| fd | 14.0 s → 4.6 s (3.1×) | 16.9 s → 5.8 s (2.9×) | 0.29 → 0.18 GiB |
| bat | 64.6 s → 36.8 s (1.8×) | 71.1 s → 44.8 s (1.6×) | 1.29 → 0.99 GiB |
| ripgrep | 12.1 s → 6.2 s (1.9×) | 11.1 s → 6.1 s (1.8×) | 0.37 → 0.25 GiB |

Every hit was checked against a real compile there (468 hits, no difference). Linked binaries are not
cached on macOS (the linker makes them differ on every link), so the gain is a little smaller than on Linux.

What the tools cache differs, and that explains most of the gap:

- **kache** caches every rustc call, including your own crates and the linking of binaries, and the
  C/C++ that build scripts compile (the `cc` crate, from version 1.2.66, sends it through kache when kache
  is `RUSTC_WRAPPER`). It rewrites paths so a new location hits; a rebuild after `cargo clean` hardly compiles anything. Its outputs are not
  byte-identical to a normal build (a restored ripgrep binary works, but differs from stock Cargo's in the
  same directory), and it used the most disk here.
- **sccache** caches every rustc call it can, including your own crates, and the C/C++ that build
  scripts compile (the `cc` crate sends it through sccache when sccache is `RUSTC_WRAPPER`). Its keys include paths, so a new location partly misses unless `SCCACHE_BASEDIRS` lists
  the directories to strip.
- **rust-shared-cache** caches dependencies' Rust by default. Your own crates and the C that build scripts
  compile are opt-in. Its outputs are byte-identical to a normal build (every hit can be checked with
  `RUST_CACHE_VERIFY=1`), and it hard-links them into each `target/` instead of copying, so it is the only
  tool here that uses less disk than stock Cargo.

- **Faster rebuilds.** The speedup depends on how much of your build is Rust dependencies. By default
  build scripts, the C they compile and your own crates are not cached, which is why sccache and kache
  are faster after `cargo clean`.
- **More, if you ask for it (v0.8.0).** `RUST_CACHE_C=1` adds the C and C++ compiled by build scripts, in
  any checkout (fd after `cargo clean`: 31 s → 10 s with both settings). `cargo shared-cache enable --c`
  turns it on for every project (v0.9.0).
  `RUST_CACHE_WORKSPACE=1` adds your own crates in release and other non-incremental builds, for the same
  directory only. The [manual](docs/manuals/man-2026-0001-user-manual.md) shows how to set up both.
- **A new location keeps working** with no configuration. A second checkout or worktree reuses the
  first one's dependencies. sccache needs `SCCACHE_BASEDIRS` for that.
- **Less disk.** Each extra copy of a project costs a fraction of a full `target/`, and `trim` keeps
  each `target/` from growing (on one busy project here it would free 41 GiB).

## Quick start

You need Linux or macOS and Rust 1.89 or newer (tested with 1.89, 1.96, 1.100 and 1.101), installed with
[rustup](https://rustup.rs). With a `cargo` from another source, such as a Linux distribution's package,
also set `export CARGO_HOME="$HOME/.cargo"` in your shell; without it v0.9.0 builds correctly but caches
no dependencies (`RUST_CACHE_VERBOSE=1` shows `uncacheable (workspace-local)`).

**1. Install**, in one of two ways. It is not on crates.io yet.

*Download* the programs for Linux x86_64 or macOS on Apple silicon from the
[releases page](https://github.com/olivierdevelops/rust-shared-cache/releases), or in a terminal:

```bash
target=x86_64-unknown-linux-gnu     # on an Apple-silicon Mac: target=aarch64-apple-darwin
curl -fLO "https://github.com/olivierdevelops/rust-shared-cache/releases/download/v0.9.0/rust-shared-cache-v0.9.0-$target.tar.gz"
tar -xzf "rust-shared-cache-v0.9.0-$target.tar.gz"
mv "rust-shared-cache-v0.9.0-$target"/cargo-shared-cache "rust-shared-cache-v0.9.0-$target"/rust-cache-* ~/.cargo/bin/
```

Each release also has a `SHA256SUMS` file to check the download against. The Linux programs need glibc
2.39 or newer; on an older system, build from source.

*Or build from source* (this needs a C compiler):

```bash
git clone https://github.com/olivierdevelops/rust-shared-cache && cd rust-shared-cache
cargo install --path . --locked
```

**2. Turn it on:**

```bash
cargo shared-cache enable           # sets build.rustc-wrapper in ~/.cargo/config.toml
cargo build                         # in any project, as usual; dependencies are now stored and reused

cargo shared-cache enable --c       # optional: also cache the C and C++ that build scripts compile
```

`enable` keeps everything else in your Cargo config and writes a backup next to it. It refuses to replace
another wrapper (such as sccache) unless you pass `--force`. Build two projects that share dependencies
and the second one restores them instead of compiling.

To see what is happening, run any build with `RUST_CACHE_VERBOSE=1`. Each dependency then prints
`rust-cache-rustc: hit <crate>` or `rust-cache-rustc: miss <crate>`.

## Commands

| Command | What it does |
|---|---|
| `cargo shared-cache enable [--c] [--force]` | Turn the cache on for every project; `--c` adds the C and C++ compiled by build scripts |
| `cargo shared-cache disable [--c]` | Turn it off; the cache itself is kept. `--c` turns off only the C part |
| `cargo shared-cache doctor` | Version, whether the wrapper is enabled, filesystem support, cache size, gc state |
| `cargo shared-cache gc [--dry-run] [--max-size 30GB] [--older-than-days 90]` | Shrink the cache now (it also runs automatically) |
| `cargo shared-cache trim [PATH]... [--dry-run] [--older-than-days 2] [--json]` | Remove superseded build outputs, old incremental data and old test scratch from target directories; the current build stays (it also runs automatically) |
| `cargo shared-cache why <crate>` | Why a crate is stored in more than one variant |
| `cargo shared-cache align` | Which differences between projects cost the most duplicate disk |
| `cargo shared-cache stats` | What the cache has saved: entries reused by other projects, bytes restored instead of compiled, compile time avoided. Below that, duplication measured by `observe` |
| `cargo shared-cache observe` | Measure duplication in one project without changing its build |

## Configuration

Everything works without configuration. These environment variables change the defaults:

| Variable | Effect |
|---|---|
| `RUST_CACHE_DISABLE=1` | **Kill switch.** The wrapper calls `rustc` directly and touches no cache file |
| `RUST_CACHE_VERBOSE=1` | Print `hit` / `miss` / `uncacheable (<reason>)` for every compilation |
| `RUST_CACHE_MAX_SIZE=20GB` | Size limit for automatic and manual `gc` (default 30GB) |
| `RUST_CACHE_MAX_AGE_DAYS=30` | Drop entries unused for this long (default 90; 0 disables) |
| `RUST_CACHE_NO_AUTO_GC=1` | Never start `gc` (or `trim`) automatically |
| `RUST_CACHE_NO_AUTO_TRIM=1` | Let the automatic `gc` leave target directories alone |
| `RUST_CACHE_TRIM_AFTER_DAYS=7` | How long `trim` keeps replaced builds and test scratch nobody uses (default 2) |
| `RUST_CACHE_WORKSPACE=1` | Also cache your own crates in non-incremental builds (v0.8.0) |
| `RUST_CACHE_C=1` | Also cache C and C++ compiled by build scripts; `cargo shared-cache enable --c` sets it and the compilers it needs (v0.9.0) |
| `RUST_CACHE_READ_ONLY=1` | Use the cache but never add to it |
| `RUST_CACHE_VERIFY=1` | Recompile every hit and compare bytes (slow; for checking the cache) |
| `XDG_CACHE_HOME` | The cache lives in `$XDG_CACHE_HOME/rust-cache` (default `~/.cache/rust-cache`) |

The [manual](docs/manuals/man-2026-0001-user-manual.md) lists every variable.

## The cache stays bounded

After a build stores something new, the wrapper starts `cargo shared-cache gc` in the background, at most
once a day.
- It removes entries no project uses until the cache is under 30 GB, and drops anything unused for
  90 days.
- Entries still linked from a `target/` directory are not counted against the limit, because deleting
  them would free nothing.
- The same run trims every `target/` directory the cache has served (v0.6.0). Cargo never deletes the
  outputs of a build that a newer build replaced, or the scratch folders tests leave in `target/tmp`, so
  a busy project's `target/` grows to tens of GB. `trim` removes those once nothing has used them for 2
  days. The newest build of everything stays, so your current configuration never recompiles. It skips a
  profile while Cargo is building in it.
- The last run's report is in `~/.cache/rust-cache/gc/last-run.log`, and `doctor` shows when it ran.

## Safety

- **A wrong artifact is a bug, not a tradeoff.** The key covers the compiler, every argument, every
  source file rustc reports reading, and every environment variable it reports. A changed input means a
  recompile. `RUST_CACHE_VERIFY=1` re-checks hits byte for byte; on the ten-project corpus, 1,096
  verified hits had 0 divergences.
- **It never breaks a build.** If the wrapper hits an internal error, it prints one line,
  `rust-cache-rustc: internal error (…); compiling without the cache`, and runs plain `rustc`.
- **Every restore is checked.** Each stored file's BLAKE3 digest is checked before it is restored. A
  modified entry is discarded and the crate recompiled.

### Filesystem notes

- **Hard links need one filesystem.** If `~/.cache` and your projects are on different filesystems, the
  cache copies instead of linking. That is still faster, but saves no disk. `doctor` shows
  `same-device=false` and `materialization copy`. Move the cache with `XDG_CACHE_HOME` to fix it.
- **btrfs and XFS** use reflinks (copy-on-write clones) when cache and project are on different
  subvolumes or hard links are otherwise unavailable.
- **Editing restored files in place.** A restored dependency in `target/` is the same file as the cache
  entry and as the copy in every other project that restored it. A tool that rewrites such a file in
  place changes it for every project. The digest check refuses that entry on the next restore, but a
  project that already restored it keeps the edited file until that crate is rebuilt. If you use such a
  tool, set `RUST_CACHE_MATERIALIZE=copy`.

## Compared with sccache, kache, and one shared `CARGO_TARGET_DIR`

| | rust-shared-cache | sccache 0.21 (local disk) | kache 2.5.1 (local) | one shared `CARGO_TARGET_DIR` |
|---|---|---|---|---|
| What is cached | dependencies' rustc outputs; opt-in: your own crates (non-incremental), C/C++ from build scripts (`enable --c`) | every cacheable rustc call, and C/C++ from build scripts (`cc` crate) | every rustc call, including your own crates and linked binaries, and C/C++ from build scripts (`cc` ≥ 1.2.66) | everything, while flags and features agree |
| Same dependency in another project, checkout or worktree | reused (paths are not in the key) | partly missed (here 925 of 1,697 restored in a second checkout) unless `SCCACHE_BASEDIRS` lists the directories | reused (paths rewritten) | reused only while every project agrees on features and flags; otherwise rebuilt and overwritten |
| Output of a hit | byte-identical to a normal build; `RUST_CACHE_VERIFY=1` checks it | — | differs from a normal build (paths) | — |
| Disk | one copy, hard-linked into each `target/` | a second copy in its cache, plus every `target/` | a second copy in its cache, plus every `target/` | one directory |
| Two builds at once | independent | independent | independent | the second waits for the first's lock |
| Old builds in `target/` | removed by `trim` (daily) | stay | stay | stay |
| Remote or CI cache | no | yes | yes | no |

Measured figures are in "What to expect" above.

## Limits

- **Linux and macOS.** Windows works and passes the tests, but is not supported yet: returning to a
  checkout after building another can recompile proc-macros and the crates that use them.
- **Local only**: no remote or shared cache, no CI cache.
- **Build scripts always run.** The C and C++ they compile is cached only after `cargo shared-cache
  enable --c`, in builds for this machine (gcc and clang, not MSVC). `configure` and `make` still run, so kache,
  which restores whole build-script runs, stays faster on projects such as fd.
- **Your own crates are cached only with `RUST_CACHE_WORKSPACE=1`**, only in non-incremental builds, and
  only for the same directory. Ordinary dev builds compile them as usual.
- **A proc macro that reads environment variables itself** (`std::env::var` during expansion) is not
  keyed. rustc does not report that read.
- **Switching between checkouts recompiles a few crates once.** With hard links (the default on one
  disk), building checkout B makes A's next build recompile A's own crates that depend on files B's
  build had to update. Since v0.5.3, build scripts no longer re-run: a checkout gets its own copy of a
  build script's inputs when they need a newer time (bat: 136 MB). `RUST_CACHE_MATERIALIZE=copy` avoids it, at the
  cost of disk sharing. See the manual, "Several checkouts and worktrees".

## Troubleshooting and bug reports

1. Run the failing build again with `RUST_CACHE_DISABLE=1`. If it still fails, the cache is not the
   cause.
2. Run `cargo shared-cache doctor` and keep the output.
3. Run the build with `RUST_CACHE_VERBOSE=1` and keep the `rust-cache-rustc:` lines.
4. Open an issue with both, using the bug-report template. Remove anything private: `doctor` prints
   paths under your home directory.

## Uninstall

```bash
cargo shared-cache disable          # remove what `enable` added to ~/.cargo/config.toml
cargo uninstall rust-shared-cache   # if you downloaded it: rm ~/.cargo/bin/{cargo-shared-cache,rust-cache-rustc,rust-cache-cc,rust-cache-cxx}
rm -rf ~/.cache/rust-cache          # the cache itself
```

Projects keep working. Their next build compiles normally.

## Documentation

- [Manual](docs/manuals/man-2026-0001-user-manual.md): commands, configuration, upgrading, storage
- [CHANGELOG](CHANGELOG.md): every release, with what changed and what was measured
- [Release notes](docs/releases/): one per release, with how it was tested
- [Demos](docs/demos/): scripted runs with their recorded output

Document IDs such as TEST-2026-0008 or PROP-2026-0014 refer to the maintainers' engineering record
(proposals, plans, test records, reports), which is not published.

## Development

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

This is a VHCO project. The design lives in `vhco-contract.json` and is approved before code is written.
`src/` holds the five VHCO folders: `domain/`, `features/`, `io/`, `infra/`, `orchestrator/`. CI also runs
`vhco validate .` and `vhco sync .` (vhco 1.7.1, in `tools/`); both must stay green. Every change goes
through a proposal, approval, plan, tests and a release note.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT),
at your option.
