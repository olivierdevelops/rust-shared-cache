# rust-shared-cache

**Global compilation caching and content deduplication for Cargo.**

Cargo shares crate *sources* globally (`~/.cargo/registry`) but not compiled *outputs*. Every project
on your machine recompiles and re-stores the same dependency artifacts, so N projects sharing a
dependency set pay N times in both compile time and disk.

This project is building the missing layer. It is being developed in measured increments, and each
increment ships only what has been demonstrated.

---

## Status: v0.1.0 — artifact observer

**This version does not cache anything and does not speed up any build.** It measures.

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
| **v0.1** | **Artifact observer** | **E4: duplication ≥ 20% — passed at 32.2%** |
| v0.2 | Exact rustc invocation cache (`RUSTC_WRAPPER`) | Speedup demonstrated; zero byte-divergences under `--verify-cache-hit` |
| v0.3 | Content-addressed object store | Realized dedup within 10 points of E4's potential |
| v0.4 | Hard-link / reflink materialization | Union physical disk < 90% of stock |

Full design: PROPOSAL-2026-0001.

## Documentation

- [Manual](docs/manual.md) — commands and configuration
- Architecture — layers and the VHCO structure
- File layout — on-disk formats
- Proposal — the full design and its 14 experiments
- E4 report — the duplication measurement
- [Release notes](docs/releases/release-v0.1.0.md) · [Demo](docs/demos/demo-v0.1.0.md)

## Development

```bash
cargo test                  # 31 tests
cargo clippy --all-targets -- -D warnings
vhco validate .             # architecture gate
vhco sync .                 # code matches the design contract
```

This is a VHCO project: the design lives in `vhco-contract.json` and is approved before
code is written. `src/` holds the five VHCO folders — `domain/`, `features/`, `io/`, `infra/`,
`orchestrator/`.

## License

MIT OR Apache-2.0
