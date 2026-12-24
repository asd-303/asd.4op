#!/usr/bin/env bash
# Prints the folder with the CLAP headers, which cargo downloads with clap-wrapper.
# Usage: scripts/clap-headers.sh
set -euo pipefail

cd "$(dirname "$0")/.."
version=$(sed -n '/^name = "clap-wrapper"$/{n;s/^version = "\(.*\)"$/\1/p;}' Cargo.lock)
headers() {
  ls -d "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/"clap-wrapper-$version"/external/clap/include |
    head -n 1
}
# They are not there yet if only the CLAP was built.
headers 2>/dev/null || { cargo fetch --locked >&2 && headers; }
