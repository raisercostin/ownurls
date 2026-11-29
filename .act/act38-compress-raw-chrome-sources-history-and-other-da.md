Compress raw Chrome sources (History and other databases) like Session Buddy ones

Each Chrome import adds ~160 MB that gc cannot share (History changes every time). Apply the same
.zst storage to `sources/chrome/<stamp>/` raw files.

## Constraints

- The server opens some raw SQLite files live (Favicons for icons) and SQLite cannot read .zst:
  either keep the latest import's databases plain, or decompress on demand into `cache/`.
- Decoded JSONL files that the indexer reads (history_visits.jsonl, ...) must stay readable
  through `open_archived`.
- Hard-linked (gc-shared) files: compress once and link the .zst, not one compressed copy per link.
