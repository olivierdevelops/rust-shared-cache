#!/usr/bin/env bash
# Interleaved A/B warm-build comparison between two wrapper binaries on the SAME
# machine, corpus and session — generalises scripts/compare-baseline.sh, which is
# pinned to the preserved v0.3.0 baseline. Written for PLAN-2026-0007's warm-build
# claim (v0.3.3 vs v0.3.4), which needs a baseline other than v0.3.0.
#
#   compare-versions.sh <old-wrapper> <new-wrapper> [n] [old-label] [new-label]
#
# Both runs use the DEFAULT configuration (no RUSTFLAGS): since v0.3.8 a hand-written remap is keyed per
# project, and cross-project sharing comes from the wrapper's automatic remap (v0.3.7+). Versions before
# v0.3.7 share nothing in this configuration, so a v0.3.4-or-older baseline measures all misses.
#
# Build an older baseline with:  git worktree add --detach <dir> <tag> && cargo build --release
set -u
OLD="${1:?old wrapper path}"
NEW="${2:?new wrapper path}"
N="${3:-15}"
OLD_LABEL="${4:-old}"
NEW_LABEL="${5:-new}"
run() { # $1=wrapper $2=label
  local W=$1 L=$2 R; R=$(mktemp -d)
  mkdir -p "$R/cache"
  for p in a b; do
    mkdir -p "$R/$p/src"
    printf '[package]\nname="%s"\nversion="0.1.0"\nedition="2021"\n\n[dependencies]\nclap = { version = "4", features = ["derive"] }\n' "$p" > "$R/$p/Cargo.toml"
    printf 'fn main(){println!("ok");}\n' > "$R/$p/src/main.rs"
  done
  # cold: populate from project a
  ( cd "$R/a" && RUSTC_WRAPPER=$W \
      XDG_CACHE_HOME=$R/cache cargo build >/dev/null 2>&1 )
  # warm: project b reuses a's entries — this is what we time
  local t0 t1
  t0=$(date +%s%N)
  ( cd "$R/b" && RUSTC_WRAPPER=$W \
      XDG_CACHE_HOME=$R/cache RUST_CACHE_VERBOSE=1 cargo build >/dev/null 2>"$R/b.log" )
  t1=$(date +%s%N)
  local hits misses
  hits=$(grep -c ': hit' "$R/b.log" 2>/dev/null || echo 0)
  misses=$(grep -c ': miss' "$R/b.log" 2>/dev/null || echo 0)
  echo "$L warm_ms=$(( (t1-t0)/1000000 )) hits=$hits misses=$misses"
  rm -rf "$R"
}
echo "=== n=$N interleaved runs each ==="
for i in $(seq 1 "$N"); do
  run "$OLD" "$OLD_LABEL"
  run "$NEW" "$NEW_LABEL"
done
