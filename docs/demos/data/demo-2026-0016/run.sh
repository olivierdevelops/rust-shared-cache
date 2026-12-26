#!/bin/bash
# DEMO-2026-0016 commands; prints a transcript.
S=/tmp/claude-1000/s/899828429976/scratchpad; D=$S/demo16; rm -rf $D; mkdir -p $D/cargo-home $D/out; cd $D
for n in registry git; do [ -e ~/.cargo/$n ] && ln -s ~/.cargo/$n cargo-home/$n; done
cp -r ~/.cache/rsc-autobench/fd-cc/fd-cc-1.0.83 fd-old-cc; cp -r ~/Documents/projects/rust-global-shared-cache/.ignore/test-repos/fd-10.5.2 fd-one; rm -rf fd-one/target fd-old-cc/target; cp -r fd-one fd-two
mkdir cargo-home/bin; for t in cargo rustc rustup; do ln -s ~/.cargo/bin/$t cargo-home/bin/$t; done; cp ~/.cache/rsc-autobench/bins/v090rc/{cargo-shared-cache,rust-cache-rustc,rust-cache-cc,rust-cache-cxx} cargo-home/bin/
unset CC CXX HOST_CC HOST_CXX RUST_CACHE_C RUSTC_WRAPPER CC_KNOWN_WRAPPER_CUSTOM
export CARGO_HOME=$D/cargo-home XDG_CACHE_HOME=$D/cache RUST_CACHE_NO_AUTO_GC=1 CARGO_NET_OFFLINE=true RUSTUP_TOOLCHAIN=1.101.0 PATH=$D/cargo-home/bin:$PATH
run() { echo "\$ $1"; bash -c "$1" 2>&1 | sed "s#$D#<demo>#g"; echo; }
B='RUST_CACHE_VERBOSE=1 cargo build --locked -vv > ../out/log 2>&1; grep Finished ../out/log; grep "^\[" ../out/log | grep -oE "rust-cache-rustc: (hit|miss) c:" | sort | uniq -c'
printf '# my settings\n[net]\nretry = 5\n' > cargo-home/config.toml
run "cargo --version; cargo shared-cache --version"
run "cargo shared-cache enable --c"
run "cat cargo-home/config.toml"
run "cargo shared-cache doctor | head -4"
run "cd fd-one && $B"
run "cd fd-two && $B"
run "cd fd-two && cargo clean -q && RUST_CACHE_VERIFY=1 cargo build --locked -vv > ../out/log 2>&1; echo exit \$?; grep -c 'CACHE DIVERGENCE' ../out/log"
run "cd fd-old-cc && grep -A1 'name = \"cc\"' Cargo.lock && $B"
run "cargo shared-cache enable --c"
run "cargo shared-cache disable --c; cat cargo-home/config.toml; cargo shared-cache doctor | head -3"
sed -i '$a [env]\nHOST_CC = "clang"' cargo-home/config.toml
run "cat cargo-home/config.toml; cargo shared-cache enable --c; echo exit \$?"
