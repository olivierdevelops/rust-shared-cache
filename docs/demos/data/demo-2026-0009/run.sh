#!/usr/bin/env bash
# DEMO-2026-0009 (v0.5.3): two checkouts whose build scripts depend on crates with build scripts
# (libz-sys's build script, cc with `parallel` -> jobserver -> libc), built A, B, A, B, A with v0.5.2 and v0.5.3.
# Sandbox cache only. Usage: run.sh <empty-scratch-dir> <v0.5.2 rust-cache-rustc> <v0.5.3 rust-cache-rustc>
set -u
D="$1"; OLD="$2"; NEW="$3"; mkdir -p "$D"; cd "$D" || exit 1
export PATH="$HOME/.cargo/bin:$PATH" CARGO_NET_OFFLINE=true RUST_CACHE_NO_AUTO_GC=1
san() { sed "s|$D|<tmp>|g; s|$HOME|~|g"; }
for p in a b; do
  cargo new -q --name app checkout-$p
  printf 'libz-sys = "=1.1.21"\n\n[build-dependencies]\ncc = { version = "=1.2.67", features = ["parallel"] }\n' >> checkout-$p/Cargo.toml
  echo 'fn main() { let _ = cc::Build::new(); }' > checkout-$p/build.rs
done
run() { # label wrapper
  local label=$1 w=$2; rm -rf checkout-a/target checkout-b/target "$D/cache-$label"
  echo "### $label"
  for step in "a cold" "b from the cache" "a nothing changed" "b nothing changed" "a nothing changed"; do
    set -- $step; local c=$1; shift
    (cd checkout-$c && env RUSTC_WRAPPER="$w" XDG_CACHE_HOME="$D/cache-$label" cargo build -v > "$D/.log" 2>&1); local rc=$?
    local units runs; units=$(grep -c '^ *Compiling ' "$D/.log"); runs=$(grep -c 'Running `[^ ]*build-script-' "$D/.log")
    printf '$ (cd checkout-%s && cargo build)   # %-16s -> %2d units compiled, %d build scripts run [exit %d]\n' "$c" "$*" "$units" "$runs" "$rc"
    [ "$*" = "nothing changed" ] && grep -m1 ' Dirty ' "$D/.log" | sed 's/ (.*//; s/: the dependency/: the dependency/' | san
  done
  echo
}
run v0.5.2 "$OLD"
run v0.5.3 "$NEW"
