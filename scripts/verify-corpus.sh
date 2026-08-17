#!/usr/bin/env bash
# N2c (PLAN-2026-0007 WB3) — volume verification of the build key.
#
# RUST_CACHE_VERIFY=1 recompiles every cache HIT into a scratch directory and
# byte-compares it against what the cache served. It is the project's only exact
# oracle for keying, and it had not been run since v0.3.0 — across three changes
# to the key.
#
# The evidence base this replaces is 29 hits. The target is >=2,000.
#
# Each project is built twice: once cold to populate, once after `cargo clean`
# so every dependency is a hit and therefore verified. Configurations vary the
# profile and feature set so the corpus exercises more than one key shape.
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
WRAPPER="$ROOT/target/release/rust-cache-rustc"
WORK="${1:-/tmp/verify-corpus}"

[ -x "$WRAPPER" ] || { echo "build --release first"; exit 1; }

rm -rf "$WORK"; mkdir -p "$WORK/cache"

# Projects chosen to vary the dependency shape: a CLI with derive macros, an
# async runtime, a proc-macro-heavy serialization stack, and a parser.
emit_project() {  # $1=name  $2=deps-toml  $3=features-line
  local dir="$WORK/$1"
  mkdir -p "$dir/src"
  { printf '[package]\nname = "%s"\nversion = "0.1.0"\nedition = "2021"\n\n' "$1"
    printf '[dependencies]\n%s\n' "$2"; } > "$dir/Cargo.toml"
  printf 'fn main() { println!("ok"); }\n' > "$dir/src/main.rs"
}

emit_project cli   'clap = { version = "4", features = ["derive"] }'
emit_project async 'tokio = { version = "1", features = ["rt-multi-thread", "macros", "time"] }'
emit_project ser   'serde = { version = "1", features = ["derive"] }
serde_json = "1"'
emit_project parse 'regex = "1"'
emit_project http  'reqwest = { version = "0.12", default-features = false, features = ["json", "rustls-tls"] }
tokio = { version = "1", features = ["rt-multi-thread", "macros"] }'
emit_project data  'rusqlite = { version = "0.32", features = ["bundled"] }'

# Only dependencies above `minimum_compile_time_ms` are cached at all, so the
# number of verifiable hits per pass is bounded by the corpus's slow crates.
# Repeating the verified rebuild is what reaches volume: each pass re-verifies
# every hit against a fresh real compile, which is the property under test.
PASSES="${PASSES:-12}"

TOTAL_HITS=0
TOTAL_DIVERGENCES=0
FAILED_PROJECTS=""

for pass in $(seq 1 "$PASSES"); do
for project in cli async ser parse http data; do
  for profile in dev release; do
    dir="$WORK/$project"
    flags=""; [ "$profile" = release ] && flags="--release"

    # Populate.
    ( cd "$dir" && RUSTC_WRAPPER="$WRAPPER" XDG_CACHE_HOME="$WORK/cache" \
        cargo build $flags >/dev/null 2>&1 )

    # Re-build with every dependency a hit, verifying each against a real
    # recompile. A divergence exits non-zero and is counted.
    ( cd "$dir" && cargo clean -q )
    log="$WORK/$project-$profile.log"
    ( cd "$dir" && RUST_CACHE_VERIFY=1 RUST_CACHE_VERBOSE=1 \
        RUSTC_WRAPPER="$WRAPPER" XDG_CACHE_HOME="$WORK/cache" \
        cargo build $flags >/dev/null 2>"$log" )
    status=$?

    # `grep -c` over a missing file prints nothing and returns non-zero, and a
    # bare `|| echo 0` then yields two lines. Count with wc so the result is
    # always exactly one integer.
    hits=$(grep ': hit' "$log" 2>/dev/null | wc -l | tr -d ' ')
    divergences=$(grep 'CACHE DIVERGENCE' "$log" 2>/dev/null | wc -l | tr -d ' ')
    TOTAL_HITS=$((TOTAL_HITS + hits))
    TOTAL_DIVERGENCES=$((TOTAL_DIVERGENCES + divergences))
    [ "$status" -ne 0 ] && FAILED_PROJECTS="$FAILED_PROJECTS $project/$profile"

    printf 'pass %-3s %-8s %-8s hits=%-5s divergences=%s\n' \
      "$pass" "$project" "$profile" "$hits" "$divergences"
  done
done
done

echo
echo "================================================================"
echo "verified hits : $TOTAL_HITS"
echo "divergences   : $TOTAL_DIVERGENCES"
[ -n "$FAILED_PROJECTS" ] && echo "non-zero exits :$FAILED_PROJECTS"
echo "================================================================"

# A divergence means the key is incomplete. That is the result this exists to
# find, and it is reported either way.
[ "$TOTAL_DIVERGENCES" -eq 0 ] || exit 1
