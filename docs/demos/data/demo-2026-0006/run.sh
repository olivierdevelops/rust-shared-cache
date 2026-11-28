#!/usr/bin/env bash
# DEMO-2026-0006 (v0.4.0 features), run against the installed release. Sandbox only:
# its own CARGO_HOME for enable/disable, its own XDG_CACHE_HOME; ~/.cargo/config.toml is never touched.
# Usage: run.sh <empty-scratch-dir>
set -u
D="$1"; mkdir -p "$D"; cd "$D" || exit 1
export PATH="$HOME/.cargo/bin:$PATH" CARGO_NET_OFFLINE=true RUST_CACHE_NO_AUTO_GC=1
san() { sed "s|$D|<tmp>|g; s|$HOME|~|g"; }
show() { echo "\$ $*" | san; "$@" > "$D/.out" 2>&1; local rc=$?; san < "$D/.out"; echo "[exit $rc]"; echo; }
echo "### W1 enable / disable"
mkdir -p home; export CARGO_HOME_DEMO="$D/home"
show env CARGO_HOME="$D/home" cargo shared-cache enable
show cat home/config.toml
show env CARGO_HOME="$D/home" cargo shared-cache enable
printf '[build]\nrustc-wrapper = "sccache"\n' > home/config.toml
show env CARGO_HOME="$D/home" cargo shared-cache enable
show env CARGO_HOME="$D/home" cargo shared-cache enable --force
show env CARGO_HOME="$D/home" cargo shared-cache disable
show cat home/config.toml
echo "### W2 an internal failure never fails the build"
cargo new -q app && (cd app && cargo add -q itoa@1 >/dev/null 2>&1)
cd app
show env RUSTC_WRAPPER="$HOME/.cargo/bin/rust-cache-rustc" XDG_CACHE_HOME="$D/cache" RUST_CACHE_FAULT_INJECT=panic cargo build -q
show ./target/debug/app
cd "$D"
echo "### W3 doctor: version, wrapper, automatic gc"
show env -u RUST_CACHE_NO_AUTO_GC XDG_CACHE_HOME="$D/cache" cargo shared-cache doctor
echo "### W4 gc limits from the environment"
show env XDG_CACHE_HOME="$D/cache" RUST_CACHE_MAX_SIZE=1MB cargo shared-cache gc --dry-run
show env XDG_CACHE_HOME="$D/cache" RUST_CACHE_MAX_SIZE=lots cargo shared-cache gc --dry-run
