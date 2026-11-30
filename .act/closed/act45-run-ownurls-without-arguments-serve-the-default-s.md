Run ownurls without arguments: serve the default space, with a Windows tray icon as acknowledgement

## User request (verbatim, 2026-11-29)

> So when i run ownurls without any argument can actually start serve. Ideally in windows can also show
> something in tray. This way i get acknowledgement that it runs.

## Design

- `ownurls` with no subcommand = `serve` on the default space, port 8765.
- Default space, first match wins:
  1. `--space` (serve) or the `OWNURLS_SPACE` environment variable;
  2. the current directory, when it is a space;
  3. the last space used explicitly (serve, import --space, import-session-buddy, space create),
     remembered in `<config>/ownurls/config.json` (`%APPDATA%` on Windows, `$XDG_CONFIG_HOME` or
     `~/.config` elsewhere). Config, not data: losing it only means passing `--space` once.
  Otherwise: an error naming these three ways.
- Already running (port taken by an ownurls page): no-argument mode opens the browser on it and exits 0
  instead of failing, so double-clicking twice is harmless. Explicit `serve` reports it as an error.
- Windows tray (no crate: about 150 lines of Win32 FFI in `mod tray`, `#[cfg(windows)]`):
  - icon drawn in code (accent-colour target), tooltip "ownurls: <space> at http://127.0.0.1:8765/";
  - a balloon "ownurls is running" at start: the acknowledgement;
  - double-click or balloon click opens the browser; right-click menu: Open, space path, Quit;
  - re-added when Explorer restarts (TaskbarCreated);
  - shown for explicit `serve` too; `--no-tray` turns it off.
- Double-click from Explorer: ownurls is a console program, so Windows opens a console for it. In
  no-argument mode, when that console belongs to ownurls alone, it is released (FreeConsole): only the
  tray remains. Errors then go to a message box, because there is no console to read.

## Rejected options

- tray-icon / tray-item crates: need an event loop crate (tao/winit) or the `windows` crate, many
  dependencies and build time for a few Win32 calls; rbang DEPS also can't declare Windows-only deps.
- A windows-subsystem build (`#![windows_subsystem = "windows"]`): no console output at all, also
  for `import`, `space verify` and other commands meant for the terminal.
- A hard-coded default space path (e.g. `~/ownurls-space`): wrong for anyone whose space lives
  elsewhere (yours is on E:); the remembered last space covers it without guessing.
- Opening the browser automatically on every start: annoying when started at login; the balloon and
  a double-click are enough.

## Done when

- `ownurls` alone serves the remembered space; tray icon, balloon, Open and Quit work; a second
  `ownurls` opens the browser and exits; tests pass.
