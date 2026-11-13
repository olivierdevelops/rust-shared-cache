#!/usr/bin/env bash
# Same-project rebuild speedup after `cargo clean` — the README's 5.68x/6.31x claim,
# Re-measures the README rebuild-speedup claim (RPT-2026-0003 E1 method) at the current build.
# re-measured at v0.3.4. Mirrors RPT-2026-0003 E1: stock cargo vs wrapper, same project.
set -u
W=~/Documents/projects/rust-global-shared-cache/target/release/rust-cache-rustc
N="${1:-5}"
proj() { # $1=dir $2=deps-toml
  mkdir -p "$1/src"
  printf '[package]\nname="p"\nversion="0.1.0"\nedition="2021"\n\n[dependencies]\n%s\n' "$2" > "$1/Cargo.toml"
  printf 'fn main(){println!("ok");}\n' > "$1/src/main.rs"
}
for spec in "p1:clap = { version = \"4\", features = [\"derive\"] }
anyhow = \"1\"" "p2:serde = { version = \"1\", features = [\"derive\"] }
serde_json = \"1\""; do
  NAME="${spec%%:*}"; DEPS="${spec#*:}"
  R=$(mktemp -d); mkdir -p "$R/cache"; proj "$R/p" "$DEPS"
  # warm the cache once
  ( cd "$R/p" && RUSTC_WRAPPER=$W XDG_CACHE_HOME=$R/cache cargo build >/dev/null 2>&1 )
  for i in $(seq 1 "$N"); do
    # STOCK: no wrapper, clean rebuild
    ( cd "$R/p" && cargo clean >/dev/null 2>&1 )
    t0=$(date +%s%N)
    ( cd "$R/p" && cargo build >/dev/null 2>&1 )
    t1=$(date +%s%N)
    stock=$(( (t1-t0)/1000000 ))
    # CACHED: wrapper, clean rebuild, cache already warm
    ( cd "$R/p" && cargo clean >/dev/null 2>&1 )
    t0=$(date +%s%N)
    ( cd "$R/p" && RUSTC_WRAPPER=$W XDG_CACHE_HOME=$R/cache cargo build >/dev/null 2>&1 )
    t1=$(date +%s%N)
    cached=$(( (t1-t0)/1000000 ))
    echo "$NAME stock_ms=$stock cached_ms=$cached"
  done
  rm -rf "$R"
done
