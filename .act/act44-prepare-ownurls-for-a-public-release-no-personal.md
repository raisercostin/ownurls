Prepare ownurls for a public release: no personal servers, paths or private context

## User concern (verbatim, 2026-11-29)

> but ownurls might go public. so i don't think i want that backup section refering to my servers.

## User decision (verbatim, 2026-12-01)

> replace paths with ~/ do act44 also

## Done (2026-12-01)

- The readme backup section uses placeholders (`<user>@<host>`, `<port>`, `<backup-dir>`). The commit
  that named the NAS was amended before any push (no remote exists), so no commit contains it.
- Readme examples use `~/ownurls-space` and `~/Downloads`. The robocopy example uses `C:\Users\me`.
- The help text has no personal port or NAS vendor: `ssh -p <port>`, "/opt/bin/rsync on some NAS systems".
- Test fixtures are synthetic:
  - `shop.example` and a made-up long title replace a real site and a real article title;
  - group `work` replaces a real tab group name;
  - `/e/home/me` replaces the personal path in the msys test.
  - The other urls are `a.example`, `a.ro`, `rust-lang.org` and one-letter hosts.
- `.act/` stays in the repo with the project (the user commits it normally). Personal paths in it are now
  `~/...`, and the downloads folder names are generic.
- Tracked files: `.act/`, `.gitignore`, `ownurls.rs`, `readme.md`. `.gitignore` excludes `snapshots/`,
  `space/` and `s1/`. Spaces live outside the repo. The NAS destination is only in the user config.

## History check (2026-12-01)

26 commits, no remote. `git log --all -G` across history found:

- **None:** the NAS host name, the backup path, or any email other than the git author's.
- **Present in older commits, gone from the current files:**
  - `home/me` paths (9 commits) and `Downloads` (4);
  - a personal ssh port in help text (2);
  - the real site, article title and tab group name in tests (1 or 2 each).

## To decide before publishing

Decision is pending: how to publish the history.

- **Recommended:** publish a fresh history: one commit of the current tree on a new branch or a new repo
  (`git checkout --orphan public && git commit`). The private repo keeps the full history.
- **Alternative:** rewrite history with git filter-repo `--replace-text`. This keeps the commit story but
  changes every hash, and it needs the user's consent because it rewrites history.
- After either, run `git log --all -S <term>` again on what will be pushed. Pushing never sends
  unreachable objects.
- The readme status line keeps the test scale (7 profiles, 874 open tabs, 103 saved groups, 22k
  bookmarks) as evidence. It identifies no one. Remove it if the user prefers.

## Rejected options

- **Rewriting all history now:** nothing is public yet, and the publishing choice above decides whether
  the history is published at all.
- **Keeping `.act/` out of the repo:** the user commits acts with the project; replacing the paths was
  enough.
