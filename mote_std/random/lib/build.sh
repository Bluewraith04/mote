#!/usr/bin/env bash
# Builds librandom.so and librandom.a into $MOTE_LIB_OUT.
set -eu
here=$(dirname "$0")
cache=$(mktemp -d)
trap 'rm -rf "$cache"' EXIT
zig build-lib "$here/random.zig" -dynamic -OReleaseSafe -fPIC -fstrip -fno-stack-check -fsingle-threaded --cache-dir "$cache" --global-cache-dir "$cache" -femit-bin="$MOTE_LIB_OUT/librandom.so" -fno-emit-h
# `ar D` stores the object under a bare name with zeroed times and owners, so every build of the archive is the same.
zig build-obj "$here/random.zig" -OReleaseSafe -fPIC -fstrip -fno-stack-check -fsingle-threaded -fno-compiler-rt --cache-dir "$cache" --global-cache-dir "$cache" -femit-bin="$cache/random.o" -fno-emit-h
ar rcsD "$cache/librandom.a" "$cache/random.o"
mv -f "$cache/librandom.a" "$MOTE_LIB_OUT/librandom.a"
