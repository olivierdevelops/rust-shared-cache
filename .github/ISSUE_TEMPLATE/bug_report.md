---
name: Bug report
about: A build failed, produced a wrong result, or the cache misbehaved
labels: bug
---

<!--
Before filing: run the same build with RUST_CACHE_DISABLE=1.
If it still fails, the cache is not the cause.

Remove anything private before posting. `doctor` and verbose logs
print paths under your home directory.
-->

## What happened

<!-- What you ran, what you expected, what you saw instead. -->

## Does it happen with the cache off?

- [ ] The build succeeds with `RUST_CACHE_DISABLE=1`
- [ ] The build also fails with `RUST_CACHE_DISABLE=1`

## `cargo shared-cache doctor`

<!-- Run it in the project directory and paste the whole output. -->

```text

```

## Versions

```text
$ cargo -V

$ rustc -V

$ uname -sr

```

## Verbose build log

<!-- The `rust-cache-rustc:` lines from the failing build, run with RUST_CACHE_VERBOSE=1:
     RUST_CACHE_VERBOSE=1 cargo build 2>&1 | grep rust-cache-rustc -->

```text

```

## Steps to reproduce

<!-- A public repository or a minimal Cargo project helps most. -->
