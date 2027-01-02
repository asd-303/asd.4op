#!/usr/bin/env bash
# Prints THIRD-PARTY.txt for a download: everything that is compiled into one plugin, or the page, on the given
# systems, with the licence texts, each text once. They come from the packages themselves, by
# the list of dependencies, and it fails if one has no text.
# Usage: scripts/third-party.sh <asd4op-clap, asd4op-vst3, asd4op-au or asd4op-browser> <Rust target>...
set -euo pipefail

cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/texts" "$work/names"
: >"$work/list"
: >"$work/order"

fail() {
  echo "$1" >&2
  exit 1
}

# Usage: text <name of the part> <file>
# Remembers the file as a text of that part. Parts with the same text share it.
text() {
  local id
  # Without the line ends of Windows, and without empty lines at the end.
  id=$(printf '%s\n' "$(tr -d '\r' <"$2")" | tee "$work/text" | cksum | tr ' ' -)
  [ -s "$2" ] || fail "$2 is empty."
  if [ ! -e "$work/texts/$id" ]; then
    mv "$work/text" "$work/texts/$id"
    echo "$id" >>"$work/order"
  fi
  if ! grep -qxF "$1" "$work/names/$id" 2>/dev/null; then
    echo "$1" >>"$work/names/$id"
  fi
}

# Usage: part <name of the part> <its licence> <file>...
part() {
  local name=$1 licence=$2 file
  shift 2
  [ $# -gt 0 ] || fail "$name has no licence text."
  echo "$name: $licence" >>"$work/list"
  for file in "$@"; do
    text "$name" "$file"
  done
}

# Fills `found` with the files in a folder, and in folders inside it, that hold a licence.
find_texts() {
  local file
  found=()
  while IFS= read -r file; do
    found+=("$file")
  done < <(find "$@" -type f \( -iname 'licen[cs]e*' -o -iname 'unlicense*' -o -iname 'copying*' \
    -o -iname 'copyright*' -o -iname 'notice*' \) ! -name '*.rs' | LC_ALL=C sort)
}

toolchain=$(rustc --print sysroot | tr '\\' /)/share/doc/rust
wrapper=

package() {
  local name=$1 version=$2 licence=$3 folder
  for folder in "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/"$name-$version"; do
    [ ! -d "$folder" ] || break
  done
  [ -d "$folder" ] || fail "The files of $name $version are not in cargo's registry."
  if [ "$name" = clap-wrapper ]; then
    # What it brings along gets a part each.
    wrapper=$folder
    find_texts "$folder" -maxdepth 1
  else
    find_texts "$folder"
  fi
  if [ ${#found[@]} -eq 0 ]; then
    case $name in
      # Their text only names the MIT licence, so the text of that comes from Rust.
      objc2 | objc2-* | block2 | dispatch2) found=(licences/objc2.md "$toolchain/licenses/MIT.txt") ;;
      *) fail "$name $version has no licence text. See licences/README.md." ;;
    esac
  fi
  part "$name $version" "$licence" "${found[@]}"
}

[ $# -ge 2 ] || fail "Usage: $0 <crate> <Rust target>..."
crate=$1
shift
for target in "$@"; do
  cargo tree --locked --package "$crate" --target "$target" --edges normal --prefix none \
    --format '{p}|{l}'
done >"$work/tree"

# The first line of a package can be the full one or a repetition, which cargo marks with a star.
sed 's/ (\*)$//' "$work/tree" | LC_ALL=C sort -u >"$work/packages"
while IFS='|' read -r line licence; do
  name=${line%% *}
  version=${line#* v}
  case $name in
    asd4op-*) ;;
    *)
      # What is ours but not only for asd.4op is listed with our own licence.
      if [ -e "crates/$name/Cargo.toml" ]; then
        part "$name ${version%% *}" "$licence" LICENSE
      else
        package "$name" "${version%% *}" "$licence"
      fi
      ;;
  esac
done <"$work/packages"

# The C and C++ code inside clap-wrapper, which the CLAP does without. A part that is new there has
# to be looked at here.
if [ -n "$wrapper" ]; then
  case "$*" in
    *-apple-*) apple=yes ;;
    *) apple= ;;
  esac
  for folder in "$wrapper"/external/*/ "$wrapper"/external/clap-wrapper/libs/*/; do
    folder=${folder%/}
    case ${folder#"$wrapper"/external/} in
      clap) part "CLAP headers" MIT "$folder/LICENSE" ;;
      clap-wrapper)
        part "clap-wrapper, the C++ code" MIT "$folder/LICENSE"
        # Declarations out of the ARA SDK. The comment above them says whose they are.
        sed '/^[^/]/{/^#/!q;}' "$folder/src/detail/ara/ara.h" | grep '^//' >"$work/ara"
        grep -q 'ARA is Copyright' "$work/ara" || fail "ARA's notice is elsewhere now."
        part "ARA declarations in clap-wrapper" Apache-2.0 "$work/ara" "$wrapper/LICENSE-APACHE"
        ;;
      clap-wrapper/libs/fmt)
        # The licence is the first comment of this file.
        sed '/\*\//q' "$folder/fmt/format.h" >"$work/fmt"
        grep -q 'Permission is hereby granted' "$work/fmt" || fail "fmt's licence is elsewhere now."
        part "{fmt}" "MIT, with an exception for compiled code" "$work/fmt"
        ;;
      clap-wrapper/libs/psl)
        [ "$crate" != asd4op-vst3 ] ||
          part "PreSonus Plug-In Extensions" "public domain" "$folder/README.md"
        ;;
      vst3sdk) [ "$crate" != asd4op-vst3 ] || part "VST 3 SDK" MIT "$folder/LICENSE.txt" ;;
      AudioUnitSDK) [ "$crate" != asd4op-au ] || part "AudioUnitSDK" Apache-2.0 "$folder/LICENSE.txt" ;;
      filesystem) [ -z "$apple" ] || part "ghc::filesystem" MIT "$folder/LICENSE" ;;
      *) fail "clap-wrapper has a new part, $folder." ;;
    esac
  done
