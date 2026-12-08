#!/usr/bin/env bash
# Installs `mote` with `cargo install`, builds the std natives, and copies `mote_std/`, the docs site and `mote-lsp` into $MOTE_HOME (default ~/.mote).
# Usage: ./install.sh [--skip-natives] [--skip-docs] [--skip-lsp]
# Set CARGO_NET_OFFLINE=true to build without the network.
set -eu
root=$(cd "$(dirname "$0")" && pwd)
mote_home=${MOTE_HOME:-"$HOME/.mote"}
natives=yes
docs=yes
lsp=yes
for arg in "$@"; do
  case "$arg" in
    --skip-natives) natives=no ;;
    --skip-docs) docs=no ;;
    --skip-lsp) lsp=no ;;
    --compile-std) ;; # The natives are built by default.
    *) echo "usage: ./install.sh [--skip-natives] [--skip-docs] [--skip-lsp]" >&2; exit 2 ;;
  esac
done

warn() { echo "warning: $*" >&2; }

# Replaces directory $2 with directory $1 in one rename.
swap_in() {
  rm -rf "$2"
  mv "$1" "$2"
}

if [ $natives = yes ]; then
  "$root/tools/build-std-libs.sh" --core "$root/mote_std"
fi

cargo install --path "$root/mote" --locked
mote_bin=$(command -v mote || echo "${CARGO_HOME:-$HOME/.cargo}/bin/mote")

mkdir -p "$mote_home"
dest="$mote_home/mote_std"
stage="$mote_home/.mote_std.$$"
rm -rf "$stage"
mkdir -p "$stage"
tar -C "$root/mote_std" --exclude='rust/target' --exclude='target' --exclude='lib/vendor' --exclude='.sdl3-build' -cf - . | tar -C "$stage" -xf -
swap_in "$stage" "$dest"
echo "installed mote_std -> $dest"

if [ $docs = yes ]; then
  docs_stage="$mote_home/.docs.$$"
  rm -rf "$docs_stage"
  if command -v mdbook >/dev/null 2>&1 && mdbook build "$root/docs" --dest-dir "$docs_stage" >/dev/null 2>&1; then
    rm -f "$docs_stage/book.toml"
    swap_in "$docs_stage" "$mote_home/docs"
    echo "installed docs -> $mote_home/docs"
  elif [ -f "$root/target/docs-site/index.html" ]; then
    rm -rf "$docs_stage"
    cp -R "$root/target/docs-site" "$docs_stage"
    rm -f "$docs_stage/book.toml"
    swap_in "$docs_stage" "$mote_home/docs"
    echo "installed prebuilt docs -> $mote_home/docs"
  else
    rm -rf "$docs_stage"
    warn "skipped docs: install mdbook (cargo install mdbook) and run again"
  fi
fi

# Copies the built language server to $1/mote-lsp in one rename.
place_lsp() {
  mkdir -p "$1"
  cp "$2" "$1/.mote-lsp.$$"
  chmod +x "$1/.mote-lsp.$$"
  mv -f "$1/.mote-lsp.$$" "$1/mote-lsp"
  echo "installed mote-lsp -> $1/mote-lsp"
}

if [ $lsp = yes ] && [ -f "$root/tools/mote-lsp/mote.toml" ]; then
  lsp_built="$root/tools/mote-lsp/target/mote_lsp"
  if "$root/tools/build-analyzer.sh" && (cd "$root/tools/mote-lsp" && "$mote_bin" build --core "$dest") && [ -f "$lsp_built" ]; then
    place_lsp "$mote_home/bin" "$lsp_built"
    cargo_bin_dir="${CARGO_HOME:-$HOME/.cargo}/bin"
    if [ -d "$cargo_bin_dir" ] && [ "$cargo_bin_dir" != "$mote_home/bin" ]; then
      place_lsp "$cargo_bin_dir" "$lsp_built"
    fi
  else
    warn "skipped mote-lsp: its build failed"
  fi
fi
