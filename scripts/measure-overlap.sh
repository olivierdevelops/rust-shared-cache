#!/usr/bin/env bash
# CMD-04 (PROP-2026-0004): disk and hit rate for one corpus, built stock and through the wrapper.
#
# Usage: measure-overlap.sh <corpus-dir> [--mode auto|remap-flag|no-remap]
#   <corpus-dir>  holds one file per project (p01, p02, ...), each a [dependencies] block;
#                 produce it with scripts/gen-overlap-corpus.sh
#   --mode        how the wrapper run gets path remapping (default: auto)
#                   auto        no RUSTFLAGS; relies on the wrapper's own behaviour (N5, v0.3.7+)
#                   remap-flag  RUSTFLAGS=--remap-path-prefix=<project>=/build, as v0.3.4 required
#                   no-remap    no RUSTFLAGS and RUST_CACHE_NO_AUTO_REMAP=1
#
# The wrapper is <repo>/target/release/rust-cache-rustc, found relative to this script, so to measure
# another build copy this script into that build's scripts/ directory. Prints one line:
#   <name> N=<n> mode=<mode> stock_kb=<kB> cached_kb=<kB> hits=<n> inv=<n> last_target_kb=<kB> shared_kb=<kB> unshared_kb=<kB>
# Results: RPT-2026-0010 (v0.3.4 method), PROP-2026-0004 T-16/T-17.
set -u
HERE="$(cd "$(dirname "$0")" && pwd)"
W="$HERE/../target/release/rust-cache-rustc"
DIR="${1:?corpus dir}"; shift
MODE=auto
if [ "${1:-}" = "--mode" ]; then MODE="${2:-}"; shift 2; fi
case "$MODE" in auto|remap-flag|no-remap) ;; *) echo "unknown mode: $MODE" >&2; exit 2;; esac
[ -x "$W" ] || { echo "build --release first" >&2; exit 1; }
NAME=$(basename "$DIR")

# Test projects come from Cargo's local registry cache; the grid must not depend on the network.
export CARGO_NET_OFFLINE=true
SR=$(mktemp -d); R=$(mktemp -d); mkdir -p "$R/cache"
trap 'rm -rf "$SR" "$R"' EXIT
PROJS=()
for spec in "$DIR"/p*; do
  pn=$(basename "$spec"); PROJS+=("$pn")
  for root in "$SR" "$R"; do
    mkdir -p "$root/$pn/src"
    { printf '[package]\nname="%s"\nversion="0.1.0"\nedition="2021"\n\n[dependencies]\n' "$pn"; cat "$spec"; } > "$root/$pn/Cargo.toml"
    printf 'fn main(){println!("ok");}\n' > "$root/$pn/src/main.rs"
  done
done
N=${#PROJS[@]}

for pn in "${PROJS[@]}"; do ( cd "$SR/$pn" && cargo build >/dev/null 2>&1 ); done
STOCK=$(du -sk "$SR" | cut -f1); rm -rf "$SR"

HITS=0
for pn in "${PROJS[@]}"; do
  case "$MODE" in
    remap-flag) ( cd "$R/$pn" && RUSTFLAGS="--remap-path-prefix=$R/$pn=/build" RUSTC_WRAPPER=$W \
                    XDG_CACHE_HOME=$R/cache RUST_CACHE_VERBOSE=1 cargo build >/dev/null 2>"$R/$pn.log" );;
    no-remap)   ( cd "$R/$pn" && RUST_CACHE_NO_AUTO_REMAP=1 RUSTC_WRAPPER=$W \
                    XDG_CACHE_HOME=$R/cache RUST_CACHE_VERBOSE=1 cargo build >/dev/null 2>"$R/$pn.log" );;
    auto)       ( cd "$R/$pn" && RUSTC_WRAPPER=$W \
                    XDG_CACHE_HOME=$R/cache RUST_CACHE_VERBOSE=1 cargo build >/dev/null 2>"$R/$pn.log" );;
  esac
  h=$(grep -c ': hit' "$R/$pn.log" 2>/dev/null | head -1); h=${h:-0}; HITS=$((HITS + h))
done

LASTP="${PROJS[$((N - 1))]}"
CACHED=$(du -sk "$R" | cut -f1)
INV=$(cat "$R"/p*.log 2>/dev/null | grep -cE ': (hit|miss)')
LAST=$(du -sk "$R/$LASTP/target" 2>/dev/null | cut -f1)
SH=$(find "$R/$LASTP/target" -type f -links +1 -printf '%s\n' 2>/dev/null | awk '{s+=$1}END{printf "%d",(s+0)/1024}')
UN=$(find "$R/$LASTP/target" -type f -links 1 -printf '%s\n' 2>/dev/null | awk '{s+=$1}END{printf "%d",(s+0)/1024}')
echo "$NAME N=$N mode=$MODE stock_kb=$STOCK cached_kb=$CACHED hits=$HITS inv=$INV last_target_kb=$LAST shared_kb=$SH unshared_kb=$UN"
