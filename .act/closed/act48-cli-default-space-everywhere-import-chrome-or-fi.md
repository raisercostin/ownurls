## User request (verbatim, 2026-11-30)

> also the single existing space is the default one. also profiles decode and chrome-extension should be
> hidden under an advanced command? the imports are in a space right? and is import from current user
> chrome-profiles and from files (and internally we will detect if we know the type of file?) or maybe
> we should have a import with standard locations: import chrome(which is from known chrome dirs),
> import dir/file ?

The user's answer to the proposal was "go".

## Design

- `import chrome` (also plain `import`) imports this user's Chrome from the standard location
  (`--chrome-dir` overrides it).
- `import <file|dir>...` recognises each path by its content, not its name:
  - a Session Buddy backup: JSON with `"format": "nxs.json..."`, or older backups starting with
    `collections`; only the first 4 KB are read;
  - a Chrome user-data folder: has `Local State`;
  - a Chrome profile folder: has `Preferences` and sits inside a user-data folder; only that profile is
    imported;
  - a folder of Session Buddy backups: its top-level `*.json` files that are backups.
  - Anything else fails with the list of types ownurls reads.
  - Every argument is checked before anything is imported.
- Imports always go into a space: `--space`, otherwise the default space.
- The space argument is optional on every `space` command except `create`:
  - `verify [SPACE] FILE...` and `extract [SPACE] SOURCE OUT` take the first argument as the space when
    it is one.
- `advanced profiles | decode | chrome-extension | snapshot --out` holds the debugging tools. snapshot
  is the old `import` without a space.
- The old spellings stay as hidden aliases: `import-session-buddy`, top-level `profiles`, `decode`,
  `chrome-extension`, and `import --out`.

## Rejected options

- **Detecting by file name (`*session-buddy*.json`):** users rename their downloads, and the content is
  certain.
- **Recursing into folders when looking for backups:** a Downloads folder can be huge. One level is
  enough, and the user can name subfolders.
- **Removing the old spellings:** existing notes and scripts use them. Hidden aliases cost nothing.
- **A `--space` option on every space command instead of a positional argument:** it would break
  `space stats <dir>`. A positional argument plus the default space covers both.
