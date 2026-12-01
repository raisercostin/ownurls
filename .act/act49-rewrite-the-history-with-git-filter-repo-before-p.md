## User decision (verbatim, 2026-12-01)

> rewrite with filter-repo . document in an subact

and, for the run: "use a worktree for that". A worktree shares the repository's refs, which filter-repo rewrites, so the rewrite ran in a separate clone instead (filter-repo's own recommendation): `2026-11-28-ownurls-public`, cloned with `--no-local` from `2026-11-28-ownurls`. The original repo was not touched.

## What was replaced

`git filter-repo --force --replace-text <rules> --replace-message <rules>` (git-filter-repo a40bce548d2c), over file contents and commit messages of all 29 commits. The rules name the personal strings literally, so they are kept outside the repo, next to it: `../2026-11-28-ownurls-filter-repo-rules.txt` (local only, never committed). In order, specific before general:

- personal home paths (drive and MSYS forms) -> `~`, and the personal downloads folder -> `~/Downloads`;
- a personal space name in an old readme example -> `my urls`;
- the NAS ssh port in help text -> `<port>`;
- a real shop domain in tests -> `shop.example`;
- a real article title in tests (full and truncated forms) -> `An example of a long article title for the label test`;
- real tab group names in tests and an act history line -> `work`, `work/todo`, `studies/topic`.

Kept on purpose: the git author name and email (the same on the user's public repos) and the public CapRover app repo name.

## Verification

- `git log --all -p` plus `git log --all --format=%B` on the rewritten clone: no match for any search string of the rules file (the personal path, folder, port, domain, title and group names).
- 29 commits, new hashes; HEAD 427e9c6 became 90ccdef.
- The latest files differ from the original HEAD only in act44 (2 lines of its history-check list now read `home/me`, `Downloads`, "a personal ssh port"); ownurls.rs is identical.
- filter-repo removed the `origin` remote (its guard against pushing back); reflog expired and gc pruned, so no old objects remain in the clone.

## Not done yet: user decision needed

- Adopting the rewritten history in `2026-11-28-ownurls`, where the ownurls session works. This step was blocked as destructive in the agent session and is left to the user: back up the old history first (`git bundle create ../2026-11-28-ownurls-history-before-filter-repo.bundle --all`, kept local because it still holds the personal data), then `git fetch ../2026-11-28-ownurls-public main && git reset --hard FETCH_HEAD`, then expire the reflog and gc. Commits made in the original after 427e9c6 must be replayed (cherry-pick) onto the rewritten history.
- Adding the public remote and pushing (only from the rewritten history). Re-run the verification search on what will be pushed first.
