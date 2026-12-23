#!/usr/bin/env bash
# Builds asd.4op as a VST3 and puts it into the folder layout hosts look for, on Linux and Windows.
# Prints the folder. For macOS there is `bundle-macos.sh`.
# Usage: scripts/bundle-vst3.sh [cargo profile, `release` if not given]
set -euo pipefail

profile=${1:-release}
case $(uname -s) in
  Linux) library=libasd4op_vst3.so binary=$(uname -m)-linux/asd.4op.so ;;
  MINGW* | MSYS*) library=asd4op_vst3.dll binary=x86_64-win/asd.4op.vst3 ;;
  *)
    echo "Only the layouts for Linux and Windows are known here." >&2
    exit 1
    ;;
esac

cd "$(dirname "$0")/.."
target=$(realpath -m "${CARGO_TARGET_DIR:-target}")
cargo build --locked --package asd4op-vst3 --profile "$profile" --target-dir "$target"

# Cargo keeps the results of its `dev` profile in `debug`.
results=$target/${profile/#dev/debug}
bundle=$results/asd.4op.vst3
rm -rf "$bundle"
mkdir -p "$(dirname "$bundle/Contents/$binary")"
cp "$results/$library" "$bundle/Contents/$binary"
echo "$bundle"
