#!/usr/bin/env bash
# Builds mote-docs-VERSION.tar.gz (the mdBook HTML of docs/, served by `mote docs`) and its .sha256.
# Usage: package-docs.sh VERSION [--out DIR] | package-docs.sh --check [--twice]
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
version=""
out="$root/target/docs-asset"
check=no
twice=no
while [ $# -gt 0 ]; do
  case "$1" in
    --check) check=yes ;;
    --twice) twice=yes ;;
    --out) mkdir -p "${2:?--out needs a directory}"; out=$(cd "$2" && pwd); shift ;;
    -*) echo "unknown argument: $1" >&2; exit 2 ;;
    *) version="$1" ;;
  esac
  shift
done
if [ $check = yes ]; then
  version=${version:-check}
fi
if [ -z "$version" ]; then
  echo "usage: package-docs.sh VERSION [--out DIR] | --check [--twice]" >&2
  exit 2
fi
if [ $twice = yes ] && [ $check = no ]; then
  echo "--twice goes with --check" >&2
  exit 2
fi

command -v mdbook >/dev/null 2>&1 || { echo "package-docs.sh needs mdbook (cargo install mdbook)" >&2; exit 1; }

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
if [ $check = yes ]; then
  out="$work/out"
fi
mkdir -p "$out"

name="mote-docs-$version"

# Builds `$1/$name.tar.gz` and `$1/$name.tar.gz.sha256`.
package() {
  local dest=$1 stage="$work/stage"
  rm -rf "$stage"
  mkdir -p "$stage/$name"
  mdbook build "$root/docs" --dest-dir "$stage/$name/docs" >/dev/null 2>&1
  rm -f "$stage/$name/docs/book.toml"
  tar -C "$stage" --sort=name --format=gnu --owner=0 --group=0 --numeric-owner --mtime="@${SOURCE_DATE_EPOCH:-0}" --mode='u+rw,go+r,go-w,a+X' -cf - "$name" | gzip -n -9 > "$dest/$name.tar.gz"
  (cd "$dest" && sha256sum "$name.tar.gz" > "$name.tar.gz.sha256")
}

package "$out"

if [ $check = no ]; then
  echo "$out/$name.tar.gz"
  cat "$out/$name.tar.gz.sha256"
  exit 0
fi

failed=0
fail() {
  echo "FAIL: $1" >&2
  failed=$((failed + 1))
}

(cd "$out" && sha256sum -c --quiet "$name.tar.gz.sha256") || fail "the .sha256 does not match the archive"
tar -tzf "$out/$name.tar.gz" > "$work/list"
has() { grep -qxF "$name/$1" "$work/list"; }

has docs/index.html || fail "no docs/index.html"
has docs/404.html || fail "no docs/404.html"
if grep -q '\.mote$' "$work/list"; then
  fail "the archive holds Mote sources"
fi
if grep -q '/book\.toml$' "$work/list"; then
  fail "the archive includes book.toml"
fi
if grep -qE '/(tests|target)/' "$work/list"; then
  fail "the archive holds tests or build output"
fi
if tar -tvzf "$out/$name.tar.gz" | grep -vq ' root/root \| 0/0 '; then
  fail "a file in the archive has an owner"
fi

if [ $twice = yes ]; then
  mkdir "$work/again"
  package "$work/again"
  if cmp -s "$out/$name.tar.gz" "$work/again/$name.tar.gz"; then
    echo "twice: the two archives are the same ($(cut -d' ' -f1 "$out/$name.tar.gz.sha256"))"
  else
    fail "the second archive differs from the first"
  fi
fi

if [ $failed -eq 0 ]; then
  echo "ok: $(wc -l < "$work/list") entries"
fi
[ $failed -eq 0 ]
