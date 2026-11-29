Export consolidated windows and tab groups as an ownurls bookmarks folder

## User request (verbatim)

> also having consolidated windows and tab groups could be via bookmarks? like exporting some in
> bookmarks automatically? so in bookmarks i could have a ownurls that is controlled by this software so
> dynamically generated when i want (not via extensions yet).

## User decision (2026-11-29, verbatim)

> for 2 i prefer to be magical. we backup chrome file before we write anyway. and we control a subspace
> there for now just the ownurls but since they might be too many to be all... we need a solution. the
> purpose is to have access to past closed tabs/tab groups and so on.

## Direction

- Write directly into the profile's `Bookmarks` file. This is a deliberate, user-approved exception to
  "never write into the Chrome user-data directory", limited to one subtree: the `ownurls` folder.
  - Back up `Bookmarks` (and `Bookmarks.bak`) into the space first; that backup is a source like any other.
  - Replace only the `ownurls` folder; every other node stays byte-for-byte as it was (compare before and after).
  - Recompute Chrome's `checksum` field. Write only while Chrome is closed, or detect that it runs and refuse.
  - Sync spreads it to every device, so add a dry run that shows the diff of the `ownurls` folder first.
- Size is the open problem: all past closed tabs and groups would be tens of thousands of bookmarks.
  Options to choose from:
  - a recent window: last N days of closed groups and windows
  - only what was closed and not reopened
  - one folder per month, newest first
  - deduplicated by url (act36)
  - a cap with a "more in ownurls" bookmark that links to the local page
- Tab history doesn't fit in a bookmark: each bookmark (or folder) can link to its ownurls page.
## Rejected options

- **Netscape bookmarks HTML file imported by hand (chrome://bookmarks -> Import):** every import adds a
  new "Imported" folder that must be deleted by hand. That isn't "magical" or controlled by ownurls. It
  stays only as a fallback when writing is impossible.
- **A Chrome extension managing the folder:** not now ("not via extensions yet").
- **Never writing into the Chrome user-data directory:** relaxed for the `ownurls` bookmarks subtree
  only, because the original file is backed up first and nothing outside the subtree changes.
