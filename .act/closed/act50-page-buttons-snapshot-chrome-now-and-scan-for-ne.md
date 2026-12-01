## User request (verbatim, 2026-12-01)

> anyway now is commited and pushed. now one more feature is having a button for chrome snapshot now?
> and one for scan for session buddy files?

## Design

- The page header has two buttons: **Snapshot Chrome** and **Scan Session Buddy**.
- They call `POST /api/job?kind=chrome|session-buddy`. Like `/api/open`, it needs the `X-Ownurls` header,
  which a cross-site page cannot send.
- Jobs run in the background, one at a time; a second start is refused with "... is still running".
  - `GET /api/job` returns the state. The buttons show the running job, and when it finishes a toast
    shows the summary and the views reload.
  - Progress goes to the log (`/log`) and the tray status.
- **Snapshot Chrome** runs the same code as `import chrome`: all profiles, from the standard location,
  into the space.
- **Scan Session Buddy** runs the same code as the new `ownurls import session-buddy`:
  - It scans `~/Downloads` plus the folders remembered in the user config as `session_buddy_dirs`.
    `import <file|dir>` adds the folder of each backup it imports.
  - It looks at the top level of each folder only, recognises backups by content, and imports those the
    space doesn't hold. It compares by sha256 with the source folder names `<sha256[..12]>-<name>`, so
    a renamed copy is skipped.
  - Hashes are remembered in memory per path, size and mtime, so a repeated scan reads only new files.
- After a job:
  - an in-memory generation counter goes into the cache keys;
  - a WAL checkpoint updates the index file's mtime, so the search, report and tree caches are not
    stale.

## Rejected options

- **Importing every found file and relying on the existing duplicate skip:** that path copies the whole
  file into the space before it notices the duplicate, which is slow for large backups on a spinning
  disk. Hashing in place skips held files without copying them.
- **A recursive scan of the home folder or a whole drive:** slow and surprising. Downloads plus the
  folders the user imported from cover where backups land.
- **Running the jobs synchronously inside the request:** a Chrome import takes tens of seconds and the
  browser request would time out. Background jobs with polling show progress instead.
- **Several jobs at once:** two imports would compete for the index writer and the disk, for no gain.
- **A folder picker in the page:** a browser page cannot read local folder paths. `import <dir>` once
  remembers the folder for every later scan.
