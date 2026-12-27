#!/usr/bin/env bash
# Builds the public export of this repository (PROP-2026-0015 C-01, PLAN-2026-0018).
#
#   scripts/export-public.sh [OUT_DIR]      default: ~/.cache/rust-shared-cache-public
#
# OUT_DIR becomes a fresh git repository with one branch, `main`, and the release tags
# below. Every commit is rewritten: one author and committer, only the kept paths
# (scripts/export-public-rewrite.py), no commit that touched only dropped paths. Dates
# are kept, so the same source history always gives the same commit hashes.
# This repository is only read; the export has no remote.
set -euo pipefail

SRC=$(git -C "$(dirname "$0")/.." rev-parse --show-toplevel)
OUT=${1:-$HOME/.cache/rust-shared-cache-public}
SOURCE_BRANCH=${SOURCE_BRANCH:-master}
NAME="Oliver Luo"
EMAIL="luowensheng2018@gmail.com"
TAGS="v0.4.0 v0.5.0 v0.5.1 v0.5.2 v0.5.3 v0.6.0 v0.6.1 v0.7.0 v0.8.0 v0.9.0"
REWRITE="$SRC/scripts/export-public-rewrite.py"

case "$OUT" in "$SRC"|"$SRC"/*) echo "OUT_DIR must be outside $SRC" >&2; exit 2 ;; esac

rm -rf "$OUT"
git clone -q --no-local --single-branch --branch "$SOURCE_BRANCH" "$SRC" "$OUT"
cd "$OUT"
git remote remove origin
git checkout -q -B main
[ "$SOURCE_BRANCH" = main ] || git branch -q -D "$SOURCE_BRANCH"

# Each release tag is carried through the rewrite by a temporary branch, then re-created
# as an annotated tag with the export's identity, the original date and message (N-4).
meta=$(mktemp -d)
trap 'rm -rf "$meta"' EXIT
for t in $TAGS; do
  git -C "$SRC" rev-parse -q --verify "refs/tags/$t^{commit}" >/dev/null || { echo "no tag $t" >&2; exit 1; }
  git branch -q "export-tag/$t" "$(git -C "$SRC" rev-parse "$t^{commit}")"
  git -C "$SRC" for-each-ref "refs/tags/$t" --format='%(taggerdate:raw)' > "$meta/$t.date"
  git -C "$SRC" for-each-ref "refs/tags/$t" --format='%(contents)' | python3 -I "$REWRITE" --check-msg > "$meta/$t.msg"
done
git tag -l | xargs -r git tag -d >/dev/null

export FILTER_BRANCH_SQUELCH_WARNING=1
git filter-branch -f --prune-empty \
  --env-filter "
    export GIT_AUTHOR_NAME='$NAME' GIT_AUTHOR_EMAIL='$EMAIL'
    export GIT_COMMITTER_NAME='$NAME' GIT_COMMITTER_EMAIL='$EMAIL'" \
  --msg-filter "python3 -I '$REWRITE' --check-msg" \
  --tree-filter "python3 -I '$REWRITE'" \
  -- --branches >/dev/null

for t in $TAGS; do
  GIT_COMMITTER_NAME="$NAME" GIT_COMMITTER_EMAIL="$EMAIL" GIT_COMMITTER_DATE="$(cat "$meta/$t.date")" \
    git tag -a --cleanup=verbatim -F "$meta/$t.msg" "$t" "export-tag/$t"
  git branch -q -D "export-tag/$t"
done

# Drop everything the rewrite left behind, so the export holds only the new objects.
git for-each-ref --format='%(refname)' refs/original | xargs -r -n1 git update-ref -d
git reflog expire --expire=now --all
git gc -q --prune=now

echo "export: $OUT"
echo "main:   $(git rev-parse main)"
for t in $TAGS; do echo "$t: $(git rev-parse "$t^{commit}")"; done
