# OwnUrls

**Snapshot everything Chrome knows about your tabs, without losing anything.**

OwnUrls copies Chrome's own files byte for byte and decodes them into JSON. It captures every profile, window, tab group, open tab with its back/forward history, recently closed tab and window, saved (closed) tab group, bookmark and history visit. It never writes into the Chrome directory.

> **Status: early release.** Tested on Chrome (Windows 10 x64, SNSS version 3) with 7 profiles, 874 open tabs, 103 saved groups and 22k bookmarks: 0 decode errors and 0 unknown session commands.

![The ownurls web page: the space tree on the left (profiles, devices, windows, saved tab groups, bookmarks, history, journeys) and the urls of the whole space on the right, each with its place in the tree and its history](ownurls-screenshot.png)

## Features

- **All profiles:** from `Local State`, plus any profile directory on disk that isn't listed there.
- **Open windows → tab groups → tabs → navigation history:** for each history entry: URL, title, time, transition, referrer, HTTP status, original request URL and task ids.
- **History kept that Chrome itself discards:** entries overwritten when you go back and then navigate somewhere new (`superseded_navigations`), entries removed by pruning (`pruned_navigations`), and tabs and windows closed during the session.
- **Recently closed:** tabs, windows and groups from `Tabs_*`, including their history.
- **Saved / closed tab groups:** title, color, creation and update time, tabs with URL, title and position, all from the `Sync Data` LevelDB.
- **Other synced URLs:** other devices' open tabs (`sessions`), the reading list and sent tabs, decoded schema-less.
- **Bookmarks:** the full original tree with every field (guid, meta_info, sync metadata), plus `*_iso` dates and a flat list with folder paths.
- **Everything, no opt-outs:** every table of History (visits, searches typed, downloads, segments, Journeys/clusters, annotations), Shortcuts and Top Sites, plus the Favicons mappings, as JSON lines. Page state (form data, scroll position) is included for each history entry. Passwords and autofill are deliberately not imported.
- **Lossless by design:** each source file is archived verbatim with its SHA-256. Records the decoder doesn't recognise, and bytes left over after known fields, are kept as base64.

## Usage

`ownurls.rs` is a single-file script. Its dependencies are `//DEPS` lines at the top. Install it with
scoopix (`scoopix install ./ownurls.rs --approve-rustc-build`), or run it from source with
[rbang](../2026-11-28--rbang) (`rbang ownurls.rs <command>`).

A space is a folder that collects data sources over time. Every source is stored byte for byte. The
search index is derived from the sources and can always be rebuilt.

```bash
ownurls space create ~/ownurls-space --name "my urls"   # once
ownurls import chrome                     # this user's Chrome, all profiles (also: plain `ownurls import`)
ownurls import chrome --profile "Profile 10"
ownurls import ~/Downloads/backup.json    # recognised by content: a Session Buddy backup,
ownurls import ~/Downloads                #   a folder of them, a Chrome user-data or profile folder
ownurls import session-buddy              # new backups in ~/Downloads and the folders imported from before
ownurls                                   # serve the default space on http://127.0.0.1:8765/ (tray icon)
ownurls space stats                       # counts of sources, moments and items
ownurls space verify ~/Downloads/*session-buddy*.json   # are the originals fully held? (safe to delete)
ownurls space reindex                     # rebuild cache/ from data/
ownurls space gc --mark                   # record duplicates only
ownurls space gc                          # also hard-link identical files, compress sources
ownurls space backup                      # rsync data/ to a remembered destination (below)
ownurls advanced profiles | decode <Session_ file> | chrome-extension <dir> | snapshot --out <dir>
```

Imports always go into a space, and every `space` command but `create` takes the space as an
optional first argument (`ownurls space stats ~/other-space`). Without one, the default space is
used: `OWNURLS_SPACE`, else the current directory if it is a space, else the last space named
explicitly (remembered in `%APPDATA%/ownurls/config.json`, or `~/.config/ownurls/` elsewhere). With a
single space, that is always the one. `import` checks every argument before it imports anything; an
unknown file fails with the list of types it reads. The old spellings (`import --space`,
`import-session-buddy`, top-level `profiles`, `decode`, `chrome-extension`) still work.

Paths work in both styles on Windows (`E:/x`, `E:\x`, Git Bash `/e/x`).

**`ownurls` with no command serves the default space** on http://127.0.0.1:8765/. Started again
while it runs, it opens the browser on the running one instead of failing.

**The page:**
- **Links** lists every url ever (the union of all captures), each once, **last active first** and
  grouped by day.
  - **Last active** is the latest of: the tab's navigation, when you last switched to it, and a visit
    that stayed in front at least `active_seconds` (user config, default 5). Chrome counts foreground
    time only while a tab is visible, so restored or background tabs don't look active.
- **The tree** is your structure and a filter: selecting a node lists every url beneath it.
  - Each device has **Current** (its newest capture) and **Archived** (pages from its earlier captures
    that are no longer there), so a phone whose tabs Chrome dropped still shows them.
  - **Other pages** holds what no other node does: deleted bookmarks, older closed tabs.
