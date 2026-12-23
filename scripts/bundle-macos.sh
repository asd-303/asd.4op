#!/usr/bin/env bash
# Builds asd.4op for macOS as an Audio Unit, a VST3 and a CLAP, each for Apple and Intel processors
# in one file, and packs them with the steps to install them and the licences. Prints where the zip
# is.
# Needs a Mac with Xcode's command line tools, and Rust for both kinds of processor:
#   rustup target add aarch64-apple-darwin x86_64-apple-darwin
set -euo pipefail

if [ "$(uname -s)" != Darwin ]; then
  echo "This needs Apple's tools, so it only runs on a Mac." >&2
  exit 1
fi

# The oldest system with the display link that the window draws by. The same as in each
# `Info.plist`.
export MACOSX_DEPLOYMENT_TARGET=14.0

cd "$(dirname "$0")/.."
mkdir -p "${CARGO_TARGET_DIR:-target}"
target=$(cd "${CARGO_TARGET_DIR:-target}" && pwd)

# Usage: bundle <crate> <library> <format> <name of the plugin>
bundle() {
  local crate=$1 library=$2 format=$3 plugin=$target/macos/$4
  # One crate at a time: together, cargo would give both of clap-wrapper's formats to each.
  cargo build --locked --release --package "$crate" --target-dir "$target" \
    --target aarch64-apple-darwin --target x86_64-apple-darwin
  mkdir -p "$plugin/Contents/MacOS"
  cp "crates/$crate/Info.plist" "$plugin/Contents/Info.plist"
  lipo -create -output "$plugin/Contents/MacOS/asd.4op" \
    "$target/aarch64-apple-darwin/release/$library" \
    "$target/x86_64-apple-darwin/release/$library"
  # Without an Apple account, so it says nothing about who made it. Macs with Apple processors
  # run nothing that has no signature at all.
  codesign --force --sign - "$plugin"
  scripts/pack-download.sh macOS "$format" "$plugin" aarch64-apple-darwin x86_64-apple-darwin >&3
}

# All progress goes to the error output, so that only the paths are left for the caller.
{
  rm -rf "$target/macos"
  bundle asd4op-au libasd4op_au.dylib AU asd.4op.component
  bundle asd4op-vst3 libasd4op_vst3.dylib VST3 asd.4op.vst3
  bundle asd4op-clap libasd4op_clap.dylib CLAP asd.4op.clap
} 3>&1 >&2
