## User request (verbatim, 2026-11-30)

> so now ownurl is installed via scoopix. scoopix will be able to create also some icon in apps and
> autostart on windows. but when is started like that i would like to have access to log as well in web
> page since i will not know where to search that

## Design

- Everything ownurls prints goes through `mod log` too. The file shadows `println!`, `eprintln!`, `print!`
  and `eprint!` with macros that print as before and also record the line. Call sites stay unchanged.
- Each line gets a local timestamp. The last 5000 lines are kept in memory.
- While serving, the log is also written to `%LOCALAPPDATA%/ownurls/logs/ownurls-<date>.log`
  (`$XDG_STATE_HOME` or `~/.local/state` elsewhere). Each start appends a `---- ownurls <version> (pid)`
  header. Log files older than 30 days are deleted. Panics are logged.
- `/log` is a page that follows `/api/log?after=N` live. It is answered before the rebuild check, so it
  also works while the index is rebuilding. The main page and the rebuild page link to it.
- The tray menu gets "Show log" and "Open log folder <dir>".
- serve's first lines name the log file and the `/log` url.

## Rejected options

- **The log file inside the space (cache/ or data/):**
  - cache/ is set aside at each reindex;
  - data/ is backed up and holds only sources;
  - a log belongs to this user and machine, not to the space.
- **A logging crate (log + env_logger, tracing):** adds dependencies and would mean rewriting 35 call
  sites; the macro shadow catches every existing print.
- **A windows-subsystem build with no console:** already rejected in act45.
- **Writing a log file for every command:** terminal commands already show their output on screen;
  only serve runs without a console.
