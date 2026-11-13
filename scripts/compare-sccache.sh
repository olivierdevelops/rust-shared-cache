#!/usr/bin/env bash
# E9: sccache vs rust-shared-cache vs stock. Time AND union physical disk.
# E9 (RPT-2026-0005): three-way comparison of stock cargo, sccache, and this wrapper,
# on both warm-build time and union physical disk. Requires sccache on PATH.
# Usage: compare-sccache.sh [n_projects]   — results recorded in RPT-2026-0009.
# RPT-2026-0005 gated the next product claim on this comparison.
set -u
W=~/Documents/projects/rust-global-shared-cache/target/release/rust-cache-rustc
DEPS='clap = { version = "4", features = ["derive"] }
serde = { version = "1", features = ["derive"] }'
NPROJ="${1:-5}"
mkproj() { for i in $(seq 1 $NPROJ); do mkdir -p "$1/p$i/src"
  printf '[package]\nname="p%s"\nversion="0.1.0"\nedition="2021"\n\n[dependencies]\n%s\n' "$i" "$DEPS" > "$1/p$i/Cargo.toml"
  printf 'fn main(){println!("ok");}\n' > "$1/p$i/src/main.rs"; done; }

echo "### STOCK ###"
R=$(mktemp -d); mkproj "$R"
for i in $(seq 1 $NPROJ); do
  t0=$(date +%s%N); ( cd "$R/p$i" && cargo build >/dev/null 2>&1 ); t1=$(date +%s%N)
  echo "stock p$i $(( (t1-t0)/1000000 ))ms"
done
echo "stock union_kb=$(du -sk $R | cut -f1)"
rm -rf "$R"

echo "### SCCACHE ###"
R=$(mktemp -d); mkproj "$R"
export SCCACHE_DIR="$R/sccache" SCCACHE_CACHE_SIZE=20G
sccache --stop-server >/dev/null 2>&1
sccache --start-server >/dev/null 2>&1
for i in $(seq 1 $NPROJ); do
  t0=$(date +%s%N); ( cd "$R/p$i" && RUSTC_WRAPPER=$(command -v sccache) cargo build >/dev/null 2>&1 ); t1=$(date +%s%N)
  echo "sccache p$i $(( (t1-t0)/1000000 ))ms"
done
sccache --show-stats 2>/dev/null | grep -E 'Cache hits|Cache misses|Cache size' | head -4
echo "sccache union_kb=$(du -sk $R | cut -f1)"
sccache --stop-server >/dev/null 2>&1
rm -rf "$R"

echo "### RUST-SHARED-CACHE (remapped) ###"
R=$(mktemp -d); mkdir -p "$R/cache"; mkproj "$R"
for i in $(seq 1 $NPROJ); do
  t0=$(date +%s%N)
  ( cd "$R/p$i" && RUSTFLAGS="--remap-path-prefix=$R/p$i=/build" RUSTC_WRAPPER=$W \
      XDG_CACHE_HOME=$R/cache cargo build >/dev/null 2>&1 )
  t1=$(date +%s%N); echo "rsc p$i $(( (t1-t0)/1000000 ))ms"
done
echo "rsc union_kb=$(du -sk $R | cut -f1)"
echo "rsc per_project_target_kb=$(du -sk $R/p$NPROJ/target | cut -f1)"
rm -rf "$R"