elif [ "$crate" != asd4op-clap ] && [ "$crate" != asd4op-browser ]; then
  fail "clap-wrapper is not among the dependencies of $crate."
fi

part "vello, which the filling of shapes follows" MIT licences/vello.txt
part "kurbo, which the outlines of lines follow" MIT licences/kurbo.txt
part "DM Sans, a font" OFL-1.1 crates/asd4op-ui/fonts/DMSans-OFL.txt
part "Fira Sans, a font" OFL-1.1 crates/asd4op-ui/fonts/FiraSans-OFL.txt

# Rust has one document for its library and everything in it, as a web page.
library=$toolchain/COPYRIGHT-library.html
[ -s "$library" ] || fail "Rust's $library is missing."
sed -e '/<head>/,/<\/head>/d' -e 's/<[^>]*>//g' -e 's/&#34;/"/g' -e "s/&#39;/'/g" \
  -e 's/&#60;/</g' -e 's/&#62;/>/g' -e 's/&lt;/</g' -e 's/&gt;/>/g' -e 's/&quot;/"/g' \
  -e 's/&#38;/\&/g' -e 's/&amp;/\&/g' -e 's/[[:space:]]*$//' "$library" | cat -s >"$work/library"
part "Rust standard library, $(rustc --version)" "Apache-2.0 OR MIT, and others" "$work/library"

line=$(printf '%80s' '' | tr ' ' =)
echo "asd.4op is free software under the GNU General Public License; see LICENSE. It contains the work"
echo "of others, and parts of ours that are not only for asd.4op, listed here with their licences. The"
echo "texts follow, each with the parts it is for."
echo
LC_ALL=C sort "$work/list"
while IFS= read -r id; do
  printf '\n%s\n' "$line"
  sed 's/^/For: /' "$work/names/$id"
  printf '%s\n\n' "$line"
  cat "$work/texts/$id"
done <"$work/order"
