#!/usr/bin/env bash
# Checks that zips for downloading hold the plugin and the texts they should, and nothing else.
# Usage: scripts/check-download.sh <asd.4op-System-Format.zip>...
set -euo pipefail

repository=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

fail() {
  echo "$1" >&2
  exit 1
}

for zip in "$@"; do
  name=$(basename "$zip" .zip)
  licences='baseview|DM Sans|Rust standard library'
  wrapper='clap-wrapper, the C[+][+] code'
  case $name in
    asd.4op-Windows-CLAP | asd.4op-Linux-CLAP) plugin=asd.4op.clap ;;
    asd.4op-Windows-VST3) plugin=asd.4op.vst3/Contents/x86_64-win/asd.4op.vst3 ;;
    asd.4op-Linux-VST3) plugin=asd.4op.vst3/Contents/x86_64-linux/asd.4op.so ;;
    asd.4op-macOS-CLAP) plugin=asd.4op.clap ;;
    asd.4op-macOS-VST3) plugin=asd.4op.vst3 ;;
    asd.4op-macOS-AU) plugin=asd.4op.component ;;
    *) fail "$zip is not the name of a download." ;;
  esac
  case $name in
    *-VST3) licences="$licences|$wrapper|VST 3 SDK" ;;
    *-AU) licences="$licences|$wrapper|AudioUnitSDK" ;;
  esac
  {
    printf '%s\n' INSTALL.txt LICENSE THIRD-PARTY.txt
    case $name in
      *-macOS-*) printf "$plugin/Contents/%s\n" Info.plist MacOS/asd.4op _CodeSignature/CodeResources ;;
      *) echo "$plugin" ;;
    esac
  } | sed "s|^|$name/|" | LC_ALL=C sort >"$work/expected"

  # Git's bash on Windows has no unzip. There is 7-Zip, which knows only Windows' names of folders.
  if command -v unzip >/dev/null; then
    unzip -q "$zip" -d "$work/$name"
  else
    7z x -o"$(cygpath -w "$work/$name")" "$zip" >/dev/null
  fi
  (cd "$work/$name" && find . ! -type d | sed 's|^\./||' | LC_ALL=C sort) >"$work/found"
  diff "$work/expected" "$work/found" || fail "$name.zip does not hold what it should."
  folder=$work/$name/$name
  while IFS= read -r file; do
    [ -s "$work/$name/$file" ] || fail "$file is empty."
  done <"$work/found"

  cmp "$repository/LICENSE" "$folder/LICENSE"
  system=${name#asd.4op-}
  "$repository/scripts/install-text.sh" "${system%-*}" "${system#*-}" | cmp - "$folder/INSTALL.txt"
  # `third-party.sh` has checked that every dependency is in it. This is whether it is the text for
  # this plugin, and whole.
  while IFS= read -r part; do
    grep -qE "^For: $part" "$folder/THIRD-PARTY.txt" || fail "$name.zip has no licence of $part."
  done < <(tr '|' '\n' <<<"$licences")

  echo "$name.zip, $(wc -c <"$zip" | tr -d ' ') bytes:"
  sed 's/^/  /' "$work/found"
done
