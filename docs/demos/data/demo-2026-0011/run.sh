#!/usr/bin/env bash
# DEMO-2026-0011 (v0.6.1): doctor in a closed pipe, the access-times line, a refused venv-like directory,
# and a trim failure with its reason. Sandbox cache only. Usage: run.sh <empty-dir> <dir with v0.6.1 bins>
set -u
D="$1"; B="$2"; mkdir -p "$D"; cd "$D" || exit 1
export PATH="$HOME/.cargo/bin:$PATH" CARGO_NET_OFFLINE=true RUST_CACHE_NO_AUTO_GC=1 XDG_CACHE_HOME="$D/cache"
san() { sed "s|$D|<tmp>|g; s|$HOME|~|g"; }
echo '$ cargo shared-cache doctor | head -2'
"$B/cargo-shared-cache" doctor 2>&1 | head -2 | san
echo "[pipeline exit ${PIPESTATUS[0]}; no panic text]"
echo '$ cargo shared-cache doctor | grep "access times"'
"$B/cargo-shared-cache" doctor 2>&1 | grep 'access times'
echo; echo '### a directory with only the standard CACHEDIR.TAG (as uv writes into every venv)'
mkdir -p venv/tmp/old && printf 'Signature: 8a477f597d28d172789f06886806bc55\n' > venv/CACHEDIR.TAG
echo '$ cargo shared-cache trim venv'
"$B/cargo-shared-cache" trim venv 2>&1 | san; echo "[exit ${PIPESTATUS[0]}; venv/tmp/old still there: $( [ -d venv/tmp/old ] && echo yes || echo no )]"
echo; echo '### a trim that cannot remove a file'
cargo new -q --lib --name app app; printf 'anyhow = "1"\n\n[features]\nextra = []\n' >> app/Cargo.toml
(cd app && RUSTC_WRAPPER="$B/rust-cache-rustc" cargo build -q 2>/dev/null && RUSTC_WRAPPER="$B/rust-cache-rustc" cargo build -q --features extra 2>/dev/null)
for u in $(ls app/target/debug/.fingerprint | grep '^app-' | head -1); do find "app/target/debug/.fingerprint/$u" -exec touch -h -d '3 days ago' {} +; done
chmod 555 app/target/debug/deps
echo '$ cargo shared-cache trim app'
"$B/cargo-shared-cache" trim app 2>&1 | san; echo "[exit ${PIPESTATUS[0]}]"
chmod 755 app/target/debug/deps
