#!/usr/bin/env bash
# Prints INSTALL.txt for a download. `docs/install/README.md` explains the texts it is made from.
# Usage: scripts/install-text.sh <Windows, macOS or Linux> <CLAP, VST3 or AU>
set -euo pipefail

system=$1 format=$2
cd "$(dirname "$0")/../docs/install"

case $format in
  CLAP) plugin=asd.4op.clap ;;
  VST3) plugin=asd.4op.vst3 ;;
  AU) plugin=asd.4op.component ;;
esac
case $system-$format in
  Linux-CLAP) folder='~/.clap' ;;
  Linux-VST3) folder='~/.vst3' ;;
  macOS-AU) folder='~/Library/Audio/Plug-Ins/Components' ;;
  macOS-*) folder="~/Library/Audio/Plug-Ins/$format" ;;
  # The text names both of its folders.
  Windows-CLAP | Windows-VST3) folder= ;;
  *)
    echo "There is no $format for $system." >&2
    exit 1
    ;;
esac

case $system in
  Windows) presets='%APPDATA%\\asd.4op\\presets' ;;
  macOS) presets='~/Library/Application Support/asd.4op/presets' ;;
  Linux) presets='~/.local/share/asd.4op/presets' ;;
esac

sed -e '/^@Presets.txt@$/{r Presets.txt' -e 'd;}' "$system.txt" |
  sed -e "s/^\[$format\] //" -e "s/^\[$system\] //" -e '/^\[[A-Za-z0-9]*\] /d' \
    -e "s|@FORMAT@|$format|g" -e "s|@ZIP@|asd.4op-$system-$format|g" -e "s|@PLUGIN@|$plugin|g" \
    -e "s|@FOLDER@|$folder|g" -e "s|@PRESETS@|$presets|g"
