# gc reporting and --mark: show duplicates instead of silently collapsing them

## User request (verbatim)

> after a gc should clearly show that a source was having reduced data because of duplicates. also a gc
> --mark should just mark them as duplicates and seen in app that are marked for deduplication. the base
> show how many duplicates in other places, and the other show that they are mirror and how many. in the
> end like in ~\work\2025-02-06--etables\ownotes\ and workflowy we can choose to delete from
> either part and let only one reference. but we will see

## Direction

- `space gc` prints per source how much it shrank (files linked, bytes shared, identical records
  dropped) and records it in the source's stats (Sources view).
- `space gc --mark` changes nothing on disk or in the index. It only records duplicate groups
  (identical files, identical records).
- In the UI, the base (first) copy shows "N duplicates elsewhere"; each other copy shows "mirror of
  <base> (N copies)".
- Later: choose which copy to delete, leaving one reference (ownotes / WorkFlowy style). Only identical data
  is deduplicated: same url and details such as timestamps.
