#!/usr/bin/env bash
# PROP-2026-0017 phase A gate, run by the macOS CI job (and by hand on any Mac).
#   E-01  a dependency restored from the cache (into a new target dir) keeps debug info lldb can read
#         for code compiled into the restored rlib
#   E-02  a no-change build refreshes fingerprint access times on APFS (trim's "last use", PROP-2026-0016)
# Prints one PASS/FAIL line per experiment; exits 1 if any fails.
# Usage: scripts/ci/macos-experiments.sh <dir with rust-cache-rustc and cargo-shared-cache>
set -u
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
B=$(cd "$1" && pwd); W=$(mktemp -d); rc=0
# Threshold 0: E-01 is about debug info, and memchr compiles faster than the default on fast runners.
export XDG_CACHE_HOME="$W/cache" RUST_CACHE_NO_AUTO_GC=1 RUST_CACHE_VERBOSE=1 RUST_CACHE_MIN_COMPILE_MS=0
cargo new -q --name app "$W/app"
printf 'memchr = "2"\n' >> "$W/app/Cargo.toml"
echo 'fn main() { let hay = std::env::args().collect::<Vec<_>>().join(" "); println!("{:?}", memchr::memchr(b'"'"'x'"'"', hay.as_bytes())); }' > "$W/app/src/main.rs"

# E-01: fill the cache in t1, restore into t2, ask lldb for line info inside the restored crate.
( cd "$W/app" && CARGO_TARGET_DIR="$W/t1" RUSTC_WRAPPER="$B/rust-cache-rustc" cargo build -q ) || rc=1
( cd "$W/app" && CARGO_TARGET_DIR="$W/t2" RUSTC_WRAPPER="$B/rust-cache-rustc" cargo build 2> "$W/t2.log" ) || rc=1
hits=$(grep -c ': hit memchr' "$W/t2.log")
# Look up code that was compiled into the restored rlib itself: a text symbol of memchr's own namespace
# defined in libmemchr-*.rlib and linked into the binary. (A name lookup is not enough: std carries its
# own copy of memchr, and #[inline] functions may be instantiated in the app's crate.) On macOS lldb
# reads that code's line table from the object file inside the restored rlib (the debug map).
# Up to Rust 1.99 the rlib is in debug/deps/, from 1.100 under debug/build/memchr/<hash>/ (PROP-2026-0019).
rlib=$(find "$W/t2/debug" -name 'libmemchr-*.rlib' | head -1)
nm -gU "$rlib" 2>/dev/null | awk '$2=="T"{print $3}' | grep '6memchr' | sort -u > "$W/rlib.syms"
nm "$W/t2/debug/app" | awk '$2 ~ /^[Tt]$/ {print $3}' | sort -u > "$W/app.syms"
resolved=0; lookup=""
for sym in $(comm -12 "$W/rlib.syms" "$W/app.syms" | head -5); do
  addr=$(nm "$W/t2/debug/app" | awk -v s="$sym" '$3==s{print $1; exit}')
  lookup=$(lldb -b -o "image lookup -v -a 0x$addr" "$W/t2/debug/app" 2>&1)
  # The compile unit is the restored rlib's own (memchr's codegen unit) and a line entry resolves;
  # the line may be in core when the symbol is a generic instantiated in memchr (Rust 1.100).
  if echo "$lookup" | grep -qE 'CompileUnit:.*registry/src/.*/memchr-2[^/]*/' &&
     echo "$lookup" | grep -qE 'LineEntry: \['; then resolved=1; break; fi
done
# lldb prints a line entry as path:line or path:line:column (the column only when the debug info has one).
if [ "$hits" -ge 1 ] && [ "$resolved" = 1 ]; then
  echo "E-01 PASS: memchr restored from the cache ($hits hit); lldb resolves $sym to $(echo "$lookup" | grep -E 'LineEntry:' | grep -oE '[^ ]+:[0-9]+(:[0-9]+)?$' | head -1) in compile unit $(echo "$lookup" | grep -oE 'memchr-2[^ /]*/src/[^ "]*' | head -1)"
else
  echo "E-01 FAIL: hits=$hits, rlib symbols in the binary: $(comm -12 "$W/rlib.syms" "$W/app.syms" | wc -l | tr -d ' ')"
  echo "--- t2 build:"; tail -20 "$W/t2.log"; echo "--- lldb:"; echo "$lookup" | tail -15; rc=1
fi

# E-02: age every fingerprint file, rebuild with nothing to do, check the kind files were read.
# Fingerprints are in debug/.fingerprint/ up to Rust 1.99 and in debug/build/<crate>/<hash>/fingerprint/
# from Rust 1.100 (PROP-2026-0019); search both.
fp="$W/t2/debug"
find "$fp" -type f -path '*fingerprint*' -exec touch -a -t 202001010000 {} +
probe=$(find "$fp" -type f -path '*fingerprint*' -name 'lib-memchr' | head -1)
times() { if stat -f '%Sa' / >/dev/null 2>&1; then stat -f 'atime %Sa  mtime %Sm' "$1"; else stat -c 'atime %x  mtime %y' "$1"; fi; }
echo "E-02 before: $(times "$probe")"
( cd "$W/app" && CARGO_TARGET_DIR="$W/t2" RUSTC_WRAPPER="$B/rust-cache-rustc" cargo build -q ) || rc=1
echo "E-02 after:  $(times "$probe")"
fresh=$(find "$fp" -type f -path '*fingerprint*' -name 'lib-memchr' -newerat 2021-01-01 | wc -l | tr -d ' ')
noatime=$(mount | grep -c ' / .*noatime')
if [ "$fresh" -ge 1 ]; then
  echo "E-02 PASS: a no-change build refreshed lib-memchr's access time (root mounted noatime: $noatime)"
else
  echo "E-02 FAIL: access time not refreshed (root mounted noatime: $noatime); trim falls back to build time"; rc=1
fi
"$B/cargo-shared-cache" doctor | grep -E '^(platform|filesystem|access times|materialization|cache directory)'
rm -rf "$W"
exit $rc
