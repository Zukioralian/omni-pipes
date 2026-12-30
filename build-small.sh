#!/bin/sh
# Two binaries: normal small, and UPX-packed smallest.
# Needs: rustup nightly + rust-src, and upx for the packed one.
set -e
export RUSTFLAGS="-Zunstable-options -Cpanic=immediate-abort -Copt-level=z -Cstrip=symbols -Zlocation-detail=none -Zfmt-debug=none"
cargo +nightly build --release --target x86_64-unknown-linux-gnu -Z build-std=core,alloc,panic_abort
BIN=target/x86_64-unknown-linux-gnu/release/omni-pipes
cp "$BIN" "$BIN-upx"
upx --best --lzma "$BIN-upx"
ls -l "$BIN" "$BIN-upx"
