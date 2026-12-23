#!/usr/bin/env bash
# Builds Steinberg's VST3 validator, a program that loads a plugin and checks how it behaves.
# Prints where it is. Needs git, CMake, a C++ compiler and the development files of X11 and
# gtkmm 3, which the SDK looks for even though the validator uses neither.
set -euo pipefail

tag=v3.8.1_build_84
# What the tag stood for when it was chosen. The commit also fixes the submodules.
commit=3cdf9ca5d1f5b1b21e0a86832aa4abe55607bd96

cd "$(dirname "$0")/.."
folder=$(realpath -m "${CARGO_TARGET_DIR:-target}")/vst3-validator
sdk=$folder/sdk
build=$folder/build

# All progress goes to the error output, so that only the path is left for the caller.
{
  if [ ! -d "$sdk" ]; then
    git clone --depth 1 --branch "$tag" https://github.com/steinbergmedia/vst3sdk.git "$sdk"
  fi
  if [ "$(git -C "$sdk" rev-parse HEAD)" != "$commit" ]; then
    echo "$sdk is not at $commit ($tag)."
    exit 1
  fi
  git -C "$sdk" submodule update --init --depth 1 base cmake pluginterfaces public.sdk

  cmake -S "$sdk" -B "$build" -DCMAKE_BUILD_TYPE=Release \
    -DSMTG_ENABLE_VST3_PLUGIN_EXAMPLES=OFF -DSMTG_ENABLE_VSTGUI_SUPPORT=OFF \
    -DSMTG_RUN_VST_VALIDATOR=OFF
  cmake --build "$build" --config Release --target validator --parallel 6
} >&2
# On Windows it ends in `.exe`, which can be left out.
echo "$build/bin/Release/validator"
