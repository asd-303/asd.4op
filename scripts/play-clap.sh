#!/usr/bin/env bash
# Loads a finished asd.4op.clap into a small host, which plays a note and checks that it sounds.
# Needs clang, and the CLAP headers, which cargo has downloaded with clap-wrapper.
# Usage: scripts/play-clap.sh <asd.4op.clap>
set -euo pipefail

plugin=$1
library=$plugin
[ ! -d "$plugin" ] || library=$plugin/Contents/MacOS/asd.4op

folder=$(mktemp -d)
trap 'rm -rf "$folder"' EXIT
headers=$("$(dirname "$0")/clap-headers.sh")
clang -std=c11 -Wall -Werror -I "$headers" -o "$folder/player.exe" \
  "$(dirname "$0")/../crates/asd4op-clap/tests/player.c"
"$folder/player.exe" "$library" "$plugin"
