#!/usr/bin/env bash
# Compare the working tree's wrapper against the preserved v0.3.0 baseline on
# the SAME machine, corpus and session — the reason .baseline/ exists
# (PLAN-2026-0006 "The comparison method").
set -u
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
N="${1:-5}"
run() { # $1=wrapper $2=label
  local W=$1 L=$2 R; R=$(mktemp -d)
  mkdir -p "$R/cache"
  for p in a b; do
    mkdir -p "$R/$p/src"
    printf '[package]\nname="%s"\nversion="0.1.0"\nedition="2021"\n\n[dependencies]\nclap = { version = "4", features = ["derive"] }\n' "$p" > "$R/$p/Cargo.toml"
    printf 'fn main(){println!("ok");}\n' > "$R/$p/src/main.rs"
  done
  # cold: populate from project a
  ( cd "$R/a" && RUSTFLAGS="--remap-path-prefix=$R/a=/build" RUSTC_WRAPPER=$W \
      XDG_CACHE_HOME=$R/cache cargo build >/dev/null 2>&1 )
  # warm: project b reuses a's entries
  local t0 t1
  t0=$(date +%s%N)
  ( cd "$R/b" && RUSTFLAGS="--remap-path-prefix=$R/b=/build" RUSTC_WRAPPER=$W \
      XDG_CACHE_HOME=$R/cache RUST_CACHE_VERBOSE=1 cargo build >/dev/null 2>"$R/b.log" )
  t1=$(date +%s%N)
  local hits misses entries dups
  hits=$(grep -c ': hit' "$R/b.log" 2>/dev/null || echo 0)
  misses=$(grep -c ': miss' "$R/b.log" 2>/dev/null || echo 0)
  entries=$(find "$R/cache" -name manifest.json | wc -l)
  dups=$(for f in $(find "$R/cache" -name manifest.json); do
           grep -o '"relative_name": "[^"]*"' "$f" | head -1; done | sort | uniq -d | wc -l)
  echo "$L warm_ms=$(( (t1-t0)/1000000 )) hits=$hits misses=$misses entries=$entries dup_artifacts=$dups"
  rm -rf "$R"
}
echo "=== n=$N runs each ==="
for i in $(seq 1 "$N"); do
  run "$ROOT/.baseline/target/release/rust-cache-rustc" "baseline-v0.3.0"
  run "$ROOT/target/release/rust-cache-rustc"           "new-------v0.3.1"
done
