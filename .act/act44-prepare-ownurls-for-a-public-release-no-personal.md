Prepare ownurls for a public release: no personal servers, paths or private context

## User concern (verbatim, 2026-11-29)

> but ownurls might go public. so i don't think i want that backup section refering to my servers.

## Done so far

- The readme backup section uses placeholders (`<user>@<host>`, `<port>`, `<backup-dir>`). The commit
  that named the Synology was amended before any push (no remote exists), so no commit contains it.

## To decide and do before publishing

- Personal paths in tracked files: readme examples (`E:/home/me/...`, `Downloads`) and one in
  ownurls.rs. Replace them with neutral examples (`~/ownurls-space`, `<downloads>`).
- `.act/` holds verbatim user quotes, machine and device names, and pointers to private projects. Either
  keep acts out of the public repo (publish from a clean branch or a fresh history), or scrub them.
- Tests and fixtures: make sure they hold only synthetic data, no real urls from the user's browsing.
- History check before the first push: `git log --all -S <term>` for host names, user names,
  ports and private paths. Expire the reflog (`git reflog expire --expire=now --all && git gc --prune=now`)
  if the local repo itself is ever shared as a folder. Pushing never sends unreachable objects.
- `.gitignore` already excludes spaces, snapshots and `s1/`. Keep private data out of the repo.

## Rejected options

- **Rewriting all history now:** nothing is public yet, and the decision about `.act/` decides
  whether history is published at all.
