Store Session Buddy sources compressed as .zst (lossless, verified by sha256)

## User decision

> sessions from session-buddy are kept as json that probably can be archived to reduce occupied space?
> ... ok. B it is.

Option B: per-file zstd (level 19, multithreaded, long-distance matching, window 2^27, checksum).

## Rejected options

- **A. NTFS compression (`compact /exe:lzx`):** no code, but tied to Windows/NTFS, inflates on copy to
  another disk, modest gain (~4–6×).
- **C. One solid archive across all backups:** best ratio, but adding a source rewrites it and one
  corruption loses everything. That's against the independent, append-only sources of the space.
- **D. Keep only what the index extracted:** drops the raw originals and breaks "lossless, re-derivable".
- **B+ (zstd dictionary trained on earlier backups):** postponed. B already gives ~105×, so it isn't needed.

## Result (2026-11-29)

- 36 Session Buddy sources: 3,914 MB -> 37 MB (~105×) in 246 s (e.g. 122.5 MB -> 0.9 MB in 6.1 s).
- Every file round-tripped to its original sha256 before the plain copy was deleted.
- `space verify` on all 36 originals (8 in one downloads folder, 28 in another): all SAFE TO DELETE, read
  from the .zst copies.
- E: free space went from 21.8 GB to 25.6 GB.

## Done when

- Import stores `<name>.json.zst` only; `space gc` compresses existing sources; `gc --mark` lists what
  would be compressed.
- The uncompressed copy is deleted only after the .zst decompresses to the original sha256.
- Index, reindex and verify read plain or .zst transparently; `space verify` still proves
  SAFE TO DELETE against the original bytes.
- Real numbers (sizes before/after, time) recorded here.
