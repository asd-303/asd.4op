#!/usr/bin/env bash
# Builds the page and serves it on this computer only: `run.sh [PORT]`. Ctrl+C ends it.
#
# With BUILD_ONLY=1 it stops after building and prints the folder, which holds plain files for any web
# server. Needs `rustup target add wasm32-unknown-unknown`, and node.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
cd "$here"
target=${CARGO_TARGET_DIR:-$here/../../target}
page=$target/browser-page

# Every browser since 2023 has wasm SIMD.
RUSTFLAGS="${WASM_FLAGS--C target-feature=+simd128}" nice cargo build --locked --jobs 4 \
    --profile browser --package asd4op-browser --lib --target wasm32-unknown-unknown \
    --target-dir "$target" >&2

mkdir -p "$target/browser-texts"
../../scripts/third-party.sh asd4op-browser wasm32-unknown-unknown >"$target/browser-texts/THIRD-PARTY.txt"
node pack.mjs "$page" "$target/wasm32-unknown-unknown/browser/asd4op_browser.wasm" \
    ../../LICENSE "$target/browser-texts/THIRD-PARTY.txt"

if [[ -n ${BUILD_ONLY:-} ]]; then
    echo "$page"
else
    exec node serve.mjs "$page" "${1:-4303}"
fi
