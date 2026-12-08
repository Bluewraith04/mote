#!/usr/bin/env bash
# Builds libfs.so and libfs.a into $MOTE_LIB_OUT.
set -eu
here=$(dirname "$0")
cache=$(mktemp -d)
trap 'rm -rf "$cache"' EXIT
zig build-lib "$here/fs.zig" -dynamic -OReleaseSafe -fPIC -fstrip -fno-stack-check -fsingle-threaded --cache-dir "$cache" --global-cache-dir "$cache" -femit-bin="$MOTE_LIB_OUT/libfs.so" -fno-emit-h
# `ar D` stores the object under a bare name with zeroed times and owners, so every build of the archive is the same.
zig build-obj "$here/fs.zig" -OReleaseSafe -fPIC -fstrip -fno-stack-check -fsingle-threaded -fno-compiler-rt --cache-dir "$cache" --global-cache-dir "$cache" -femit-bin="$cache/fs.o" -fno-emit-h
ar rcsD "$cache/libfs.a" "$cache/fs.o"
mv -f "$cache/libfs.a" "$MOTE_LIB_OUT/libfs.a"
