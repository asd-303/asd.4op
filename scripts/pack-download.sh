#!/usr/bin/env bash
# Packs one finished plugin into its zip for downloading, with the steps to install it and the
# licences. Prints where the zip is. Needs 7-Zip, except on a Mac.
# Usage: scripts/pack-download.sh <Windows, macOS or Linux> <CLAP, VST3 or AU> <plugin> <Rust target>...
set -euo pipefail

system=$1 format=$2 plugin=$(cd "$(dirname "$3")" && pwd)/$(basename "$3")
shift 3

cd "$(dirname "$0")/.."
mkdir -p "${CARGO_TARGET_DIR:-target}/download"
downloads=$(cd "${CARGO_TARGET_DIR:-target}/download" && pwd)
name=asd.4op-$system-$format
folder=$downloads/$name
crate=asd4op-$(printf %s "$format" | tr '[:upper:]' '[:lower:]')

{
  rm -rf "$folder" "$folder.zip"
  mkdir "$folder"
  cp -R "$plugin" "$folder/"
  scripts/install-text.sh "$system" "$format" >"$folder/INSTALL.txt"
  cp LICENSE "$folder/LICENSE"
  scripts/third-party.sh "$crate" "$@" >"$folder/THIRD-PARTY.txt"
  if [ "$system" = macOS ]; then
    # Apple's own tool, which keeps the marks of files that can be run.
    ditto -c -k --norsrc --keepParent "$folder" "$folder.zip"
  else
    (cd "$downloads" && 7z a -tzip "$name.zip" "$name")
  fi
} >&2
echo "$folder.zip"
