#!/usr/bin/env bash
set -euo pipefail

if [ $# -lt 1 ]; then
  echo "usage: $0 <name>" >&2
  exit 1
fi

name=$1
if ! [[ $name =~ ^[a-z0-9][a-z0-9-]*$ ]]; then
  echo "error: name must match ^[a-z0-9][a-z0-9-]*$ (got '$name')" >&2
  exit 1
fi

root=$(git rev-parse --show-toplevel)
dir="$root/../Sortie-$name"
branch="feat/$name"

git -C "$root" fetch origin --prune

if ! git -C "$root" show-ref --verify --quiet "refs/heads/$branch"; then
  echo "error: branch $branch does not exist" >&2
  exit 1
fi

merged=no
if git -C "$root" merge-base --is-ancestor "$branch" origin/main; then
  merged=yes
elif ! git -C "$root" cherry origin/main "$branch" | grep -q '^+'; then
  merged=yes
elif command -v gh >/dev/null 2>&1 \
  && [ -n "$(gh pr list --head "$branch" --state merged --json number --jq '.[].number' 2>/dev/null)" ]; then
  merged=yes
fi

if [ "$merged" != yes ]; then
  echo "error: $branch is not merged into origin/main; refusing to delete." >&2
  exit 1
fi

git -C "$root" worktree remove "$dir"
git -C "$root" branch -D "$branch"
echo "removed $dir and $branch"
