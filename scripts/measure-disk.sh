#!/usr/bin/env bash
# Union physical disk, 3 projects sharing a dependency set — README's -22.1% (remapped)
# Re-measures the README union-disk claims (RPT-2026-0004 E6 method) at the current build.
# and +0.1% (default) pair, re-measured at v0.3.4. Mirrors RPT-2026-0004 E6.
set -u
W=~/Documents/projects/rust-global-shared-cache/target/release/rust-cache-rustc
DEPS='clap = { version = "4", features = ["derive"] }
serde = { version = "1", features = ["derive"] }'
mk() { for p in x y z; do mkdir -p "$1/$p/src"
  printf '[package]\nname="%s"\nversion="0.1.0"\nedition="2021"\n\n[dependencies]\n%s\n' "$p" "$DEPS" > "$1/$p/Cargo.toml"
  printf 'fn main(){println!("ok");}\n' > "$1/$p/src/main.rs"; done; }
# du -s --apparent-size=no gives PHYSICAL blocks, so hardlinks counted once when measured together
measure() { du -sk --exclude='' "$@" 2>/dev/null | awk '{s+=$1} END {print s}'; }

echo "--- A: stock cargo (no wrapper) ---"
R=$(mktemp -d); mk "$R"
for p in x y z; do ( cd "$R/$p" && cargo build >/dev/null 2>&1 ); done
STOCK=$(du -sk "$R" | awk '{print $1}')
echo "stock_total_kb=$STOCK"; rm -rf "$R"

echo "--- B: wrapper, DEFAULT (no remap) ---"
R=$(mktemp -d); mkdir -p "$R/cache"; mk "$R"
for p in x y z; do ( cd "$R/$p" && RUSTC_WRAPPER=$W XDG_CACHE_HOME=$R/cache cargo build >/dev/null 2>&1 ); done
DEF=$(du -sk "$R" | awk '{print $1}')
echo "default_total_kb=$DEF (includes cache)"; rm -rf "$R"

echo "--- C: wrapper, REMAPPED ---"
R=$(mktemp -d); mkdir -p "$R/cache"; mk "$R"
for p in x y z; do ( cd "$R/$p" && RUSTFLAGS="--remap-path-prefix=$R/$p=/build" \
   RUSTC_WRAPPER=$W XDG_CACHE_HOME=$R/cache cargo build >/dev/null 2>&1 ); done
REM=$(du -sk "$R" | awk '{print $1}')
echo "remapped_total_kb=$REM (includes cache)"; rm -rf "$R"

python3 -c "
s,d,r=$STOCK,$DEF,$REM
print(f'stock    {s:8d} kB   baseline')
print(f'default  {d:8d} kB   {(d-s)/s*100:+.1f}%')
print(f'remapped {r:8d} kB   {(r-s)/s*100:+.1f}%')
"
