# rust-shared-cache

**Compile each dependency once per machine, not once per project.**

Cargo shares crate *sources* across projects (`~/.cargo/registry`) but not the compiled *outputs*: every
project, checkout and worktree compiles `serde`, `tokio` or `regex` again and keeps its own copy in
`target/`. rust-shared-cache is a `rustc` wrapper that stores each compiled dependency once in
`~/.cache/rust-cache` and hard-links it into every project that needs the same build.

## Who it is for

- You build **several checkouts, worktrees or projects on one Linux machine** that share dependencies.
- You run `cargo clean`, switch branches, or move `CARGO_TARGET_DIR`, and are tired of recompiling
  dependencies that did not change.
- You are short on disk and have many `target/` directories.

It is **not** for CI fleets or shared remote caches. Use [sccache](https://github.com/mozilla/sccache)
there.

## What to expect

Measured on ten public Rust projects (ripgrep, fd, bat, mdbook, just, tokei, hyperfine, mini-redis)
with rustc 1.96 on Linux, debug builds, against stock Cargo and sccache 0.17
(TEST-2026-0008):

| Situation | Stock Cargo | rust-shared-cache | sccache |
|---|---:|---:|---:|
| First build of all ten (empty cache) | 102.6 s | 104.4 s (+2%) | 138.1 s (+35%) |
| Rebuild after `cargo clean` | 104.5 s | **58.7 s (1.8×)** | 54.0 s (1.9×) |
| Same projects built in a new location | 104.5 s | **59.3 s (1.8×)** | 149.2 s (0.7×) |
| Disk for two copies of all ten | ≈ 9.3 GiB | **5.8 GiB** | 10.9 GiB |

These are from one run. A repeat at the same machine speed agreed within 3%, and the hit counts
were identical in all six runs.

- **Faster rebuilds.** The speedup depends on how much of your build is Rust dependencies. Build
  scripts, C code compiled by build scripts, linking and your own crates are not cached.
- **A new location keeps working.** A second checkout or worktree reuses the first one's dependencies.
  sccache's keys include the path, so it does not.
- **Less disk.** Each extra copy of a project costs a fraction of a full `target/`.

## Quick start

Install from source (Linux, Rust 1.85 or newer). It is not on crates.io yet:

```bash
git clone <this repository> rust-shared-cache && cd rust-shared-cache
cargo install --path . --locked     # installs `cargo shared-cache` and the wrapper `rust-cache-rustc`
cargo shared-cache enable           # sets build.rustc-wrapper in ~/.cargo/config.toml
cargo build                         # in any project, as usual; dependencies are now stored and reused
```

`enable` keeps everything else in your Cargo config and writes a backup next to it. It refuses to replace
another wrapper (such as sccache) unless you pass `--force`. Build two projects that share dependencies
and the second one restores them instead of compiling.

To see what is happening, run any build with `RUST_CACHE_VERBOSE=1`. Each dependency then prints
`rust-cache-rustc: hit <crate>` or `rust-cache-rustc: miss <crate>`.

## Commands

| Command | What it does |
|---|---|
| `cargo shared-cache enable [--force]` | Turn the cache on for every project |
| `cargo shared-cache disable` | Turn it off; the cache itself is kept |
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

## Compared with sccache, and with one shared `CARGO_TARGET_DIR`

| | rust-shared-cache | sccache (local disk) | one shared `CARGO_TARGET_DIR` |
|---|---|---|---|
| Same dependency in another project, checkout or worktree | reused (paths are not in the key) | missed: its keys include the path | reused only while every project agrees on features and flags; otherwise rebuilt and overwritten |
| Disk | one copy, hard-linked into each `target/` | a second copy in its cache, plus every `target/` | one directory |
| Two builds at once | independent | independent | the second waits for the first's lock |
| Old builds in `target/` | removed by `trim` (daily) | stay | stay |
| C compiled by build scripts | not cached | cached | not rebuilt while unchanged |
| Remote or CI cache | no | yes | no |

Measured figures are in "What to expect" above.

## Limits

- **Linux only** for now. macOS and Windows are not supported.
- **Local only**: no remote or shared cache, no CI cache.
- **Only `rustc` is cached.** Build-script runs and C/C++ code compiled by build scripts (`cc`, `cmake`)
  run every time. For projects dominated by C builds (jemalloc, libgit2), sccache does better.
- **Your own crates are not cached.** Workspace members are always compiled: they change too often to
  be worth storing.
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
cargo shared-cache disable          # remove build.rustc-wrapper from ~/.cargo/config.toml
cargo uninstall rust-shared-cache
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
