Consolidate: clean windows, tab groups and tabs with history; remove duplicate tabs

## User request (verbatim)

> also add to next features to create clean window/tab groups (open or closed)/tabs with history. in
> general i want actually a consolidation like remove all duplicate tabs (particularly that some might
> consume space/memory/cpu).

## Direction

- From the space, produce a clean, consolidated view: windows → tab groups (open or closed) → tabs,
  each tab keeping its full history (recovered entries included).
- Find duplicate open tabs (same URL, across windows and profiles) and propose closing all but one;
  keep the tab with the longest history or the one in a named group.
- Rank by cost: tabs likely to use memory/CPU (media, heavy apps, many duplicates of one site).
- Closing only after the safe-to-close check (act29): the space must hold the tab and its history.
- Apply in Chrome via the ownurls focus extension (close tabs, recreate clean groups), never by
  writing into the Chrome user-data directory.
