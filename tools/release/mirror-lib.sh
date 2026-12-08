# Shared by update-mirror.sh and sync-mirror.sh: what the public mirror holds and the checks on it.

# Copies the tracked files of the repository at $1 into $2, without the offline setting of the development machine.
mirror_copy() {
    local root=$1 dest=$2
    (
        cd "$root"
        git ls-files -z -- . ':!:.cargo/config.toml' ':!:GEMINI.md' ':!:CLAUDE.md' | tar --null -T - -cf - | tar -xf - -C "$dest"
    )
    # `tools/check.sh` asks for that setting, which the mirror does not have.
    sed -i "/offline = true/d" "$dest/tools/check.sh"
    if grep -q "offline = true" "$dest/tools/check.sh"; then
        echo "error: tools/check.sh still asks for offline = true" >&2
        return 1
    fi
}

# Fails when a file the mirror checkout $1 would commit names a private path or note; ignored build outputs are never committed, so they are not read.
mirror_check_leaks() {
    local leaks
    leaks=$(cd "$1" && git ls-files -z --cached --others --exclude-standard -- . ':!:tools/release/mirror-lib.sh' | xargs -0 -r grep -IHn -E -e 'ADR[ -]?[0-9]{4}|docs/adr|Checkpoint\.md|/mnt/c/|C:\\src\\' -e "$HOME/" -- 2>/dev/null || true)
    if [ -n "$leaks" ]; then
        echo "error: private references in the mirror:" >&2
        echo "$leaks" >&2
        return 1
    fi
}

mirror_require_clean() {
    if [ -n "$(git -C "$1" status --porcelain --untracked-files=no)" ]; then
        echo "error: commit the working tree of $1 first; the mirror is built from committed files" >&2
        return 1
    fi
}

# Replaces the files of the mirror checkout $2 with the committed files of $1, checks for leaks, runs the tests unless $3 is 1, and commits with subject $4 and the body in file $5 (optional).
# Sets mirror_committed to 1 when it committed; the caller removes "$2/target" when it is done.
mirror_sync() {
    local root=$1 dest=$2 skip_tests=$3 subject=$4 body_file=${5:-} pinned
    mirror_committed=0
    pinned=$(git -C "$dest" show HEAD:editors/zed/extension.toml 2>/dev/null | sed -n 's/^rev = "\(.*\)"/\1/p' || true)
    (cd "$dest" && git ls-files -z | xargs -0 rm -f)
    find "$dest" -type d -empty -not -path "$dest/.git" -not -path "$dest/.git/*" -delete
    mirror_copy "$root" "$dest"
    # The old pin stays until the grammar's own commit exists, so a failed run leaves nothing half pinned.
    if [ -n "$pinned" ]; then
        sed -i "s/^rev = \".*\"/rev = \"$pinned\"/" "$dest/editors/zed/extension.toml"
    fi

    if ! mirror_check_leaks "$dest"; then
        mirror_restore "$dest"
        return 1
    fi
    if [ "$skip_tests" = 0 ]; then
        if ! (cd "$dest" && cargo test --workspace --locked --no-fail-fast); then
            echo "error: the mirror's tests failed; nothing was committed" >&2
            mirror_restore "$dest"
            return 1
        fi
    fi

    git -C "$dest" add -A
    if git -C "$dest" diff --cached --quiet; then
        echo "no changes since the last mirror commit"
        return 0
    fi
    if [ -n "$body_file" ]; then
        { printf '%s\n\n' "$subject"; cat "$body_file"; } | git -C "$dest" commit -q -F -
    else
        git -C "$dest" commit -q -m "$subject"
    fi
    # Zed fetches the grammar at `rev`, so it names the last commit that changed the grammar.
    if [ -z "$pinned" ] || ! git -C "$dest" diff --quiet HEAD~1 HEAD -- editors/tree-sitter-mote; then
        sed -i "s/^rev = \".*\"/rev = \"$(git -C "$dest" rev-parse HEAD)\"/" "$dest/editors/zed/extension.toml"
        git -C "$dest" commit -q -am "Pin the Zed grammar to the grammar's last change"
    fi
    mirror_committed=1
    echo "committed \"$subject\" in $dest"
}

# Puts the mirror checkout $1 back to its last commit.
mirror_restore() {
    git -C "$1" checkout -q -- .
    git -C "$1" clean -fdq
}
