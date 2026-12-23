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
version=$(sed -n '/^name = "clap-wrapper"$/{n;s/^version = "\(.*\)"$/\1/p;}' "$(dirname "$0")/../Cargo.lock")
headers=("${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/"clap-wrapper-$version"/external/clap/include)
clang -std=c11 -Wall -Werror -I "${headers[0]}" -o "$folder/player.exe" \
  "$(dirname "$0")/../crates/asd4op-clap/tests/player.c"
"$folder/player.exe" "$library" "$plugin"
