#!/usr/bin/env bash
# CMD-05 (PROP-2026-0004): generate a corpus of N projects whose dependency lists overlap by P percent.
#
# Usage: gen-overlap-corpus.sh <out-dir> <N> <overlap-percent>
#   N                1..10
#   overlap-percent  0, 25, 50, 75 or 100
#
# Each project has 4 dependencies. With k = 4 * P / 100, every project takes the first k lines of the
# [core] section of scripts/overlap-pool.txt, then 4 - k lines of the [unique] section, project i
# starting at unique line (i - 1) * 4 + 1. Writes <out-dir>/n<N>-o<P>/p01 .. p<NN> and prints that path.
set -u
OUT="${1:-}"; N="${2:-}"; P="${3:-}"
case "$N" in ''|*[!0-9]*) echo "N must be 1..10" >&2; exit 2;; esac
[ "$N" -ge 1 ] && [ "$N" -le 10 ] || { echo "N must be 1..10" >&2; exit 2; }
case "$P" in 0|25|50|75|100) ;; *) echo "overlap must be 0, 25, 50, 75 or 100" >&2; exit 2;; esac
[ -n "$OUT" ] || { echo "usage: gen-overlap-corpus.sh <out-dir> <N> <overlap-percent>" >&2; exit 2; }

POOL="$(cd "$(dirname "$0")" && pwd)/overlap-pool.txt"
mapfile -t CORE < <(sed -n '/^\[core\]/,/^\[unique\]/p' "$POOL" | grep -v '^\[')
mapfile -t UNIQUE < <(sed -n '/^\[unique\]/,$p' "$POOL" | grep -v '^\[')
{ [ "${#CORE[@]}" -eq 4 ] && [ "${#UNIQUE[@]}" -eq 40 ]; } || { echo "pool malformed" >&2; exit 1; }

K=$(( 4 * P / 100 ))
DIR="$OUT/n${N}-o${P}"
rm -rf "$DIR"; mkdir -p "$DIR" || exit 1
for ((i = 1; i <= N; i++)); do
  f="$DIR/$(printf 'p%02d' "$i")"
  : > "$f"
  for ((c = 0; c < K; c++)); do echo "${CORE[$c]}" >> "$f"; done
  for ((u = 0; u < 4 - K; u++)); do echo "${UNIQUE[$(( (i - 1) * 4 + u ))]}" >> "$f"; done
done
echo "$DIR"
