---
name: task
description: Run a Sortie task end to end in its own git worktree. `/task <name> <goal>` writes the spec, creates the worktree, implements, verifies, pushes and opens a PR without stopping to ask. `/task clean <name>` removes the worktree once the PR is merged.
---

# /task

Autonomous parallel-task workflow. Uses `scripts/wt.sh`, `scripts/wt-clean.sh` and
`docs/tasks/_template.md`. Follow CLAUDE.md throughout (safety rules, Rust conventions,
teaching mode, definition of done).

Arguments: `<name> <goal...>` or `clean <name>`. `<name>` matches `^[a-z0-9][a-z0-9-]*$`.
If `<name>` or the goal is missing, ask for it. Otherwise do not ask for confirmation
between steps.

## `/task <name> <goal>`

1. **Worktree.** Run `scripts/wt.sh <name>` from the source checkout. It creates
   `../Sortie-<name>` on `feat/<name>` from `origin/main`. Do all further work inside that
   directory with absolute paths, never in the source checkout. If it reports that no spec
   exists yet, that is expected: the spec is written next.
2. **Spec.** In the worktree, copy `docs/tasks/_template.md` to `docs/tasks/<name>.md` and
   fill it in from the goal and `docs/implementation-plan.md` (as it exists on `origin/main`):
   goal, May touch, Must not touch, Dependencies, safety checklist. Keep the scope as small as
   one vertical slice. The spec is committed with the feature in step 8.
3. **Overlap check.** Run `git worktree list` and read the specs in `docs/tasks/` of the other
   open task worktrees (and the source checkout). If their "May touch" paths overlap yours
   (especially schema, migrations, `Cargo.toml`/`Cargo.lock`, journal/undo core), narrow your
   scope or stop and report the conflict. Do not start overlapping work.
4. **Stop only for real ambiguity.** CLAUDE.md requires asking when requirements are
   ambiguous in a way that affects data safety or architecture. Ask then, and only then. If
   you stop here or at step 3, leave the worktree and spec in place and say so in the report.
5. **Implement.** Spawn a general-purpose Agent whose prompt says: work only in
   `/…/Sortie-<name>`, implement `docs/tasks/<name>.md`, stay inside its scope, follow
   CLAUDE.md, commit in small steps. Give it the spec text, not just the path.
6. **Verify.** In the worktree run, and fix until all pass:
   ```
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   cargo build
   ```
   Report honestly if something cannot be made to pass; do not open a PR claiming success.
7. **Review.** Run `/code-review high` on the worktree's diff against `origin/main`. Fix
   confirmed findings, then re-run step 6.
8. **Ship.** Commit the spec with the feature, `git push -u origin feat/<name>`, and open a
   PR with `gh pr create --base main`. The body has a summary, the checklist state, and the
   exact verification results.
9. **Report.** Give the PR URL, what was done, and anything left open. Do not merge: the
   maintainer merges.

## `/task clean <name>`

1. Check the PR state with `gh pr view feat/<name> --json state`. If it is not `MERGED`,
   report that and stop.
2. Run `scripts/wt-clean.sh <name>`. If it refuses because the worktree has untracked or
   modified files, list them and stop; never use `--force`.
3. Report what was removed.

## Never

- Never merge a PR, force-push, or use `--force` on worktree removal.
- Never work outside the task's "May touch" scope. If the task needs more, update the spec,
  re-run the overlap check, and say so in the PR.
