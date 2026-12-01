#!/usr/bin/env bash
# DEMO-2026-0010 (v0.6.0): a project tested in two configurations; the first is left unused (its unit
# fingerprints aged 3 days, as if not built since), and a test left a scratch folder in target/tmp.
# `trim --dry-run`, `trim`, then both configurations build again. Sandbox cache only.
# Usage: run.sh <empty-scratch-dir> <dir holding v0.6.0 rust-cache-rustc and cargo-shared-cache>
set -u
D="$1"; B="$2"; mkdir -p "$D"; cd "$D" || exit 1
export PATH="$HOME/.cargo/bin:$PATH" CARGO_NET_OFFLINE=true RUST_CACHE_NO_AUTO_GC=1 \
       RUSTC_WRAPPER="$B/rust-cache-rustc" XDG_CACHE_HOME="$D/cache"
san() { sed "s|$D|<tmp>|g; s|$HOME|~|g"; }
cargo new -q --lib --name app app
printf 'anyhow = "1"\n\n[features]\nextra = []\n' >> app/Cargo.toml
echo 'pub fn answer() -> anyhow::Result<u8> { Ok(if cfg!(feature = "extra") { 2 } else { 1 }) }' > app/src/lib.rs
mkdir -p app/tests
cat > app/tests/scratch.rs <<'RS'
#[test]
fn scratch() {
    assert!(app::answer().unwrap() > 0);
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("run-1");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("data.bin"), vec![0u8; 1 << 20]).unwrap();
}
RS
step() { echo "\$ cargo shared-cache ${*:2}"; "$@" 2>&1 | san; echo "[exit ${PIPESTATUS[0]}]"; }
units() { (cd app && cargo test --no-run "$@" 2>&1) | grep -c '^ *Compiling '; }
echo "### build and test both configurations"
(cd app && cargo test -q >/dev/null 2>"$D/.log") || { san < "$D/.log"; exit 1; }
before=$(ls app/target/debug/.fingerprint | grep '^app-')
(cd app && cargo test -q --features extra >/dev/null 2>"$D/.log") || { san < "$D/.log"; exit 1; }
echo "configuration 1 units: $(echo $before | wc -w); after configuration 2: $(ls app/target/debug/.fingerprint | grep -c '^app-')"
echo "### configuration 1 and the test scratch are left unused for 3 days"
for u in $before; do find "app/target/debug/.fingerprint/$u" -exec touch -h -d '3 days ago' {} +; done
find app/target/tmp -exec touch -h -d '3 days ago' {} +
echo "target/: $(du -sh app/target | cut -f1)"
step "$B/cargo-shared-cache" trim --dry-run app
step "$B/cargo-shared-cache" trim app
echo "target/: $(du -sh app/target | cut -f1)"
echo "### configuration 2 (in use) builds with $(units --features extra) packages compiled"
echo "### configuration 1 rebuilds with $(units) package compiled (the project; anyhow comes from the cache)"
echo "\$ cargo shared-cache doctor   (the auto lines; automatic gc left on for this one)"
env -u RUST_CACHE_NO_AUTO_GC "$B/cargo-shared-cache" doctor 2>&1 | grep -E "^auto (gc|trim)" | san
