---
name: commit
description: Prepare or create atomic, dependency-ordered commits in the repository's message style.
disable-model-invocation: true
---

# Atomic commits

Follow the checked-out [contribution policy](../../../docs/src/contributing.md#agent-commit-workflow)
and [AGENTS.md](../../../AGENTS.md). Natural-language commit requests reach this local file
directly; manual-only invocation does not make the recipe unavailable.

## Prepare

1. Record HEAD, branch, status, staged/unstaged diffs and untracked files. Preserve the existing
   split and unrelated work. Inspect actual contents for secrets and stray changes.
2. Read `git log --oneline -30` and the last five message bodies, plus any local message/hook
   configuration. Match the observed style. Use current crate names for scopes, or no scope
   for cross-crate changes; count claims from the staged diff or omit them.
3. Plan one concern per commit in dependency order. Keep behavior changes separate from
   refactors, mechanical renames separate from content changes, and manifests with lockfiles.
   Keep generated outputs with their source; explain binary provenance.
4. Stage named paths or selected hunks, never `git add -A` or `git commit -a`. For mixed files,
   save a patch outside the checkout, select its hunks, and use `git apply --cached` (with
   `--recount` if needed). Inspect `git diff --cached` and record `git write-tree`.

## Verify the exact candidate

Prefer an owned detached worktree so adjacent staged/unstaged hunks remain untouched:

```sh
git diff --cached --binary > <owned-patch-path>
git worktree add --detach <owned-ci-path> <recorded-head>
git -C <owned-ci-path> apply --index <owned-patch-path>
```

Verify that `git write-tree` in the CI checkout matches the recorded candidate, then run
**`just ci`** there. On failure, fix in the original full tree, restage and regenerate the
candidate; the isolated copy is not the editing context. Commit only the tree that passed.

If worktree isolation is unavailable and a stash is necessary, record and verify the exact
object created by this operation. Restore with `git stash apply <verified-object>`, preserving
the original index/working split from saved patches. On conflict, retain the stash and working
tree for path/hunk-level reconciliation. Never use a generic reset/checkout recovery recipe.
Leave shared stash cleanup to the user and report the saved object; no pop/drop can accidentally
target a snapshot created concurrently in another worktree.

## Finalize only when requested

Prepare the message outside the checkout with the policy's AI roles, checks and required
trailers. Use the configured identity/signing without disabling a failing signer. Create the
requested commit, then verify its parent, tree, trailers and configured signature.

Inspect hook changes as a new candidate requiring verification; amend only on an explicit
request. Restore any saved work, review status, and report the new commit IDs and remaining
changes. Remove only verified owned CI copies. Pushing and publishing need separate requests.

Complete when every requested commit is independently checked, contains only its intended
concern, and all other work is preserved. Preparation-only requests stop before creating commits.

Modified local procedure based on Lusinhas/pi-config, with the original MIT licence retained.
[Skill maintenance](../README.md) records its source; [PITFALLS.md](PITFALLS.md) is historical,
not an override of this workflow.
