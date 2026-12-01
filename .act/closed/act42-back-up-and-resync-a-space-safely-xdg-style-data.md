Back up and resync a space safely: XDG-style data/cache split inside the space

## User request (2026-11-29, verbatim)

> Add to the acts one about how to resync. [pasted notes on rsync and SQLite: snapshot with .backup or
> VACUUM INTO, sqlite3_rsync, plain rsync only when nothing writes, archived databases are immutable,
> index.sqlite is the only changing file and is derived] But it looks the index is not actually needed
> to be backed up. maybe this is the best solution. but then this means that the index should live in
> another space according to xdg conventions right? but for start follow xdg conventions right here
> inside ~/ownurls-space/ ?

## Facts

- Everything under `sources/` is written once and never changed: raw Chrome files, `.zst` Session
  Buddy files, manifests. Plain rsync of these is safe at any time.
- `index.sqlite` (+ `-wal`, `-shm`) and `cache/tree.json` are derived: `ownurls space reindex`
  rebuilds them from `sources/`. They are the only files that change after import.

## Direction

- Split the space, XDG-style, inside its own folder:
  - `data/` (like XDG_DATA_HOME): `space.json` and `sources/`. Back up and sync only this.
  - `cache/` (like XDG_CACHE_HOME): `index.sqlite*` and `tree.json`. Never backed up; rebuilt on demand.
  - `state/` (like XDG_STATE_HOME), only if something non-derived appears, such as user choices from
    act33 "delete one copy" or act39 settings. Anything a user decides is data, not cache.
- Migration: move the existing files once. An old layout found at open is moved automatically.
- Backup/resync recipe documented in the readme: `rsync -a --delete <space>/data/ <dest>/data/` (or
  robocopy /MIR), then `ownurls space reindex <dest>` on the other side. Safe while the server runs,
  because data/ is append-only; only gc rewrites (hard links, compression), so don't sync during gc.
- Later, global XDG: default spaces in `$XDG_DATA_HOME/ownurls/<space>` and caches in
  `$XDG_CACHE_HOME/ownurls/<space>` (on Windows: %LOCALAPPDATA%), with `--space` still taking any folder.

## Rejected options

- **Back up index.sqlite too, via `.backup`/`VACUUM INTO` snapshot or `sqlite3_rsync`:** it's derived,
  so this costs space and care for nothing a reindex can't rebuild. Snapshots also defeat rsync deltas
  (VACUUM rewrites every page). Reconsider only if reindex time becomes a problem (now minutes).
- **Put the index in the global XDG cache right away:** the space would stop being one self-contained
  folder (moving or copying it would need two places). Do the split inside the space first, as the user
  asked.
- **Litestream / continuous replication:** overkill for append-only sources.
- **Plain rsync of the whole space including index.sqlite:** a torn copy is possible while the server,
  an import or gc writes it.
