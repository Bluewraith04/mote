#!/usr/bin/env bash
# Copies the committed state of this repository into a checkout of the public mirror, tests it, commits and tags it, and builds the source asset; it pushes nothing.
# Usage: update-mirror.sh VERSION [DEST] [--skip-tests] [--message-file FILE] [--windows-libs DIR]
# --windows-libs is the mote_std folder of a Windows checkout with built libraries; it adds the x86_64-windows source asset.
set -euo pipefail

root=$(git -C "$(dirname "$0")/.." rev-parse --show-toplevel)
. "$root/tools/release/mirror-lib.sh"

version=""
dest="$HOME/projects/mote-mirror"
skip_tests=0
message_file=""
windows_libs=""
positional=0
expect_message=0
expect_windows=0
for arg in "$@"; do
    if [ "$expect_message" = 1 ]; then
        message_file=$arg
        expect_message=0
        continue
    fi
    if [ "$expect_windows" = 1 ]; then
        windows_libs=$arg
        expect_windows=0
        continue
    fi
    case $arg in
        --skip-tests) skip_tests=1 ;;
        --message-file) expect_message=1 ;;
        --windows-libs) expect_windows=1 ;;
        *)
            positional=$((positional + 1))
            if [ "$positional" = 1 ]; then version=$arg; else dest=$arg; fi
            ;;
    esac
done
[ -n "$version" ] || { echo "usage: update-mirror.sh VERSION [DEST] [--skip-tests] [--message-file FILE] [--windows-libs DIR]" >&2; exit 2; }
[ -z "$message_file" ] || [ -f "$message_file" ] || { echo "error: no message file $message_file" >&2; exit 2; }
[ -z "$windows_libs" ] || [ -d "$windows_libs" ] || { echo "error: no Windows mote_std folder $windows_libs" >&2; exit 2; }
tag="v$version"

mirror_require_clean "$root"
manifest=$(sed -n '/^\[workspace.package\]/,/^\[/ s/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)
if [ "$manifest" != "$version" ]; then
    echo "error: Cargo.toml says $manifest, not $version; bump the manifest first" >&2
    exit 1
fi
[ -d "$dest/.git" ] || { echo "error: $dest is not a checkout of the mirror; clone it first" >&2; exit 1; }
mirror_require_clean "$dest"
if git -C "$dest" rev-parse -q --verify "refs/tags/$tag" >/dev/null; then
    echo "error: $dest already has the tag $tag" >&2
    exit 1
fi

trap 'rm -rf "$dest/target"' EXIT
mirror_sync "$root" "$dest" "$skip_tests" "Mote $version" "$message_file"

git -C "$dest" tag -a "$tag" -m "Mote $version"
echo "tagged $tag at $(git -C "$dest" rev-parse --short HEAD); push with: git -C $dest push origin main $tag"

"$root/tools/release/package-source.sh" "$version" --out "$root/target/release-asset"
if [ -n "$windows_libs" ]; then
    "$root/tools/release/package-source.sh" "$version" --out "$root/target/release-asset" --triple x86_64-windows --libs "$windows_libs"
fi
"$root/tools/release/package-docs.sh" "$version" --out "$root/target/release-asset"
echo "attach the generated files above to the $tag release"
