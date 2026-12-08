#!/usr/bin/env bash
# Builds `mote-analyzer` into `tools/mote-lsp/lib/x86_64-linux/`.
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
out="$root/tools/mote-lsp/lib/x86_64-linux"
target="$root/target"

mkdir -p "$out"
cargo build --release --manifest-path "$root/Cargo.toml" -p mote-analyzer

cp "$target/release/libmote_analyzer.so" "$out/.libmote_analyzer.so.$$"
mv -f "$out/.libmote_analyzer.so.$$" "$out/libmote_analyzer.so"

if [ -f "$target/release/libmote_analyzer.a" ]; then
  # Keep only `mote_analyzer_*` global so its Rust std cannot clash with `libmote_runtime.a`.
  work=$(mktemp -d)
  ld -r --whole-archive "$target/release/libmote_analyzer.a" -o "$work/mote_analyzer.o"
  objcopy -w --keep-global-symbol='mote_analyzer_*' --keep-global-symbol='DW.ref.*' "$work/mote_analyzer.o"
  ar rcs "$out/.libmote_analyzer.a.$$" "$work/mote_analyzer.o"
  mv -f "$out/.libmote_analyzer.a.$$" "$out/libmote_analyzer.a"
  rm -rf "$work"
fi

if [ ! -f "$out/libmote_analyzer.so" ]; then
  echo "mote_analyzer: build wrote no $out/libmote_analyzer.so" >&2
  exit 1
fi

echo "built $out/libmote_analyzer.so"
