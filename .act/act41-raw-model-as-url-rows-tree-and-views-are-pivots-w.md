Raw model as url rows; tree and views are pivots with lifecycle (opened, closed, deleted)

## User thoughts (verbatim, 2026-11-29)

> after i close tabs/group tabs/windows what will happen with them in my app? i will see that they were
> deleted at some moment? i'm thinking that the best raw model is urls rows and entire ui and tree and so
> on is just grouping them and pivoting them with status, on what device, when, how many times, in how
> many archives and so on? these are thoughts to be added in an act. not necessary to fix them now

## What happens today (2026-11-29)

- The Space tree for this computer shows the latest Chrome import only. A tab you close drops out of
  it at the next import.
- It is still kept:
  - in older moments (Moments tab)
  - in search items (with first and last seen times)
  - in recently closed (Chrome keeps the last 25)
  - in saved tab groups (closed groups)
  - in History visits
- Nothing marks it as "closed at about T (seen last in import X, gone in import Y)", so the closing is
  not visible as an event.

## Direction

- One raw table of url observations: (url, title, time observed, source/import, device, profile,
  window, group, position, status: open | closed | saved | bookmarked | visited, history ref).
- Lifecycle derived across imports: first seen open, last seen open, closed between imports X and Y
  (or exactly, when recently-closed has the time), reopened, deleted from bookmarks.
- Every view is a grouping or pivot of these rows:
  - the tree: profile → device → window → group → tab
  - by host
  - by time
  - by status (open now, closed this week, ...)
  - counts: how many times opened, on how many devices, in how many archives
- Consequences:
  - act36 (consolidate), act39 (bookmarks folder of closed tabs) and act29 (safe to close) become
    queries on this model.
  - base/mirror (act33) becomes a count per row.
