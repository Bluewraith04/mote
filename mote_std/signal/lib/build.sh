#!/usr/bin/env bash
# Builds libsignal.so and libsignal.a into $MOTE_LIB_OUT.
set -eu
here=$(dirname "$0")
cache=$(mktemp -d)
trap 'rm -rf "$cache"' EXIT
zig build-lib "$here/signal.zig" -dynamic -OReleaseSafe -fPIC -fstrip -fno-stack-check --cache-dir "$cache" --global-cache-dir "$cache" -femit-bin="$MOTE_LIB_OUT/libsignal.so" -fno-emit-h
# `ar D` stores the object under a bare name with zeroed times and owners, so every build of the archive is the same.
zig build-obj "$here/signal.zig" -OReleaseSafe -fPIC -fstrip -fno-stack-check -fno-compiler-rt --cache-dir "$cache" --global-cache-dir "$cache" -femit-bin="$cache/signal.o" -fno-emit-h
ar rcsD "$cache/libsignal.a" "$cache/signal.o"
mv -f "$cache/libsignal.a" "$MOTE_LIB_OUT/libsignal.a"
