#!/usr/bin/env bash
# DEMO-2026-0007 (v0.5.0 features), against the installed release and, for contrast, a v0.4.0
# wrapper given as $2. Sandbox cache only. Usage: run.sh <empty-scratch-dir> <dir-with-v0.4.0-rust-cache-rustc>
set -u
D="$1"; OLD="$2"; mkdir -p "$D"; cd "$D" || exit 1
export PATH="$HOME/.cargo/bin:$PATH" CARGO_NET_OFFLINE=true RUST_CACHE_NO_AUTO_GC=1
NEW="$HOME/.cargo/bin/rust-cache-rustc"
san() { sed "s|$D|<tmp>|g; s|$HOME|~|g"; }
show() { echo "\$ $*" | san; "$@" > "$D/.out" 2>&1; local rc=$?; san < "$D/.out"; echo "[exit $rc]"; echo; }
counts() { grep -o 'rust-cache-rustc: [a-z ]*' | sed 's/ [a-z_]*$//' | sort | uniq -c; }
for p in first second third; do cargo new -q $p && (cd $p && cargo add -q itoa@1 memchr@2 >/dev/null 2>&1); done
echo "### W1 a target directory that already existed shares (INC-2026-0006)"
echo "\$ (cd first && cargo build)                 # stores the dependencies"
(cd first && env RUSTC_WRAPPER="$NEW" XDG_CACHE_HOME="$D/cache" RUST_CACHE_VERBOSE=1 cargo build -q 2>&1 | counts); echo
echo "\$ mkdir second/target && (cd second && cargo build)   # v0.4.0 wrapper"
mkdir second/target; (cd second && env RUSTC_WRAPPER="$OLD/rust-cache-rustc" XDG_CACHE_HOME="$D/cache" RUST_CACHE_VERBOSE=1 RUST_CACHE_READ_ONLY=1 cargo build -q 2>&1 | counts); echo
echo "\$ rm -rf second/target && mkdir second/target && (cd second && cargo build)   # v0.5.x wrapper"
rm -rf second/target; mkdir second/target; (cd second && env RUSTC_WRAPPER="$NEW" XDG_CACHE_HOME="$D/cache" RUST_CACHE_VERBOSE=1 cargo build -q 2>&1 | counts); echo
echo "\$ ls second/target/CACHEDIR.TAG second/target/.rustc_info.json"
ls second/target/CACHEDIR.TAG second/target/.rustc_info.json 2>&1 | san; echo
echo "### W2 when no target directory can be found, verbose output says why"
mkdir -p ch/registry/src/index.example-0000/demo-0.1.0/src loose
echo 'pub fn answer() -> u32 { 42 }' > ch/registry/src/index.example-0000/demo-0.1.0/src/lib.rs
show env CARGO_HOME="$D/ch" XDG_CACHE_HOME="$D/cache" RUST_CACHE_VERBOSE=1 "$NEW" rustc --crate-name demo --edition=2021 --crate-type lib "$D/ch/registry/src/index.example-0000/demo-0.1.0/src/lib.rs" --emit=dep-info,metadata,link --out-dir "$D/loose"
echo "### W3 what the cache saved"
(cd third && env RUSTC_WRAPPER="$NEW" XDG_CACHE_HOME="$D/cache" cargo build -q 2>/dev/null)
show env XDG_CACHE_HOME="$D/cache" cargo shared-cache stats
