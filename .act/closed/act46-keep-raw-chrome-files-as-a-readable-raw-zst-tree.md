The user rejected the blob store of act38: raw data must stay interpretable without ownurls' code,
and `data/blobs/<sha>.zst` needs files.json (or ownurls) to know what a file is. Measured on the
real space, dedup saved less than expected: full imports compressed 214 MB vs 133 MB deduplicated
(History, sessions and Sync Data change at every import; only small unchanged files dedup).

## Decision

Each import keeps `raw/<Chrome path>.zst`, one plain zstd file per original, no dedup across
imports. `manifest.json` already records size and sha256 of every raw file (checked on the real
space: 0 raw files missing from it), so no extra listing. `zstd -d -r raw/` + `sha256sum` restore
and check without ownurls. Packing compresses in place, verified against the manifest, and removes
the original only after the .zst decompresses to the same bytes. `space gc` copies blobs back into
each import's raw/ (verified) and removes only blobs now held by some raw/.

## Rejected options

- Content-addressed blobs (act38's first version): opaque without code; deleting an import leaves
  orphans; one damaged blob affects every import using it.
- Text pointer files for unchanged files (`X.zst.same` -> earlier import): saves the 37%, but
  deleting an older import breaks newer ones.
- Hard links across imports: backup needs `rsync -H`; fails on exFAT and cloud storage.
- If size ever matters: delta-compress History against the previous import (zstd --patch-from),
  keeping the base import readable.
