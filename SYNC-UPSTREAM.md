# Syncing `instrumented-hegota-devnet` with upstream

This repo (`decentri-dev/ethrex`) is a long-running downstream fork. The branch
`instrumented-hegota-devnet` tracks the upstream Hegotá devnet but adds our own
**Firehose instrumentation** (the `crates/firehose-tracer/` crate plus a few
inline hooks) that will **never** be pushed upstream.

This guide is the safe, repeatable procedure for pulling new upstream commits
**underneath** our commits while keeping ours on top — and preserving any
uncommitted staged/unstaged work in the tree.

## Branch layout

```
main                                ← clean mirror of real ethrex
   └─ upstream/hegota-devnet         ← upstream Hegotá devnet (source of truth)
        └─ instrumented-hegota-devnet  ← upstream/hegota-devnet + OUR commits on top
```

- **Upstream remote (`upstream`)** → `https://github.com/lambdaclass/ethrex.git` (the real ethrex)
- **Origin remote (`origin`)** → `https://github.com/decentri-dev/ethrex.git` (our fork)

## The three rules that keep this easy forever

1. **Always rebase, never `git merge upstream/...`** on this branch. Mixing merge
   and rebase creates a tangled history that is painful to sync later.
2. **Keep our changes thin and isolated.** New files (like the `firehose-tracer/`
   crate) can never conflict. The fewer upstream files we edit inline, the fewer
   conflicts on every sync.
3. **Sync often.** Small upstream deltas mean small, rare conflicts.

---

## Step 0 — One-time setup (only needed once)

Point git at the real upstream so we pull from the source, not our fork's mirror:

```bash
git remote add upstream https://github.com/lambdaclass/ethrex.git
git remote -v   # verify `upstream` points at lambdaclass/ethrex
```

Never repeated — it's saved in the repo config.

## Step 1 — See what's incoming (read-only, safe)

```bash
git fetch upstream hegota-devnet

# how many new commits are coming
git rev-list --count hegota-devnet..upstream/hegota-devnet

# which files upstream changed — look for overlap with OUR files
git diff --stat hegota-devnet...upstream/hegota-devnet
```

This is the conflict forecast: files upstream changed that we also touch = possible
conflicts; files only upstream touched = clean.

## Step 2 — Make a safety net (fully reversible)

```bash
# a) snapshot the current committed tip in a backup branch
git branch -f backup/instrumented-hegota-devnet-$(date +%Y%m%d) instrumented-hegota-devnet

# b) stash uncommitted work (staged + unstaged together)
git stash push -m "pre-rebase-wip-$(date +%Y%m%d)"
```

After this `git status` must be **clean** — rebase requires a clean tree. The
backup branch restores committed history; the stash holds working changes safely.

## Step 3 — Rebase our commits onto the new upstream

```bash
git checkout instrumented-hegota-devnet
git rebase upstream/hegota-devnet
```

Git resets the base to the new upstream and replays **only our commits** on top.

If it stops on a conflict:

```bash
git diff --name-only --diff-filter=U   # list conflicted files
# edit files, keeping both intents
git add <resolved-file>
git rebase --continue                  # NEVER `git commit` during a rebase
```

To bail out entirely and return to the pre-rebase state: `git rebase --abort`.

## Step 4 — Restore uncommitted work

```bash
git stash pop --index
```

`--index` restores staged changes as **staged** and unstaged as **unstaged**,
preserving the exact split. Resolve any conflict the same way (`git add`), then
confirm the tree:

```bash
git status --short
```

## Step 5 — Verify it still builds

Git merges *text* cleanly, but upstream may have changed a signature our code calls:

```bash
cargo check
```

## Step 6 — Publish to our fork

Rebase rewrites history, so a normal push is rejected. Use the safe force:

```bash
git push origin instrumented-hegota-devnet --force-with-lease
```

`--force-with-lease` (not plain `--force`) refuses to push if someone else pushed
to the branch since our last fetch — it protects teammates' work.

## Step 7 — Clean up (once the result is trusted)

```bash
git branch -D backup/instrumented-hegota-devnet-YYYYMMDD
```

Keep the backup until everything is confirmed working; delete it later.

---

## The whole thing, condensed

```bash
git fetch upstream hegota-devnet
git branch -f backup/instr-$(date +%Y%m%d) instrumented-hegota-devnet
git stash push -m "pre-rebase-$(date +%Y%m%d)"
git checkout instrumented-hegota-devnet
git rebase upstream/hegota-devnet          # resolve conflicts if any
git stash pop --index                      # restore working changes
cargo check                                # verify build
git push origin instrumented-hegota-devnet --force-with-lease
```

## Recovery — if anything goes wrong

- **Abort an in-progress rebase:** `git rebase --abort`
- **Restore committed history from backup:** `git reset --hard backup/instrumented-hegota-devnet-YYYYMMDD`
  (note: a hard reset discards current uncommitted changes — stash them first if needed)
- **Recover a dropped stash:** `git fsck --no-reflogs | grep commit`, or check `git reflog`

---

## If upstream merges Hegotá into `main` (branch retirement)

If upstream folds `hegota-devnet` into `main` (likely squash-merged), this branch's
base goes stale. Do **not** rebase onto the tangled result — instead transplant our
commits onto the new base:

```bash
git fetch upstream
git checkout -b instrumented-main upstream/main
git cherry-pick <our-commit-1> <our-commit-2>   # oldest -> newest
```

Then continue syncing `instrumented-main` against `upstream/main` with the same
rebase flow above.
