# Manual — rust-shared-cache v0.3.0

**Version:** 0.3.0 (observer + invocation cache + link materialization and garbage collection)

v0.1 measured duplication. **v0.2 caches compiler output and makes builds faster.**

## Caching builds (v0.2)

The cache works through Cargo's `RUSTC_WRAPPER`:

```bash
export RUSTC_WRAPPER=/path/to/rust-cache-rustc
cargo build                       # dependencies are cached and restored
```

| Environment variable | Effect |
|---|---|
| `RUST_CACHE_VERBOSE=1` | Report each `hit`, `miss` and `uncacheable` decision |
| `RUST_CACHE_VERIFY=1` | Recompile every hit and byte-compare it; fail loudly on divergence |
| `RUST_CACHE_READ_ONLY=1` | Consume the cache but never write to it (for CI) |
| `RUST_CACHE_DISABLE=1` | Bypass the cache entirely; behave as bare rustc |
| `RUST_CACHE_MATERIALIZE=` | Force `hardlink`, `reflink` or `copy` instead of automatic selection |

### Disk sharing (v0.3)

Restored artifacts are placed into `target/` by **hard link** where possible, so the bytes exist once
on disk no matter how many projects use them. Measured across three projects sharing a dependency:
**22.1% less total physical disk** than stock Cargo, counting the global cache.

Selection is automatic and probed, never assumed:

| Order | Strategy | When |
|---|---|---|
| 1 | hard link | cache and `target/` are on one device — consumes no extra blocks |
| 2 | reflink | filesystem supports copy-on-write (btrfs, XFS) |
| 3 | copy | always available |

**One consequence to know about:** a hard-linked artifact shares an inode with a read-only cache
object, so a tool that rewrites an artifact *in place* gets a permission error rather than silently
corrupting the copy every other project sees. That is the safe failure. If your pipeline rewrites
artifacts, use `RUST_CACHE_MATERIALIZE=copy`. `cargo shared-cache doctor` warns about this whenever
hard links are active.

### Bounding the cache

```bash
cargo shared-cache gc --dry-run                      # report only, deletes nothing
cargo shared-cache gc --max-size 20GB
cargo shared-cache gc --older-than-days 30
```

Collection removes unreachable entries first, then entries older than the age limit, then the
least-recently-used until the size cap is met — and stops as soon as it is, so nothing is discarded
that did not have to be. `--dry-run` produces the identical plan without deleting anything.

### Diagnosing

```bash
cargo shared-cache doctor
```

```
cache directory     /home/you/.cache/rust-cache
filesystem          same-device=true hardlink=true reflink=false
materialization     hardlink
entries             3 (39.6 MiB)
```

### What is cached, and what is not

| Kind | Cached | Why |
|---|---|---|
| Registry and git dependencies | **Yes** | Stable, expensive, shared between projects |
| Workspace-local crates | No | They change constantly; Cargo's incremental mode already covers them |
| Units built with `-C incremental` | No | Mutable per-project compiler state |
| Capability probes (`-vV`, `--print`) | No | Not compilations |
| Invocations with an unrecognised flag | No | A flag we cannot interpret may change the output, so we refuse to guess |
| Compilations faster than 250 ms | No | Hashing costs more than recompiling |
| `.d` dependency-info files | No | They record absolute paths; regenerated per project on restore |

Every refusal is reported with a typed reason under `RUST_CACHE_VERBOSE=1`.

### Cross-project sharing requires path remapping

With debug information enabled, rustc embeds the output directory into compiled artifacts, so two
projects compiling identical source produce **different bytes** (see INC-2026-0001). The cache keys
on the output directory unless you remap paths:

```bash
export RUSTFLAGS="--remap-path-prefix=$PWD=/build"
```

Each project must remap **its own root** onto the **same** destination string. Without it, caching
still works and still helps — it is confined to one project, which covers `cargo clean` and
branch-switch rebuilds (measured 5.7×–6.3× faster).

### Verifying correctness

```bash
RUST_CACHE_VERIFY=1 cargo build
```

Every hit is recompiled into a scratch directory and compared byte for byte. A divergence means the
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

Duplication aggregated across every project observed on this machine. Content identical in several
projects is counted once, which is what makes this the cross-project figure.

```bash
cargo shared-cache stats
```

Re-observing a project replaces its earlier entry rather than double-counting it.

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
