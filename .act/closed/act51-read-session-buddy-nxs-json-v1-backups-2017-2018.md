## User request (verbatim, 2026-12-01)

> so i also have some session buddy here ~/Dropbox/togo/_conf/sessionbuddy

## Found

- 6 backups from 2017-2018 in `nxs.json.v1` (Session Buddy 3.6). The format is a single `sessions` list
  with types saved, previous and current, holding windows and tabs. v2 has `collections` and `history`
  instead.
- 5 of the 6 start with two UTF-8 byte order marks.
- Before this act, the import would have stored the bytes but indexed 0 moments: every v2 field
  defaults to empty. Nothing would have been lost, but nothing would have shown in search either.

## Design

- `read_sb` strips any number of leading byte order marks and maps v1 onto the v2 model:
  - saved sessions become collections: title from `name`, `created` (or `generated`), id from the
    stable `gid`;
  - previous and current sessions become history snapshots of type `v1-previous` / `v1-current`, timed
    by `generated`.
- Windows and tabs share the v2 field names: url, title, active, pinned, state.
- Detection already accepted `nxs.json.v1` and repeated byte order marks.

## Evidence

- `space verify` on the 6 real files: collections, snapshots and tab counts match an independent
  Python count (169, 633, 719, 1020, 18341, 489 tabs).
- Test `session_buddy_v1_backups_with_byte_order_marks_are_indexed`. 42 tests pass.

## Rejected options

- **A separate v1 importer with its own moment types:** the v1 sessions are the same thing as v2
  collections and snapshots, so one model keeps search, verify and the tree unchanged.
- **Rejecting v1 files at detection:** they hold 2017-2018 browsing history that exists nowhere else.
