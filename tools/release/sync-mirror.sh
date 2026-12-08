#!/usr/bin/env bash
# Copies the committed state of this repository into a checkout of the public mirror, tests it, and commits it with a message, without a tag or release assets; it pushes nothing.
# Usage: sync-mirror.sh MESSAGE [DEST] [--skip-tests] [--message-file FILE]
# MESSAGE is the commit subject; --message-file adds a body. Use update-mirror.sh for a release.
set -euo pipefail

root=$(git -C "$(dirname "$0")/.." rev-parse --show-toplevel)
. "$root/tools/release/mirror-lib.sh"

subject=""
dest="$HOME/projects/mote-mirror"
skip_tests=0
message_file=""
positional=0
expect_message=0
for arg in "$@"; do
    if [ "$expect_message" = 1 ]; then
        message_file=$arg
        expect_message=0
        continue
    fi
    case $arg in
        --skip-tests) skip_tests=1 ;;
        --message-file) expect_message=1 ;;
        -*) echo "unknown argument: $arg" >&2; exit 2 ;;
        *)
            positional=$((positional + 1))
            if [ "$positional" = 1 ]; then subject=$arg; else dest=$arg; fi
            ;;
    esac
done
[ -n "$subject" ] || { echo "usage: sync-mirror.sh MESSAGE [DEST] [--skip-tests] [--message-file FILE]" >&2; exit 2; }
[ -z "$message_file" ] || [ -f "$message_file" ] || { echo "error: no message file $message_file" >&2; exit 2; }

mirror_require_clean "$root"
[ -d "$dest/.git" ] || { echo "error: $dest is not a checkout of the mirror; clone it first" >&2; exit 1; }
mirror_require_clean "$dest"

trap 'rm -rf "$dest/target"' EXIT
mirror_sync "$root" "$dest" "$skip_tests" "$subject" "$message_file"
if [ "$mirror_committed" = 1 ]; then
    echo "push with: git -C $dest push origin main"
fi
