#!/usr/bin/env bash
# Writes llms-full.txt: llms.txt followed by every docs/SUMMARY.md chapter, in order.
# Usage: llms-full.sh [--check]   (--check fails when llms-full.txt is out of date)
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
out="$root/llms-full.txt"
check=0
case "${1:-}" in
  "") ;;
  --check) check=1 ;;
  *) echo "usage: llms-full.sh [--check]" >&2; exit 2 ;;
esac

# Drops carriage returns and leading and trailing blank lines.
trimmed() {
  tr -d '\r' <"$1" | sed -e '/./,$!d' | sed -e ':a' -e '/^\n*$/{$d;N;ba' -e '}'
}

bundle() {
  trimmed "$root/llms.txt"
  grep -o '](\([^)]*\.md\))' "$root/docs/SUMMARY.md" | sed -e 's/^](//' -e 's/)$//' | while read -r chapter; do
    [ -f "$root/docs/$chapter" ] || { echo "llms-full.sh: missing docs/$chapter" >&2; exit 1; }
    printf '\n---\n\n<!-- source: docs/%s -->\n\n' "$chapter"
    trimmed "$root/docs/$chapter" | sed -e 's/^```mote,ignore/```mote/'
  done
}

if [ "$check" = 1 ]; then
  if ! bundle | cmp -s - "$out"; then
    echo "llms-full.txt is out of date; run tools/llms-full.sh" >&2
    exit 1
  fi
  echo "llms-full.txt is up to date"
else
  bundle >"$out.tmp"
  mv "$out.tmp" "$out"
  echo "wrote $out"
fi
