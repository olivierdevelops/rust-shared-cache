#!/usr/bin/env bash
# PROP-2026-0017 phase A gate, run by the macOS CI job (and by hand on any Mac).
#   E-01  a dependency restored from the cache (into a new target dir) keeps debug info lldb can read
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
lookup=$(lldb -b -o "image lookup -v -r -n 'memchr::memchr::memchr$'" "$W/t2/debug/app" 2>&1)
if [ "$hits" -ge 1 ] && echo "$lookup" | grep -q 'LineEntry:.*memchr'; then
  echo "E-01 PASS: memchr restored from the cache ($hits hit) and lldb resolves its source lines"
else
  echo "E-01 FAIL: hits=$hits"; echo "--- t2 build:"; tail -20 "$W/t2.log"; echo "--- lldb:"; echo "$lookup" | tail -15; rc=1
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