- **Raw data** has **Snapshots** (every capture as it was) and **Captures** (the imports, with whether
  the space owns them).

**Buttons on the page:** **Snapshot Chrome** imports this user's Chrome (all profiles) into the
space. **Scan Session Buddy** looks for backups in your Downloads folder (where Windows says it is,
also when moved) and in every folder you imported backups from (remembered in the user config as
`session_buddy_dirs`), and imports the ones the space doesn't hold yet (compared by sha256, so
renamed copies are skipped too). **Backup** runs `ownurls space backup` to the remembered destination,
never as a mirror, so nothing is deleted on the backup side. Each runs in the background, one at a
time; the progress is in the log and the tray, and the page reloads its data when it is done.

**The log** is at http://127.0.0.1:8765/log (linked from the page, also during an index rebuild) and
in `%LOCALAPPDATA%/ownurls/logs/ownurls-<date>.log` (`$XDG_STATE_HOME` or `~/.local/state` elsewhere;
kept 30 days). Useful when ownurls starts from a shortcut or at login and has no console.

On Windows, `serve` shows a tray icon (a green target) with a "running" balloon: double-click opens
the UI, right-click shows Open, Show log, Open log folder, what it is doing (for example the index
rebuild with the time left), the space, the backup age, the full version and Quit (`--no-tray` turns
it off). `space reindex` shows the icon too while it runs. Started by double-click, it releases its
console window, so only the tray remains; errors then appear in a message box.

### Layout, backup and resync

```text
<space>/data/      space.json + sources/   the originals: back this up
<space>/cache/     index.sqlite, tree.json derived: never backed up, `space reindex` rebuilds it
```

When `cache/` is missing, or the index doesn't hold exactly the sources in `data/`, ownurls rebuilds
it from `data/` by itself. Commands rebuild first; `serve` listens at once, logs each source with the
time so far and an estimate of the time left, shows that progress at the URL (the API answers 503),
and logs "index ready" (plus a tray balloon) when the data is there. About 2 minutes for 43 sources
on a spinning disk. The log has one line per source (time, size, new moments and items) and the
tray tooltip shows the step and the time left; `OWNURLS_PROFILE=1` also times each part of a Chrome
import.

A rebuild never deletes the old cache first: it renames `cache/` to `cache-<time>-todelete` next to
it and logs that name. Delete it once you're happy with the new index; it is derived data.
`space reindex --delete-old-cache` deletes it for you, only after the rebuild succeeded.

`data/` only grows: imports add new folders, and only `space gc` rewrites files (hard links,
compression). Copy it at any time except while gc runs. The server and imports can keep running.

**`ownurls space backup`** does it with rsync and remembers the destination and the time of the
last successful backup in the user config (`%APPDATA%/ownurls/config.json`), never in the repo.
`serve` logs the backup age, the tray menu shows it, and after 7 days (or with no backup yet) a
balloon reminds you once per start.

```bash
ownurls space backup --to <user>@<host>:<backup-dir>/ --rsh "ssh -p <port> -o BatchMode=yes"   --rsync-path /opt/bin/rsync          # first time (on some NAS systems rsync is /opt/bin/rsync); remembered
ownurls space backup                   # every later time: the default space, same destination
ownurls space backup --dry-run         # what would be copied
ownurls space backup --mirror          # make the backup identical: lists what it would delete first,
ownurls space backup --mirror --yes    #   then deletes with --yes; refuses an incomplete data/
```

On Windows it runs the MSYS2 rsync (with its own ssh, never Windows OpenSSH). By hand:

```bash
# to another machine over ssh (on Windows: an MSYS2 rsync with an MSYS2 ssh, never Windows OpenSSH)
rsync --itemize-changes --recursive --links --times --no-perms --modify-window=1 --partial \
  --rsh="ssh -p <port>" <space>/data <user>@<host>:<backup-dir>/
rsync -a <space>/data/ <other-disk>/ownurls-space/data/                         # another local disk
robocopy C:\Users\me\ownurls-space\data F:\backup\ownurls-space\data /E        # cmd
ownurls space reindex F:/backup/ownurls-space                                   # only when you use the copy
```

Without `--delete` (rsync) or `/MIR` (robocopy), the backup never loses a source, even when the space
side is damaged. rsync copies hard-linked files as separate files unless you add `-H`.

```text
<space>/data/space.json
<space>/data/sources/chrome/<stamp>/manifest.json   one Chrome import: every file with size, mtime, sha256
<space>/data/sources/chrome/<stamp>/raw/**.zst       its raw files in Chrome's own layout, each one zstd file
<space>/data/sources/session-buddy/<sha12>-<name>/   one backup, verbatim as .zst; identical files are skipped
<space>/cache/index.sqlite                           moments + searchable items (FTS5); derived
<space>/cache/decoded/chrome/<stamp>/                decoded JSON of the newest import; derived from the raw files
```

