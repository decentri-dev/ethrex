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
# FIRST: record the base our commits currently sit on, BEFORE fetching.
# This is the single most important value in the whole procedure (see Step 3).
git rev-parse upstream/hegota-devnet > /tmp/old-base.txt && cat /tmp/old-base.txt

git fetch upstream hegota-devnet

# how many new commits are coming
git rev-list --count HEAD..upstream/hegota-devnet

# which files upstream changed — look for overlap with OUR files
git diff --stat $(cat /tmp/old-base.txt)...upstream/hegota-devnet
```

This is the conflict forecast: files upstream changed that we also touch = possible
conflicts; files only upstream touched = clean.

**Watch the fetch output for a forced update:**

```
 + 4c2a0f6221...56c594475c hegota-devnet -> upstream/hegota-devnet  (forced update)
```

A leading `+` and `(forced update)` mean upstream **rewrote** `hegota-devnet`
history. Our old base no longer exists upstream, and a plain `git rebase` will
misbehave badly — see Step 3. If you missed the line, this also detects it:

```bash
git merge-base --is-ancestor $(cat /tmp/old-base.txt) upstream/hegota-devnet \
  && echo "clean fast-forward" || echo "UPSTREAM REWROTE HISTORY — use --onto"
```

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

Always transplant with `--onto`, naming the old base explicitly:

```bash
git checkout instrumented-hegota-devnet
git rebase --onto upstream/hegota-devnet $(cat /tmp/old-base.txt)
```

This replays **exactly** the commits after our old base — ours and nothing else.

**Do not use a bare `git rebase upstream/hegota-devnet`.** It picks its own base
via `git merge-base`, which is only equivalent when upstream fast-forwarded. After
an upstream force-push the merge-base walks back to where the two histories last
agreed — which can be hundreds of commits — and git then tries to replay all of
upstream's *own* rewritten commits as if they were ours. Verify the replay list
before starting; it must contain only commits you recognise as ours:

```bash
git log --oneline $(cat /tmp/old-base.txt)..HEAD
```

### When upstream has independently implemented one of our commits

Upstream tracks the same devnet we do, so they sometimes land their own version of
a fix we carry. When a commit of ours conflicts, check whether upstream's side
already does the job — and usually does it better (fork-gated, more complete):

```bash
git show <our-commit> --stat        # what ours touched
git show upstream/hegota-devnet:<path> | grep <the-symbol>
```

If upstream supersedes it, drop ours rather than forcing an older version back on
top of theirs:

```bash
git rebase --skip
```

The functionality stays — upstream owns it now, and that is one less file we have
to carry through every future sync (rule #2).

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
cargo check                          # and, since most of our code is feature-gated:
cargo check -p ethrex --features firehose
```

Check **both** feature sets: most instrumentation is behind `--features firehose`,
but it also changes shared signatures (e.g. `LevmCallTracer::new`), so the default
build has to keep compiling too.

### Cargo.lock conflicts

Resolve by taking upstream's lock and letting cargo re-add our crates:

```bash
git checkout --ours -- Cargo.lock    # during a rebase, --ours == upstream
cargo metadata --format-version 1 > /dev/null
```

Then **re-pin anything cargo bumped past our toolchain.** `rust-toolchain.toml`
pins the compiler, and our `firehose-tracer` depends on `alloy-* = "2.0"`, whose
newest 2.x needs a newer rustc than that pin. Symptom:

```
error: rustc 1.91.0 is not supported by the following packages:
  alloy-consensus@2.4.1 requires rustc 1.94.1
```

Fix by pinning back to the versions from the pre-rebase lock (all in one command,
or later ones will still demand the newer release):

```bash
git show <pre-rebase-tip>:Cargo.lock | \
  awk '/^name = "alloy-/{n=$3} /^version = "2\./{if(n)print n, $3; n=""}'
cargo update --precise 2.1.0 -p alloy-consensus@2.4.1 -p alloy-eips@2.4.1 \
  -p alloy-genesis@2.4.1 -p alloy-serde@2.4.1 -p alloy-tx-macros@2.4.1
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
OLD_BASE=$(git rev-parse upstream/hegota-devnet)   # BEFORE fetching
git fetch upstream hegota-devnet
git branch -f backup/instr-$(date +%Y%m%d) instrumented-hegota-devnet
git stash push -m "pre-rebase-$(date +%Y%m%d)"     # only if the tree is dirty
git checkout instrumented-hegota-devnet
git log --oneline $OLD_BASE..HEAD                  # must list ONLY our commits
git rebase --onto upstream/hegota-devnet $OLD_BASE # resolve conflicts if any
git stash pop --index                              # restore working changes
cargo check && cargo check -p ethrex --features firehose
git push origin instrumented-hegota-devnet --force-with-lease
```

Commit before syncing when you can: a commit is durable and pushable, a stash is
neither. Push the commits to `origin` *first*, so the work has a remote copy before
any history rewriting starts.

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
