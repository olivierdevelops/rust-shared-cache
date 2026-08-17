# Manual — rust-shared-cache v0.1.0

**Version:** 0.1.0 (artifact observer)
**This version measures; it does not cache.**

## Commands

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
