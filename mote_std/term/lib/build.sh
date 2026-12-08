#!/usr/bin/env bash
# Builds libterm.so and libterm.a into $MOTE_LIB_OUT.
set -eu
here=$(dirname "$0")
cache=$(mktemp -d)
trap 'rm -rf "$cache"' EXIT
zig build-lib "$here/term.zig" -dynamic -OReleaseSafe -fPIC -fstrip -fno-stack-check -fsingle-threaded --cache-dir "$cache" --global-cache-dir "$cache" -femit-bin="$MOTE_LIB_OUT/libterm.so" -fno-emit-h
# `ar D` stores the object under a bare name with zeroed times and owners, so every build of the archive is the same.
zig build-obj "$here/term.zig" -OReleaseSafe -fPIC -fstrip -fno-stack-check -fsingle-threaded -fno-compiler-rt --cache-dir "$cache" --global-cache-dir "$cache" -femit-bin="$cache/term.o" -fno-emit-h
ar rcsD "$cache/libterm.a" "$cache/term.o"
mv -f "$cache/libterm.a" "$MOTE_LIB_OUT/libterm.a"
