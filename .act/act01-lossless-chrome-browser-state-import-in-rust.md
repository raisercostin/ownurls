# Lossless Chrome browser-state import (Rust)

## User request (verbatim)

> Create a browser import of urls, tabs, open sessions, closed tab groups and open tab groups, bookmarks
> and for open tabs especially navigation history because when i'm in them i can clearly see i can
> navigate back and forth. one reason for which i don't close my tabs. So create it in rust. use
> act(act --help) practice to keep track of todos. see rust practice. I should not lose any data on
> that parts. Probably also import all available profiles. How i see now but correct me if i'm wrong.
> browser(chrome for now)->profiles->windows->tab groups->open/closed->each tab->full navigtation
> history(time, url) then in profile also all bookmarks (also structure and url, moment, name, etc).

## Constraints

- Rust, Cargo project (deps justified), follow `~/.agents/actors/daedalus-senior-architect/practices/practice-rust.md`:
  thin CLI adapter, testable core, `--help`/`--version`, stdout for results, stderr for diagnostics.
- No data loss: every source file is archived verbatim (with sha256) before parsing; parsers keep
  unknown/undecoded records as raw bytes so the structured view can be re-derived later.
- Read-only towards Chrome: never write into the Chrome user-data directory; copy locked files first.
- All profiles listed in `Local State` are imported.

## Data model (corrected)

browser -> profiles -> {
  session snapshots (Session_* files) -> windows -> tabs (each tab may reference a tab group of that window)
     -> navigation entries (index, url, title, timestamp, transition, referrer, http status, ...)
  tab groups (open: metadata per window session; saved/closed: profile-level Saved Tab Groups store)
  recently closed tabs/windows/groups (Tabs_* files, TabRestoreService)
  bookmarks tree (folders, urls, names, date_added, date_last_used, guid, meta_info)
  history urls + visits (History SQLite)
}

## Acceptance

- `ownurls import` on this machine produces a snapshot directory with raw copies + structured JSON for
  every profile, including navigation history of each open tab.
- Unit tests cover the SNSS/pickle decoding, time conversion and bookmark normalization.
