#!/usr/bin/env bash
# DEMO-2026-0008 (v0.5.2): two checkouts sharing one cache, built A, B, A, B, A with v0.5.1 and v0.5.2.
# Sandbox cache only. Usage: run.sh <empty-scratch-dir> <v0.5.1 rust-cache-rustc> <v0.5.2 rust-cache-rustc>
set -u
D="$1"; OLD="$2"; NEW="$3"; mkdir -p "$D"; cd "$D" || exit 1
export PATH="$HOME/.cargo/bin:$PATH" CARGO_NET_OFFLINE=true RUST_CACHE_NO_AUTO_GC=1
san() { sed "s|$D|<tmp>|g; s|$HOME|~|g"; }
units() { grep -c '^ *Compiling ' "$D/.log"; }
for p in a b; do
  cargo new -q --name app checkout-$p
  printf 'serde = { version = "=1.0.229", features = ["derive"] }\nserde_json = "=1.0.154"\nlibc = "0.2"\n' >> checkout-$p/Cargo.toml
done
run() { # label wrapper
  local label=$1 w=$2; rm -rf checkout-a/target checkout-b/target "$D/cache-$label"
  echo "### $label"
  for step in "a cold" "b from the cache" "a nothing changed" "b nothing changed" "a nothing changed"; do
    set -- $step; local c=$1; shift
    (cd checkout-$c && env RUSTC_WRAPPER="$w" XDG_CACHE_HOME="$D/cache-$label" cargo build -v > "$D/.log" 2>&1); local rc=$?
    printf '$ (cd checkout-%s && cargo build)   # %-20s -> %2d units compiled [exit %d]\n' "$c" "$*" "$(units)" "$rc"
    [ "$*" = "nothing changed" ] && grep -m1 ' Dirty ' "$D/.log" | sed 's/ (.*//' | san
  done
  echo
}
run v0.5.1 "$OLD"
run v0.5.2 "$NEW"
