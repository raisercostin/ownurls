# Acts

- [ ] `act01` Lossless Chrome browser-state import in Rust #status/open
  - [ ] `act52` Links-first navigation: all urls ever by day, tree as filter with Current/Archived, Raw data tab #status/open
    - [ ] `act41` Raw model as url rows; tree and views are pivots with lifecycle (opened, closed, deleted) #status/open
    - [ ] `act53` Virtual taxonomy nodes and facet filters over the same pages #status/open
  - [x] `act51` Read Session Buddy nxs.json.v1 backups (2017-2018) and files with byte order marks #status/closed
  - [x] `act50` Page buttons: snapshot Chrome now and scan for new Session Buddy backups #status/closed
  - [x] `act48` CLI: default space everywhere, import chrome or <file|dir> by content, advanced for tools #status/closed
  - [ ] `act47` Log in the web page and a log file, for ownurls started from a shortcut or at login #status/open
  - [x] `act45` Run ownurls without arguments: serve the default space, with a Windows tray icon as acknowledgement #status/closed
  - [ ] `act44` Prepare ownurls for a public release: no personal servers, paths or private context #status/open
    - [ ] `act49` Rewrite the history with git filter-repo before publishing #status/open
  - [ ] `act43` Check the user's own Tab Tracker (vaultmark) and Session Voyeur extensions as sources or helpers #status/open
  - [x] `act42` Back up and resync a space safely: XDG-style data/cache split inside the space #status/closed
  - [ ] `act40` Measure whether Android Chrome syncs all its tabs #status/open
  - [ ] `act39` Export consolidated windows and tab groups as an ownurls bookmarks folder #status/open
  - [x] `act38` Compress raw Chrome sources (History and other databases) like Session Buddy ones #status/closed
    - [x] `act46` Keep raw Chrome files as a readable raw/**.zst tree per import instead of blobs #status/closed
  - [x] `act37` Store Session Buddy sources compressed as .zst (lossless, verified by sha256) #status/closed
  - [ ] `act36` Consolidate: clean windows, tab groups and tabs with history; remove duplicate tabs #status/open
  - [x] `act35` Icons, Journeys, tabs from History, merged searches, identical-data dedup #status/closed
  - [x] `act34` Lazy tree: load containers only, fetch urls per node and search on the server #status/closed
  - [x] `act33` gc per-source report and --mark showing duplicates as base and mirrors #status/closed
  - [ ] `act32` Host ownurls on CapRover via ownurls host caprover #status/open
  - [x] `act31` Take all data by default and decode searches, downloads, shortcuts, top sites #status/closed
  - [x] `act30` Decode Top Sites and omnibox Shortcuts #status/closed
  - [ ] `act29` Safe-to-close check: prove a tab is held by the space before closing it #status/open
  - [x] `act28` Show favicons from archived Favicons DB in the UI #status/closed
  - [ ] `act27` Recover history of closed saved-group tabs from visits by url and time #status/open
  - [x] `act26` Decode remaining History tables: keyword_search_terms, downloads, segments #status/closed
  - [x] `act25` Focus open tab from UI, newest-first order, expand/collapse all, accumulated History visits #status/closed
  - [x] `act24` Navigational tree with url panel, find/filter and node-scoped search #status/closed
  - [x] `act23` Detect window names and recover full tab history from History visit graph #status/closed
  - [x] `act22` Searchable space tree with open vs closed saved groups and correct colors #status/closed
  - [x] `act17` Space with searchable index and local web server over imported sources #status/closed
    - [x] `act21` Serve search and moment timeline UI over HTTP #status/closed
    - [x] `act20` Index Chrome imports as moments and searchable items #status/closed
    - [x] `act19` Import Session Buddy backups into space with dedup #status/closed
    - [x] `act18` Create space layout and rebuildable SQLite FTS index #status/closed
  - [x] `act16` Run ownurls as rbang script with //DEPS instead of Cargo.toml #status/closed
  - [x] `act15` Move ownurls code into single root ownurls.rs with Cargo deps #status/closed
  - [ ] `act14` Verify closed tab group decoding in Tabs_ against a real sample #status/open
  - [x] `act13` Merge navigation history across snapshots to outlive Chrome 7-entry cap #status/closed
  - [x] `act12` Decode synced sessions of other devices into typed tabs and navigations #status/closed
  - [ ] `act11` Capture locked current Session and Tabs files via shadow copy #status/open
  - [x] `act10` Verify import on real profiles and document findings #status/closed
  - [x] `act09` Export History urls and visits from SQLite #status/closed
  - [x] `act08` Export saved and closed tab groups from Sync Data LevelDB #status/closed
  - [x] `act07` Decode Tabs_ recently closed tabs windows and groups #status/closed
  - [x] `act06` Decode SNSS session files into windows tabs groups and navigation history #status/closed
  - [x] `act05` Export bookmarks tree with all fields #status/closed
  - [x] `act04` Discover all profiles from Local State #status/closed
  - [x] `act03` Archive raw Chrome profile files verbatim with sha256 manifest #status/closed
  - [x] `act02` Scaffold Cargo project with CLI and version #status/closed

## Authors
- actor01 Local/User #actor/actor01

## Events

### act01
- 2026-11-28T19:40:07+02 #actor/actor01 created title="Lossless Chrome browser-state import in Rust"

### act02
- 2026-11-28T19:40:17+02 #actor/actor01 created title="Scaffold Cargo project with CLI and version"
- 2026-11-28T19:40:17+02 #actor/actor01 moved parent="act01"
- 2026-11-28T19:42:34+02 #actor/actor01 started duration="PT1H" expires-unix="1795891354"
- 2026-11-28T19:55:59+02 #actor/actor01 closed reason="Cargo project with clap CLI, --version, lib/main split"

### act03
- 2026-11-28T19:40:17+02 #actor/actor01 created title="Archive raw Chrome profile files verbatim with sha256 manifest"
- 2026-11-28T19:40:17+02 #actor/actor01 moved parent="act01"
- 2026-11-28T19:55:59+02 #actor/actor01 closed reason="archive.rs copies files verbatim with sha256; LevelDB copied with stability retry; locked files recorded"

### act04
- 2026-11-28T19:40:17+02 #actor/actor01 created title="Discover all profiles from Local State"
- 2026-11-28T19:40:17+02 #actor/actor01 moved parent="act01"
- 2026-11-28T19:56:00+02 #actor/actor01 closed reason="profiles.rs merges Local State info_cache with on-disk profile dirs; 7 profiles found"

### act05
- 2026-11-28T19:40:17+02 #actor/actor01 created title="Export bookmarks tree with all fields"
- 2026-11-28T19:40:17+02 #actor/actor01 moved parent="act01"
- 2026-11-28T19:56:00+02 #actor/actor01 closed reason="bookmarks.rs keeps full tree, adds *_iso dates, flat list with paths; 22264 urls in Default"

### act06
- 2026-11-28T19:40:17+02 #actor/actor01 created title="Decode SNSS session files into windows tabs groups and navigation history"
- 2026-11-28T19:40:17+02 #actor/actor01 moved parent="act01"
- 2026-11-28T19:56:00+02 #actor/actor01 closed reason="session.rs replays SNSS v3; 874 tabs/51 windows/4 groups, 0 decode errors, keeps superseded/pruned/closed"

### act07
- 2026-11-28T19:40:18+02 #actor/actor01 created title="Decode Tabs_ recently closed tabs windows and groups"
- 2026-11-28T19:40:18+02 #actor/actor01 moved parent="act01"
- 2026-11-28T19:56:00+02 #actor/actor01 closed reason="tab_restore.rs decodes Tabs_ entries (tab/window/group) with navigations; 0 unknown commands on real data"

### act08
- 2026-11-28T19:40:18+02 #actor/actor01 created title="Export saved and closed tab groups from Sync Data LevelDB"
- 2026-11-28T19:40:18+02 #actor/actor01 moved parent="act01"
- 2026-11-28T19:56:00+02 #actor/actor01 closed reason="saved_groups.rs reads Sync Data LevelDB copy; 103 groups/2352 tabs in Default, 24 in Profile 10"

### act09
- 2026-11-28T19:40:18+02 #actor/actor01 created title="Export History urls and visits from SQLite"
- 2026-11-28T19:40:18+02 #actor/actor01 moved parent="act01"
- 2026-11-28T19:56:00+02 #actor/actor01 closed reason="history.rs exports all columns of urls and visits as JSONL via immutable read-only SQLite"

### act10
- 2026-11-28T19:40:18+02 #actor/actor01 created title="Verify import on real profiles and document findings"
- 2026-11-28T19:40:18+02 #actor/actor01 moved parent="act01"
- 2026-11-28T19:56:07+02 #actor/actor01 closed reason="Real import of 7 profiles: 0 decode errors, findings (7-entry cap, locked current files) documented in readme.md"

### act11
- 2026-11-28T19:56:00+02 #actor/actor01 created title="Capture locked current Session and Tabs files via shadow copy"
- 2026-11-28T19:56:00+02 #actor/actor01 moved parent="act01"

### act12
- 2026-11-28T19:56:00+02 #actor/actor01 created title="Decode synced sessions of other devices into typed tabs and navigations"
- 2026-11-28T19:56:00+02 #actor/actor01 moved parent="act01"
- 2026-11-28T22:20:16+02 #actor/actor01 closed reason="sync_devices() decodes SessionSpecifics headers/tabs into devices->windows->tabs->navigations; shown in Space view and indexed as chrome-synced-device moments"

### act13
- 2026-11-28T19:56:01+02 #actor/actor01 created title="Merge navigation history across snapshots to outlive Chrome 7-entry cap"
- 2026-11-28T19:56:01+02 #actor/actor01 moved parent="act01"
- 2026-11-29T00:06:08+02 #actor/actor01 closed reason="Verified: navigation items accumulate across imports (later imports add only new entries: 3853, +3, +20), visits table keeps every import (Default from 2026-08-31), History visit-graph recovery extends tabs past the ~7 on-disk entries (Jeanne Mas tab 22 entries)"

### act14
- 2026-11-28T19:56:01+02 #actor/actor01 created title="Verify closed tab group decoding in Tabs_ against a real sample"
- 2026-11-28T19:56:01+02 #actor/actor01 moved parent="act01"

### act15
- 2026-11-28T20:05:52+02 #actor/actor01 created title="Convert ownurls to single-file std-only ownurls.rs per rust-script skill"
- 2026-11-28T20:05:52+02 #actor/actor01 moved parent="act01"
- 2026-11-28T20:10:11+02 #actor/actor01 updated title="Move ownurls code into single root ownurls.rs with Cargo deps"
- 2026-11-28T20:10:11+02 #actor/actor01 closed reason="All modules inlined into ownurls.rs (2799 lines), Cargo.toml [[bin]] path=ownurls.rs, src/ removed; 20 tests pass; real import unchanged; --dev-autoupdate watches ownurls.rs/Cargo.toml/Cargo.lock"

### act16
- 2026-11-28T21:49:56+02 #actor/actor01 created title="Run ownurls as rbang script with //DEPS instead of Cargo.toml"
- 2026-11-28T21:49:56+02 #actor/actor01 moved parent="act01"
- 2026-11-28T21:49:56+02 #actor/actor01 closed reason="//DEPS header (rusqlite:0.43:bundled, serde/clap derive via feature slot); Cargo.toml/lock/exe/target removed; rbang ownurls.rs import: 7 profiles, 0 errors; 17 tests pass in rbang edit project"

### act17
- 2026-11-28T22:04:33+02 #actor/actor01 created title="Space with searchable index and local web server over imported sources"
- 2026-11-28T22:04:33+02 #actor/actor01 moved parent="act01"
- 2026-11-28T22:20:10+02 #actor/actor01 closed reason="Space + server PoC running on real data: 9 sources, 2292 moments, 109510 items"

### act18
- 2026-11-28T22:04:34+02 #actor/actor01 created title="Create space layout and rebuildable SQLite FTS index"
- 2026-11-28T22:04:34+02 #actor/actor01 moved parent="act17"
- 2026-11-28T22:20:10+02 #actor/actor01 closed reason="Space create/open, sources/ layout, index.sqlite with moments/items/FTS5; space reindex rebuilds identical counts (test) and real space in 75s"

### act19
- 2026-11-28T22:04:34+02 #actor/actor01 created title="Import Session Buddy backups into space with dedup"
- 2026-11-28T22:04:34+02 #actor/actor01 moved parent="act17"
- 2026-11-28T22:20:10+02 #actor/actor01 closed reason="import-session-buddy: verbatim copy, sha dedup, moments dedup by id; 8 real backups -> 2292 moments; space verify: all 8 SAFE TO DELETE (identical copy + 4.4M tab entries matched)"

### act20
- 2026-11-28T22:04:34+02 #actor/actor01 created title="Index Chrome imports as moments and searchable items"
- 2026-11-28T22:04:34+02 #actor/actor01 moved parent="act17"
- 2026-11-28T22:20:10+02 #actor/actor01 closed reason="Chrome imports indexed: session moments, synced devices (Oneplus 4972 tabs, AMANTAWIN3, Motorola), navigations, closed, saved groups, bookmarks, history"

### act21
- 2026-11-28T22:04:34+02 #actor/actor01 created title="Serve search and moment timeline UI over HTTP"
- 2026-11-28T22:04:34+02 #actor/actor01 moved parent="act17"
- 2026-11-28T22:20:10+02 #actor/actor01 closed reason="serve: std HTTP on 127.0.0.1:8765, Space tree view (profiles->devices->windows->groups->tabs->history, bookmarks, saved, closed), Search with facets, Moments timeline, Sources"

### act22
- 2026-11-28T22:35:53+02 #actor/actor01 created title="Searchable space tree with open vs closed saved groups and correct colors"
- 2026-11-28T22:35:53+02 #actor/actor01 moved parent="act01"
- 2026-11-28T22:35:54+02 #actor/actor01 closed reason="Sync color enum fixed (grey=1): grey and red groups show their colours; saved groups marked open (saved_guid of open session group, with window) vs closed: 4 open/99 closed; /api/fulltree 108518 nodes cached; UI tree filters with ancestors, match list with paths, reveal in tree"

### act23
- 2026-11-28T22:56:14+02 #actor/actor01 created title="Detect window names and recover full tab history from History visit graph"
- 2026-11-28T22:56:14+02 #actor/actor01 moved parent="act01"
- 2026-11-28T22:56:15+02 #actor/actor01 closed reason="Window user_title decoded (Main, Messages, Music, Jane...); HistoryChains follows from/opener/originator visit links to chain start, no cap: Jeanne Mas tab 22 entries (15 recovered, matches Chrome back menu); 591 local + 1215 phone + 184 Motorola + 132 WIN10 entries recovered; unit test"

### act24
- 2026-11-28T22:56:14+02 #actor/actor01 created title="Navigational tree with url panel, find/filter and node-scoped search"
- 2026-11-28T22:56:14+02 #actor/actor01 moved parent="act01"
- 2026-11-28T22:56:15+02 #actor/actor01 closed reason="Tree shows containers only with url counts, no-group wrapper when windows have groups; right panel lists urls in tree order or by hostname with expandable history; filter/find modes with Enter/prev/next; search within node; independent scrolling; JS syntax-checked with node"
- 2026-11-28T23:15:09+02 #actor/actor01 added content="act24-navigational-tree-with-url-panel-find-filter-and.md"

### act25
- 2026-11-28T23:03:45+02 #actor/actor01 created title="Focus open tab from UI, newest-first order, expand/collapse all, accumulated History visits"
- 2026-11-28T23:03:45+02 #actor/actor01 moved parent="act01"
- 2026-11-28T23:03:45+02 #actor/actor01 closed reason="visits table (UNIQUE profile,time,url) kept across imports, History > device > month > day in tree (Default 29395 visits from This computer/Oneplus/Motorola); target button via ownurls focus extension (chrome-extension command) with fallback POST /api/open --profile-directory (403 without POST+X-Ownurls); newest first order; expand/collapse all; saved groups show created/updated device + position"

### act26
- 2026-11-28T23:03:46+02 #actor/actor01 created title="Decode remaining History tables: keyword_search_terms, downloads, segments"
- 2026-11-28T23:03:46+02 #actor/actor01 moved parent="act01"
- 2026-11-28T23:35:42+02 #actor/actor01 closed reason="Covered: all History tables exported; searches and downloads indexed and in tree"

### act27
- 2026-11-28T23:03:46+02 #actor/actor01 created title="Recover history of closed saved-group tabs from visits by url and time"
- 2026-11-28T23:03:46+02 #actor/actor01 moved parent="act01"

### act28
- 2026-11-28T23:13:58+02 #actor/actor01 created title="Show favicons from archived Favicons DB in the UI"
- 2026-11-28T23:13:58+02 #actor/actor01 moved parent="act01"
- 2026-11-29T00:06:08+02 #actor/actor01 closed reason="Verified: /api/icon returns PNGs from the archived Favicons DB (github.com 755B octocat, youtube watch 567B), 404 for unknown sites (hidden in UI); page renders <img class=fav src=/api/icon?profile&url> on url rows"

### act29
- 2026-11-28T23:13:58+02 #actor/actor01 created title="Safe-to-close check: prove a tab is held by the space before closing it"
- 2026-11-28T23:13:58+02 #actor/actor01 moved parent="act01"

### act30
- 2026-11-28T23:13:58+02 #actor/actor01 created title="Decode Top Sites and omnibox Shortcuts"
- 2026-11-28T23:13:58+02 #actor/actor01 moved parent="act01"
- 2026-11-28T23:35:42+02 #actor/actor01 closed reason="Covered: Top Sites and omnibox Shortcuts exported, indexed, in tree"

### act31
- 2026-11-28T23:35:41+02 #actor/actor01 created title="Take all data by default and decode searches, downloads, shortcuts, top sites"
- 2026-11-28T23:35:41+02 #actor/actor01 moved parent="act01"
- 2026-11-28T23:35:42+02 #actor/actor01 closed reason="Removed --include-page-state/--skip-history (page state always kept); every table of History/Shortcuts/Top Sites and Favicons mappings exported; searches 1121, downloads 94, shortcuts 396, top sites 10 indexed and shown as tree nodes"

### act32
- 2026-11-28T23:46:29+02 #actor/actor01 created title="Host ownurls on CapRover via ownurls host caprover"
- 2026-11-28T23:46:29+02 #actor/actor01 moved parent="act01"

### act33
- 2026-11-29T00:01:51+02 #actor/actor01 created title="gc per-source report and --mark showing duplicates as base and mirrors"
- 2026-11-29T00:01:51+02 #actor/actor01 moved parent="act01"
- 2026-11-29T08:34:37+02 #actor/actor01 closed reason="space gc prints base/mirror per source (records, moments, visits, files); --mark records file_dups only; mirrors table filled at index time; Sources view + /api/source show 'mirror of X (N copies)' and 'N duplicates elsewhere'. Found and fixed two collapses: same-id moments with other content now kept as variants (7), and visits keyed by visit_id so 104 redirect rows are no longer merged. 24 tests pass; 8 SB originals still SAFE TO DELETE."

### act34
- 2026-11-29T00:01:51+02 #actor/actor01 created title="Lazy tree: load containers only, fetch urls per node and search on the server"
- 2026-11-29T00:01:51+02 #actor/actor01 moved parent="act01"
- 2026-11-29T00:06:08+02 #actor/actor01 started duration="PT1H" expires-unix="1795907168"
- 2026-11-29T00:10:07+02 #actor/actor01 closed reason="Lazy UI: /api/tree sends containers only (1.08 MB vs 60 MB), /api/urls pages urls per node (tree/time/host order, focus page), /api/nav loads a url's history on demand, /api/hits counts per container and ordered hits; all answer in 2-42 ms; flat view cached in memory, tree cached on disk; unit test"

### act35
- 2026-11-29T00:01:52+02 #actor/actor01 created title="Icons, Journeys, tabs from History, merged searches, identical-data dedup"
- 2026-11-29T00:01:52+02 #actor/actor01 moved parent="act01"
- 2026-11-29T00:01:52+02 #actor/actor01 closed reason="favicon endpoint from archived Favicons DB; Journeys 1558+3895 named by sites; Tabs from History 2797+3869 tabs incl. closed (annotations filled across imports via ON CONFLICT coalesce); searches merged per term with engines as details; items unique on identical (kind,url,title,time,context): 216850->105209; space gc linked 287 identical files (289 MB); 8 Session Buddy originals still SAFE TO DELETE after gc; tree build 2.3s (missing visits(profile,visit_id) index fixed), disk-cached"

### act36
- 2026-11-29T11:00:15+02 #actor/actor01 created title="act01"
- 2026-11-29T11:04:51+02 #actor/actor01 updated title="Consolidate: clean windows, tab groups and tabs with history; remove duplicate tabs"
- 2026-11-29T11:04:51+02 #actor/actor01 moved parent="act01"

### act37
- 2026-11-29T11:23:58+02 #actor/actor01 created title="Store Session Buddy sources compressed as .zst (lossless, verified by sha256)"
- 2026-11-29T11:23:58+02 #actor/actor01 moved parent="act01"
- 2026-11-29T11:58:12+02 #actor/actor01 closed reason="36 Session Buddy sources 3,914 MB -> 37 MB (~105x), each round-tripped to its sha256 before the plain copy was removed; all 36 originals verify SAFE TO DELETE from the .zst copies; rejected options A/C/D/B+ recorded in the act."

### act38
- 2026-11-29T11:23:58+02 #actor/actor01 created title="Compress raw Chrome sources (History and other databases) like Session Buddy ones"
- 2026-11-29T11:23:58+02 #actor/actor01 moved parent="act01"
- 2026-11-30T14:45:33+02 #actor/actor01 closed reason="Migrated the real space: data/ 1.2 GB -> 304 MB, all blobs sha256-verified, extract and reindex checked (43 sources, 117,754 items); commit 45957c0"

### act39
- 2026-11-29T11:27:49+02 #actor/actor01 created title="Export consolidated windows and tab groups as an ownurls bookmarks folder"
- 2026-11-29T11:27:49+02 #actor/actor01 moved parent="act01"

### act40
- 2026-11-29T11:27:49+02 #actor/actor01 created title="Measure whether Android Chrome syncs all its tabs"
- 2026-11-29T11:27:49+02 #actor/actor01 moved parent="act01"

### act41
- 2026-11-29T11:46:39+02 #actor/actor01 created title="Raw model as url rows; tree and views are pivots with lifecycle (opened, closed, deleted)"
- 2026-11-29T11:46:39+02 #actor/actor01 moved parent="act01"
- 2026-12-05T12:19:05+02 #actor/actor01 moved parent="act52"

### act42
- 2026-11-29T11:58:40+02 #actor/actor01 created title="Back up and resync a space safely: XDG-style data/cache split inside the space"
- 2026-11-29T11:58:40+02 #actor/actor01 moved parent="act01"
- 2026-11-29T12:07:52+02 #actor/actor01 closed reason="data/ + cache/ split inside the space; old layout migrated automatically on open by renames only (~/ownurls-space migrated: data 569 MB, cache 1.2 GB); readme has the rsync/robocopy recipe; 28 tests pass."

### act43
- 2026-11-29T12:10:20+02 #actor/actor01 created title="Check the user's own Tab Tracker (vaultmark) and Session Voyeur extensions as sources or helpers"
- 2026-11-29T12:10:20+02 #actor/actor01 moved parent="act01"

### act44
- 2026-11-29T12:42:20+02 #actor/actor01 created title="Prepare ownurls for a public release: no personal servers, paths or private context"
- 2026-11-29T12:42:20+02 #actor/actor01 moved parent="act01"

### act45
- 2026-11-29T18:07:37+02 #actor/actor01 created title="Run ownurls without arguments: serve the default space, with a Windows tray icon as acknowledgement"
- 2026-11-29T18:07:37+02 #actor/actor01 moved parent="act01"
- 2026-11-30T20:52:49+02 #actor/actor01 closed reason="Done: ownurls alone serves the default space; tray icon, balloon, Open, Quit, index progress, backup line and full version used through 2026-11-30 (commits a623775, 0660e77); a second start opens the browser; 37 tests pass."

### act46
- 2026-11-30T16:49:08+02 #actor/actor01 created title="Keep raw Chrome files as a readable raw/**.zst tree per import instead of blobs"
- 2026-11-30T16:49:08+02 #actor/actor01 moved parent="act38"
- 2026-11-30T16:55:24+02 #actor/actor01 closed reason="Real space converted: 823 raw files back in per-import raw/**.zst (208 MB), data/blobs removed, every import extracted with sha256 checked, reindex 43 sources / 5,163 moments / 117,754 items; commit 1556f67"

### act47
- 2026-11-30T21:12:01+02 #actor/actor01 created title="Log in the web page and a log file, for ownurls started from a shortcut or at login"
- 2026-11-30T21:12:01+02 #actor/actor01 moved parent="act01"

### act48
- 2026-11-30T21:12:01+02 #actor/actor01 created title="CLI: default space everywhere, import chrome or <file|dir> by content, advanced for tools"
- 2026-11-30T21:12:01+02 #actor/actor01 moved parent="act01"
- 2026-11-30T21:16:45+02 #actor/actor01 closed reason="Done: import chrome | <file|dir> recognised by content (tests: import_recognises_what_it_is_given_by_content), optional space on all space commands (space stats / verify FILE ran on the default space: 43 sources, 5163 moments, 117754 items; SAFE TO DELETE), advanced profiles|decode|chrome-extension|snapshot, old spellings parse (old_and_new_spellings_parse); 40 tests pass."

### act49
- 2026-12-01T12:13:16+02 #actor/actor01 created title="Rewrite the history with git filter-repo before publishing"
- 2026-12-01T12:13:16+02 #actor/actor01 moved parent="act44"

### act50
- 2026-12-01T12:41:42+02 #actor/actor01 created title="Page buttons: snapshot Chrome now and scan for new Session Buddy backups"
- 2026-12-01T12:41:42+02 #actor/actor01 moved parent="act01"
- 2026-12-01T12:52:05+02 #actor/actor01 closed reason="Done: Snapshot Chrome ran from the page at 2026-12-01 12:45 (log): 7 profiles, 0 errors, 43->44 sources, 5163->5167 moments, 117754->120359 items, 1m48s; Session Buddy scan verified on an isolated space (1 new imported, then 0 new); scan now uses Windows' Downloads folder (FOLDERID_Downloads); Backup button added (remembered destination, no mirror); import skips held backups by hash; 41 tests pass."

### act51
- 2026-12-01T19:49:13+02 #actor/actor01 created title="Read Session Buddy nxs.json.v1 backups (2017-2018) and files with byte order marks"
- 2026-12-01T19:49:13+02 #actor/actor01 moved parent="act01"
- 2026-12-01T19:49:13+02 #actor/actor01 closed reason="Done: v1 sessions map to collections and snapshots; 6 real v1 files verify with matching counts; 42 tests pass."

### act52
- 2026-12-05T12:19:05+02 #actor/actor01 created title="Links-first navigation: all urls ever by day, tree as filter with Current/Archived, Raw data tab"
- 2026-12-05T12:19:05+02 #actor/actor01 moved parent="act01"

### act53
- 2026-12-05T12:19:05+02 #actor/actor01 created title="Virtual taxonomy nodes and facet filters over the same pages"
- 2026-12-05T12:19:05+02 #actor/actor01 moved parent="act52"

## Graph

| Relation | From | To |
| --- | --- | --- |
| `contains` | `act01` | `act02` |
| `contains` | `act01` | `act03` |
| `contains` | `act01` | `act04` |
| `contains` | `act01` | `act05` |
| `contains` | `act01` | `act06` |
| `contains` | `act01` | `act07` |
| `contains` | `act01` | `act08` |
| `contains` | `act01` | `act09` |
| `contains` | `act01` | `act10` |
| `contains` | `act01` | `act11` |
| `contains` | `act01` | `act12` |
| `contains` | `act01` | `act13` |
| `contains` | `act01` | `act14` |
| `contains` | `act01` | `act15` |
| `contains` | `act01` | `act16` |
| `contains` | `act01` | `act17` |
| `contains` | `act01` | `act22` |
| `contains` | `act01` | `act23` |
| `contains` | `act01` | `act24` |
| `contains` | `act01` | `act25` |
| `contains` | `act01` | `act26` |
| `contains` | `act01` | `act27` |
| `contains` | `act01` | `act28` |
| `contains` | `act01` | `act29` |
| `contains` | `act01` | `act30` |
| `contains` | `act01` | `act31` |
| `contains` | `act01` | `act32` |
| `contains` | `act01` | `act33` |
| `contains` | `act01` | `act34` |
| `contains` | `act01` | `act35` |
| `contains` | `act01` | `act36` |
| `contains` | `act01` | `act37` |
| `contains` | `act01` | `act38` |
| `contains` | `act01` | `act39` |
| `contains` | `act01` | `act40` |
| `contains` | `act01` | `act42` |
| `contains` | `act01` | `act43` |
| `contains` | `act01` | `act44` |
| `contains` | `act01` | `act45` |
| `contains` | `act01` | `act47` |
| `contains` | `act01` | `act48` |
| `contains` | `act01` | `act50` |
| `contains` | `act01` | `act51` |
| `contains` | `act01` | `act52` |
| `contains` | `act17` | `act18` |
| `contains` | `act17` | `act19` |
| `contains` | `act17` | `act20` |
| `contains` | `act17` | `act21` |
| `contains` | `act38` | `act46` |
| `contains` | `act44` | `act49` |
| `contains` | `act52` | `act41` |
| `contains` | `act52` | `act53` |

```mermaid
flowchart LR
  act01["act01 Lossless Chrome browser-state import in Rust"]
  act02["act02 Scaffold Cargo project with CLI and version"]
  act03["act03 Archive raw Chrome profile files verbatim with sha256 manifest"]
  act04["act04 Discover all profiles from Local State"]
  act05["act05 Export bookmarks tree with all fields"]
  act06["act06 Decode SNSS session files into windows tabs groups and navigation history"]
  act07["act07 Decode Tabs_ recently closed tabs windows and groups"]
  act08["act08 Export saved and closed tab groups from Sync Data LevelDB"]
  act09["act09 Export History urls and visits from SQLite"]
  act10["act10 Verify import on real profiles and document findings"]
  act11["act11 Capture locked current Session and Tabs files via shadow copy"]
  act12["act12 Decode synced sessions of other devices into typed tabs and navigations"]
  act13["act13 Merge navigation history across snapshots to outlive Chrome 7-entry cap"]
  act14["act14 Verify closed tab group decoding in Tabs_ against a real sample"]
  act15["act15 Move ownurls code into single root ownurls.rs with Cargo deps"]
  act16["act16 Run ownurls as rbang script with //DEPS instead of Cargo.toml"]
  act17["act17 Space with searchable index and local web server over imported sources"]
  act18["act18 Create space layout and rebuildable SQLite FTS index"]
  act19["act19 Import Session Buddy backups into space with dedup"]
  act20["act20 Index Chrome imports as moments and searchable items"]
  act21["act21 Serve search and moment timeline UI over HTTP"]
  act22["act22 Searchable space tree with open vs closed saved groups and correct colors"]
  act23["act23 Detect window names and recover full tab history from History visit graph"]
  act24["act24 Navigational tree with url panel, find/filter and node-scoped search"]
  act25["act25 Focus open tab from UI, newest-first order, expand/collapse all, accumulated History visits"]
  act26["act26 Decode remaining History tables: keyword_search_terms, downloads, segments"]
  act27["act27 Recover history of closed saved-group tabs from visits by url and time"]
  act28["act28 Show favicons from archived Favicons DB in the UI"]
  act29["act29 Safe-to-close check: prove a tab is held by the space before closing it"]
  act30["act30 Decode Top Sites and omnibox Shortcuts"]
  act31["act31 Take all data by default and decode searches, downloads, shortcuts, top sites"]
  act32["act32 Host ownurls on CapRover via ownurls host caprover"]
  act33["act33 gc per-source report and --mark showing duplicates as base and mirrors"]
  act34["act34 Lazy tree: load containers only, fetch urls per node and search on the server"]
  act35["act35 Icons, Journeys, tabs from History, merged searches, identical-data dedup"]
  act36["act36 Consolidate: clean windows, tab groups and tabs with history; remove duplicate tabs"]
  act37["act37 Store Session Buddy sources compressed as .zst (lossless, verified by sha256)"]
  act38["act38 Compress raw Chrome sources (History and other databases) like Session Buddy ones"]
  act39["act39 Export consolidated windows and tab groups as an ownurls bookmarks folder"]
  act40["act40 Measure whether Android Chrome syncs all its tabs"]
  act41["act41 Raw model as url rows; tree and views are pivots with lifecycle (opened, closed, deleted)"]
  act42["act42 Back up and resync a space safely: XDG-style data/cache split inside the space"]
  act43["act43 Check the user's own Tab Tracker (vaultmark) and Session Voyeur extensions as sources or helpers"]
  act44["act44 Prepare ownurls for a public release: no personal servers, paths or private context"]
  act45["act45 Run ownurls without arguments: serve the default space, with a Windows tray icon as acknowledgement"]
  act46["act46 Keep raw Chrome files as a readable raw/**.zst tree per import instead of blobs"]
  act47["act47 Log in the web page and a log file, for ownurls started from a shortcut or at login"]
  act48["act48 CLI: default space everywhere, import chrome or <file|dir> by content, advanced for tools"]
  act49["act49 Rewrite the history with git filter-repo before publishing"]
  act50["act50 Page buttons: snapshot Chrome now and scan for new Session Buddy backups"]
  act51["act51 Read Session Buddy nxs.json.v1 backups (2017-2018) and files with byte order marks"]
  act52["act52 Links-first navigation: all urls ever by day, tree as filter with Current/Archived, Raw data tab"]
  act53["act53 Virtual taxonomy nodes and facet filters over the same pages"]
  act01 -->|contains| act02
  act01 -->|contains| act03
  act01 -->|contains| act04
  act01 -->|contains| act05
  act01 -->|contains| act06
  act01 -->|contains| act07
  act01 -->|contains| act08
  act01 -->|contains| act09
  act01 -->|contains| act10
  act01 -->|contains| act11
  act01 -->|contains| act12
  act01 -->|contains| act13
  act01 -->|contains| act14
  act01 -->|contains| act15
  act01 -->|contains| act16
  act01 -->|contains| act17
  act01 -->|contains| act22
  act01 -->|contains| act23
  act01 -->|contains| act24
  act01 -->|contains| act25
  act01 -->|contains| act26
  act01 -->|contains| act27
  act01 -->|contains| act28
  act01 -->|contains| act29
  act01 -->|contains| act30
  act01 -->|contains| act31
  act01 -->|contains| act32
  act01 -->|contains| act33
  act01 -->|contains| act34
  act01 -->|contains| act35
  act01 -->|contains| act36
  act01 -->|contains| act37
  act01 -->|contains| act38
  act01 -->|contains| act39
  act01 -->|contains| act40
  act01 -->|contains| act42
  act01 -->|contains| act43
  act01 -->|contains| act44
  act01 -->|contains| act45
  act01 -->|contains| act47
  act01 -->|contains| act48
  act01 -->|contains| act50
  act01 -->|contains| act51
  act01 -->|contains| act52
  act17 -->|contains| act18
  act17 -->|contains| act19
  act17 -->|contains| act20
  act17 -->|contains| act21
  act38 -->|contains| act46
  act44 -->|contains| act49
  act52 -->|contains| act41
  act52 -->|contains| act53
```
