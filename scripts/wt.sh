#!/usr/bin/env bash
# Create a sibling git worktree for a parallel task.
# usage: scripts/wt.sh <name> [base-ref]     (base-ref defaults to origin/main)
#
# The worktree is created NEXT TO the repo (../Sortie-<name>), not inside it,
# so the relative GPUI path ../vendor/zed keeps resolving.
set -euo pipefail

if [ $# -lt 1 ]; then
  echo "usage: $0 <name> [base-ref]" >&2
  exit 1
fi

name=$1
base=${2:-origin/main}

if ! [[ $name =~ ^[a-z0-9][a-z0-9-]*$ ]]; then
  echo "error: name must match ^[a-z0-9][a-z0-9-]*$ (got '$name')" >&2
  exit 1
fi

root=$(git rev-parse --show-toplevel)
dir="$root/../Sortie-$name"
branch="feat/$name"
spec="docs/tasks/$name.md"

if [ -e "$dir" ]; then
  echo "error: $dir already exists" >&2
  exit 1
fi

git -C "$root" fetch origin
# --no-track: the branch must not use origin/main as its upstream.
# Push it later with `git push -u origin $branch`.
git -C "$root" worktree add --no-track "$dir" -b "$branch" "$base"

# The spec is usually uncommitted in the source checkout, so the new
# worktree (built from $base) does not have it. Copy it over.
if [ -f "$dir/$spec" ]; then
  :
elif [ -f "$root/$spec" ]; then
  mkdir -p "$dir/docs/tasks"
  cp "$root/$spec" "$dir/$spec"
  echo "note: copied uncommitted $spec into the worktree" >&2
else
  echo "warning: no task spec at $spec (copy docs/tasks/_template.md first); the worktree has none" >&2
fi

echo "worktree: $(cd "$dir" && pwd)"
echo "branch:   $branch (from $base)"
echo "next:     cd $dir && claude \"Implement $spec. Stay within its listed scope.\""
