Check the user's own Tab Tracker (vaultmark) and Session Voyeur extensions as sources or helpers

## User request (verbatim, 2026-11-29)

> add also in acts to check chrome-extension://elccpmiiakfifpedagbgdooefkghdgcd/viewer.html loaded from
> Unpacked extension Loaded from: ~\work\2025-10-04--vaultmark and also session voyeur
> Unpacked extension Loaded from:
> ~\work\2025-10-18--scripts\.gene\analysis-patterns\ap1-session-proxy\SessionVoyeurChromeExtension

## What they are (from their manifests)

- **Tab Tracker** (`D:/home/me/work/2025-10-04--vaultmark`, id elccpmiiakfifpedagbgdooefkghdgcd,
  viewer.html): "Tracks all windows, tab groups, tabs, and URLs for export."
- **Session Voyeur** 1.2.0 (`.../ap1-session-proxy/SessionVoyeurChromeExtension`): "Bridges local CLI
  scripts to secure web browser sessions. Auto-activates on #voyeur-url to show an inline sidebar panel."

## To check

- Does Tab Tracker hold data (extension storage or IndexedDB under the profile's `Local Extension
  Settings/<id>` or `IndexedDB/chrome-extension_<id>_0.indexeddb.leveldb`) or exports that ownurls should
  import as a source? Is it already archived by `import` (LevelDB copy)?
- Can Tab Tracker's live view of windows, groups and tabs (chrome.tabs/tabGroups APIs) replace or
  feed the "ownurls focus" extension? It sees current state without the locked Session files (act11),
  and could apply act36 (close duplicates) and act39 (bookmarks) later.
- Session Voyeur: does its CLI-to-browser bridge help ownurls (open, focus or close tabs from the CLI or
  server, read live sessions)? Is there anything in it to reuse instead of growing our own extension?
- Decide: import source, merge into one ownurls extension, or leave separate. Record the rejected options.
