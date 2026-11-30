Compress raw Chrome sources (History and other databases) like Session Buddy ones

Each Chrome import adds ~160 MB that gc cannot share (History changes every time). Apply the same
.zst storage to `sources/chrome/<stamp>/` raw files.

## Constraints

- The server opens some raw SQLite files live (Favicons for icons) and SQLite cannot read .zst:
  either keep the latest import's databases plain, or decompress on demand into `cache/`.
- Decoded JSONL files that the indexer reads (history_visits.jsonl, ...) must stay readable
  through `open_archived`.
- Hard-linked (gc-shared) files: compress once and link the .zst, not one compressed copy per link.

## Measured (2026-11-30, import 2026-11-30T12-24-45 against the 5 earlier ones)

392 MB per import; 183 MB (47%) byte-identical to a file of an earlier import. Decoded JSON
(`profiles/`) is 203 MB of it (99 MB identical); raw Sessions 48 MB (35 identical), Favicons 47 (1),
History 43 (26), Bookmarks 20 (0.2), Bookmarks.bak 20 (20). The rest are files changed slightly.

## Decision (user, 2026-11-30): content-addressed storage

- `data/blobs/<sha[0..2]>/<sha256>.zst`: each distinct raw file once, zstd, verified on write by
  decompressing to the same sha256 (and cross-checked against the manifest's sha256).
- `data/sources/chrome/<stamp>/`: `manifest.json` (unchanged) + `files.json` (every raw file:
  path, size, sha256). No `raw/`, no `profiles/`.
- Decoded JSON is derived from raw, so it lives in `cache/decoded/chrome/<stamp>/` (with a copy of
  the manifest): kept for the newest import (the tree and favicons use it), regenerated from blobs
  for older imports during a reindex and dropped again.
- `space extract <source> <dir>` restores the exact original raw tree (sha256 checked).
- Migration of existing imports in `space gc`: re-decode from raw and compare with the stored
  `profiles/`; pack raw into blobs; delete the stored decoded JSON only when the re-decode is
  identical, otherwise keep it in data/ and report the difference.
- A plain rsync of data/ then sends only new blobs: no -H needed, any target filesystem works.

## Rejected options

- Keep the `raw/` tree with per-file `.zst` and hard links for identical files: dedup on the backup
  only with `rsync -H` and only on filesystems with hard links (not exFAT, not most cloud storage).
- Keep decoded JSON in data/: it is fully derived from raw/ (half of every import).
- Delta-encode slightly changed files (zstd --patch-from, chunking like restic/borg): more saving on
  Bookmarks/History, but a chain of dependent files; later, if compressed blobs are still too big.

## Result (2026-11-30, real space)

- `space gc` packed all 6 imports: 1062 MB of raw files -> 133 MB of new blobs (each import adds
  7-27 MB). `data/` went from 1.2 GB to 304 MB (blobs 128 MB, chrome manifests + kept decoded JSON
  137 MB, Session Buddy 40 MB).
- Decoded JSON of 4 imports was identical when decoded again and moved out of data/. The 2 oldest
  imports keep theirs: they were decoded by an older decoder, so the new decode has more tables
  (history_*, favicons, shortcuts, top sites) and bigger session files; 0 files only in the stored
  copy, and a checked session file is fully contained in the new decode.
- `space extract` of the oldest import restored 107 files, sizes and sha256 checked.
- Reindex from the blob store: 43 sources, 117,754 items (same). Moments 5,163 instead of 5,165:
  a synced device's unreferenced tabs were ordered by HashMap iteration on ties, so an identical
  device state sometimes looked like a variant. Fixed with the tab id as tie-breaker (test
  `a_synced_device_state_always_gives_the_same_moment`); no content was missing.
