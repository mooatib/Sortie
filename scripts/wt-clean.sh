#!/usr/bin/env bash
# Remove a task worktree and its branch, only if the branch is merged.
# Detects normal merges and squash merges.
# usage: scripts/wt-clean.sh <name>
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
  merged=yes   # regular or fast-forward merge
elif ! git -C "$root" cherry origin/main "$branch" | grep -q '^+'; then
  merged=yes   # every commit has an equivalent on main (rebase merge)
elif command -v gh >/dev/null 2>&1 \
  && [ -n "$(gh pr list --head "$branch" --state merged --json number --jq '.[].number' 2>/dev/null)" ]; then
  merged=yes   # squash merge: GitHub says the PR was merged
fi

if [ "$merged" != yes ]; then
  echo "error: $branch is not merged into origin/main; refusing to delete." >&2
  exit 1
fi

# No --force: git refuses if the worktree has uncommitted changes.
git -C "$root" worktree remove "$dir"
# -D is safe here: merged-ness was verified above (git's own -d check
# cannot see squash merges).
git -C "$root" branch -D "$branch"
echo "removed $dir and $branch"
