#!/usr/bin/env bash
# Builds libnet.so and libnet.a (sockets, Zig) and libnettls.so and libnettls.a (TLS, Rust) into $MOTE_LIB_OUT.
set -eu
here=$(dirname "$0")
cache=$(mktemp -d)
trap 'rm -rf "$cache"' EXIT
zig build-lib "$here/net.zig" -dynamic -OReleaseSafe -fPIC -fstrip -fno-stack-check -fsingle-threaded --cache-dir "$cache" --global-cache-dir "$cache" -femit-bin="$MOTE_LIB_OUT/libnet.so" -fno-emit-h
# `ar D` stores the object under a bare name with zeroed times and owners, so every build of the archive is the same.
zig build-obj "$here/net.zig" -OReleaseSafe -fPIC -fstrip -fno-stack-check -fsingle-threaded -fno-compiler-rt --cache-dir "$cache" --global-cache-dir "$cache" -femit-bin="$cache/net.o" -fno-emit-h
ar rcsD "$cache/libnet.a" "$cache/net.o"
mv -f "$cache/libnet.a" "$MOTE_LIB_OUT/libnet.a"
cargo build --release --manifest-path "$here/../rust/Cargo.toml" --target-dir "$here/../rust/target"
cp "$here/../rust/target/release/libnettls.so" "$MOTE_LIB_OUT/"
# The archive keeps only its tls_ symbols global, so its Rust std cannot clash with the one in the runtime.
ld -r --whole-archive "$here/../rust/target/release/libnettls.a" -o "$cache/nettls.o"
objcopy -w --keep-global-symbol='tls_*' --keep-global-symbol='DW.ref.*' "$cache/nettls.o"
rm -f "$MOTE_LIB_OUT/libnettls.a"
ar rcs "$MOTE_LIB_OUT/libnettls.a" "$cache/nettls.o"