- **Readable without ownurls.** Every import folder stands alone: `raw/Default/History.zst` is
  Chrome's `Default/History`, compressed. `zstd -d -r raw/` gives back the original files and
  `sha256sum` checks them against `manifest.json`. Each file is compressed only after it matches the
  SHA-256 recorded at import time, and the original is removed only after the `.zst` decompresses to
  the same bytes. About 37 MB per import (from about 180 MB).
- **`space extract <space> <stamp> <dir>`** does the same in one step, with the checks.
- **Decoded JSON is derived**, so it lives in `cache/`: kept for the newest import, regenerated from
  the blobs for older ones when the index is rebuilt.
- **`space gc`** brings imports stored by earlier versions to this layout (plain `raw/` files, or
  `data/blobs/` + `files.json`). Their stored decoded JSON is removed only when decoding the raw
  files again gives identical output; otherwise it stays in `data/` and gc lists the differences.

- **Moments:** what was open at a point in time, in one format (windows → groups → tabs → history). Sources are Chrome session files, Chrome's synced other devices, and Session Buddy snapshots and collections. They're deduplicated by ID across backups.
- **Items:** searchable records: navigations, closed tabs, saved-group tabs, bookmarks, history URLs and collection links. Each URL also gets one `seen` record: first/last time and how many moments it appeared in.
- **`space verify`** prints `SAFE TO DELETE` for an original file only when the space holds a byte-identical copy (SHA-256 recomputed at verify time) and every collection, snapshot, window and tab of the file matches the index. Otherwise it prints `KEEP` and exits with code 3.
- **Base and mirrors:** identical data is stored once. The first source that brought a record, moment or file is its *base*; every other source holding the identical data is a *mirror*, recorded in `mirrors` and `file_dups`, so nothing is silently collapsed. A moment with the same ID but other content (for example, a synced device state rebuilt with more recovered history) is not a duplicate: it's kept as a variant `<id>@<source>`. Visits are unique per Chrome visit row (`visit_id`, time, URL), so redirect hops at the same microsecond all stay.
- **`space gc`** prints, per source, base vs mirror counts for records, moments, visits and files. `--mark` changes nothing on disk; without it, identical files are hard-linked (content unchanged). The *Sources* view shows the same report, and selecting a source lists its mirrors ("mirror of X (N copies)") and its bases with duplicates elsewhere.
- **Web UI:**
  - *Space*: profiles → devices (this computer, synced phones and PCs, Session Buddy) → windows → groups → tabs → history, plus bookmarks, saved groups and recently closed.
  - *Search*: full text with facets by kind.
  - *Moments*: a timeline with earlier/later navigation.
  - *Sources*: what's in the space.

## Output

```text
snapshots/2026-11-28T19-54-20/
  manifest.json                 # profiles, every archived file (size, mtime, sha256, status), summaries, warnings, errors
  raw/                          # verbatim copies, same layout as the Chrome user-data dir
  profiles/<profile dir>/
    profile.json                # Local State entry
    open_tabs.jsonl             # one line per open tab of the newest session: window, group, current url, history
    sessions/Session_*.json     # full replay of each session file
    recently_closed/Tabs_*.json
    saved_tab_groups.json
    sync_url_entries.jsonl
    bookmarks.json  bookmarks_flat.jsonl
    history_urls.jsonl  history_visits.jsonl
```

## Data model

```text
chrome
 └─ profile
     ├─ session file (Session_*, newest = current state)
     │   └─ window ─┬─ tab_groups (title, color, saved_guid, tab_ids)
     │              └─ tabs (group ref, pinned, ...) ─ navigations [index, time, url, title, ...]
     ├─ recently closed (Tabs_*): tab | window{tabs} | group{tabs}
     ├─ saved tab groups (sync store): group{tabs}
     ├─ bookmarks tree
     └─ history urls + visits
```

A tab group belongs to a window, and each tab points to its group. A group can be open (in a window), saved/closed (in the sync store, linked to an open group by `saved_guid`), or recently closed (`Tabs_*`).

## Known limitations

- **Chrome stores only about 7 history entries per tab on disk.** When it rewrites a session file it keeps the selected entry and up to 6 entries around it. The longer back list you see in a tab exists only in memory and is lost when Chrome restarts. Run `ownurls import` regularly: each snapshot keeps what was on disk at that moment, and `history_visits.jsonl` has the complete visit log, though it isn't linked to tabs.
- **Chrome locks its current `Session_*`/`Tabs_*` files** while it runs. The manifest marks them `locked`, and the previous file is decoded instead. Chrome rotates these files every few minutes, so the previous one is usually recent. To capture the current one, close Chrome first.
- Saved-group and sync decoding infers fields from Chrome's protobuf field numbers. The generic decoded tree is always included next to the interpreted fields.
- Encrypted SNSS files (versions 2 and 4) are archived but not decoded.
