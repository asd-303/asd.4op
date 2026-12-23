#!/usr/bin/env bash
# Builds asd.4op as a CLAP and a VST3 for the Linux or Windows it runs on, and packs a zip of each.
# Prints where they are. Needs 7-Zip, and on Windows Git's bash. For macOS there is
# `bundle-macos.sh`.
set -euo pipefail

cd "$(dirname "$0")/.."
case $(uname -s) in
  Linux) system=Linux library=libasd4op_clap.so rust=x86_64-unknown-linux-gnu ;;
  MINGW* | MSYS*)
    system=Windows library=asd4op_clap.dll rust=x86_64-pc-windows-msvc
    # Microsoft's C and C++ libraries go into the plugins, so that there is nothing else to install.
    export RUSTFLAGS="${RUSTFLAGS:-} -C target-feature=+crt-static"
    ;;
  *)
    echo "This makes the downloads for Linux and Windows only." >&2
    exit 1
    ;;
esac
if [ "$(rustc -vV | sed -n 's/^host: //p')" != "$rust" ]; then
  echo "The downloads are for $rust only." >&2
  exit 1
fi

target=$(realpath -m "${CARGO_TARGET_DIR:-target}")
cargo build --locked --release --package asd4op-clap --target-dir "$target"
clap=$target/release/asd.4op.clap
cp "$target/release/$library" "$clap"
vst3=$(scripts/bundle-vst3.sh)

scripts/pack-download.sh "$system" CLAP "$clap" "$rust"
scripts/pack-download.sh "$system" VST3 "$vst3" "$rust"
