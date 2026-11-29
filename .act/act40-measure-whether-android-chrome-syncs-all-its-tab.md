Measure whether Android Chrome syncs all its tabs

## User question (verbatim)

> at some moment tabs on android chrome where not all showed in here or synced except if i gone on each
> of them and focus on android. is that "bug" still affecting androids?

## Direction

- Compare the tab count on the phone's tab switcher with the space's count for that device
  (sessions-dt header windows vs tab records), per import.
- In the space, flag synced phone tabs without navigation entries and tabs not referenced by any
  window ("Tabs not in a window list"), which could be the "not loaded yet" tabs.
- Report per device: tabs in windows, unreferenced tabs, tabs with empty history, last-modified time.
