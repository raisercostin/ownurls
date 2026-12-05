//DESCRIPTION Lossless import of Chrome profiles, windows, tab groups, tabs with navigation history, bookmarks and history
//DEPS anyhow:1 base64:0.23 hex:0.4 sha2:0.11 serde_json:1 chrono:0.4 rusty-leveldb:4
//DEPS rusqlite:0.43:bundled serde:1:derive clap:4:derive zstd:0.13:zstdmt
//ICON <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><circle cx="16" cy="16" r="16" fill="#2f6f5e"/>
//ICON <circle cx="16" cy="16" r="8.75" fill="none" stroke="#fff" stroke-width="3.5"/><circle cx="16" cy="16" r="3.5" fill="#fff"/></svg>

//! ownurls: lossless import of Chrome profiles, windows, tab groups, tabs (with back/forward
//! history), recently closed entries, saved tab groups, bookmarks and history.
//! Single-file script run with rbang: `rbang ownurls.rs import`.

const VERSION: &str = "0.1.0";

use anyhow::{Context, Result};
use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};

// Everything ownurls prints also goes to its log (`mod log`): the /log page and, while serving, a log
// file. These shadow std's print macros in the whole file.
macro_rules! println {
    ($($t:tt)*) => { $crate::log::out_line(&::std::format!($($t)*)) };
}
macro_rules! eprintln {
    ($($t:tt)*) => { $crate::log::err_line(&::std::format!($($t)*)) };
}
macro_rules! print {
    ($($t:tt)*) => { $crate::log::out_text(&::std::format!($($t)*)) };
}
macro_rules! eprint {
    ($($t:tt)*) => { $crate::log::err_text(&::std::format!($($t)*)) };
}

/// The full version, `0.1.0-<commit date>.<count>.<branch>.g<commit>.h<source hash>`: set at compile
/// time by rbang (SCRIPT_VERSION); for a scoopix install, the version folder the exe runs from
/// (`~/.scoopix/apps/ownurls/<version>/bin/ownurls.exe`); otherwise VERSION-dev and the build time.
fn full_version() -> &'static str {
    static V: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    V.get_or_init(|| {
        if let Some(v) = option_env!("SCRIPT_VERSION") {
            return v.to_string();
        }
        let exe = std::env::current_exe().ok().and_then(|e| e.canonicalize().ok());
        let parts: Vec<String> = exe.iter().flat_map(|e| e.components()).map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
        if let Some(i) = parts.iter().position(|p| p == ".scoopix") {
            if parts.get(i + 1).map(String::as_str) == Some("apps") && parts.get(i + 4).map(String::as_str) == Some("bin") {
                if let Some(v) = parts.get(i + 3) {
                    return v.clone();
                }
            }
        }
        let built = exe.and_then(|e| e.metadata().ok()).and_then(|m| m.modified().ok()).map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%Y-%m-%d %H:%M").to_string());
        match built {
            Some(t) => format!("{VERSION}-dev, built {t}"),
            None => format!("{VERSION}-dev"),
        }
    })
}

/// What ownurls printed, for a user who started it from a shortcut or at login and has no console:
/// the last lines in memory (the /log page) and, while serving, a log file per day in the user's
/// state folder (`%LOCALAPPDATA%/ownurls/logs` on Windows, `$XDG_STATE_HOME` or `~/.local/state`
/// elsewhere), kept 30 days.
pub mod log {
    use std::collections::VecDeque;
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    const KEEP_LINES: usize = 5000;
    const KEEP_DAYS: u64 = 30;

    struct Log {
        next: u64,
        lines: VecDeque<(u64, String)>,
        partial: String,
        file: Option<std::fs::File>,
        path: Option<PathBuf>,
    }
    static LOG: Mutex<Log> = Mutex::new(Log { next: 1, lines: VecDeque::new(), partial: String::new(), file: None, path: None });

    pub fn out_line(s: &str) {
        std::println!("{s}");
        record(s, true);
    }
    pub fn err_line(s: &str) {
        std::eprintln!("{s}");
        record(s, true);
    }
    pub fn out_text(s: &str) {
        std::print!("{s}");
        record(s, false);
    }
    pub fn err_text(s: &str) {
        std::eprint!("{s}");
        record(s, false);
    }

    fn record(s: &str, newline: bool) {
        if let Ok(mut g) = LOG.lock() {
            take(&mut g, s, newline);
        }
    }

    /// Complete lines get a local time stamp and go to memory and the file; a partial line waits.
    fn take(g: &mut Log, s: &str, newline: bool) {
        g.partial.push_str(s);
        if newline {
            g.partial.push('\n');
        }
        while let Some(i) = g.partial.find('\n') {
            let line: String = g.partial.drain(..=i).collect();
            let stamped = format!("{} {}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f"), line.trim_end_matches(['\r', '\n']));
            if let Some(f) = g.file.as_mut() {
                let _ = writeln!(f, "{stamped}");
            }
            let n = g.next;
            g.next += 1;
            g.lines.push_back((n, stamped));
            if g.lines.len() > KEEP_LINES {
                g.lines.pop_front();
            }
        }
    }

    /// The folder of the log files.
    pub fn dir() -> Option<PathBuf> {
        let base = if cfg!(windows) {
            std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
        } else {
            std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("state")))
        }?;
        Some(base.join("ownurls").join("logs"))
    }

    /// The file this process writes to, once `to_file` ran.
    pub fn file() -> Option<PathBuf> {
        LOG.lock().ok()?.path.clone()
    }

    /// Write the log to `ownurls-<date>.log` from now on (appended; the lines printed so far go in
    /// first), log panics too, and remove our log files older than 30 days.
    pub fn to_file() -> Option<PathBuf> {
        let dir = dir()?;
        std::fs::create_dir_all(&dir).ok()?;
        prune(&dir);
        let path = dir.join(format!("ownurls-{}.log", chrono::Local::now().format("%Y-%m-%d")));
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&path).ok()?;
        {
            let mut g = LOG.lock().ok()?;
            let _ = writeln!(file, "---- ownurls {} (pid {})", crate::full_version(), std::process::id());
            for (_, l) in &g.lines {
                let _ = writeln!(file, "{l}");
            }
            g.file = Some(file);
            g.path = Some(path.clone());
        }
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            // try_lock: a panic while the log is locked must not hang.
            if let Ok(mut g) = LOG.try_lock() {
                take(&mut g, &format!("PANIC {info}"), true);
            }
            previous(info);
        }));
        Some(path)
    }

    fn prune(dir: &Path) {
        let max_age = std::time::Duration::from_secs(KEEP_DAYS * 86400);
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|a| a > max_age);
            if old && name.starts_with("ownurls-") && name.ends_with(".log") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }

    /// Lines numbered above `after`, oldest first, and the number the next line will get.
    pub fn since(after: u64) -> (Vec<(u64, String)>, u64) {
        let Ok(g) = LOG.lock() else { return (Vec::new(), 0) };
        (g.lines.iter().filter(|(n, _)| *n > after).cloned().collect(), g.next)
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn printed_text_becomes_stamped_lines_also_when_printed_in_pieces() {
            let (_, start) = super::since(u64::MAX);
            super::record("log-test-start-", false);
            super::record("end", true);
            super::record("second\nthird", true);
            let (lines, _) = super::since(start - 1);
            let texts: Vec<&str> = lines.iter().map(|(_, l)| l.as_str()).collect();
            assert!(texts.iter().any(|l| l.ends_with(" log-test-start-end")), "{texts:?}");
            assert!(texts.iter().any(|l| l.ends_with(" second")) && texts.iter().any(|l| l.ends_with(" third")), "{texts:?}");
            assert!(texts.iter().all(|l| l.as_bytes().get(4) == Some(&b'-')), "starts with the date: {texts:?}");
        }
    }
}

/// Long-running work shows itself: on Windows a tray icon whose tooltip and menu carry the status.
pub mod activity {
    /// Show the icon (no-op elsewhere). `url` is what Open and a double-click open, when there is one.
    pub fn start(url: Option<String>, space: String) {
        #[cfg(windows)]
        crate::tray::spawn(url, space);
        #[cfg(not(windows))]
        let _ = (url, space);
    }

    pub fn status(s: &str) {
        #[cfg(windows)]
        crate::tray::status(s);
        #[cfg(not(windows))]
        let _ = s;
    }

    pub fn stop() {
        #[cfg(windows)]
        crate::tray::remove();
    }
}


/// Lossless import of Chrome profiles, windows, tab groups, tabs (with back/forward history),
/// recently closed entries, saved tab groups, bookmarks and history.
///
/// Without a command: serve the default space (OWNURLS_SPACE, the current directory if it is a space,
/// or the last space used) on http://127.0.0.1:8765/, with a tray icon on Windows.
#[derive(Parser)]
#[command(name = "ownurls", version = VERSION, about)]
struct Cli {
    /// Chrome user-data directory (default: the OS standard location).
    #[arg(long, global = true)]
    chrome_dir: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Import into a space: `import chrome` (this user's Chrome, standard location),
    /// `import session-buddy` (new backups in Downloads and remembered folders) or
    /// `import <file|dir>...` (each one recognised by its content).
    ///
    /// Recognised: a Session Buddy backup (nxs.json), a Chrome user-data folder (has `Local State`),
    /// a Chrome profile folder (has `Preferences`, inside a user-data folder), and a folder holding
    /// Session Buddy backups. Everything is checked before anything is imported.
    Import {
        /// `chrome` (the default), `session-buddy`, or files and folders.
        #[arg(value_name = "chrome|session-buddy|FILE|DIR")]
        what: Vec<String>,
        /// Only these Chrome profiles (directory like "Profile 10" or display name). Repeatable.
        #[arg(long = "profile")]
        profiles: Vec<String>,
        /// The space (default: OWNURLS_SPACE, the current directory if it is a space, or the last used).
        #[arg(long)]
        space: Option<PathBuf>,
        /// Old spelling of `advanced snapshot --out`: a snapshot folder outside any space.
        #[arg(long, hide = true)]
        out: Option<PathBuf>,
    },
    /// Old spelling of `import <files>`.
    #[command(hide = true)]
    ImportSessionBuddy {
        #[arg(long)]
        space: Option<PathBuf>,
        files: Vec<PathBuf>,
    },
    /// Manage a space: create, stats, backup, reindex, gc, verify, extract (`space --help`).
    ///
    /// A space is a folder: data/ holds every source byte for byte (back it up), cache/ the
    /// derived index (rebuilt by reindex). Every command but create works on the default space
    /// when none is given: OWNURLS_SPACE, the current directory if it is a space, or the last used.
    Space {
        #[command(subcommand)]
        action: SpaceCommand,
    },
    /// Serve the space's search and timeline UI on http://127.0.0.1:<port>/ (log at /log).
    Serve {
        /// Default: OWNURLS_SPACE, the current directory if it is a space, or the last space used.
        #[arg(long)]
        space: Option<PathBuf>,
        #[arg(long, default_value_t = 8765)]
        port: u16,
        /// Don't show the Windows tray icon.
        #[arg(long)]
        no_tray: bool,
    },
    /// Tools for checking and debugging: profiles, decode, chrome-extension, snapshot.
    Advanced {
        #[command(subcommand)]
        action: AdvancedCommand,
    },
    /// Old spelling of `advanced chrome-extension`.
    #[command(hide = true)]
    ChromeExtension { dir: PathBuf },
    /// Old spelling of `advanced profiles`.
    #[command(hide = true)]
    Profiles,
    /// Old spelling of `advanced decode`.
    #[command(hide = true)]
    Decode { file: PathBuf },
}

#[derive(Subcommand)]
enum AdvancedCommand {
    /// List Chrome profiles found in Local State and on disk.
    Profiles,
    /// Decode one Session_* or Tabs_* file to JSON on stdout.
    Decode { file: PathBuf },
    /// Write the "ownurls focus" Chrome extension (load unpacked once per profile) so 🎯 can focus open tabs.
    ChromeExtension { dir: PathBuf },
    /// Copy Chrome's files and their structured JSON into a timestamped folder outside any space.
    Snapshot {
        /// Root directory for snapshots.
        #[arg(long, default_value = "snapshots")]
        out: PathBuf,
        /// Only these profiles (directory like "Profile 10" or display name). Repeatable.
        #[arg(long = "profile")]
        profiles: Vec<String>,
    },
}

#[derive(Subcommand)]
enum SpaceCommand {
    /// Create an empty space folder.
    Create {
        dir: PathBuf,
        #[arg(long)]
        name: Option<String>,
    },
    /// Show counts of sources, moments and items.
    Stats { dir: Option<PathBuf> },
    /// Rebuild the index from data/ in a fresh cache/. The old cache/ is renamed to
    /// cache-<time>-todelete and kept, so nothing is lost if the rebuild fails.
    Reindex {
        dir: Option<PathBuf>,
        /// Delete the old cache after the rebuild succeeds (never before, never on failure).
        #[arg(long)]
        delete_old_cache: bool,
    },
    /// Share storage between byte-identical source files (hard links); content is not changed.
    /// Prints per source what it holds itself (base) and what was identical elsewhere (mirror).
    Gc {
        dir: Option<PathBuf>,
        /// Only record duplicates (shown in the app as base / mirror); change nothing on disk.
        #[arg(long)]
        mark: bool,
        /// Print the full report as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Check whether original Session Buddy files are fully held by the space (safe to delete).
    Verify {
        /// [SPACE] FILE...: the first argument is the space when it is one.
        #[arg(value_name = "SPACE|FILE", required = true)]
        args: Vec<PathBuf>,
    },
    /// Copy data/ with rsync to a backup (remembered in the user config, never in the repo).
    /// Without --mirror nothing is deleted on the backup side.
    Backup {
        dir: Option<PathBuf>,
        /// Destination: user@host:dir or a folder; data/ goes into it. Remembered for next time.
        #[arg(long)]
        to: Option<String>,
        /// ssh command for rsync, e.g. "ssh -p <port> -o BatchMode=yes". Remembered.
        #[arg(long)]
        rsh: Option<String>,
        /// rsync on the other side, e.g. /opt/bin/rsync on some NAS systems. Remembered.
        #[arg(long)]
        rsync_path: Option<String>,
        /// Make the backup identical to data/ (rsync --delete). Lists what it would delete first and
        /// needs --yes for that; refuses a data/ that looks incomplete.
        #[arg(long)]
        mirror: bool,
        /// Confirm the deletions --mirror listed.
        #[arg(long)]
        yes: bool,
        /// Show what would be copied; change nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Restore a Chrome import's original files (manifest.json + raw/, decompressed), byte-identical.
    Extract {
        /// [SPACE] SOURCE OUT: SOURCE is the import, e.g. 2026-11-30T12-24-45 or chrome/2026-11-30T12-24-45.
        #[arg(value_name = "ARG", num_args = 2..=3, required = true)]
        args: Vec<PathBuf>,
    },
}

fn user_data(cli: &Cli) -> Result<PathBuf> {
    cli.chrome_dir.clone().or_else(default_chrome_user_data).context("cannot determine Chrome user-data directory; pass --chrome-dir")
}

/// `[SPACE] REST...`: the first argument is the space when it is one (or when there are more
/// arguments than `rest` needs); otherwise the default space.
fn space_and_rest(args: &[PathBuf], rest: std::ops::RangeInclusive<usize>) -> Result<(PathBuf, &[PathBuf])> {
    let first_is_space = args.len() > *rest.end() || (args.len() > *rest.start() && default_space::is_space(&args[0]));
    if first_is_space {
        Ok((default_space::resolve(Some(&args[0]))?, &args[1..]))
    } else {
        Ok((default_space::resolve(None)?, args))
    }
}

fn open_space(dir: Option<&Path>) -> Result<space::Space> {
    space::Space::open_synced(&default_space::resolve(dir)?)
}

fn run(cli: Cli) -> Result<()> {
    let Some(command) = &cli.command else {
        let space = default_space::resolve(None)?;
        return server::serve(&space, &server::ServeOptions { port: 8765, tray: true, open_if_running: true });
    };
    match command {
        Command::Import { out: Some(out), profiles, space: None, what } if what.is_empty() || what == &["chrome"] => import_chrome(user_data(&cli)?, profiles, None, out)?,
        Command::Import { what, profiles, space, out: _ } => import(&cli, what, profiles, space.as_deref())?,
        Command::ImportSessionBuddy { space, files } => {
            let sp = open_space(space.as_deref())?;
            add_session_buddies(&sp, files)?;
            println!("{:?}", sp.stats()?);
        }
        Command::Space { action } => match action {
            SpaceCommand::Create { dir, name } => {
                space::Space::create(dir, name.as_deref())?;
                default_space::remember(dir);
                println!("created space {}", dir.display());
            }
            SpaceCommand::Stats { dir } => println!("{:?}", open_space(dir.as_deref())?.stats()?),
            SpaceCommand::Reindex { dir, delete_old_cache } => {
                let sp = space::Space::open(&default_space::resolve(dir.as_deref())?)?;
                activity::start(None, sp.root.display().to_string().replace('\\', "/"));
                let r = sp.reindex_with(*delete_old_cache, |p| {
                    eprintln!("ownurls: {}", p.line());
                    activity::status(&p.short());
                });
                activity::stop();
                println!("{:?}", r?);
            }
            SpaceCommand::Gc { dir, mark, json } => {
                let r = space::gc(&open_space(dir.as_deref())?, *mark)?;
                if *json {
                    println!("{}", serde_json::to_string_pretty(&r)?);
                } else {
                    print!("{}", space::gc_text(&r));
                }
            }
            SpaceCommand::Backup { dir, to, rsh, rsync_path, mirror, yes, dry_run } => {
                let space = default_space::resolve(dir.as_deref())?;
                let o = backup::Options { to: to.clone(), rsh: rsh.clone(), rsync_path: rsync_path.clone(), mirror: *mirror, yes: *yes, dry_run: *dry_run };
                println!("{}", backup::run(&space, &o)?);
            }
            SpaceCommand::Extract { args } => {
                let (dir, rest) = space_and_rest(args, 2..=2)?;
                let sp = space::Space::open(&dir)?;
                let (source, out) = (rest[0].to_string_lossy().replace('\\', "/"), &rest[1]);
                let name = source.trim_start_matches("chrome/");
                let n = sp.extract_chrome(&sp.chrome_root().join(name), out)?;
                println!("restored {n} raw files of chrome/{name} into {} (sizes and sha256 checked)", out.display());
            }
            SpaceCommand::Verify { args } => {
                let (dir, files) = space_and_rest(args, 1..=usize::MAX)?;
                if files.is_empty() {
                    anyhow::bail!("name the Session Buddy files to check: ownurls space verify [SPACE] FILE...");
                }
                let sp = space::Space::open_synced(&dir)?;
                let mut all_safe = true;
                for f in files {
                    let v = sp.verify_session_buddy(f)?;
                    let safe = v["safe_to_delete"] == true;
                    all_safe &= safe;
                    println!(
                        "{} {}  collections={} snapshots={} tabs={} identical_copy={} missing={}",
                        if safe { "SAFE TO DELETE" } else { "KEEP          " },
                        f.display(),
                        v["collections"],
                        v["snapshots"],
                        v["tabs"],
                        v["archived_copy"]["identical"],
                        v["content_missing"].as_array().map_or(0, |a| a.len())
                    );
                }
                if !all_safe {
                    std::process::exit(3);
                }
            }
        },
        Command::Serve { space, port, no_tray } => {
            let space = default_space::resolve(space.as_deref())?;
            server::serve(&space, &server::ServeOptions { port: *port, tray: !no_tray, open_if_running: false })?
        }
        Command::Advanced { action } => match action {
            AdvancedCommand::Profiles => list_profiles(&cli)?,
            AdvancedCommand::Decode { file } => decode_file(file)?,
            AdvancedCommand::ChromeExtension { dir } => write_extension(dir)?,
            AdvancedCommand::Snapshot { out, profiles } => import_chrome(user_data(&cli)?, profiles, None, out)?,
        },
        Command::ChromeExtension { dir } => write_extension(dir)?,
        Command::Profiles => list_profiles(&cli)?,
        Command::Decode { file } => decode_file(file)?,
    }
    Ok(())
}

/// `import [chrome|FILE|DIR]...`: everything is recognised first, so a wrong argument changes nothing.
fn import(cli: &Cli, what: &[String], profiles: &[String], space: Option<&Path>) -> Result<()> {
    let mut chrome: Vec<(PathBuf, Vec<String>)> = Vec::new();
    let mut session_buddy: Vec<PathBuf> = Vec::new();
    let mut scan = false;
    let chrome_word = ["chrome".to_string()];
    for w in if what.is_empty() { &chrome_word[..] } else { what } {
        if w == "chrome" {
            chrome.push((user_data(cli)?, profiles.to_vec()));
            continue;
        }
        if w == "session-buddy" {
            scan = true;
            continue;
        }
        match detect::what(Path::new(w))? {
            detect::Found::SessionBuddy(f) => {
                f.parent().map(remember_session_buddy_dir);
                session_buddy.push(f)
            }
            detect::Found::SessionBuddyFolder(files) => {
                eprintln!("ownurls: {w}: {} Session Buddy backups", files.len());
                remember_session_buddy_dir(Path::new(w));
                session_buddy.extend(files);
            }
            detect::Found::ChromeUserData(d) => chrome.push((d, profiles.to_vec())),
            detect::Found::ChromeProfile(d, p) => chrome.push((d, vec![p])),
        }
    }
    let sp = open_space(space)?;
    if scan {
        let (new, found, dirs) = scan_session_buddy(&sp)?;
        eprintln!("ownurls: {}", scan_summary(new.len(), found, &dirs));
        session_buddy.extend(new);
    }
    for (user_data, profiles) in chrome {
        import_chrome(user_data, &profiles, Some(&sp), Path::new("snapshots"))?;
    }
    if !session_buddy.is_empty() {
        // Held backups are recognised by hash in place, without copying them into the space first.
        let new = sp.new_session_buddies(&session_buddy)?;
        if new.len() < session_buddy.len() {
            println!("skipped {} Session Buddy backups the space already holds", session_buddy.len() - new.len());
        }
        if !new.is_empty() {
            add_session_buddies(&sp, &new)?;
        }
    }
    println!("{:?}", sp.stats()?);
    Ok(())
}

fn add_session_buddies(sp: &space::Space, files: &[PathBuf]) -> Result<()> {
    sp.add_session_buddies(files, |_, id, added, stats| println!("{} {id} {stats}", if added { "added  " } else { "skipped (identical copy already in space)" }))
}

/// Import Chrome into the space, or without one into a snapshot folder under `out`.
fn import_chrome(user_data: PathBuf, profiles: &[String], sp: Option<&space::Space>, out: &Path) -> Result<()> {
    let opts = importer::ImportOptions {
        user_data,
        out_root: sp.map(|s| s.chrome_root()).unwrap_or(out.to_path_buf()),
        only_profiles: profiles.to_vec(),
        keep_page_state: true,
        decoded_root: sp.map(|s| s.decoded_root()),
    };
    let snap = importer::run(&opts)?;
    let manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(snap.join("manifest.json"))?)?;
    for p in manifest["profiles"].as_array().into_iter().flatten() {
        let s = &p["summary"];
        println!(
            "{:<12} {:<22} open_tabs={} sessions={} closed_files={} bookmarks={} saved_groups={} history_urls={} warnings={} errors={}",
            p["profile"]["dir"].as_str().unwrap_or(""),
            p["profile"]["name"].as_str().unwrap_or(""),
            s["open_tabs"],
            s["sessions"].as_array().map_or(0, |a| a.len()),
            s["recently_closed"].as_array().map_or(0, |a| a.len()),
            s["bookmarks"]["urls"],
            s["saved_tab_groups"]["groups"],
            s["history"]["urls"],
            p["warnings"].as_array().map_or(0, |a| a.len()),
            p["errors"].as_array().map_or(0, |a| a.len()),
        );
    }
    println!("snapshot: {}", snap.display());
    if let Some(sp) = sp {
        println!("indexed: {}", sp.add_chrome(&snap)?);
    }
    Ok(())
}

fn list_profiles(cli: &Cli) -> Result<()> {
    let ud = user_data(cli)?;
    let ls = std::fs::read(ud.join("Local State")).ok().and_then(|b| serde_json::from_slice(&b).ok());
    for p in profiles::discover(&ud, ls.as_ref()) {
        println!(
            "{:<14} {:<24} {:<36} on_disk={} in_local_state={}",
            p.dir,
            p.name.unwrap_or_default(),
            p.user_name.unwrap_or_default(),
            p.exists_on_disk,
            p.listed_in_local_state
        );
    }
    Ok(())
}

fn decode_file(file: &Path) -> Result<()> {
    let bytes = std::fs::read(file).with_context(|| format!("read {}", file.display()))?;
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let label = file.to_string_lossy();
    let json = if name.starts_with("Tabs_") || name.contains("Tabs") {
        serde_json::to_string_pretty(&tab_restore::decode(&label, &bytes, true)?)?
    } else {
        serde_json::to_string_pretty(&session::decode(&label, &bytes, true)?)?
    };
    println!("{json}");
    Ok(())
}

fn write_extension(dir: &Path) -> Result<()> {
    extension::write(dir)?;
    println!("wrote {}; load it in chrome://extensions (Developer mode -> Load unpacked) in each profile", dir.display());
    Ok(())
}

/// Folders scanned for Session Buddy backups: the user's Downloads (where Windows says it is; it can
/// be moved to another drive), plus the folders remembered in
/// the user config (`session_buddy_dirs`; `import <file|dir>` adds the folder of each backup).
fn session_buddy_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    #[cfg(windows)]
    dirs.extend(tray::downloads_dir());
    if let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) {
        dirs.push(PathBuf::from(home).join("Downloads"));
    }
    for d in default_space::config()["session_buddy_dirs"].as_array().into_iter().flatten().filter_map(|v| v.as_str()) {
        dirs.push(PathBuf::from(d));
    }
    let mut seen = std::collections::HashSet::new();
    dirs.retain(|d| d.is_dir() && seen.insert(std::path::absolute(d).unwrap_or(d.clone()).to_string_lossy().replace('\\', "/").to_lowercase()));
    dirs
}

/// Remember a folder that held Session Buddy backups, for later scans (best effort, user config).
fn remember_session_buddy_dir(dir: &Path) {
    let Ok(abs) = std::path::absolute(dir) else { return };
    let abs = abs.to_string_lossy().replace('\\', "/");
    if default_space::config()["session_buddy_dirs"].as_array().is_some_and(|a| a.iter().any(|x| x.as_str() == Some(abs.as_str()))) {
        return;
    }
    default_space::update_config(|v| {
        let mut a = v["session_buddy_dirs"].as_array().cloned().unwrap_or_default();
        a.push(abs.into());
        v["session_buddy_dirs"] = a.into();
    });
}

/// `import session-buddy` and the page's Scan button: the backups in the scanned folders (top level)
/// that the space doesn't hold yet. Returns (new files, backups found, folders scanned).
fn scan_session_buddy(sp: &space::Space) -> Result<(Vec<PathBuf>, usize, Vec<PathBuf>)> {
    let dirs = session_buddy_dirs();
    let mut found = Vec::new();
    for d in &dirs {
        if let Ok(detect::Found::SessionBuddyFolder(files)) = detect::what(d) {
            found.extend(files);
        }
    }
    let new = sp.new_session_buddies(&found)?;
    Ok((new, found.len(), dirs))
}

fn scan_summary(new: usize, found: usize, dirs: &[PathBuf]) -> String {
    let dirs = dirs.iter().map(|d| d.display().to_string().replace(char::from(92), "/")).collect::<Vec<_>>().join(", ");
    format!("{found} Session Buddy backups in {}; {new} new", if dirs.is_empty() { "no folder (none exists)".to_string() } else { dirs })
}

/// What a path given to `import` is, recognised by content (not by name).
mod detect {
    use anyhow::{bail, Result};
    use std::io::Read;
    use std::path::{Path, PathBuf};

    pub enum Found {
        SessionBuddy(PathBuf),
        SessionBuddyFolder(Vec<PathBuf>),
        ChromeUserData(PathBuf),
        /// The user-data folder and the profile's directory name.
        ChromeProfile(PathBuf, String),
    }

    const KNOWN: &str = "ownurls reads: `chrome`; a Session Buddy backup (JSON, \"format\": \"nxs.json...\"); a Chrome user-data folder (has `Local State`); a Chrome profile folder (has `Preferences`, inside a user-data folder); a folder holding Session Buddy backups";

    /// A Session Buddy backup: a JSON object whose `format` is nxs.json..., or (older backups without
    /// `format`) one that starts with its `collections`. Only the first 4 KB are read.
    pub fn is_session_buddy(f: &Path) -> bool {
        let mut head = Vec::with_capacity(4096);
        if std::fs::File::open(f).and_then(|r| r.take(4096).read_to_end(&mut head)).is_err() {
            return false;
        }
        let t = String::from_utf8_lossy(&head);
        let t = t.trim_start_matches('\u{feff}').trim_start();
        if !t.starts_with('{') {
            return false;
        }
        let value_after = |key: &str| t.find(key).map(|i| t[i + key.len()..].trim_start().trim_start_matches(':').trim_start().to_string());
        match value_after("\"format\"") {
            Some(v) => v.starts_with("\"nxs.json"),
            None => value_after("\"collections\"").is_some_and(|v| v.starts_with('[')),
        }
    }

    pub fn what(p: &Path) -> Result<Found> {
        if p.is_file() {
            if is_session_buddy(p) {
                return Ok(Found::SessionBuddy(p.to_path_buf()));
            }
            bail!("{}: not a file type ownurls knows ({KNOWN})", p.display());
        }
        if !p.is_dir() {
            bail!("{}: no such file or folder", p.display());
        }
        if p.join("Local State").is_file() {
            return Ok(Found::ChromeUserData(p.to_path_buf()));
        }
        if p.join("Preferences").is_file() {
            if let (Some(ud), Some(name)) = (p.parent().filter(|u| u.join("Local State").is_file()), p.file_name()) {
                return Ok(Found::ChromeProfile(ud.to_path_buf(), name.to_string_lossy().into_owned()));
            }
        }
        let mut files: Vec<PathBuf> = std::fs::read_dir(p)?
            .flatten()
            .map(|e| e.path())
            .filter(|f| f.is_file() && f.extension().is_some_and(|x| x.eq_ignore_ascii_case("json")) && is_session_buddy(f))
            .collect();
        files.sort();
        if files.is_empty() {
            bail!("{}: nothing in this folder that ownurls knows ({KNOWN})", p.display());
        }
        Ok(Found::SessionBuddyFolder(files))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn import_recognises_what_it_is_given_by_content() {
            let dir = crate::testdir::tempdir().unwrap();
            let d = dir.path();
            let sb = d.join("backups").join("any-name.json");
            std::fs::create_dir_all(sb.parent().unwrap()).unwrap();
            std::fs::write(&sb, r#"{"format":"nxs.json.v2","collections":[]}"#).unwrap();
            std::fs::write(d.join("backups/old.json"), "\u{feff} { \"collections\" : [ ] }").unwrap();
            std::fs::write(d.join("backups/other.json"), r#"{"format":"something-else"}"#).unwrap();
            std::fs::write(d.join("backups/notes.txt"), "{\"format\":\"nxs.json.v2\"}").unwrap();
            assert!(matches!(what(&sb).unwrap(), Found::SessionBuddy(_)));
            assert!(what(&d.join("backups/other.json")).is_err(), "unknown JSON");
            match what(&d.join("backups")).unwrap() {
                Found::SessionBuddyFolder(f) => assert_eq!(f.len(), 2, "the two backups, not other.json or the .txt: {f:?}"),
                _ => panic!("a folder of backups"),
            }
            let ud = d.join("User Data");
            std::fs::create_dir_all(ud.join("Profile 3")).unwrap();
            std::fs::write(ud.join("Local State"), "{}").unwrap();
            std::fs::write(ud.join("Profile 3/Preferences"), "{}").unwrap();
            assert!(matches!(what(&ud).unwrap(), Found::ChromeUserData(_)));
            match what(&ud.join("Profile 3")).unwrap() {
                Found::ChromeProfile(u, p) => assert_eq!((u, p.as_str()), (ud.clone(), "Profile 3")),
                _ => panic!("a profile folder"),
            }
            let empty = d.join("empty");
            std::fs::create_dir_all(&empty).unwrap();
            let e = what(&empty).err().unwrap().to_string();
            assert!(e.contains("Session Buddy") && e.contains("Local State"), "the error lists what ownurls reads: {e}");
            assert!(what(&d.join("missing")).is_err());
        }
    }
}

#[cfg(test)]
mod cli_tests {
    use super::*;

    #[test]
    fn old_and_new_spellings_parse() {
        let p = |a: &[&str]| Cli::try_parse_from(std::iter::once("ownurls").chain(a.iter().copied())).map(|c| c.command.is_some());
        for ok in [
            &["import"][..],
            &["import", "chrome", "--profile", "Default"],
            &["import", "a.json", "b"],
            &["import", "--space", "s"],
            &["import-session-buddy", "--space", "s", "a.json"],
            &["space", "stats"],
            &["space", "stats", "s"],
            &["space", "reindex"],
            &["space", "verify", "a.json"],
            &["space", "extract", "chrome/x", "out"],
            &["space", "extract", "s", "chrome/x", "out"],
            &["advanced", "profiles"],
            &["advanced", "snapshot", "--out", "x"],
            &["profiles"],
            &["decode", "f"],
        ] {
            assert!(p(ok).unwrap_or(false), "{ok:?}");
        }
        assert!(p(&["space", "extract", "only-one"]).is_err());
        let help = Cli::command().render_help().to_string();
        let listed = |c: &str| help.lines().any(|l| l.trim_start().starts_with(&format!("{c} ")));
        assert!(listed("advanced") && listed("import"), "{help}");
        for hidden in ["import-session-buddy", "chrome-extension", "profiles", "decode"] {
            assert!(!listed(hidden), "{hidden} is listed: {help}");
        }
    }
}

/// Git Bash / MSYS spell `E:\x` as `/e/x`; Windows can't open that, and the shell doesn't always
/// convert it (for example when ownurls is started through rbang). Accept it on Windows, also in
/// `--opt=/e/x`. Elsewhere arguments are left alone: there `/e/x` is a real absolute path and
/// `e:/x` or `e:\x` are plain relative paths.
fn msys_path(arg: String) -> String {
    msys_path_on(arg, cfg!(windows))
}

fn msys_path_on(arg: String, windows: bool) -> String {
    if !windows {
        return arg;
    }
    let convert = |p: &str| -> Option<String> {
        let b = p.as_bytes();
        (b.len() >= 2 && b[0] == b'/' && b[1].is_ascii_alphabetic() && (b.len() == 2 || b[2] == b'/'))
            .then(|| format!("{}:/{}", (b[1] as char).to_ascii_uppercase(), p.get(3..).unwrap_or("")))
    };
    if let Some(c) = convert(&arg) {
        return c;
    }
    if let Some((opt, val)) = arg.split_once('=') {
        if opt.starts_with("--") {
            if let Some(c) = convert(val) {
                return format!("{opt}={c}");
            }
        }
    }
    arg
}

#[cfg(test)]
mod msys_tests {
    #[test]
    fn elsewhere_paths_are_left_as_given() {
        let m = |s: &str| super::msys_path_on(s.to_string(), false);
        assert_eq!(m("/e/home/x"), "/e/home/x", "a real absolute path on Linux");
        assert_eq!(m("e:/x"), "e:/x");
        assert_eq!(m("e:\\x"), "e:\\x");
        assert!(std::path::Path::new("e:/x").is_relative() || cfg!(windows));
    }

    #[test]
    fn converts_git_bash_paths_only() {
        let m = |s: &str| super::msys_path_on(s.to_string(), true);
        assert_eq!(m("/e/home/me/ownurls-space"), "E:/home/me/ownurls-space");
        assert_eq!(m("/d"), "D:/");
        assert_eq!(m("--space=/e/x"), "--space=E:/x");
        assert_eq!(m("/etc/x"), "/etc/x", "not a drive letter");
        assert_eq!(m("serve"), "serve");
        assert_eq!(m("E:/x"), "E:/x");
    }
}

fn main() {
    let matches = Cli::command().version(full_version()).get_matches_from(std::env::args().map(msys_path));
    let cli = Cli::from_arg_matches(&matches).unwrap_or_else(|e| e.exit());
    // No console to read errors in: started as ownurlsw.exe (scoopix's GUI-subsystem twin, used by the
    // Start menu and autostart), or double-clicked in Explorer, where Windows opened a console just
    // for us; that one is released, the tray is the UI. Errors then go to a message box.
    #[cfg(windows)]
    let no_console = !tray::has_console() || (cli.command.is_none() && tray::release_own_console());
    // A panic or an error here ends the process: take the tray icon away first, or it stays
    // as a ghost until the mouse passes over it.
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(cli)));
    match r {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            activity::stop();
            #[cfg(windows)]
            if no_console {
                tray::message_box(&format!("{e:#}"));
            }
            eprintln!("ownurls: {e:#}");
            std::process::exit(1);
        }
        Err(panic) => {
            activity::stop();
            std::panic::resume_unwind(panic);
        }
    }
}

/// Which space to use when none is named: OWNURLS_SPACE, the current directory if it is a space,
/// or the last space used explicitly (remembered in <config>/ownurls/config.json).
mod default_space {
    use anyhow::{bail, Result};
    use std::path::{Path, PathBuf};

    fn config_file() -> Option<PathBuf> {
        let dir = if cfg!(windows) {
            std::env::var_os("APPDATA").map(PathBuf::from)
        } else {
            std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        }?;
        Some(dir.join("ownurls").join("config.json"))
    }

    pub fn is_space(p: &Path) -> bool {
        p.join("data").join("space.json").is_file() || p.join("space.json").is_file()
    }

    /// The user config (`{}` when missing or unreadable).
    pub fn config() -> serde_json::Value {
        config_file().and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_else(|| serde_json::json!({}))
    }

    /// Change the user config and write it back (best effort, like `remember`).
    pub fn update_config(change: impl FnOnce(&mut serde_json::Value)) {
        let Some(file) = config_file() else { return };
        let mut v = config();
        change(&mut v);
        let _ = file.parent().map(std::fs::create_dir_all);
        let _ = serde_json::to_vec_pretty(&v).map(|b| std::fs::write(&file, b));
    }

    pub fn remembered() -> Option<PathBuf> {
        config()["space"].as_str().map(PathBuf::from)
    }

    pub fn resolve(explicit: Option<&Path>) -> Result<PathBuf> {
        if let Some(p) = explicit {
            remember(p);
            return Ok(p.to_path_buf());
        }
        if let Some(p) = std::env::var_os("OWNURLS_SPACE").filter(|v| !v.is_empty()) {
            return Ok(PathBuf::from(super::msys_path(p.to_string_lossy().into_owned())));
        }
        let cwd = std::env::current_dir()?;
        if is_space(&cwd) {
            return Ok(cwd);
        }
        match remembered() {
            Some(p) if is_space(&p) => Ok(p),
            last => bail!(
                "no space given{}; pass --space <dir>, set OWNURLS_SPACE, or run in a space folder (create one with `ownurls space create <dir>`)",
                last.map(|p| format!(" (the last one used, {}, is not a space any more)", p.display())).unwrap_or_default()
            ),
        }
    }

    /// Best effort: the config only saves typing, so a failure to write it is not an error.
    pub fn remember(space: &Path) {
        let Ok(abs) = std::path::absolute(space) else { return };
        let abs = abs.to_string_lossy().replace('\\', "/");
        if config()["space"].as_str() == Some(abs.as_str()) {
            return;
        }
        update_config(|v| v["space"] = abs.into());
    }
}

/// `space backup`: copy a space's data/ with rsync to a destination remembered in the user config
/// (never in the repo), and remember when the last backup succeeded (serve reminds after 7 days).
pub mod backup {
    use anyhow::{bail, Context, Result};
    use serde_json::json;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    /// Days after which serve reminds about a backup.
    pub const REMIND_AFTER_DAYS: i64 = 7;

    #[derive(Debug, Clone, Default)]
    pub struct Target {
        /// rsync destination: `user@host:dir` or a local folder; data/ goes into it.
        pub to: String,
        /// ssh command for rsync (RSYNC_RSH), e.g. `ssh -p <port> -o BatchMode=yes`.
        pub rsh: Option<String>,
        /// rsync on the other side, e.g. /opt/bin/rsync on some NAS systems.
        pub rsync_path: Option<String>,
        pub last_ok: Option<String>,
    }

    fn key(space: &Path) -> String {
        std::path::absolute(space).unwrap_or(space.to_path_buf()).to_string_lossy().replace('\\', "/")
    }

    /// The remembered target of a space.
    pub fn target(space: &Path) -> Option<Target> {
        let v = crate::default_space::config();
        let b = &v["backups"][key(space)];
        let s = |k: &str| b[k].as_str().filter(|x| !x.is_empty()).map(str::to_string);
        Some(Target { to: s("to")?, rsh: s("rsh"), rsync_path: s("rsync_path"), last_ok: s("last_ok") })
    }

    fn save(space: &Path, t: &Target) {
        crate::default_space::update_config(|v| {
            if !v["backups"].is_object() {
                v["backups"] = json!({});
            }
            v["backups"][key(space)] = json!({"to": t.to, "rsh": t.rsh, "rsync_path": t.rsync_path, "last_ok": t.last_ok});
        });
    }

    /// "3 days ago (to host:dir)" / None when never backed up; plus whether to remind.
    pub fn age(space: &Path) -> (String, bool) {
        let Some(t) = target(space) else { return ("no backup yet: run `ownurls space backup --to <dest>`".into(), true) };
        let Some(last) = t.last_ok.as_deref().and_then(|l| chrono::DateTime::parse_from_rfc3339(l).ok()) else {
            return (format!("no successful backup yet to {}", t.to), true);
        };
        let days = (chrono::Utc::now() - last.with_timezone(&chrono::Utc)).num_days();
        let ago = match days {
            0 => "today".to_string(),
            1 => "yesterday".to_string(),
            d => format!("{d} days ago"),
        };
        let at = last.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M");
        let (files, bytes) = pending(space, last.into());
        let todo = if files == 0 { "everything backed up".to_string() } else { format!("not backed up: {files} files, {:.1} MB", bytes as f64 / 1e6) };
        (format!("last backup {at} ({ago}), {todo}; to {}", t.to), days >= REMIND_AFTER_DAYS || (files > 0 && days >= 1))
    }

    /// Files in data/ added or changed after `since` (the last successful backup): what the next
    /// backup copies. From file times only (no reading, no network): about a thousand stats.
    pub fn pending(space: &Path, since: std::time::SystemTime) -> (usize, u64) {
        let (mut files, mut bytes) = (0, 0);
        let mut stack = vec![space.join("data")];
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                let Ok(m) = e.metadata() else { continue };
                if m.is_dir() {
                    stack.push(e.path());
                } else if m.modified().is_ok_and(|t| t > since) {
                    files += 1;
                    bytes += m.len();
                }
            }
        }
        (files, bytes)
    }

    /// `E:/x` or `E:\x` -> `/e/x` for the MSYS rsync on Windows; other paths unchanged.
    pub fn msys(p: &str) -> String {
        let b = p.as_bytes();
        if cfg!(windows) && b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'/' || b[2] == b'\\') {
            format!("/{}/{}", (b[0] as char).to_ascii_lowercase(), p[3..].replace('\\', "/"))
        } else {
            p.to_string()
        }
    }

    /// The rsync to run: on Windows the MSYS2 one (scoopix's rsync.cmd sets up its own ssh), never a
    /// Windows OpenSSH pairing.
    fn rsync_program() -> PathBuf {
        if cfg!(windows) {
            for dir in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) {
                for name in ["rsync.cmd", "rsync.exe"] {
                    if dir.join(name).is_file() {
                        return dir.join(name);
                    }
                }
            }
        }
        PathBuf::from("rsync")
    }

    /// data/ is complete enough to be the master of a mirror: space.json, and every Chrome import
    /// has its manifest and raw/. A mirror deletes on the backup side, so refuse a damaged source.
    fn check_mirror_source(data: &Path) -> Result<()> {
        if !data.join("space.json").is_file() {
            bail!("{} has no space.json; refusing to mirror it", data.display());
        }
        let mut imports = 0;
        for e in std::fs::read_dir(data.join("sources/chrome")).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() && !e.file_name().to_string_lossy().starts_with('.') {
                if !p.join("manifest.json").is_file() || !p.join("raw").is_dir() {
                    bail!("{} has no manifest.json or raw/; refusing to mirror (it would delete the good copy on the backup side)", p.display());
                }
                imports += 1;
            }
        }
        let sb = std::fs::read_dir(data.join("sources/session-buddy")).into_iter().flatten().count();
        if imports + sb == 0 {
            bail!("{} holds no sources; refusing to mirror it", data.display());
        }
        Ok(())
    }

    fn rsync(t: &Target, data: &Path, mirror: bool, dry_run: bool) -> Result<(bool, Vec<String>)> {
        let mut cmd = Command::new(rsync_program());
        cmd.args(["--itemize-changes", "--recursive", "--links", "--times", "--no-perms", "--modify-window=1", "--partial", "--stats"]);
        if mirror {
            cmd.arg("--delete");
        }
        if dry_run {
            cmd.arg("--dry-run");
        }
        if let Some(p) = &t.rsync_path {
            cmd.arg(format!("--rsync-path={p}"));
        }
        if let Some(r) = &t.rsh {
            cmd.env("RSYNC_RSH", r);
        }
        cmd.arg(msys(&data.to_string_lossy().replace('\\', "/"))).arg(msys(&t.to));
        let out = cmd.output().with_context(|| format!("run {} (install rsync, e.g. `scoopix install main/rsync`)", rsync_program().display()))?;
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let err = String::from_utf8_lossy(&out.stderr).into_owned();
        if !dry_run {
            print!("{text}");
        }
        eprint!("{}", err.lines().filter(|l| !l.starts_with("** ")).map(|l| format!("{l}\n")).collect::<String>());
        Ok((out.status.success(), text.lines().map(str::to_string).collect()))
    }

    pub struct Options {
        pub to: Option<String>,
        pub rsh: Option<String>,
        pub rsync_path: Option<String>,
        pub mirror: bool,
        pub yes: bool,
        pub dry_run: bool,
    }

    /// Back up `<space>/data` into the target (data/ lands in it). Returns a one-line summary.
    pub fn run(space: &Path, o: &Options) -> Result<String> {
        let data = space.join("data");
        if !data.join("space.json").is_file() {
            bail!("{} is not a space (no data/space.json)", space.display());
        }
        let mut t = target(space).unwrap_or_default();
        if let Some(to) = &o.to {
            t.to = to.clone();
        }
        if o.rsh.is_some() {
            t.rsh = o.rsh.clone();
        }
        if o.rsync_path.is_some() {
            t.rsync_path = o.rsync_path.clone();
        }
        if t.to.is_empty() {
            bail!("no backup destination for {}: pass --to <user@host:dir | dir> once (remembered in the user config)", space.display());
        }
        // Remembered at once (last_ok unchanged), so a run stopped by --mirror's list keeps it.
        save(space, &t);
        if o.mirror {
            check_mirror_source(&data)?;
            let (ok, lines) = rsync(&t, &data, true, true)?;
            if !ok {
                bail!("rsync dry run failed; nothing changed");
            }
            let deleting: Vec<&String> = lines.iter().filter(|l| l.starts_with("*deleting")).collect();
            if !deleting.is_empty() && !o.yes {
                for l in deleting.iter().take(30) {
                    println!("{l}");
                }
                if deleting.len() > 30 {
                    println!("... {} deletions in all", deleting.len());
                }
                bail!("--mirror would delete {} paths on {} that are not in {} (listed above); run again with --yes to do it", deleting.len(), t.to, data.display());
            }
        }
        let (ok, lines) = rsync(&t, &data, o.mirror, o.dry_run)?;
        if !ok {
            bail!("rsync failed; the last successful backup is still {}", t.last_ok.as_deref().unwrap_or("none"));
        }
        let changed = lines.iter().filter(|l| l.starts_with('<') || l.starts_with('>') || l.starts_with("cd") || l.starts_with("*deleting")).count();
        if o.dry_run {
            for l in &lines {
                println!("{l}");
            }
            save(space, &Target { last_ok: t.last_ok.clone(), ..t.clone() });
            return Ok(format!("dry run: {changed} changes would go to {} (nothing copied)", t.to));
        }
        t.last_ok = Some(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
        save(space, &t);
        Ok(format!("backed up {} to {}: {changed} changes{}", data.display(), t.to, if o.mirror { " (mirror)" } else { "" }))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn windows_paths_become_msys_paths_for_rsync() {
            if cfg!(windows) {
                assert_eq!(msys("E:/home/x/data"), "/e/home/x/data");
                assert_eq!(msys(r"E:\home\x"), "/e/home/x");
            }
            assert_eq!(msys("user@host:/volume1/x"), "user@host:/volume1/x");
            assert_eq!(msys("/e/already"), "/e/already");
        }

        #[test]
        fn a_mirror_needs_a_complete_source() {
            let dir = crate::testdir::tempdir().unwrap();
            let data = dir.path().join("data");
            assert!(check_mirror_source(&data).is_err());
            std::fs::create_dir_all(data.join("sources/chrome/2026-11-30T10-00-00/raw")).unwrap();
            std::fs::write(data.join("space.json"), "{}").unwrap();
            assert!(check_mirror_source(&data).is_err(), "an import without manifest.json");
            std::fs::write(data.join("sources/chrome/2026-11-30T10-00-00/manifest.json"), "{}").unwrap();
            assert!(check_mirror_source(&data).is_ok());
        }
    }
}

use std::path::{Path, PathBuf};

/// Default Chrome user-data directory for the current OS.
pub fn default_chrome_user_data() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Google/Chrome/User Data"))
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support/Google/Chrome"))
    } else {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config/google-chrome"))
    }
}

pub mod time {
//! Chrome timestamps: microseconds since 1601-01-01 UTC ("WebKit"/Windows epoch).

use chrono::{DateTime, Utc};

/// Microseconds between 1601-01-01 and 1970-01-01.
pub const WEBKIT_UNIX_DELTA_MICROS: i64 = 11_644_473_600_000_000;

/// Convert a Chrome internal time value to RFC3339 (UTC). Zero/negative/out-of-range -> None.
pub fn webkit_micros_to_iso(value: i64) -> Option<String> {
    if value <= 0 {
        return None;
    }
    let unix_micros = value.checked_sub(WEBKIT_UNIX_DELTA_MICROS)?;
    DateTime::<Utc>::from_timestamp_micros(unix_micros)
        .map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Micros, true))
}

/// Same as [`webkit_micros_to_iso`] but for the decimal-string form used in `Bookmarks`.
pub fn webkit_str_to_iso(value: &str) -> Option<String> {
    value.parse::<i64>().ok().and_then(webkit_micros_to_iso)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_known_value() {
        // 13408803687298281 was observed in a real session file.
        assert_eq!(
            webkit_micros_to_iso(13_408_803_687_298_281).unwrap(),
            "2025-11-28T11:41:27.298281Z"
        );
    }

    #[test]
    fn unix_epoch_and_zero() {
        assert_eq!(
            webkit_micros_to_iso(WEBKIT_UNIX_DELTA_MICROS).unwrap(),
            "1970-01-01T00:00:00.000000Z"
        );
        assert_eq!(webkit_micros_to_iso(0), None);
        assert_eq!(webkit_str_to_iso("0"), None);
        assert_eq!(webkit_str_to_iso("x"), None);
    }
}
}

pub mod pickle {
//! Reader for Chromium `base::Pickle` payloads (little endian, 4-byte aligned).

use anyhow::{Result, bail};

pub struct PickleReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> PickleReader<'a> {
    /// `bytes` is a full pickle: a u32 payload-size header followed by the payload.
    pub fn new(bytes: &'a [u8]) -> Result<Self> {
        if bytes.len() < 4 {
            bail!("pickle shorter than header");
        }
        let declared = u32::from_le_bytes(bytes[0..4].try_into().unwrap()) as usize;
        let available = bytes.len() - 4;
        let end = 4 + declared.min(available);
        Ok(Self { data: &bytes[4..end], pos: 0 })
    }

    pub fn remaining(&self) -> usize {
        self.data.len() - self.pos
    }

    pub fn rest(&self) -> &'a [u8] {
        &self.data[self.pos..]
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if self.remaining() < n {
            bail!("pickle underflow: need {n}, have {}", self.remaining());
        }
        let slice = &self.data[self.pos..self.pos + n];
        // Every pickle item is padded to a 4-byte boundary.
        self.pos = (self.pos + n + 3) & !3;
        self.pos = self.pos.min(self.data.len());
        Ok(slice)
    }

    pub fn read_i32(&mut self) -> Result<i32> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    pub fn read_u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    pub fn read_i64(&mut self) -> Result<i64> {
        Ok(i64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }

    pub fn read_u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }

    pub fn read_bool(&mut self) -> Result<bool> {
        Ok(self.read_i32()? != 0)
    }

    pub fn read_bytes(&mut self) -> Result<&'a [u8]> {
        let len = self.read_i32()?;
        if len < 0 {
            bail!("negative byte length {len}");
        }
        self.take(len as usize)
    }

    /// UTF-8 string (Chrome `std::string`); invalid UTF-8 is replaced, callers that must keep bytes use `read_bytes`.
    pub fn read_string(&mut self) -> Result<String> {
        Ok(String::from_utf8_lossy(self.read_bytes()?).into_owned())
    }

    /// UTF-16 string (`std::u16string`): length counts UTF-16 code units.
    pub fn read_string16(&mut self) -> Result<String> {
        let len = self.read_i32()?;
        if len < 0 {
            bail!("negative string16 length {len}");
        }
        let raw = self.take(len as usize * 2)?;
        let units: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        Ok(String::from_utf16_lossy(&units))
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Minimal pickle writer for tests.
    #[derive(Default)]
    pub struct PickleWriter(pub Vec<u8>);

    impl PickleWriter {
        fn pad(&mut self) {
            while self.0.len() % 4 != 0 {
                self.0.push(0);
            }
        }
        pub fn i32(mut self, v: i32) -> Self {
            self.0.extend(v.to_le_bytes());
            self
        }
        pub fn u32(mut self, v: u32) -> Self {
            self.0.extend(v.to_le_bytes());
            self
        }
        pub fn i64(mut self, v: i64) -> Self {
            self.0.extend(v.to_le_bytes());
            self
        }
        pub fn u64(mut self, v: u64) -> Self {
            self.0.extend(v.to_le_bytes());
            self
        }
        pub fn str(mut self, s: &str) -> Self {
            self.0.extend((s.len() as i32).to_le_bytes());
            self.0.extend(s.as_bytes());
            self.pad();
            self
        }
        pub fn str16(mut self, s: &str) -> Self {
            let units: Vec<u16> = s.encode_utf16().collect();
            self.0.extend((units.len() as i32).to_le_bytes());
            for u in units {
                self.0.extend(u.to_le_bytes());
            }
            self.pad();
            self
        }
        pub fn finish(self) -> Vec<u8> {
            let mut out = (self.0.len() as u32).to_le_bytes().to_vec();
            out.extend(self.0);
            out
        }
    }

    #[test]
    fn reads_mixed_values_with_padding() {
        let bytes = PickleWriter::default()
            .i32(7)
            .str("abc")
            .str16("héllo")
            .i64(-5)
            .u64(u64::MAX)
            .finish();
        let mut r = PickleReader::new(&bytes).unwrap();
        assert_eq!(r.read_i32().unwrap(), 7);
        assert_eq!(r.read_string().unwrap(), "abc");
        assert_eq!(r.read_string16().unwrap(), "héllo");
        assert_eq!(r.read_i64().unwrap(), -5);
        assert_eq!(r.read_u64().unwrap(), u64::MAX);
        assert_eq!(r.remaining(), 0);
        assert!(r.read_i32().is_err());
    }
}
}

pub mod snss {
//! SNSS container used by Chrome `Sessions/Session_*` and `Sessions/Tabs_*` files.
//!
//! Layout: "SNSS" magic, i32 version, then records `u16 size | u8 command id | payload[size-1]`.

use anyhow::{Result, bail};
use base64::Engine;
use serde::Serialize;

pub const MAGIC: &[u8; 4] = b"SNSS";
/// Version 3 terminates the initial snapshot with this command id.
pub const INITIAL_STATE_MARKER: u8 = 255;

#[derive(Debug, Clone)]
pub struct Record {
    pub index: usize,
    pub offset: usize,
    pub id: u8,
    pub payload: Vec<u8>,
}

#[derive(Debug)]
pub struct SnssFile {
    pub version: i32,
    pub records: Vec<Record>,
    /// Bytes at the end that did not form a complete record (e.g. file being written).
    pub trailing_bytes: usize,
}

pub fn parse(bytes: &[u8]) -> Result<SnssFile> {
    if bytes.len() < 8 || &bytes[0..4] != MAGIC {
        bail!("not an SNSS file");
    }
    let version = i32::from_le_bytes(bytes[4..8].try_into().unwrap());
    if version == 2 || version == 4 {
        bail!("encrypted SNSS (version {version}) is not supported; raw copy is preserved");
    }
    let mut records = Vec::new();
    let mut pos = 8;
    while pos + 2 <= bytes.len() {
        let size = u16::from_le_bytes([bytes[pos], bytes[pos + 1]]) as usize;
        if size == 0 || pos + 2 + size > bytes.len() {
            break;
        }
        let id = bytes[pos + 2];
        let payload = bytes[pos + 3..pos + 2 + size].to_vec();
        records.push(Record { index: records.len(), offset: pos, id, payload });
        pos += 2 + size;
    }
    Ok(SnssFile { version, records, trailing_bytes: bytes.len() - pos })
}

/// A command kept verbatim because it is unknown or failed to decode.
#[derive(Debug, Clone, Serialize, Default)]
pub struct RawCommand {
    pub index: usize,
    pub offset: usize,
    pub id: u8,
    pub payload_b64: String,
    /// Printable URLs found inside the payload, so unknown records stay searchable.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub urls_found: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl RawCommand {
    pub fn from_record(r: &Record, error: Option<String>) -> Self {
        Self {
            index: r.index,
            offset: r.offset,
            id: r.id,
            payload_b64: base64::engine::general_purpose::STANDARD.encode(&r.payload),
            urls_found: find_urls(&r.payload),
            error,
        }
    }
}

/// Extract ASCII runs that look like URLs.
pub fn find_urls(bytes: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, &b) in bytes.iter().chain(std::iter::once(&0u8)).enumerate() {
        let printable = (0x21..0x7f).contains(&b);
        match (printable, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                let run = &bytes[s..i];
                if let Some(p) = find_scheme(run) {
                    out.push(String::from_utf8_lossy(&run[p..]).into_owned());
                }
                start = None;
            }
            _ => {}
        }
    }
    out
}

fn find_scheme(run: &[u8]) -> Option<usize> {
    let s = std::str::from_utf8(run).ok()?;
    ["https://", "http://", "chrome://", "chrome-extension://", "file://", "about:"]
        .iter()
        .filter_map(|p| s.find(p))
        .min()
}

/// Fixed-layout (non-pickle) payload helpers.
pub fn le_i32(p: &[u8], at: usize) -> Result<i32> {
    p.get(at..at + 4)
        .map(|b| i32::from_le_bytes(b.try_into().unwrap()))
        .ok_or_else(|| anyhow::anyhow!("payload too short for i32 at {at}"))
}

pub fn le_i64(p: &[u8], at: usize) -> Result<i64> {
    p.get(at..at + 8)
        .map(|b| i64::from_le_bytes(b.try_into().unwrap()))
        .ok_or_else(|| anyhow::anyhow!("payload too short for i64 at {at}"))
}

pub fn le_u64(p: &[u8], at: usize) -> Result<u64> {
    p.get(at..at + 8)
        .map(|b| u64::from_le_bytes(b.try_into().unwrap()))
        .ok_or_else(|| anyhow::anyhow!("payload too short for u64 at {at}"))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn build(records: &[(u8, Vec<u8>)]) -> Vec<u8> {
        let mut out = b"SNSS".to_vec();
        out.extend(3i32.to_le_bytes());
        for (id, payload) in records {
            out.extend(((payload.len() + 1) as u16).to_le_bytes());
            out.push(*id);
            out.extend(payload);
        }
        out
    }

    #[test]
    fn parses_records_and_reports_truncation() {
        let mut bytes = build(&[(6, vec![1, 2, 3]), (255, vec![])]);
        bytes.extend([9, 0, 1]); // truncated record
        let f = parse(&bytes).unwrap();
        assert_eq!(f.version, 3);
        assert_eq!(f.records.len(), 2);
        assert_eq!(f.records[0].id, 6);
        assert_eq!(f.records[0].payload, vec![1, 2, 3]);
        assert_eq!(f.records[1].id, 255);
        assert_eq!(f.trailing_bytes, 3);
    }

    #[test]
    fn rejects_non_snss() {
        assert!(parse(b"XXXX\x03\0\0\0").is_err());
    }

    #[test]
    fn finds_urls_in_binary() {
        let mut b = vec![0u8, 5, 0];
        b.extend(b"xxhttps://example.com/a?b=1");
        b.push(0);
        b.extend(b"chrome://settings");
        assert_eq!(find_urls(&b), vec!["https://example.com/a?b=1", "chrome://settings"]);
    }
}
}

pub mod navigation {
//! `sessions::SerializedNavigationEntry` as written by `WriteToPickle`.

use crate::pickle::PickleReader;
use crate::time::webkit_micros_to_iso;
use anyhow::Result;
use base64::Engine;
use serde::Serialize;

#[derive(Debug, Clone, Serialize, Default)]
pub struct Navigation {
    /// Position in the tab's back/forward list.
    pub index: i32,
    pub url: String,
    pub title: String,
    pub timestamp: Option<String>,
    pub timestamp_raw: Option<i64>,
    /// Core transition type (link, typed, reload, ...), qualifiers stripped.
    pub transition: Option<String>,
    pub transition_raw: Option<u32>,
    pub has_post_data: Option<bool>,
    pub referrer_url: Option<String>,
    pub referrer_policy: Option<i32>,
    pub original_request_url: Option<String>,
    pub is_overriding_user_agent: Option<bool>,
    pub http_status_code: Option<i32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub extended_info: Vec<(String, String)>,
    pub task_id: Option<i64>,
    pub parent_task_id: Option<i64>,
    pub root_task_id: Option<i64>,
    /// Size of the opaque page state (form data, scroll position, ...). Bytes are in the raw archive.
    pub page_state_len: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_state_b64: Option<String>,
    /// Bytes after the fields this decoder knows (newer Chrome versions); kept for lossless re-decoding.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unknown_tail_b64: Option<String>,
    /// Which session record produced this entry.
    pub record_index: usize,
}

const TRANSITIONS: [&str; 11] = [
    "link",
    "typed",
    "auto_bookmark",
    "auto_subframe",
    "manual_subframe",
    "generated",
    "auto_toplevel",
    "form_submit",
    "reload",
    "keyword",
    "keyword_generated",
];

pub fn transition_name(raw: u32) -> String {
    let core = (raw & 0xff) as usize;
    let mut name = TRANSITIONS.get(core).map(|s| s.to_string()).unwrap_or(format!("core_{core}"));
    let quals = [
        (0x0080_0000, "blocked"),
        (0x0100_0000, "forward_back"),
        (0x0200_0000, "from_address_bar"),
        (0x0400_0000, "home_page"),
        (0x0800_0000, "from_api"),
        (0x1000_0000, "chain_start"),
        (0x2000_0000, "chain_end"),
        (0x4000_0000, "client_redirect"),
        (0x8000_0000, "server_redirect"),
    ];
    for (bit, q) in quals {
        if raw & bit != 0 {
            name.push('|');
            name.push_str(q);
        }
    }
    name
}

/// Decode a navigation after the leading tab id has been consumed.
/// Required fields are index/url/title; everything after is optional so older and newer
/// Chrome versions decode as far as their data goes.
pub fn read_navigation(r: &mut PickleReader, record_index: usize, keep_page_state: bool) -> Result<Navigation> {
    let mut n = Navigation {
        index: r.read_i32()?,
        url: r.read_string()?,
        title: r.read_string16()?,
        record_index,
        ..Default::default()
    };
    // Optional section: stop silently at the end of data.
    let _ = (|| -> Result<()> {
        let state = r.read_bytes()?;
        n.page_state_len = state.len();
        if keep_page_state && !state.is_empty() {
            n.page_state_b64 = Some(base64::engine::general_purpose::STANDARD.encode(state));
        }
        let t = r.read_u32()?;
        n.transition_raw = Some(t);
        n.transition = Some(transition_name(t));
        n.has_post_data = Some(r.read_i32()? & 1 != 0);
        n.referrer_url = Some(r.read_string()?).filter(|s| !s.is_empty());
        let _obsolete_policy = r.read_i32()?;
        n.original_request_url = Some(r.read_string()?).filter(|s| !s.is_empty());
        n.is_overriding_user_agent = Some(r.read_bool()?);
        let ts = r.read_i64()?;
        n.timestamp_raw = Some(ts);
        n.timestamp = webkit_micros_to_iso(ts);
        let _obsolete_search_terms = r.read_string16()?;
        n.http_status_code = Some(r.read_i32()?);
        n.referrer_policy = Some(r.read_i32()?);
        let count = r.read_i32()?;
        for _ in 0..count.max(0) {
            let k = r.read_string()?;
            let v = r.read_string()?;
            n.extended_info.push((k, v));
        }
        n.task_id = Some(r.read_i64()?);
        n.parent_task_id = Some(r.read_i64()?);
        n.root_task_id = Some(r.read_i64()?);
        let _obsolete_children = r.read_i32()?;
        Ok(())
    })();
    if r.remaining() > 0 {
        n.unknown_tail_b64 = Some(base64::engine::general_purpose::STANDARD.encode(r.rest()));
    }
    Ok(n)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::pickle::tests::PickleWriter;

    pub fn nav_pickle(tab: i32, index: i32, url: &str, title: &str, ts: i64) -> Vec<u8> {
        PickleWriter::default()
            .i32(tab)
            .i32(index)
            .str(url)
            .str16(title)
            .str("STATE")
            .u32(0x0100_0000 | 8)
            .i32(0)
            .str("https://ref/")
            .i32(2)
            .str("")
            .i32(0)
            .i64(ts)
            .str16("")
            .i32(200)
            .i32(5)
            .i32(1)
            .str("k")
            .str("v")
            .i64(1)
            .i64(2)
            .i64(-1)
            .i32(0)
            .finish()
    }

    #[test]
    fn decodes_full_entry() {
        let bytes = nav_pickle(42, 3, "https://a/", "Tïtle", 13_408_803_687_298_281);
        let mut r = PickleReader::new(&bytes).unwrap();
        assert_eq!(r.read_i32().unwrap(), 42);
        let n = read_navigation(&mut r, 9, true).unwrap();
        assert_eq!(n.index, 3);
        assert_eq!(n.url, "https://a/");
        assert_eq!(n.title, "Tïtle");
        assert_eq!(n.page_state_len, 5);
        assert!(n.page_state_b64.is_some());
        assert_eq!(n.transition.as_deref(), Some("reload|forward_back"));
        assert_eq!(n.referrer_url.as_deref(), Some("https://ref/"));
        assert_eq!(n.original_request_url, None);
        assert_eq!(n.timestamp.as_deref(), Some("2025-11-28T11:41:27.298281Z"));
        assert_eq!(n.http_status_code, Some(200));
        assert_eq!(n.extended_info, vec![("k".into(), "v".into())]);
        assert_eq!(n.root_task_id, Some(-1));
        assert!(n.unknown_tail_b64.is_none());
        assert_eq!(n.record_index, 9);
    }

    #[test]
    fn truncated_entry_keeps_core_fields() {
        let bytes = PickleWriter::default().i32(1).i32(0).str("https://x/").str16("x").finish();
        let mut r = PickleReader::new(&bytes).unwrap();
        r.read_i32().unwrap();
        let n = read_navigation(&mut r, 0, false).unwrap();
        assert_eq!(n.url, "https://x/");
        assert_eq!(n.timestamp, None);
    }
}
}

pub mod session {
//! Replay of `Sessions/Session_*` command logs into windows, tab groups, tabs and navigations.
//!
//! Chrome only keeps the *current* state when it replays a session. To avoid losing data we
//! additionally keep: closed tabs/windows seen in the log, navigations overwritten by a later
//! navigation at the same index (forward history replaced), and navigations removed by pruning.

use crate::navigation::{Navigation, read_navigation};
use crate::pickle::PickleReader;
use crate::snss::{self, RawCommand, Record, le_i32, le_i64, le_u64};
use crate::time::webkit_micros_to_iso;
use anyhow::{Result, bail};
use serde::Serialize;
use std::collections::BTreeMap;

pub mod cmd {
    pub const SET_TAB_WINDOW: u8 = 0;
    pub const SET_TAB_INDEX_IN_WINDOW: u8 = 2;
    pub const TAB_NAVIGATION_PATH_PRUNED_FROM_BACK: u8 = 5;
    pub const UPDATE_TAB_NAVIGATION: u8 = 6;
    pub const SET_SELECTED_NAVIGATION_INDEX: u8 = 7;
    pub const SET_SELECTED_TAB_IN_INDEX: u8 = 8;
    pub const SET_WINDOW_TYPE: u8 = 9;
    pub const TAB_NAVIGATION_PATH_PRUNED_FROM_FRONT: u8 = 11;
    pub const SET_PINNED_STATE: u8 = 12;
    pub const SET_EXTENSION_APP_ID: u8 = 13;
    pub const SET_WINDOW_BOUNDS3: u8 = 14;
    pub const SET_WINDOW_APP_NAME: u8 = 15;
    pub const TAB_CLOSED: u8 = 16;
    pub const WINDOW_CLOSED: u8 = 17;
    pub const SESSION_STORAGE_ASSOCIATED: u8 = 19;
    pub const SET_ACTIVE_WINDOW: u8 = 20;
    pub const LAST_ACTIVE_TIME: u8 = 21;
    pub const SET_WINDOW_WORKSPACE2: u8 = 23;
    pub const TAB_NAVIGATION_PATH_PRUNED: u8 = 24;
    pub const SET_TAB_GROUP: u8 = 25;
    pub const SET_TAB_GROUP_METADATA2: u8 = 27;
    pub const SET_TAB_GUID: u8 = 28;
    pub const SET_TAB_USER_AGENT_OVERRIDE2: u8 = 29;
    pub const SET_TAB_DATA: u8 = 30;
    pub const SET_WINDOW_USER_TITLE: u8 = 31;
    pub const SET_WINDOW_VISIBLE_ON_ALL_WORKSPACES: u8 = 32;
    pub const ADD_TAB_EXTRA_DATA: u8 = 33;
    pub const ADD_WINDOW_EXTRA_DATA: u8 = 34;
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Tab {
    pub id: i32,
    pub window_id: Option<i32>,
    pub index_in_window: Option<i32>,
    pub pinned: bool,
    /// Tab group token (hex) of the window's group this tab belongs to.
    pub group: Option<String>,
    pub current_navigation_index: Option<i32>,
    pub last_active_time: Option<String>,
    pub guid: Option<String>,
    pub extension_app_id: Option<String>,
    pub user_agent_override: Option<String>,
    pub session_storage_id: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub data: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub extra_data: BTreeMap<String, String>,
    /// The back/forward list as Chrome would restore it, ordered by index.
    pub navigations: Vec<Navigation>,
    /// Entries replaced by a later navigation at the same index (lost forward history).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub superseded_navigations: Vec<Navigation>,
    /// Entries Chrome dropped from the list by pruning commands.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pruned_navigations: Vec<Navigation>,
    pub closed_at: Option<String>,
}

impl Tab {
    pub fn current_url(&self) -> Option<&str> {
        let idx = self.current_navigation_index?;
        self.navigations.iter().find(|n| n.index == idx).map(|n| n.url.as_str())
    }

    fn upsert_navigation(&mut self, nav: Navigation) {
        match self.navigations.binary_search_by_key(&nav.index, |n| n.index) {
            Ok(pos) => {
                let old = std::mem::replace(&mut self.navigations[pos], nav);
                // Rewriting an identical entry (title/state refresh) is not a lost history entry.
                if old.url != self.navigations[pos].url || old.timestamp_raw != self.navigations[pos].timestamp_raw {
                    self.superseded_navigations.push(old);
                }
            }
            Err(pos) => self.navigations.insert(pos, nav),
        }
    }

    /// Keep only the first `count` entries.
    fn prune_from_back(&mut self, count: i32) {
        let (keep, drop): (Vec<_>, Vec<_>) = self.navigations.drain(..).partition(|n| n.index < count);
        self.navigations = keep;
        self.pruned_navigations.extend(drop);
    }

    /// Remove `count` entries starting at `index`, shifting later entries down.
    fn prune(&mut self, index: i32, count: i32) {
        let mut keep = Vec::new();
        for mut n in self.navigations.drain(..) {
            if n.index >= index && n.index < index + count {
                self.pruned_navigations.push(n);
            } else {
                if n.index >= index + count {
                    n.index -= count;
                }
                keep.push(n);
            }
        }
        self.navigations = keep;
    }
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct TabGroup {
    pub token: String,
    pub title: Option<String>,
    pub color: Option<u32>,
    pub color_name: Option<String>,
    /// Values after the color whose meaning varies by Chrome version (e.g. collapsed flag).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub extra_ints: Vec<i32>,
    /// GUID linking this open group to its Saved Tab Group entry, when present.
    pub saved_guid: Option<String>,
    pub tab_ids: Vec<i32>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub show_state: i32,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Window {
    pub id: i32,
    pub is_active: bool,
    pub window_type: Option<i32>,
    pub bounds: Option<Bounds>,
    pub selected_tab_index: Option<i32>,
    pub app_name: Option<String>,
    pub user_title: Option<String>,
    pub workspace: Option<String>,
    pub visible_on_all_workspaces: Option<bool>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub extra_data: BTreeMap<String, String>,
    pub tab_groups: Vec<TabGroup>,
    pub tabs: Vec<Tab>,
    pub closed_at: Option<String>,
}

#[derive(Debug, Serialize, Default)]
pub struct SessionSnapshot {
    pub source_file: String,
    pub snss_version: i32,
    pub record_count: usize,
    /// Records before the 255 marker are Chrome's snapshot; later ones are the incremental log.
    pub initial_state_marker_index: Option<usize>,
    pub trailing_bytes: usize,
    pub windows: Vec<Window>,
    /// Tabs whose window is unknown (should be rare).
    pub orphan_tabs: Vec<Tab>,
    /// Windows closed during this session (their tabs included).
    pub closed_windows: Vec<Window>,
    /// Tabs closed during this session (individually).
    pub closed_tabs: Vec<Tab>,
    /// Group metadata never referenced by an open tab (e.g. group closed/saved).
    pub unreferenced_tab_groups: Vec<TabGroup>,
    pub unknown_commands: Vec<RawCommand>,
    pub decode_errors: Vec<RawCommand>,
    pub counts: Counts,
}

#[derive(Debug, Serialize, Default)]
pub struct Counts {
    pub windows: usize,
    pub tabs: usize,
    pub navigations: usize,
    pub tab_groups: usize,
    pub closed_tabs: usize,
    pub closed_windows: usize,
}

pub fn color_name(c: u32) -> String {
    ["grey", "blue", "red", "yellow", "green", "pink", "purple", "cyan", "orange"]
        .get(c as usize)
        .map(|s| s.to_string())
        .unwrap_or(format!("color_{c}"))
}

pub fn token_hex(high: u64, low: u64) -> String {
    format!("{high:016x}{low:016x}")
}

#[derive(Default)]
struct State {
    tabs: BTreeMap<i32, Tab>,
    windows: BTreeMap<i32, Window>,
    groups: BTreeMap<String, TabGroup>,
    active_window: Option<i32>,
    closed_tabs: Vec<Tab>,
    closed_windows: Vec<Window>,
}

impl State {
    fn tab(&mut self, id: i32) -> &mut Tab {
        self.tabs.entry(id).or_insert_with(|| Tab { id, ..Default::default() })
    }
    fn window(&mut self, id: i32) -> &mut Window {
        self.windows.entry(id).or_insert_with(|| Window { id, ..Default::default() })
    }
}

fn pickle_int_string(p: &[u8]) -> Result<(i32, String)> {
    let mut r = PickleReader::new(p)?;
    Ok((r.read_i32()?, r.read_string()?))
}

fn apply(state: &mut State, rec: &Record, keep_page_state: bool) -> Result<bool> {
    use cmd::*;
    let p = &rec.payload;
    match rec.id {
        SET_TAB_WINDOW => {
            let (w, t) = (le_i32(p, 0)?, le_i32(p, 4)?);
            state.window(w);
            state.tab(t).window_id = Some(w);
        }
        SET_TAB_INDEX_IN_WINDOW => {
            let (t, i) = (le_i32(p, 0)?, le_i32(p, 4)?);
            state.tab(t).index_in_window = Some(i);
        }
        TAB_NAVIGATION_PATH_PRUNED_FROM_BACK => {
            let (t, c) = (le_i32(p, 0)?, le_i32(p, 4)?);
            state.tab(t).prune_from_back(c);
        }
        TAB_NAVIGATION_PATH_PRUNED_FROM_FRONT => {
            let (t, c) = (le_i32(p, 0)?, le_i32(p, 4)?);
            state.tab(t).prune(0, c);
        }
        TAB_NAVIGATION_PATH_PRUNED => {
            let (t, i, c) = (le_i32(p, 0)?, le_i32(p, 4)?, le_i32(p, 8)?);
            state.tab(t).prune(i, c);
        }
        UPDATE_TAB_NAVIGATION => {
            let mut r = PickleReader::new(p)?;
            let t = r.read_i32()?;
            let nav = read_navigation(&mut r, rec.index, keep_page_state)?;
            state.tab(t).upsert_navigation(nav);
        }
        SET_SELECTED_NAVIGATION_INDEX => {
            let (t, i) = (le_i32(p, 0)?, le_i32(p, 4)?);
            state.tab(t).current_navigation_index = Some(i);
        }
        SET_SELECTED_TAB_IN_INDEX => {
            let (w, i) = (le_i32(p, 0)?, le_i32(p, 4)?);
            state.window(w).selected_tab_index = Some(i);
        }
        SET_WINDOW_TYPE => {
            let (w, ty) = (le_i32(p, 0)?, le_i32(p, 4)?);
            state.window(w).window_type = Some(ty);
        }
        SET_PINNED_STATE => {
            let t = le_i32(p, 0)?;
            state.tab(t).pinned = p.get(4).copied().unwrap_or(0) != 0;
        }
        SET_EXTENSION_APP_ID => {
            let (t, s) = pickle_int_string(p)?;
            state.tab(t).extension_app_id = Some(s);
        }
        SET_WINDOW_BOUNDS3 => {
            let w = le_i32(p, 0)?;
            state.window(w).bounds = Some(Bounds {
                x: le_i32(p, 4)?,
                y: le_i32(p, 8)?,
                width: le_i32(p, 12)?,
                height: le_i32(p, 16)?,
                show_state: le_i32(p, 20)?,
            });
        }
        SET_WINDOW_APP_NAME => {
            let (w, s) = pickle_int_string(p)?;
            state.window(w).app_name = Some(s);
        }
        TAB_CLOSED => {
            let (t, when) = (le_i32(p, 0)?, le_i64(p, 8)?);
            let mut tab = state.tabs.remove(&t).unwrap_or(Tab { id: t, ..Default::default() });
            tab.closed_at = webkit_micros_to_iso(when);
            state.closed_tabs.push(tab);
        }
        WINDOW_CLOSED => {
            let (w, when) = (le_i32(p, 0)?, le_i64(p, 8)?);
            let mut win = state.windows.remove(&w).unwrap_or(Window { id: w, ..Default::default() });
            win.closed_at = webkit_micros_to_iso(when);
            let ids: Vec<i32> = state.tabs.values().filter(|t| t.window_id == Some(w)).map(|t| t.id).collect();
            for id in ids {
                win.tabs.push(state.tabs.remove(&id).unwrap());
            }
            state.closed_windows.push(win);
        }
        SESSION_STORAGE_ASSOCIATED => {
            let (t, s) = pickle_int_string(p)?;
            state.tab(t).session_storage_id = Some(s);
        }
        SET_ACTIVE_WINDOW => state.active_window = Some(le_i32(p, 0)?),
        LAST_ACTIVE_TIME => {
            let (t, when) = (le_i32(p, 0)?, le_i64(p, 8)?);
            state.tab(t).last_active_time = webkit_micros_to_iso(when);
        }
        SET_WINDOW_WORKSPACE2 => {
            let (w, s) = pickle_int_string(p)?;
            state.window(w).workspace = Some(s);
        }
        SET_TAB_GROUP => {
            let t = le_i32(p, 0)?;
            let (high, low) = (le_u64(p, 8)?, le_u64(p, 16)?);
            let has = p.get(24).copied().unwrap_or(0) != 0;
            state.tab(t).group = has.then(|| token_hex(high, low));
        }
        SET_TAB_GROUP_METADATA2 => {
            let mut r = PickleReader::new(p)?;
            let token = token_hex(r.read_u64()?, r.read_u64()?);
            let mut g = TabGroup { token: token.clone(), ..Default::default() };
            g.title = Some(r.read_string16()?);
            let c = r.read_u32()?;
            g.color = Some(c);
            g.color_name = Some(color_name(c));
            while r.remaining() >= 4 {
                // A trailing length-prefixed string holds the saved-group GUID.
                if r.remaining() >= 8 {
                    let len = i32::from_le_bytes(r.rest()[0..4].try_into().unwrap());
                    if len > 0 && len as usize + 4 <= r.remaining() && r.remaining() - 4 - len as usize <= 3 {
                        g.saved_guid = Some(r.read_string()?);
                        break;
                    }
                }
                g.extra_ints.push(r.read_i32()?);
            }
            state.groups.insert(token, g);
        }
        SET_TAB_GUID => {
            let (t, s) = pickle_int_string(p)?;
            state.tab(t).guid = Some(s);
        }
        SET_TAB_USER_AGENT_OVERRIDE2 => {
            let (t, s) = pickle_int_string(p)?;
            state.tab(t).user_agent_override = Some(s);
        }
        SET_TAB_DATA => {
            let mut r = PickleReader::new(p)?;
            let t = r.read_i32()?;
            let n = r.read_i32()?;
            let mut data = BTreeMap::new();
            for _ in 0..n.max(0) {
                data.insert(r.read_string()?, r.read_string()?);
            }
            state.tab(t).data = data;
        }
        SET_WINDOW_USER_TITLE => {
            let (w, s) = pickle_int_string(p)?;
            state.window(w).user_title = Some(s);
        }
        SET_WINDOW_VISIBLE_ON_ALL_WORKSPACES => {
            let w = le_i32(p, 0)?;
            state.window(w).visible_on_all_workspaces = Some(p.get(4).copied().unwrap_or(0) != 0);
        }
        ADD_TAB_EXTRA_DATA | ADD_WINDOW_EXTRA_DATA => {
            let mut r = PickleReader::new(p)?;
            let id = r.read_i32()?;
            let (k, v) = (r.read_string()?, r.read_string()?);
            if rec.id == ADD_TAB_EXTRA_DATA {
                state.tab(id).extra_data.insert(k, v);
            } else {
                state.window(id).extra_data.insert(k, v);
            }
        }
        snss::INITIAL_STATE_MARKER => {}
        _ => return Ok(false),
    }
    Ok(true)
}

pub fn decode(source_file: &str, bytes: &[u8], keep_page_state: bool) -> Result<SessionSnapshot> {
    let file = snss::parse(bytes)?;
    if file.records.is_empty() {
        bail!("no records");
    }
    let mut state = State::default();
    let mut out = SessionSnapshot {
        source_file: source_file.to_string(),
        snss_version: file.version,
        record_count: file.records.len(),
        trailing_bytes: file.trailing_bytes,
        ..Default::default()
    };
    for rec in &file.records {
        if rec.id == snss::INITIAL_STATE_MARKER {
            out.initial_state_marker_index = Some(rec.index);
        }
        match apply(&mut state, rec, keep_page_state) {
            Ok(true) => {}
            Ok(false) => out.unknown_commands.push(RawCommand::from_record(rec, None)),
            Err(e) => out.decode_errors.push(RawCommand::from_record(rec, Some(e.to_string()))),
        }
    }

    // Assemble: tabs into windows, groups into windows by tab membership.
    let State { tabs, mut windows, mut groups, active_window, closed_tabs, closed_windows } = state;
    for tab in tabs.into_values() {
        match tab.window_id.and_then(|w| windows.get_mut(&w)) {
            Some(win) => win.tabs.push(tab),
            None => out.orphan_tabs.push(tab),
        }
    }
    for win in windows.values_mut() {
        win.is_active = active_window == Some(win.id);
        win.tabs.sort_by_key(|t| (t.index_in_window.unwrap_or(i32::MAX), t.id));
        let mut order: Vec<String> = Vec::new();
        for t in &win.tabs {
            if let Some(g) = &t.group {
                if !order.contains(g) {
                    order.push(g.clone());
                }
            }
        }
        for token in order {
            let mut g = groups.remove(&token).unwrap_or(TabGroup { token: token.clone(), ..Default::default() });
            g.tab_ids = win.tabs.iter().filter(|t| t.group.as_deref() == Some(&token)).map(|t| t.id).collect();
            win.tab_groups.push(g);
        }
    }
    out.unreferenced_tab_groups = groups.into_values().collect();
    out.windows = windows.into_values().collect();
    out.closed_tabs = closed_tabs;
    out.closed_windows = closed_windows;
    out.counts = Counts {
        windows: out.windows.len(),
        tabs: out.windows.iter().map(|w| w.tabs.len()).sum::<usize>() + out.orphan_tabs.len(),
        navigations: out
            .windows
            .iter()
            .flat_map(|w| &w.tabs)
            .chain(&out.orphan_tabs)
            .map(|t| t.navigations.len())
            .sum(),
        tab_groups: out.windows.iter().map(|w| w.tab_groups.len()).sum(),
        closed_tabs: out.closed_tabs.len(),
        closed_windows: out.closed_windows.len(),
    };
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navigation::tests::nav_pickle;
    use crate::pickle::tests::PickleWriter;
    use crate::snss::tests::build;

    fn ints(v: &[i32]) -> Vec<u8> {
        v.iter().flat_map(|i| i.to_le_bytes()).collect()
    }

    fn group_payload(tab: i32, high: u64, low: u64) -> Vec<u8> {
        let mut p = ints(&[tab, 0]);
        p.extend(high.to_le_bytes());
        p.extend(low.to_le_bytes());
        p.extend([1, 0, 0, 0, 0, 0, 0, 0]);
        p
    }

    #[test]
    fn replays_windows_tabs_groups_and_history() {
        let meta = PickleWriter::default()
            .u64(1)
            .u64(2)
            .str16("job")
            .u32(4)
            .i32(1)
            .i32(1)
            .str("cae69379-580f-4950-bcf7-5cb50149a5b5")
            .finish();
        let mut closed = ints(&[11, 0]);
        closed.extend(13_408_803_687_298_281i64.to_le_bytes());
        let bytes = build(&[
            (cmd::SET_TAB_WINDOW, ints(&[1, 10])),
            (cmd::SET_TAB_INDEX_IN_WINDOW, ints(&[10, 0])),
            (cmd::UPDATE_TAB_NAVIGATION, nav_pickle(10, 0, "https://a/", "A", 1)),
            (cmd::UPDATE_TAB_NAVIGATION, nav_pickle(10, 1, "https://b/", "B", 2)),
            (cmd::UPDATE_TAB_NAVIGATION, nav_pickle(10, 2, "https://c/", "C", 3)),
            (cmd::SET_SELECTED_NAVIGATION_INDEX, ints(&[10, 1])),
            (cmd::SET_TAB_GROUP, group_payload(10, 1, 2)),
            (cmd::SET_TAB_GROUP_METADATA2, meta),
            (cmd::SET_TAB_WINDOW, ints(&[1, 11])),
            (cmd::UPDATE_TAB_NAVIGATION, nav_pickle(11, 0, "https://closed/", "X", 4)),
            (snss::INITIAL_STATE_MARKER, vec![]),
            // Went back to index 1 and navigated: index 2 replaced, history kept as superseded.
            (cmd::UPDATE_TAB_NAVIGATION, nav_pickle(10, 2, "https://d/", "D", 5)),
            (cmd::TAB_NAVIGATION_PATH_PRUNED, ints(&[10, 0, 1])),
            (cmd::TAB_CLOSED, closed),
            (cmd::SET_ACTIVE_WINDOW, ints(&[1])),
            (200, vec![1, 2, 3]),
        ]);
        let s = decode("Session_x", &bytes, false).unwrap();
        assert_eq!(s.initial_state_marker_index, Some(10));
        assert_eq!(s.windows.len(), 1);
        let w = &s.windows[0];
        assert!(w.is_active);
        assert_eq!(w.tabs.len(), 1);
        let t = &w.tabs[0];
        let urls: Vec<_> = t.navigations.iter().map(|n| (n.index, n.url.as_str())).collect();
        assert_eq!(urls, vec![(0, "https://b/"), (1, "https://d/")]);
        assert_eq!(t.superseded_navigations[0].url, "https://c/");
        assert_eq!(t.pruned_navigations[0].url, "https://a/");
        assert_eq!(w.tab_groups.len(), 1);
        let g = &w.tab_groups[0];
        assert_eq!(g.title.as_deref(), Some("job"));
        assert_eq!(g.color_name.as_deref(), Some("green"));
        assert_eq!(g.extra_ints, vec![1, 1]);
        assert_eq!(g.saved_guid.as_deref(), Some("cae69379-580f-4950-bcf7-5cb50149a5b5"));
        assert_eq!(g.tab_ids, vec![10]);
        assert_eq!(s.closed_tabs.len(), 1);
        assert_eq!(s.closed_tabs[0].navigations[0].url, "https://closed/");
        assert_eq!(s.closed_tabs[0].closed_at.as_deref(), Some("2025-11-28T11:41:27.298281Z"));
        assert_eq!(s.unknown_commands.len(), 1);
        assert_eq!(s.unknown_commands[0].id, 200);
        assert!(s.decode_errors.is_empty());
    }
}
}

pub mod tab_restore {
//! `Sessions/Tabs_*`: Chrome's "recently closed" list (TabRestoreService).
//!
//! Entries are a window, a group or a standalone tab. A window/group command declares how many
//! tab entries follow it; each tab entry starts with a SelectedNavigationInTab command.

use crate::navigation::{Navigation, read_navigation};
use crate::pickle::PickleReader;
use crate::session::{color_name, token_hex};
use crate::snss::{self, RawCommand, Record, le_i32, le_i64};
use crate::time::webkit_micros_to_iso;
use anyhow::Result;
use serde::Serialize;

pub mod cmd {
    pub const UPDATE_TAB_NAVIGATION: u8 = 1;
    pub const RESTORED_ENTRY: u8 = 2;
    pub const SELECTED_NAVIGATION_IN_TAB: u8 = 4;
    pub const PINNED_STATE: u8 = 5;
    pub const SET_EXTENSION_APP_ID: u8 = 6;
    pub const SET_WINDOW_APP_NAME: u8 = 7;
    pub const WINDOW: u8 = 9;
    pub const SET_TAB_GROUP_DATA: u8 = 10;
    pub const SET_WINDOW_USER_TITLE: u8 = 12;
    pub const GROUP: u8 = 13;
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ClosedTab {
    pub id: i32,
    pub closed_at: Option<String>,
    pub current_navigation_index: i32,
    pub pinned: Option<bool>,
    pub extension_app_id: Option<String>,
    pub group: Option<GroupRef>,
    pub navigations: Vec<Navigation>,
    /// Commands applying to this tab that are kept verbatim.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub raw_commands: Vec<RawCommand>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct GroupRef {
    pub token: Option<String>,
    pub title: Option<String>,
    pub color: Option<u32>,
    pub color_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ClosedContainer {
    pub id: i32,
    pub closed_at: Option<String>,
    pub selected_tab_index: Option<i32>,
    pub declared_tab_count: i32,
    pub app_name: Option<String>,
    pub user_title: Option<String>,
    pub group: Option<GroupRef>,
    /// Fields after the decoded prefix (bounds, show state, workspace, ...), as integers/strings.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub extra_fields: Vec<serde_json::Value>,
    pub tabs: Vec<ClosedTab>,
    pub payload: RawCommand,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Entry {
    Tab(ClosedTab),
    Window(ClosedContainer),
    Group(ClosedContainer),
}

#[derive(Debug, Serialize, Default)]
pub struct RecentlyClosed {
    pub source_file: String,
    pub snss_version: i32,
    pub record_count: usize,
    pub trailing_bytes: usize,
    pub entries: Vec<Entry>,
    /// Entry ids that the user restored (Chrome would drop them from the list).
    pub restored_entry_ids: Vec<i32>,
    pub unknown_commands: Vec<RawCommand>,
    pub decode_errors: Vec<RawCommand>,
}

/// Decode remaining pickle values greedily: strings where a plausible length prefix exists, ints otherwise.
fn greedy_values(r: &mut PickleReader) -> Vec<serde_json::Value> {
    let mut out = Vec::new();
    while r.remaining() >= 4 {
        let rest = r.rest();
        let len = i32::from_le_bytes(rest[0..4].try_into().unwrap());
        if len > 0 && (len as usize) + 4 <= rest.len() {
            let s = &rest[4..4 + len as usize];
            if s.iter().all(|b| (0x20..0x7f).contains(b)) {
                if let Ok(v) = r.read_string() {
                    out.push(v.into());
                    continue;
                }
            }
        }
        match r.read_i32() {
            Ok(v) => out.push(v.into()),
            Err(_) => break,
        }
    }
    out
}

fn decode_window(rec: &Record) -> Result<ClosedContainer> {
    let mut r = PickleReader::new(&rec.payload)?;
    let mut c = ClosedContainer {
        id: r.read_i32()?,
        selected_tab_index: Some(r.read_i32()?),
        declared_tab_count: r.read_i32()?,
        payload: RawCommand::from_record(rec, None),
        ..Default::default()
    };
    c.closed_at = webkit_micros_to_iso(r.read_i64()?);
    c.extra_fields = greedy_values(&mut r);
    Ok(c)
}

fn decode_group(rec: &Record) -> Result<ClosedContainer> {
    // Layout varies across versions: id, token(high, low), title16, color, selected index, count, timestamp.
    let mut r = PickleReader::new(&rec.payload)?;
    let id = r.read_i32()?;
    let token = token_hex(r.read_u64()?, r.read_u64()?);
    let title = r.read_string16()?;
    let color = r.read_u32()?;
    let mut c = ClosedContainer {
        id,
        group: Some(GroupRef { token: Some(token), title: Some(title), color: Some(color), color_name: Some(color_name(color)) }),
        payload: RawCommand::from_record(rec, None),
        ..Default::default()
    };
    c.selected_tab_index = Some(r.read_i32()?);
    c.declared_tab_count = r.read_i32()?;
    c.closed_at = webkit_micros_to_iso(r.read_i64()?);
    c.extra_fields = greedy_values(&mut r);
    Ok(c)
}

pub fn decode(source_file: &str, bytes: &[u8], keep_page_state: bool) -> Result<RecentlyClosed> {
    let file = snss::parse(bytes)?;
    let mut out = RecentlyClosed {
        source_file: source_file.to_string(),
        snss_version: file.version,
        record_count: file.records.len(),
        trailing_bytes: file.trailing_bytes,
        ..Default::default()
    };
    // Open container waiting for `remaining` tabs.
    let mut container: Option<(bool, ClosedContainer, i32)> = None;
    let mut tab: Option<ClosedTab> = None;

    fn flush_tab(tab: &mut Option<ClosedTab>, container: &mut Option<(bool, ClosedContainer, i32)>, out: &mut RecentlyClosed) {
        if let Some(t) = tab.take() {
            if let Some((_, c, remaining)) = container.as_mut() {
                c.tabs.push(t);
                *remaining -= 1;
            } else {
                out.entries.push(Entry::Tab(t));
            }
        }
        if container.as_ref().is_some_and(|(_, _, r)| *r <= 0) {
            flush_container(container, out);
        }
    }
    fn flush_container(container: &mut Option<(bool, ClosedContainer, i32)>, out: &mut RecentlyClosed) {
        if let Some((is_window, c, _)) = container.take() {
            out.entries.push(if is_window { Entry::Window(c) } else { Entry::Group(c) });
        }
    }

    for rec in &file.records {
        let result: Result<bool> = (|| {
            let p = &rec.payload;
            match rec.id {
                cmd::WINDOW | cmd::GROUP => {
                    flush_tab(&mut tab, &mut container, &mut out);
                    flush_container(&mut container, &mut out);
                    let is_window = rec.id == cmd::WINDOW;
                    let c = if is_window { decode_window(rec)? } else { decode_group(rec)? };
                    let n = c.declared_tab_count;
                    container = Some((is_window, c, n));
                }
                cmd::SELECTED_NAVIGATION_IN_TAB => {
                    flush_tab(&mut tab, &mut container, &mut out);
                    let ts = if p.len() >= 16 { le_i64(p, 8)? } else { 0 };
                    tab = Some(ClosedTab {
                        id: le_i32(p, 0)?,
                        current_navigation_index: le_i32(p, 4)?,
                        closed_at: webkit_micros_to_iso(ts),
                        ..Default::default()
                    });
                }
                cmd::UPDATE_TAB_NAVIGATION => {
                    let mut r = PickleReader::new(p)?;
                    let _tab_id = r.read_i32()?;
                    let nav = read_navigation(&mut r, rec.index, keep_page_state)?;
                    match tab.as_mut() {
                        Some(t) => t.navigations.push(nav),
                        None => anyhow::bail!("navigation without tab entry"),
                    }
                }
                cmd::RESTORED_ENTRY => out.restored_entry_ids.push(le_i32(p, 0)?),
                cmd::PINNED_STATE => match tab.as_mut() {
                    Some(t) => t.pinned = Some(p.first().copied().unwrap_or(0) != 0),
                    None => return Ok(false),
                },
                cmd::SET_EXTENSION_APP_ID => {
                    let mut r = PickleReader::new(p)?;
                    let _id = r.read_i32()?;
                    let s = r.read_string()?;
                    match tab.as_mut() {
                        Some(t) => t.extension_app_id = Some(s),
                        None => return Ok(false),
                    }
                }
                cmd::SET_WINDOW_APP_NAME | cmd::SET_WINDOW_USER_TITLE => {
                    let mut r = PickleReader::new(p)?;
                    let _id = r.read_i32()?;
                    let s = r.read_string()?;
                    match container.as_mut() {
                        Some((_, c, _)) if rec.id == cmd::SET_WINDOW_APP_NAME => c.app_name = Some(s),
                        Some((_, c, _)) => c.user_title = Some(s),
                        None => return Ok(false),
                    }
                }
                cmd::SET_TAB_GROUP_DATA => {
                    let mut r = PickleReader::new(p)?;
                    let _id = r.read_i32()?;
                    let token = token_hex(r.read_u64()?, r.read_u64()?);
                    let title = r.read_string16()?;
                    let color = r.read_u32()?;
                    match tab.as_mut() {
                        Some(t) => {
                            t.group = Some(GroupRef { token: Some(token), title: Some(title), color: Some(color), color_name: Some(color_name(color)) })
                        }
                        None => return Ok(false),
                    }
                }
                _ => return Ok(false),
            }
            Ok(true)
        })();
        match result {
            Ok(true) => {}
            Ok(false) => {
                let raw = RawCommand::from_record(rec, None);
                match tab.as_mut() {
                    Some(t) => t.raw_commands.push(raw),
                    None => out.unknown_commands.push(raw),
                }
            }
            Err(e) => out.decode_errors.push(RawCommand::from_record(rec, Some(e.to_string()))),
        }
    }
    flush_tab(&mut tab, &mut container, &mut out);
    flush_container(&mut container, &mut out);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navigation::tests::nav_pickle;
    use crate::pickle::tests::PickleWriter;
    use crate::snss::tests::build;

    fn sel(id: i32, idx: i32, ts: i64) -> Vec<u8> {
        let mut v = id.to_le_bytes().to_vec();
        v.extend(idx.to_le_bytes());
        v.extend(ts.to_le_bytes());
        v
    }

    #[test]
    fn groups_tabs_into_windows_and_standalone_entries() {
        let window = PickleWriter::default().i32(100).i32(0).i32(2).i64(13_408_803_687_298_281).i32(5).str("ws").finish();
        let bytes = build(&[
            (cmd::SELECTED_NAVIGATION_IN_TAB, sel(1, 0, 13_408_803_687_298_281)),
            (cmd::UPDATE_TAB_NAVIGATION, nav_pickle(1, 0, "https://solo/", "S", 1)),
            (cmd::WINDOW, window),
            (cmd::SELECTED_NAVIGATION_IN_TAB, sel(2, 1, 0)),
            (cmd::UPDATE_TAB_NAVIGATION, nav_pickle(2, 0, "https://w1a/", "A", 1)),
            (cmd::UPDATE_TAB_NAVIGATION, nav_pickle(2, 1, "https://w1b/", "B", 2)),
            (cmd::SELECTED_NAVIGATION_IN_TAB, sel(3, 0, 0)),
            (cmd::UPDATE_TAB_NAVIGATION, nav_pickle(3, 0, "https://w2/", "C", 3)),
            (cmd::SELECTED_NAVIGATION_IN_TAB, sel(4, 0, 0)),
            (cmd::UPDATE_TAB_NAVIGATION, nav_pickle(4, 0, "https://after/", "D", 4)),
            (cmd::RESTORED_ENTRY, 1i32.to_le_bytes().to_vec()),
        ]);
        let rc = decode("Tabs_x", &bytes, false).unwrap();
        assert_eq!(rc.entries.len(), 3);
        match &rc.entries[0] {
            Entry::Tab(t) => {
                assert_eq!(t.navigations[0].url, "https://solo/");
                assert_eq!(t.closed_at.as_deref(), Some("2025-11-28T11:41:27.298281Z"));
            }
            other => panic!("{other:?}"),
        }
        match &rc.entries[1] {
            Entry::Window(w) => {
                assert_eq!(w.tabs.len(), 2);
                assert_eq!(w.tabs[0].navigations.len(), 2);
                assert_eq!(w.extra_fields, vec![serde_json::json!(5), serde_json::json!("ws")]);
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(&rc.entries[2], Entry::Tab(t) if t.id == 4));
        assert_eq!(rc.restored_entry_ids, vec![1]);
    }
}
}

pub mod bookmarks {
//! `Bookmarks` JSON: preserved verbatim, enriched with ISO dates and folder paths.

use crate::time::webkit_str_to_iso;
use serde::Serialize;
use serde_json::{Map, Value};

#[derive(Debug, Serialize, PartialEq)]
pub struct FlatBookmark {
    pub path: Vec<String>,
    pub name: String,
    pub url: String,
    pub guid: Option<String>,
    pub id: Option<String>,
    pub date_added: Option<String>,
    pub date_last_used: Option<String>,
}

pub struct Bookmarks {
    /// The original document with `*_iso` siblings added next to every `date_*` field.
    pub tree: Value,
    pub flat: Vec<FlatBookmark>,
    pub folders: usize,
}

const DATE_FIELDS: [&str; 3] = ["date_added", "date_last_used", "date_modified"];

fn enrich(node: &mut Map<String, Value>, path: &mut Vec<String>, flat: &mut Vec<FlatBookmark>, folders: &mut usize) {
    for f in DATE_FIELDS {
        if let Some(iso) = node.get(f).and_then(Value::as_str).and_then(webkit_str_to_iso) {
            node.insert(format!("{f}_iso"), Value::String(iso));
        }
    }
    let name = node.get("name").and_then(Value::as_str).unwrap_or("").to_string();
    let get = |k: &str| node.get(k).and_then(Value::as_str).map(str::to_string);
    if let Some(url) = get("url") {
        flat.push(FlatBookmark {
            path: path.clone(),
            name,
            url,
            guid: get("guid"),
            id: get("id"),
            date_added: get("date_added_iso"),
            date_last_used: get("date_last_used_iso"),
        });
    } else if let Some(Value::Array(children)) = node.get_mut("children") {
        *folders += 1;
        path.push(name);
        for c in children.iter_mut() {
            if let Value::Object(m) = c {
                enrich(m, path, flat, folders);
            }
        }
        path.pop();
    }
}

pub fn parse(bytes: &[u8]) -> anyhow::Result<Bookmarks> {
    let mut tree: Value = serde_json::from_slice(bytes)?;
    let mut flat = Vec::new();
    let mut folders = 0;
    if let Some(Value::Object(roots)) = tree.get_mut("roots") {
        for (key, root) in roots.iter_mut() {
            if let Value::Object(m) = root {
                let mut path = vec![format!("[{key}]")];
                // The root's own name is shown in paths via its key, so start enrichment on children.
                for f in DATE_FIELDS {
                    if let Some(iso) = m.get(f).and_then(Value::as_str).and_then(webkit_str_to_iso) {
                        m.insert(format!("{f}_iso"), Value::String(iso));
                    }
                }
                if let Some(Value::Array(children)) = m.get_mut("children") {
                    folders += 1;
                    for c in children.iter_mut() {
                        if let Value::Object(cm) = c {
                            enrich(cm, &mut path, &mut flat, &mut folders);
                        }
                    }
                }
            }
        }
    }
    Ok(Bookmarks { tree, flat, folders })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enriches_and_flattens_preserving_unknown_fields() {
        let doc = br#"{"checksum":"c","version":1,"sync_metadata":"AAAA","roots":{
          "bookmark_bar":{"name":"Bookmarks bar","type":"folder","date_added":"13408803687298281","children":[
            {"name":"Dev","type":"folder","children":[
              {"name":"Rust","type":"url","url":"https://rust-lang.org/","guid":"g1","id":"5",
               "date_added":"13408803687298281","meta_info":{"k":"v"}}]}]},
          "other":{"name":"Other","type":"folder","children":[]}}}"#;
        let b = parse(doc).unwrap();
        assert_eq!(b.flat.len(), 1);
        assert_eq!(b.flat[0].path, vec!["[bookmark_bar]", "Dev"]);
        assert_eq!(b.flat[0].date_added.as_deref(), Some("2025-11-28T11:41:27.298281Z"));
        assert_eq!(b.folders, 3);
        let rust = &b.tree["roots"]["bookmark_bar"]["children"][0]["children"][0];
        assert_eq!(rust["meta_info"]["k"], "v");
        assert_eq!(rust["date_added"], "13408803687298281");
        assert_eq!(b.tree["sync_metadata"], "AAAA");
        assert_eq!(b.tree["roots"]["bookmark_bar"]["date_added_iso"], "2025-11-28T11:41:27.298281Z");
    }
}
}

pub mod profiles {
//! Profile discovery from `Local State` plus any profile-looking directory on disk.

use serde::Serialize;
use serde_json::Value;
use std::path::Path;

#[derive(Debug, Serialize, Clone)]
pub struct Profile {
    /// Directory name under the user-data dir, e.g. `Default`, `Profile 10`.
    pub dir: String,
    pub name: Option<String>,
    pub user_name: Option<String>,
    pub gaia_name: Option<String>,
    pub exists_on_disk: bool,
    pub listed_in_local_state: bool,
    /// Full `profile.info_cache` entry, verbatim.
    pub info: Value,
}

fn is_profile_dir(dir: &Path) -> bool {
    dir.join("Preferences").is_file() && (dir.join("History").is_file() || dir.join("Bookmarks").is_file() || dir.join("Sessions").is_dir())
}

pub fn discover(user_data: &Path, local_state: Option<&Value>) -> Vec<Profile> {
    let mut out: Vec<Profile> = Vec::new();
    if let Some(Value::Object(cache)) = local_state.and_then(|v| v.pointer("/profile/info_cache")) {
        for (dir, info) in cache {
            let s = |k: &str| info.get(k).and_then(Value::as_str).map(str::to_string);
            out.push(Profile {
                dir: dir.clone(),
                name: s("name"),
                user_name: s("user_name").filter(|x| !x.is_empty()),
                gaia_name: s("gaia_name").filter(|x| !x.is_empty()),
                exists_on_disk: user_data.join(dir).is_dir(),
                listed_in_local_state: true,
                info: info.clone(),
            });
        }
    }
    if let Ok(entries) = std::fs::read_dir(user_data) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if out.iter().any(|p| p.dir == name) || !is_profile_dir(&e.path()) {
                continue;
            }
            out.push(Profile {
                dir: name,
                name: None,
                user_name: None,
                gaia_name: None,
                exists_on_disk: true,
                listed_in_local_state: false,
                info: Value::Null,
            });
        }
    }
    out.sort_by(|a, b| a.dir.cmp(&b.dir));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_local_state_and_disk() {
        let dir = crate::testdir::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("Default")).unwrap();
        let unlisted = dir.path().join("Profile 3");
        std::fs::create_dir_all(unlisted.join("Sessions")).unwrap();
        std::fs::write(unlisted.join("Preferences"), "{}").unwrap();
        std::fs::create_dir_all(dir.path().join("Crashpad")).unwrap();
        let ls: Value = serde_json::json!({"profile":{"info_cache":{
            "Default":{"name":"Person 1","user_name":"a@b"},
            "Profile 9":{"name":"gone","user_name":""}}}});
        let p = discover(dir.path(), Some(&ls));
        let dirs: Vec<_> = p.iter().map(|p| (p.dir.as_str(), p.exists_on_disk, p.listed_in_local_state)).collect();
        assert_eq!(dirs, vec![("Default", true, true), ("Profile 3", true, false), ("Profile 9", false, true)]);
        assert_eq!(p[0].user_name.as_deref(), Some("a@b"));
        assert_eq!(p[2].user_name, None);
    }
}
}

pub mod archive {
//! Verbatim copy of source files with sha256, so nothing depends on parser completeness.

use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Serialize, Clone)]
pub struct ArchivedFile {
    /// Path relative to the Chrome user-data dir, forward slashes.
    pub path: String,
    pub status: Status,
    pub size: Option<u64>,
    pub modified: Option<String>,
    pub sha256: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Copied,
    /// Exclusively locked by a running Chrome (Windows sharing violation).
    Locked,
    Error,
}

/// Files and directories (relative to a profile dir) that hold the data we import.
pub const PROFILE_ITEMS: &[&str] = &[
    "Bookmarks",
    "Bookmarks.bak",
    "Preferences",
    "Secure Preferences",
    "History",
    "History-journal",
    "History-wal",
    "Sessions",
    "Current Session",
    "Current Tabs",
    "Last Session",
    "Last Tabs",
    "Sync Data/LevelDB",
    // Icons, most-visited tiles and omnibox shortcuts (what you typed -> where you went).
    "Favicons",
    "Favicons-journal",
    "Top Sites",
    "Top Sites-journal",
    "Shortcuts",
    "Shortcuts-journal",
];

pub fn copy_hash(src: &Path, dst: &Path) -> io::Result<(u64, String)> {
    let mut input = File::open(src)?;
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut output = File::create(dst)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut total = 0u64;
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        output.write_all(&buf[..n])?;
        total += n as u64;
    }
    output.flush()?;
    Ok((total, hex::encode(hasher.finalize())))
}

fn is_lock_error(e: &io::Error) -> bool {
    // ERROR_SHARING_VIOLATION (32) / ERROR_LOCK_VIOLATION (33)
    matches!(e.raw_os_error(), Some(32) | Some(33)) || e.kind() == io::ErrorKind::ResourceBusy
}

pub fn archive_file(user_data: &Path, rel: &str, raw_root: &Path) -> ArchivedFile {
    let src = user_data.join(rel);
    let meta = fs::metadata(&src).ok();
    let modified = meta
        .as_ref()
        .and_then(|m| m.modified().ok())
        .map(|t| chrono::DateTime::<chrono::Utc>::from(t).to_rfc3339());
    let size = meta.as_ref().map(|m| m.len());
    match copy_hash(&src, &raw_root.join(rel)) {
        Ok((n, sha)) => ArchivedFile { path: rel.to_string(), status: Status::Copied, size: Some(n), modified, sha256: Some(sha), error: None },
        Err(e) => {
            let _ = fs::remove_file(raw_root.join(rel));
            ArchivedFile {
                path: rel.to_string(),
                status: if is_lock_error(&e) { Status::Locked } else { Status::Error },
                size,
                modified,
                sha256: None,
                error: Some(e.to_string()),
            }
        }
    }
}

/// Name, size and mtime of every file in a directory (non-recursive), to detect concurrent writes.
fn listing(dir: &Path) -> Vec<(String, u64, Option<std::time::SystemTime>)> {
    let mut v: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            m.is_file().then(|| (e.file_name().to_string_lossy().into_owned(), m.len(), m.modified().ok()))
        })
        .collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

/// Copy a directory that a live process may be rewriting (LevelDB compaction): retry until the
/// listing is identical before and after the copy. Returns the files and the attempts used.
pub fn archive_dir_consistent(user_data: &Path, rel: &str, raw_root: &Path, max_attempts: usize) -> (Vec<ArchivedFile>, usize, bool) {
    let src = user_data.join(rel);
    let mut last = Vec::new();
    for attempt in 1..=max_attempts {
        let _ = fs::remove_dir_all(raw_root.join(rel));
        let before = listing(&src);
        last = expand(user_data, rel).iter().map(|f| archive_file(user_data, f, raw_root)).collect();
        if listing(&src) == before {
            return (last, attempt, true);
        }
        std::thread::sleep(std::time::Duration::from_millis(250 * attempt as u64));
    }
    (last, max_attempts, false)
}

/// Recursively list files under `user_data/rel` (or the single file), relative paths.
pub fn expand(user_data: &Path, rel: &str) -> Vec<String> {
    let p = user_data.join(rel);
    if p.is_file() {
        return vec![rel.to_string()];
    }
    let mut out = Vec::new();
    let mut stack: Vec<PathBuf> = vec![p];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let path = e.path();
            if path.is_dir() {
                stack.push(path);
            } else if let Ok(r) = path.strip_prefix(user_data) {
                out.push(r.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_and_hashes_directory_tree() {
        let src = crate::testdir::tempdir().unwrap();
        let dst = crate::testdir::tempdir().unwrap();
        fs::create_dir_all(src.path().join("P/Sessions")).unwrap();
        fs::write(src.path().join("P/Sessions/Session_1"), b"abc").unwrap();
        fs::write(src.path().join("P/Bookmarks"), b"{}").unwrap();
        let files = expand(src.path(), "P/Sessions");
        assert_eq!(files, vec!["P/Sessions/Session_1"]);
        let a = archive_file(src.path(), &files[0], dst.path());
        assert_eq!(a.status, Status::Copied);
        assert_eq!(a.sha256.as_deref(), Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
        assert_eq!(fs::read(dst.path().join("P/Sessions/Session_1")).unwrap(), b"abc");
        let missing = archive_file(src.path(), "P/Nope", dst.path());
        assert_eq!(missing.status, Status::Error);
    }
}
}

pub mod protobuf {
//! Schema-less protobuf decoding into JSON, used for sync stores whose .proto may change.

use base64::Engine;
use serde_json::{Map, Value, json};

fn varint(b: &[u8], pos: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *b.get(*pos)?;
        *pos += 1;
        v |= ((byte & 0x7f) as u64) << shift;
        if byte & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

/// Parse a whole buffer as a message; `None` if it is not a well-formed message.
pub fn decode_message(b: &[u8], depth: usize) -> Option<Vec<(u32, Value)>> {
    if depth > 16 {
        return None;
    }
    let mut pos = 0;
    let mut fields = Vec::new();
    while pos < b.len() {
        let key = varint(b, &mut pos)?;
        let (field, wire) = ((key >> 3) as u32, key & 7);
        if field == 0 {
            return None;
        }
        let value = match wire {
            0 => json!(varint(b, &mut pos)?),
            1 => {
                let v = u64::from_le_bytes(b.get(pos..pos + 8)?.try_into().ok()?);
                pos += 8;
                json!({ "fixed64": v, "double": f64::from_bits(v) })
            }
            2 => {
                let len = varint(b, &mut pos)? as usize;
                let data = b.get(pos..pos.checked_add(len)?)?;
                pos += len;
                length_delimited(data, depth)
            }
            5 => {
                let v = u32::from_le_bytes(b.get(pos..pos + 4)?.try_into().ok()?);
                pos += 4;
                json!({ "fixed32": v, "float": f32::from_bits(v) })
            }
            _ => return None,
        };
        fields.push((field, value));
    }
    Some(fields)
}

fn length_delimited(data: &[u8], depth: usize) -> Value {
    if let Ok(s) = std::str::from_utf8(data) {
        if !data.is_empty() && s.chars().all(|c| !c.is_control() || c == '\n' || c == '\t') {
            return Value::String(s.to_string());
        }
    }
    if !data.is_empty() {
        if let Some(fields) = decode_message(data, depth + 1) {
            return to_object(fields);
        }
    }
    json!({ "bytes_b64": base64::engine::general_purpose::STANDARD.encode(data) })
}

/// Field numbers become keys; repeated fields become arrays.
pub fn to_object(fields: Vec<(u32, Value)>) -> Value {
    let mut grouped: std::collections::BTreeMap<u32, Vec<Value>> = Default::default();
    for (f, v) in fields {
        grouped.entry(f).or_default().push(v);
    }
    let mut m = Map::new();
    for (f, mut vs) in grouped {
        let v = if vs.len() == 1 { vs.pop().unwrap() } else { Value::Array(vs) };
        m.insert(f.to_string(), v);
    }
    Value::Object(m)
}

pub fn decode_to_json(b: &[u8]) -> Value {
    match decode_message(b, 0) {
        Some(f) => to_object(f),
        None => json!({ "bytes_b64": base64::engine::general_purpose::STANDARD.encode(b) }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_nested_message_strings_and_varints() {
        // field1 = "abc", field2 = 150, field4 = { field2 = "t" }
        let b = [0x0a, 3, b'a', b'b', b'c', 0x10, 0x96, 0x01, 0x22, 3, 0x12, 1, b't'];
        let v = decode_to_json(&b);
        assert_eq!(v["1"], "abc");
        assert_eq!(v["2"], 150);
        assert_eq!(v["4"]["2"], "t");
    }

    #[test]
    fn invalid_message_falls_back_to_bytes() {
        let v = decode_to_json(&[0xff, 0xff]);
        assert!(v["bytes_b64"].is_string());
    }
}
}

pub mod saved_groups {
//! Saved (closed or open-and-saved) tab groups from the profile's `Sync Data/LevelDB` store.
//!
//! Chrome stores sync data types in one LevelDB; saved tab groups use keys like
//! `saved_tab_group-dt-<guid>` (data) and `saved_tab_group-md-<guid>` (sync metadata). Values are
//! protobufs (`SavedTabGroupSpecifics`, possibly wrapped). We decode them schema-less and then
//! interpret the well-known fields, always keeping the generic tree.

use crate::protobuf::decode_to_json;
use crate::time::webkit_micros_to_iso;
use anyhow::{Context, Result};
use base64::Engine;
use rusty_leveldb::{DB, LdbIterator, Options};
use serde::Serialize;
use serde_json::Value;
use std::path::Path;

#[derive(Debug, Serialize, Default)]
pub struct SavedGroup {
    pub guid: String,
    pub title: Option<String>,
    pub color: Option<u64>,
    pub created: Option<String>,
    pub updated: Option<String>,
    pub tabs: Vec<SavedTab>,
    pub decoded: Value,
}

#[derive(Debug, Serialize, Default)]
pub struct SavedTab {
    pub guid: String,
    pub group_guid: Option<String>,
    pub url: Option<String>,
    pub title: Option<String>,
    pub position: Option<u64>,
    pub created: Option<String>,
    pub updated: Option<String>,
    pub decoded: Value,
}

#[derive(Debug, Serialize, Default)]
pub struct SavedGroups {
    pub groups: Vec<SavedGroup>,
    /// Tabs whose group record was not found.
    pub orphan_tabs: Vec<SavedTab>,
    /// Every key with the tab-group prefixes, verbatim (key + base64 value), for lossless re-decoding.
    pub raw_entries: Vec<RawEntry>,
    /// Counts of key prefixes present in the store (to spot other interesting data types).
    pub key_prefixes: std::collections::BTreeMap<String, usize>,
}

#[derive(Debug, Serialize)]
pub struct RawEntry {
    pub key: String,
    pub value_b64: String,
}

fn is_guid(s: &str) -> bool {
    s.len() == 36 && s.chars().filter(|c| *c == '-').count() == 4
}

/// Find the `SavedTabGroupSpecifics` object: field 1 is a GUID string and field 4 or 5 a message.
fn find_specifics(v: &Value) -> Option<&Value> {
    let obj = v.as_object()?;
    if obj.get("1").and_then(Value::as_str).is_some_and(is_guid) && (obj.get("4").is_some_and(Value::is_object) || obj.get("5").is_some_and(Value::is_object)) {
        return Some(v);
    }
    obj.values().filter(|x| x.is_object()).find_map(find_specifics)
}

fn s(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(Value::as_str).map(str::to_string)
}

fn u(v: &Value, k: &str) -> Option<u64> {
    v.get(k).and_then(Value::as_u64)
}

fn time(v: &Value, k: &str) -> Option<String> {
    u(v, k).and_then(|t| webkit_micros_to_iso(t as i64))
}

pub fn interpret(entries: &[(String, Vec<u8>)]) -> SavedGroups {
    let mut out = SavedGroups::default();
    let mut tabs = Vec::new();
    for (key, value) in entries {
        if !key.starts_with("saved_tab_group-dt-") {
            continue;
        }
        let decoded = decode_to_json(value);
        let Some(spec) = find_specifics(&decoded) else {
            out.orphan_tabs.push(SavedTab { guid: key.clone(), decoded, ..Default::default() });
            continue;
        };
        let guid = s(spec, "1").unwrap_or_default();
        if let Some(g) = spec.get("4") {
            out.groups.push(SavedGroup {
                guid,
                title: s(g, "2"),
                color: u(g, "3"),
                created: time(spec, "2"),
                updated: time(spec, "3"),
                tabs: Vec::new(),
                decoded: decoded.clone(),
            });
        } else if let Some(t) = spec.get("5") {
            // SavedTabGroupTab: group_guid=1, position=2, url=3, title=4.
            tabs.push(SavedTab {
                guid,
                group_guid: s(t, "1"),
                position: u(t, "2"),
                url: s(t, "3"),
                title: s(t, "4"),
                created: time(spec, "2"),
                updated: time(spec, "3"),
                decoded: decoded.clone(),
            });
        }
    }
    tabs.sort_by_key(|t| t.position.unwrap_or(u64::MAX));
    for t in tabs {
        match out.groups.iter_mut().find(|g| Some(&g.guid) == t.group_guid.as_ref()) {
            Some(g) => g.tabs.push(t),
            None => out.orphan_tabs.push(t),
        }
    }
    out
}

fn copy_dir(src: &Path, dst: &Path) -> Result<()> {
    std::fs::create_dir_all(dst)?;
    for e in std::fs::read_dir(src)? {
        let e = e?;
        if e.path().is_file() && e.file_name() != "LOCK" {
            std::fs::copy(e.path(), dst.join(e.file_name()))?;
        }
    }
    Ok(())
}

/// Read all entries from a LevelDB directory. The directory is copied to a scratch location first
/// because opening a LevelDB may write to it (log recovery), and the source must stay untouched.
pub fn read_leveldb(dir: &Path, scratch: &Path) -> Result<Vec<(String, Vec<u8>)>> {
    copy_dir(dir, scratch).context("copy leveldb to scratch")?;
    let opts = Options { create_if_missing: false, ..Default::default() };
    let mut db = DB::open(scratch, opts).map_err(|e| anyhow::anyhow!("open leveldb: {e}"))?;
    let mut it = db.new_iter().map_err(|e| anyhow::anyhow!("iterate leveldb: {e}"))?;
    let mut out = Vec::new();
    while let Some((k, v)) = it.next() {
        out.push((String::from_utf8_lossy(&k).into_owned(), v.to_vec()));
    }
    Ok(out)
}

pub fn extract(entries: &[(String, Vec<u8>)]) -> SavedGroups {
    let mut out = interpret(entries);
    for (k, v) in entries {
        let prefix = k.split(['-', ':']).next().unwrap_or("").to_string();
        *out.key_prefixes.entry(prefix).or_default() += 1;
        if k.starts_with("saved_tab_group") || k.starts_with("shared_tab_group") {
            out.raw_entries.push(RawEntry { key: k.clone(), value_b64: base64::engine::general_purpose::STANDARD.encode(v) });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ld(field: u8, data: &[u8]) -> Vec<u8> {
        let mut v = vec![(field << 3) | 2, data.len() as u8];
        v.extend(data);
        v
    }
    fn vi(field: u8, x: u8) -> Vec<u8> {
        vec![field << 3, x]
    }

    #[test]
    fn interprets_groups_and_tabs() {
        let g_guid = "11111111-2222-3333-4444-555555555555";
        let t_guid = "aaaaaaaa-2222-3333-4444-555555555555";
        let mut group = ld(1, g_guid.as_bytes());
        group.extend(ld(4, &[ld(2, b"job"), vi(3, 4)].concat()));
        let mut tab = ld(1, t_guid.as_bytes());
        tab.extend(ld(5, &[ld(1, g_guid.as_bytes()), vi(2, 0), ld(3, b"https://x/"), ld(4, b"X")].concat()));
        // Wrapped in an outer message (field 1) like SavedTabGroupData.
        let wrapped_tab = ld(1, &tab);
        let entries = vec![
            (format!("saved_tab_group-dt-{g_guid}"), group),
            (format!("saved_tab_group-dt-{t_guid}"), wrapped_tab),
            ("bookmarks-dt-1".to_string(), vec![1]),
        ];
        let sg = extract(&entries);
        assert_eq!(sg.groups.len(), 1);
        assert_eq!(sg.groups[0].title.as_deref(), Some("job"));
        assert_eq!(sg.groups[0].color, Some(4));
        assert_eq!(sg.groups[0].tabs.len(), 1);
        assert_eq!(sg.groups[0].tabs[0].url.as_deref(), Some("https://x/"));
        assert_eq!(sg.raw_entries.len(), 2);
        assert_eq!(sg.key_prefixes["bookmarks"], 1);
    }
}
}

pub mod history {
//! `History` SQLite: every column of `urls` and `visits` as JSON lines.

use crate::time::webkit_micros_to_iso;
use anyhow::Result;
use base64::Engine;
use rusqlite::{Connection, OpenFlags, types::ValueRef};
use serde_json::{Map, Value};
use std::io::Write;
use std::path::Path;

/// Columns holding Chrome timestamps; an `_iso` sibling is added for each.
const TIME_COLUMNS: [&str; 6] = ["last_visit_time", "visit_time", "start_time", "end_time", "last_access_time", "time_slot"];

/// Open read-only and immutable so SQLite never writes next to the archived copy.
pub fn open(path: &Path) -> Result<Connection> {
    let uri = format!("file:{}?immutable=1", path.to_string_lossy().replace('\\', "/"));
    Ok(Connection::open_with_flags(uri, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI)?)
}

pub fn tables(conn: &Connection) -> Result<Vec<String>> {
    let mut st = conn.prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")?;
    let names = st.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(names)
}

/// Stream `SELECT * FROM table` to JSON lines; returns the row count.
pub fn export_table(conn: &Connection, table: &str, out: &mut impl Write) -> Result<usize> {
    let mut st = conn.prepare(&format!("SELECT * FROM \"{}\"", table.replace('"', "\"\"")))?;
    let cols: Vec<String> = st.column_names().into_iter().map(|s| s.to_string()).collect();
    let mut rows = st.query([])?;
    let mut n = 0;
    while let Some(row) = rows.next()? {
        let mut m = Map::new();
        for (i, c) in cols.iter().enumerate() {
            let v = match row.get_ref(i)? {
                ValueRef::Null => Value::Null,
                ValueRef::Integer(x) => {
                    if TIME_COLUMNS.contains(&c.as_str()) {
                        if let Some(iso) = webkit_micros_to_iso(x) {
                            m.insert(format!("{c}_iso"), Value::String(iso));
                        }
                    }
                    Value::from(x)
                }
                ValueRef::Real(x) => Value::from(x),
                ValueRef::Text(t) => Value::String(String::from_utf8_lossy(t).into_owned()),
                ValueRef::Blob(b) => Value::String(base64::engine::general_purpose::STANDARD.encode(b)),
            };
            m.insert(c.clone(), v);
        }
        serde_json::to_writer(&mut *out, &Value::Object(m))?;
        out.write_all(b"\n")?;
        n += 1;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_rows_with_iso_times() {
        let dir = crate::testdir::tempdir().unwrap();
        let db = dir.path().join("History");
        {
            let c = Connection::open(&db).unwrap();
            c.execute_batch(
                "CREATE TABLE urls(id INTEGER PRIMARY KEY, url TEXT, title TEXT, last_visit_time INTEGER, favicon BLOB);
                 INSERT INTO urls VALUES(1,'https://a/','A',13408803687298281, x'0102');",
            )
            .unwrap();
        }
        let c = open(&db).unwrap();
        assert_eq!(tables(&c).unwrap(), vec!["urls"]);
        let mut buf = Vec::new();
        assert_eq!(export_table(&c, "urls", &mut buf).unwrap(), 1);
        let v: Value = serde_json::from_slice(&buf).unwrap();
        assert_eq!(v["url"], "https://a/");
        assert_eq!(v["last_visit_time_iso"], "2025-11-28T11:41:27.298281Z");
        assert_eq!(v["favicon"], "AQI=");
    }
}
}

pub mod importer {
//! Orchestrates one import: archive raw files, then decode each part per profile.
//! A failure in one part is recorded in the manifest and never aborts the others.

use crate::archive::{self, ArchivedFile, Status};
use crate::profiles::{self, Profile};
use crate::{bookmarks, history, saved_groups, session, tab_restore};
use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::{Value, json};
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

pub struct ImportOptions {
    pub user_data: PathBuf,
    pub out_root: PathBuf,
    pub only_profiles: Vec<String>,
    pub keep_page_state: bool,
    /// Where decoded JSON goes (`<root>/<stamp>/profiles/`); None keeps it next to raw/ in the snapshot.
    pub decoded_root: Option<PathBuf>,
}

#[derive(Serialize)]
pub struct Manifest {
    pub tool: &'static str,
    pub version: &'static str,
    pub created: String,
    pub browser: &'static str,
    /// Machine the import ran on; synced devices with this name are this computer's own synced copy.
    pub host: String,
    pub user_data: String,
    pub local_state: ArchivedFile,
    pub profiles: Vec<ProfileReport>,
}

#[derive(Serialize)]
pub struct ProfileReport {
    pub profile: Profile,
    pub files: Vec<ArchivedFile>,
    pub summary: serde_json::Map<String, Value>,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
}

fn write_json(path: &Path, v: &impl Serialize) -> Result<()> {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p)?;
    }
    let mut w = BufWriter::new(File::create(path)?);
    serde_json::to_writer_pretty(&mut w, v)?;
    w.flush()?;
    Ok(())
}

fn write_jsonl<T: Serialize>(path: &Path, items: impl IntoIterator<Item = T>) -> Result<usize> {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p)?;
    }
    let mut w = BufWriter::new(File::create(path)?);
    let mut n = 0;
    for it in items {
        serde_json::to_writer(&mut w, &it)?;
        w.write_all(b"\n")?;
        n += 1;
    }
    w.flush()?;
    Ok(n)
}

/// `Session_13440360558558714` -> 13440360558558714 (creation time) for ordering.
fn file_stamp(rel: &str) -> i64 {
    rel.rsplit('_').next().and_then(|s| s.parse().ok()).unwrap_or(0)
}

pub fn host_name() -> String {
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_default()
}

pub fn run(opts: &ImportOptions) -> Result<PathBuf> {
    let stamp = chrono::Local::now().format("%Y-%m-%dT%H-%M-%S").to_string();
    let snap = opts.out_root.join(&stamp);
    let raw = snap.join("raw");
    fs::create_dir_all(&raw).with_context(|| format!("create {}", raw.display()))?;

    let local_state_file = archive::archive_file(&opts.user_data, "Local State", &raw);
    let local_state: Option<Value> = fs::read(raw.join("Local State")).ok().and_then(|b| serde_json::from_slice(&b).ok());
    let mut profile_list = profiles::discover(&opts.user_data, local_state.as_ref());
    if !opts.only_profiles.is_empty() {
        profile_list.retain(|p| opts.only_profiles.iter().any(|o| o == &p.dir || Some(o) == p.name.as_ref()));
    }

    let decoded = opts.decoded_root.as_ref().map(|d| d.join(&stamp)).unwrap_or_else(|| snap.clone());
    let mut reports = Vec::new();
    for p in profile_list {
        eprintln!("ownurls: importing profile {} ({})", p.dir, p.name.as_deref().unwrap_or("?"));
        let report = import_profile(opts, &raw, &decoded, p);
        reports.push(report);
    }

    let manifest = Manifest {
        tool: "ownurls",
        version: crate::VERSION,
        created: chrono::Utc::now().to_rfc3339(),
        browser: "chrome",
        host: host_name(),
        user_data: opts.user_data.to_string_lossy().into_owned(),
        local_state: local_state_file,
        profiles: reports,
    };
    write_json(&snap.join("manifest.json"), &manifest)?;
    if decoded != snap {
        write_json(&decoded.join("manifest.json"), &manifest)?;
        fs::write(decoded.join(".complete"), b"")?;
    }
    Ok(snap)
}

fn import_profile(opts: &ImportOptions, raw: &Path, decoded: &Path, profile: Profile) -> ProfileReport {
    let mut r = ProfileReport { profile, files: Vec::new(), summary: Default::default(), warnings: Vec::new(), errors: Vec::new() };
    let dir = r.profile.dir.clone();
    if !r.profile.exists_on_disk {
        r.warnings.push("profile listed in Local State but directory is missing".into());
    }

    // 1. Raw archive first: everything below decodes from these copies.
    for item in archive::PROFILE_ITEMS {
        let rel_item = format!("{dir}/{item}");
        let files = if item.ends_with("LevelDB") && opts.user_data.join(&rel_item).is_dir() {
            let (files, attempts, stable) = archive::archive_dir_consistent(&opts.user_data, &rel_item, raw, 8);
            if !stable {
                r.warnings.push(format!("{rel_item} kept changing during {attempts} copy attempts; copy may be inconsistent"));
            } else if attempts > 1 {
                r.warnings.push(format!("{rel_item} copied consistently after {attempts} attempts"));
            }
            files
        } else {
            archive::expand(&opts.user_data, &rel_item).iter().map(|rel| archive::archive_file(&opts.user_data, rel, raw)).collect()
        };
        for f in files {
            // LevelDB's LOCK file is always held by Chrome and carries no data.
            if f.status == Status::Locked && !f.path.ends_with("/LOCK") {
                r.warnings.push(format!("{} is locked by running Chrome; close Chrome (or use a shadow copy) to capture it", f.path));
            }
            r.files.push(f);
        }
    }
    let copied: Vec<String> = r.files.iter().filter(|f| f.status == Status::Copied).map(|f| f.path.clone()).collect();
    let profile_json = serde_json::to_value(&r.profile).unwrap_or(Value::Null);
    let d = decode_profile(raw, decoded, &dir, &profile_json, &copied, opts.keep_page_state);
    r.summary = d.summary;
    r.errors.extend(d.errors);
    r
}

pub struct Decoded {
    pub summary: serde_json::Map<String, Value>,
    pub errors: Vec<String>,
}

/// Decode one profile's archived raw files into `<decoded>/profiles/<dir>/`. Reads only `raw` (a
/// directory laid out like the Chrome user-data dir) and the list of files that were copied, so it
/// runs the same at import time and later from the stored raw files (the decoded JSON is derived).
pub fn decode_profile(raw: &Path, decoded: &Path, dir: &str, profile: &Value, copied_files: &[String], keep_page_state: bool) -> Decoded {
    let mut summary = serde_json::Map::new();
    let mut errors: Vec<String> = Vec::new();
    let out = decoded.join("profiles").join(dir);
    let _ = fs::create_dir_all(&out);
    write_json(&out.join("profile.json"), profile).unwrap_or_else(|e| errors.push(format!("profile.json: {e:#}")));
    let copied = |prefix: &str| -> Vec<String> { copied_files.iter().filter(|p| p.starts_with(prefix)).cloned().collect() };


    // 2. Sessions (open windows, groups, tabs, navigation history).
    let mut session_files = copied(&format!("{dir}/Sessions/Session_"));
    session_files.sort_by_key(|p| file_stamp(p));
    let mut latest_session: Option<session::SessionSnapshot> = None;
    let mut session_summaries = Vec::new();
    for rel in &session_files {
        let name = rel.rsplit('/').next().unwrap();
        match fs::read(raw.join(rel)).map_err(anyhow::Error::from).and_then(|b| session::decode(rel, &b, keep_page_state)) {
            Ok(s) => {
                session_summaries.push(json!({"file": rel, "counts": &s.counts, "unknown_commands": s.unknown_commands.len(), "decode_errors": s.decode_errors.len()}));
                if let Err(e) = write_json(&out.join("sessions").join(format!("{name}.json")), &s) {
                    errors.push(format!("{rel}: {e:#}"));
                }
                latest_session = Some(s);
            }
            Err(e) => errors.push(format!("{rel}: {e:#}")),
        }
    }
    summary.insert("sessions".into(), Value::Array(session_summaries));
    if let Some(s) = &latest_session {
        let rows = s.windows.iter().flat_map(|w| {
            w.tabs.iter().map(move |t| {
                let group = t.group.as_ref().and_then(|g| w.tab_groups.iter().find(|x| &x.token == g));
                json!({
                    "session_file": s.source_file,
                    "window_id": w.id,
                    "tab_index": t.index_in_window,
                    "pinned": t.pinned,
                    "group_title": group.and_then(|g| g.title.clone()),
                    "group_color": group.and_then(|g| g.color_name.clone()),
                    "current_url": t.current_url(),
                    "current_navigation_index": t.current_navigation_index,
                    "last_active_time": t.last_active_time,
                    "history": t.navigations.iter().map(|n| json!({"index": n.index, "time": n.timestamp, "url": n.url, "title": n.title})).collect::<Vec<_>>(),
                })
            })
        });
        match write_jsonl(&out.join("open_tabs.jsonl"), rows) {
            Ok(n) => {
                summary.insert("open_tabs_from".into(), json!(s.source_file));
                summary.insert("open_tabs".into(), json!(n));
            }
            Err(e) => errors.push(format!("open_tabs.jsonl: {e:#}")),
        }
    }

    // 3. Recently closed (Tabs_*).
    let mut tab_files = copied(&format!("{dir}/Sessions/Tabs_"));
    tab_files.sort_by_key(|p| file_stamp(p));
    let mut closed_summaries = Vec::new();
    for rel in &tab_files {
        let name = rel.rsplit('/').next().unwrap();
        match fs::read(raw.join(rel)).map_err(anyhow::Error::from).and_then(|b| tab_restore::decode(rel, &b, keep_page_state)) {
            Ok(t) => {
                closed_summaries.push(json!({"file": rel, "entries": t.entries.len(), "unknown_commands": t.unknown_commands.len(), "decode_errors": t.decode_errors.len()}));
                if let Err(e) = write_json(&out.join("recently_closed").join(format!("{name}.json")), &t) {
                    errors.push(format!("{rel}: {e:#}"));
                }
            }
            Err(e) => errors.push(format!("{rel}: {e:#}")),
        }
    }
    summary.insert("recently_closed".into(), Value::Array(closed_summaries));

    // 4. Bookmarks.
    let bm = format!("{dir}/Bookmarks");
    if copied(&bm).iter().any(|p| p == &bm) {
        match fs::read(raw.join(&bm)).map_err(anyhow::Error::from).and_then(|b| bookmarks::parse(&b)) {
            Ok(b) => {
                let res = write_json(&out.join("bookmarks.json"), &b.tree).and_then(|_| write_jsonl(&out.join("bookmarks_flat.jsonl"), &b.flat));
                match res {
                    Ok(n) => {
                        summary.insert("bookmarks".into(), json!({"urls": n, "folders": b.folders}));
                    }
                    Err(e) => errors.push(format!("bookmarks: {e:#}")),
                }
            }
            Err(e) => errors.push(format!("bookmarks: {e:#}")),
        }
    }

    // 5. Saved / closed tab groups.
    let ldb = format!("{dir}/Sync Data/LevelDB");
    if !copied(&ldb).is_empty() {
        // Unique per decode: several imports may decode the same profile at once.
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let scratch = std::env::temp_dir().join(format!("ownurls-ldb-{}-{n}-{}", std::process::id(), dir.replace(' ', "_")));
        let _ = fs::remove_dir_all(&scratch);
        match saved_groups::read_leveldb(&raw.join(&ldb), &scratch) {
            Ok(entries) => {
                let sg = saved_groups::extract(&entries);
                summary.insert(
                    "saved_tab_groups".into(),
                    json!({"groups": sg.groups.len(), "tabs": sg.groups.iter().map(|g| g.tabs.len()).sum::<usize>(), "orphan_tabs": sg.orphan_tabs.len()}),
                );
                write_json(&out.join("saved_tab_groups.json"), &sg).unwrap_or_else(|e| errors.push(format!("saved_tab_groups: {e:#}")));
                // Other URL-bearing sync types (other devices' tabs, reading list, sent tabs), decoded schema-less.
                let other = entries
                    .iter()
                    .filter(|(k, _)| ["sessions-dt-", "reading_list-dt-", "send_tab_to_self-dt-"].iter().any(|p| k.starts_with(p)))
                    .map(|(k, v)| json!({"key": k, "decoded": crate::protobuf::decode_to_json(v)}));
                match write_jsonl(&out.join("sync_url_entries.jsonl"), other) {
                    Ok(n) => {
                        summary.insert("sync_url_entries".into(), json!(n));
                    }
                    Err(e) => errors.push(format!("sync_url_entries: {e:#}")),
                }
            }
            Err(e) => errors.push(format!("{ldb}: {e:#}")),
        }
        let _ = fs::remove_dir_all(&scratch);
    }

    // 6. SQLite databases: every table as JSON lines (<prefix>_<table>.jsonl).
    //    History: urls, visits, searches typed, downloads, segments, journeys/clusters, annotations...
    for (file, prefix, skip) in [("History", "history", &[][..]), ("Shortcuts", "shortcuts", &[][..]), ("Top Sites", "topsites", &[][..]), ("Favicons", "favicons", &["favicon_bitmaps"][..])] {
        let rel = format!("{dir}/{file}");
        if !copied(&rel).iter().any(|p| p == &rel) {
            continue;
        }
        let res = (|| -> Result<Value> {
            let conn = history::open(&raw.join(&rel))?;
            let mut counts = serde_json::Map::new();
            for table in history::tables(&conn)? {
                if skip.contains(&table.as_str()) || table == "sqlite_sequence" {
                    continue;
                }
                let mut w = BufWriter::new(File::create(out.join(format!("{prefix}_{table}.jsonl")))?);
                counts.insert(table.clone(), json!(history::export_table(&conn, &table, &mut w)?));
                w.flush()?;
            }
            Ok(Value::Object(counts))
        })();
        match res {
            Ok(v) => {
                summary.insert(prefix.into(), v);
            }
            Err(e) => errors.push(format!("{prefix}: {e:#}")),
        }
    }
    Decoded { summary, errors }
}
}

/// Self-cleaning temporary directory for tests (std-only replacement for the tempfile crate).
#[cfg(test)]
pub mod testdir {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    pub struct TempDir(PathBuf);

    impl TempDir {
        pub fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    pub fn tempdir() -> std::io::Result<TempDir> {
        static N: AtomicUsize = AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!("ownurls-test-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        std::fs::create_dir_all(&p)?;
        Ok(TempDir(p))
    }
}

pub mod space {
//! A space: a folder that accumulates imported data sources and a derived, rebuildable index.
//!
//! ```text
//! <space>/data/space.json                                (XDG "data": back this up)
//! <space>/data/sources/chrome/<stamp>/manifest.json     one Chrome import: every file with size + sha256
//! <space>/data/sources/chrome/<stamp>/raw/**.zst         its raw files, Chrome's layout, each zstd-compressed
//! <space>/cache/decoded/chrome/<stamp>/                  decoded JSON (newest import; regenerated)
//! <space>/data/sources/session-buddy/<sha12>-<name>/     one Session Buddy backup (verbatim, .zst)
//! <space>/cache/index.sqlite                             (XDG "cache") derived; `space reindex` rebuilds it
//! <space>/cache/tree.json                                derived view of the index
//! ```
//!
//! `data/` only grows (imports append; only gc rewrites, by linking/compressing), so it can be copied
//! with rsync or robocopy at any time except during gc. `cache/` is never backed up.
//!
//! Every source is kept byte-for-byte; the index is only a view. "Moments" are what was open at a
//! point in time (Chrome session files, Session Buddy snapshots and collections) in one format.

use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS sources(id TEXT PRIMARY KEY, kind TEXT, label TEXT, imported_at TEXT, origin TEXT, sha256 TEXT, stats TEXT);
CREATE TABLE IF NOT EXISTS moments(id INTEGER PRIMARY KEY, ext_id TEXT UNIQUE, source_id TEXT, source_kind TEXT, time TEXT, type TEXT, title TEXT, windows INTEGER, tabs INTEGER, data TEXT);
CREATE INDEX IF NOT EXISTS moments_time ON moments(time);
CREATE TABLE IF NOT EXISTS items(id INTEGER PRIMARY KEY, source_id TEXT, source_kind TEXT, kind TEXT, url TEXT, title TEXT, time TEXT, first_seen TEXT, last_seen TEXT, seen INTEGER, context TEXT, moment_id INTEGER, data TEXT);
CREATE INDEX IF NOT EXISTS items_url ON items(url);
CREATE UNIQUE INDEX IF NOT EXISTS items_identical ON items(kind, url, title, coalesce(time, ''), context);
CREATE INDEX IF NOT EXISTS items_kind_time ON items(kind, time);
CREATE TABLE IF NOT EXISTS visits(profile TEXT, time INTEGER, url TEXT, title TEXT, transition INTEGER, device TEXT, source_id TEXT,
  visit_id INTEGER, tab_id INTEGER, window_id INTEGER, foreground_ms INTEGER, response_code INTEGER, language TEXT, search_terms TEXT, alt_title TEXT, related_searches TEXT,
  UNIQUE(profile, visit_id, time, url));
CREATE TABLE IF NOT EXISTS journeys(profile TEXT, cluster_id INTEGER, keywords TEXT, UNIQUE(profile, cluster_id));
CREATE TABLE IF NOT EXISTS journey_visits(profile TEXT, cluster_id INTEGER, visit_id INTEGER, time INTEGER, url TEXT, display TEXT, engagement REAL, UNIQUE(profile, cluster_id, visit_id));
CREATE INDEX IF NOT EXISTS visits_time ON visits(profile, time);
CREATE INDEX IF NOT EXISTS visits_visit_id ON visits(profile, visit_id);
CREATE INDEX IF NOT EXISTS visits_tab ON visits(profile, window_id, tab_id, time);
-- Identical records are stored once (the base, items/moments.source_id); every other source that
-- held the same record is a mirror, recorded here so nothing is silently collapsed.
CREATE TABLE IF NOT EXISTS mirrors(tbl TEXT, row_id INTEGER, source_id TEXT, PRIMARY KEY(tbl, row_id, source_id)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS mirrors_source ON mirrors(source_id, tbl);
-- Byte-identical files under sources/: marked by `space gc --mark`, hard-linked by `space gc`.
CREATE TABLE IF NOT EXISTS file_dups(path TEXT PRIMARY KEY, source_id TEXT, base_path TEXT, base_source TEXT, size INTEGER, sha256 TEXT, linked INTEGER, marked_at TEXT);
CREATE VIRTUAL TABLE IF NOT EXISTS items_fts USING fts5(url, title, context, content='items', content_rowid='id', tokenize='unicode61 remove_diacritics 2');
"#;

/// Moment model shared by every source.
#[derive(Debug, Serialize, Deserialize, Default, Clone)]
pub struct MWindow {
    pub id: String,
    /// Window name set by the user (Chrome "Name window...", Session Buddy folder title).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub state: Option<String>,
    pub groups: Vec<MGroup>,
    pub tabs: Vec<MTab>,
}

#[derive(Debug, Serialize, Deserialize, Default, Clone)]
pub struct MGroup {
    pub id: String,
    pub title: Option<String>,
    pub color: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Default, Clone)]
pub struct MTab {
    pub url: String,
    pub title: String,
    pub group: Option<String>,
    pub pinned: bool,
    pub active: bool,
    /// When the user last switched to the tab (Chrome session files), if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_active: Option<String>,
    /// Back/forward list when the source has it (Chrome); `current` marks the shown entry.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<MNav>,
}

#[derive(Debug, Serialize, Deserialize, Default, Clone)]
pub struct MNav {
    pub time: Option<String>,
    pub url: String,
    pub title: String,
    pub current: bool,
    /// Older entry rebuilt from the History visit graph (Chrome keeps only ~7 entries per tab on disk).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub recovered: bool,
    #[serde(skip)]
    pub raw_time: Option<i64>,
}

pub struct Space {
    pub root: PathBuf,
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn ms_to_iso(ms: i64) -> Option<String> {
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms).map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
}

#[derive(Default, Debug, Serialize)]
pub struct Stats {
    pub moments: i64,
    pub items: i64,
    pub sources: i64,
}

/// Where a rebuild of the index is: steps are the sources, then the url summary.
pub struct Progress {
    pub done: usize,
    pub total: usize,
    pub current: String,
    pub started: std::time::Instant,
    /// Size of the steps done and of all steps (bytes on disk of each source): the estimate weighs
    /// a big Chrome import more than a small Session Buddy file. 0 total: count steps instead.
    pub done_bytes: u64,
    pub total_bytes: u64,
}

impl Progress {
    pub fn finished(&self) -> bool {
        self.done >= self.total
    }

    /// "indexing 5/43 chrome/...; 1m10s so far, about 4m left". The estimate is the average time
    /// per step so far times the steps left, so it starts rough and improves with each source.
    pub fn line(&self) -> String {
        let elapsed = self.started.elapsed().as_secs();
        if self.finished() {
            return format!("index rebuilt: {} steps in {}", self.total, fmt_secs(elapsed));
        }
        let left = if self.done == 0 {
            "estimating the time left after the first source".to_string()
        } else {
            let left = if self.total_bytes > 0 && self.done_bytes > 0 {
                elapsed as f64 * (self.total_bytes - self.done_bytes) as f64 / self.done_bytes as f64
            } else {
                elapsed as f64 * (self.total - self.done) as f64 / self.done as f64
            };
            format!("about {} left", fmt_secs(left as u64))
        };
        format!("rebuilding the index {}/{}: {}; {} so far, {left}", self.done + 1, self.total, self.current, fmt_secs(elapsed))
    }
}

impl Progress {
    /// The same for a tray tooltip (127 characters): the estimate first, the long source name last.
    pub fn short(&self) -> String {
        let elapsed = self.started.elapsed().as_secs();
        if self.finished() {
            return format!("index rebuilt in {}", fmt_secs(elapsed));
        }
        let left = if self.total_bytes > 0 && self.done_bytes > 0 {
            format!("about {} left", fmt_secs((elapsed as f64 * (self.total_bytes - self.done_bytes) as f64 / self.done_bytes as f64) as u64))
        } else {
            "estimating".to_string()
        };
        format!("indexing {}/{}, {left} · {}", self.done + 1, self.total, self.current)
    }
}

fn fmt_secs(s: u64) -> String {
    if s < 60 { format!("{s}s") } else { format!("{}m{:02}s", s / 60, s % 60) }
}

struct ItemRow<'a> {
    kind: &'a str,
    url: &'a str,
    title: &'a str,
    time: Option<&'a str>,
    context: &'a str,
    moment: Option<i64>,
    data: Option<String>,
}

fn insert_item(c: &Connection, source: &str, source_kind: &str, r: ItemRow) -> Result<()> {
    if r.url.is_empty() {
        return Ok(());
    }
    let n = c
        .prepare_cached("INSERT OR IGNORE INTO items(source_id, source_kind, kind, url, title, time, first_seen, last_seen, seen, context, moment_id, data) VALUES(?1,?2,?3,?4,?5,?6,?6,?6,1,?7,?8,?9)")?
        .execute(params![source, source_kind, r.kind, r.url, r.title, r.time, r.context, r.moment, r.data])?;
    if n == 0 {
        let base: Option<(i64, String)> = c
            .prepare_cached("SELECT id, source_id FROM items WHERE kind=?1 AND url=?2 AND title=?3 AND coalesce(time,'')=coalesce(?4,'') AND context=?5")?
            .query_row(params![r.kind, r.url, r.title, r.time, r.context], |x| Ok((x.get(0)?, x.get(1)?)))
            .optional()?;
        if let Some((id, base_source)) = base {
            add_mirror(c, "items", id, &base_source, source)?;
        }
    }
    Ok(())
}

fn add_mirror(c: &Connection, tbl: &str, row_id: i64, base_source: &str, source: &str) -> Result<()> {
    if base_source != source {
        c.prepare_cached("INSERT OR IGNORE INTO mirrors(tbl, row_id, source_id) VALUES(?1,?2,?3)")?.execute(params![tbl, row_id, source])?;
    }
    Ok(())
}

fn insert_moment(c: &Connection, ext_id: &str, source: &str, source_kind: &str, time: Option<&str>, ty: &str, title: &str, windows: &[MWindow]) -> Result<Option<i64>> {
    let tabs: usize = windows.iter().map(|w| w.tabs.len()).sum();
    let data = serde_json::to_string(windows)?;
    let n = c
        .prepare_cached("INSERT OR IGNORE INTO moments(ext_id, source_id, source_kind, time, type, title, windows, tabs, data) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)")?
        .execute(params![ext_id, source, source_kind, time, ty, title, windows.len() as i64, tabs as i64, data])?;
    if n == 0 {
        let base: Option<(i64, String, String)> =
            c.prepare_cached("SELECT id, source_id, data FROM moments WHERE ext_id=?1")?.query_row([ext_id], |x| Ok((x.get(0)?, x.get(1)?, x.get(2)?))).optional()?;
        if let Some((id, base_source, stored)) = base {
            if stored == data {
                add_mirror(c, "moments", id, &base_source, source)?;
            } else if base_source != source {
                // Same id but other content (e.g. a synced device state rebuilt with more recovered
                // history) is not a duplicate: keep it as a variant moment and note it against the base.
                add_mirror(c, "moments_differs", id, &base_source, source)?;
                return insert_moment(c, &format!("{ext_id}@{source}"), source, source_kind, time, ty, title, windows);
            }
        }
    }
    Ok((n == 1).then(|| c.last_insert_rowid()))
}

// ---------- Session Buddy (nxs.json.v2, and v1 from Session Buddy 3) ----------

#[derive(Deserialize)]
struct SbFile {
    #[serde(default)]
    format: Option<String>,
    #[serde(default)]
    collections: Vec<SbCollection>,
    #[serde(default)]
    history: Vec<SbSnapshot>,
    /// nxs.json.v1 (Session Buddy 3, until about 2019): one list of saved, previous and current
    /// sessions; `read_sb` maps saved ones to collections and the others to history snapshots.
    #[serde(default)]
    sessions: Vec<SbV1Session>,
}

#[derive(Deserialize)]
struct SbV1Session {
    #[serde(rename = "type", default)]
    ty: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    id: Value,
    /// Stable across backups for the same saved session.
    #[serde(default)]
    gid: Option<String>,
    #[serde(default)]
    generated: Option<String>,
    #[serde(default)]
    created: Option<String>,
    #[serde(default)]
    windows: Vec<SbWindow>,
}

fn iso_ms(s: Option<&str>) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(s?).ok().map(|t| t.timestamp_millis())
}

/// v1 sessions in the v2 model: saved -> collections, previous/current -> history snapshots
/// ("v1-previous", "v1-current"); ids are the stable gid when there is one.
fn sb_v1_into_v2(sb: &mut SbFile) {
    for s in std::mem::take(&mut sb.sessions) {
        let id = s.gid.clone().filter(|g| !g.is_empty()).unwrap_or_else(|| id_str(&s.id));
        let ty = s.ty.as_deref().unwrap_or("session");
        if ty == "saved" {
            let created = iso_ms(s.created.as_deref()).or(iso_ms(s.generated.as_deref()));
            sb.collections.push(SbCollection { id, created, title: s.name.clone(), folders: s.windows });
        } else {
            let created = iso_ms(s.generated.as_deref()).or(iso_ms(s.created.as_deref()));
            sb.history.push(SbSnapshot { id: Value::String(id), created, ty: Some(format!("v1-{ty}")), windows: s.windows });
        }
    }
}

#[derive(Deserialize)]
struct SbCollection {
    id: String,
    #[serde(default)]
    created: Option<i64>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    folders: Vec<SbWindow>,
}

#[derive(Deserialize)]
struct SbSnapshot {
    id: Value,
    /// Some 2024 exports omit it; their numeric ids are then the creation time in ms.
    #[serde(default)]
    created: Option<i64>,
    #[serde(rename = "type", default)]
    ty: Option<String>,
    #[serde(default)]
    windows: Vec<SbWindow>,
}

#[derive(Deserialize)]
struct SbWindow {
    #[serde(default)]
    id: Value,
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default, alias = "links")]
    tabs: Vec<SbTab>,
}

#[derive(Deserialize)]
struct SbTab {
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(rename = "groupId", default)]
    group_id: Option<i64>,
    #[serde(default)]
    active: Option<bool>,
    #[serde(default)]
    pinned: Option<bool>,
}

fn id_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn sb_windows(ws: &[SbWindow]) -> Vec<MWindow> {
    ws.iter()
        .map(|w| {
            let mut groups: Vec<MGroup> = Vec::new();
            let tabs = w
                .tabs
                .iter()
                .map(|t| {
                    let group = t.group_id.filter(|g| *g >= 0).map(|g| g.to_string());
                    if let Some(g) = &group {
                        if !groups.iter().any(|x| &x.id == g) {
                            groups.push(MGroup { id: g.clone(), title: None, color: None });
                        }
                    }
                    MTab {
                        url: t.url.clone().unwrap_or_default(),
                        title: t.title.clone().unwrap_or_default(),
                        group,
                        pinned: t.pinned.unwrap_or(false),
                        active: t.active.unwrap_or(false),
                        last_active: None,
                        history: Vec::new(),
                    }
                })
                .collect();
            MWindow { id: id_str(&w.id), name: w.title.clone().filter(|t| !t.is_empty()), state: w.state.clone(), groups, tabs }
        })
        .collect()
}

fn read_sb(path: &Path) -> Result<SbFile> {
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut open_archived(path)?, &mut bytes).with_context(|| format!("read {}", path.display()))?;
    // Some v1 backups start with one or two UTF-8 byte order marks.
    let mut body: &[u8] = &bytes;
    while let Some(rest) = body.strip_prefix(b"\xEF\xBB\xBF") {
        body = rest;
    }
    let mut sb: SbFile = serde_json::from_slice(body).with_context(|| format!("parse {}", path.display()))?;
    if sb.format.as_deref().is_some_and(|f| !f.starts_with("nxs.json")) {
        bail!("{}: unsupported format {:?}", path.display(), sb.format);
    }
    sb_v1_into_v2(&mut sb);
    Ok(sb)
}

// ---------- Space ----------

impl Space {
    pub fn create(root: &Path, name: Option<&str>) -> Result<Space> {
        let s = Space { root: root.to_path_buf() };
        if s.data_dir().join("space.json").exists() || root.join("space.json").exists() {
            bail!("{} is already a space", root.display());
        }
        fs::create_dir_all(s.sources_dir())?;
        let name = name.map(str::to_string).unwrap_or_else(|| root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or("space".into()));
        fs::write(s.data_dir().join("space.json"), serde_json::to_string_pretty(&json!({"name": name, "created": now(), "format": "ownurls.space.v1"}))?)?;
        s.connect()?;
        Ok(s)
    }

    pub fn open(root: &Path) -> Result<Space> {
        let s = Space { root: root.to_path_buf() };
        if root.join("space.json").is_file() && !s.data_dir().join("space.json").exists() {
            s.migrate_to_data_cache()?;
        }
        if !s.data_dir().join("space.json").is_file() {
            bail!("{} is not a space; create it with `ownurls space create {}`", root.display(), root.display());
        }
        Ok(s)
    }

    /// Move a space from the first layout (everything at the root) to data/ + cache/. Renames only,
    /// on the same volume, so hard links made by gc survive and nothing is copied.
    fn migrate_to_data_cache(&self) -> Result<()> {
        eprintln!("ownurls: moving {} to the data/ + cache/ layout", self.root.display());
        fs::create_dir_all(self.data_dir())?;
        fs::create_dir_all(self.cache_dir())?;
        for name in ["index.sqlite", "index.sqlite-wal", "index.sqlite-shm"] {
            let from = self.root.join(name);
            if from.exists() {
                fs::rename(&from, self.cache_dir().join(name)).with_context(|| format!("move {} (is the server still running?)", from.display()))?;
            }
        }
        if self.root.join("sources").is_dir() {
            fs::rename(self.root.join("sources"), self.sources_dir())?;
        }
        // space.json last: until it moves, the old layout is still recognised and the move resumes.
        fs::rename(self.root.join("space.json"), self.data_dir().join("space.json"))?;
        Ok(())
    }

    /// Originals: back these up.
    pub fn data_dir(&self) -> PathBuf {
        self.root.join("data")
    }

    pub fn sources_dir(&self) -> PathBuf {
        self.data_dir().join("sources")
    }

    /// Derived and rebuildable: never backed up.
    pub fn cache_dir(&self) -> PathBuf {
        self.root.join("cache")
    }

    pub fn name(&self) -> String {
        fs::read(self.data_dir().join("space.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .and_then(|v| v["name"].as_str().map(str::to_string))
            .unwrap_or_default()
    }

    pub fn index_path(&self) -> PathBuf {
        self.cache_dir().join("index.sqlite")
    }

    pub fn connect(&self) -> Result<Connection> {
        fs::create_dir_all(self.cache_dir())?;
        let c = Connection::open(self.index_path())?;
        // The index is about 1 GB, often on a spinning disk: SQLite's default 2 MB page cache made
        // nearly every lookup a seek. 256 MB of cache plus memory-mapped reads keep the hot pages
        // (unique indexes for dedup, mirrors) in memory.
        c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA cache_size=-262144; PRAGMA mmap_size=1073741824; PRAGMA temp_store=MEMORY;")?;
        c.execute_batch(SCHEMA)?;
        Ok(c)
    }

    pub fn chrome_root(&self) -> PathBuf {
        self.sources_dir().join("chrome")
    }

    /// Of these Session Buddy files, the ones the space doesn't hold yet, by sha256 (each source
    /// folder is named `<sha256[..12]>-<name>`). Hashes are remembered per path, size and mtime, so
    /// a repeated scan reads only new or changed files.
    pub fn new_session_buddies(&self, files: &[PathBuf]) -> Result<Vec<PathBuf>> {
        use std::sync::Mutex;
        static HASHES: Mutex<Option<std::collections::HashMap<String, String>>> = Mutex::new(None);
        let held: std::collections::HashSet<String> =
            fs::read_dir(self.sb_root()).into_iter().flatten().flatten().filter_map(|e| e.file_name().to_string_lossy().split('-').next().map(str::to_string)).collect();
        let mut out = Vec::new();
        for f in files {
            let m = fs::metadata(f).with_context(|| format!("read {}", f.display()))?;
            let key = format!("{}|{}|{:?}", f.display(), m.len(), m.modified().ok());
            let cached = HASHES.lock().unwrap().as_ref().and_then(|h| h.get(&key).cloned());
            let sha = match cached {
                Some(s) => s,
                None => {
                    let (_, s) = hash_file(f)?;
                    HASHES.lock().unwrap().get_or_insert_with(Default::default).insert(key, s.clone());
                    s
                }
            };
            if !held.contains(&sha[..12]) {
                out.push(f.clone());
            }
        }
        Ok(out)
    }

    fn sb_root(&self) -> PathBuf {
        self.sources_dir().join("session-buddy")
    }

    /// Session Buddy sources still stored uncompressed: (source id, file, sha256, bytes).
    fn uncompressed_sb(&self) -> Vec<(String, PathBuf, String, u64)> {
        let mut out = Vec::new();
        for e in fs::read_dir(self.sb_root()).into_iter().flatten().flatten() {
            let Some(meta) = read_json(&e.path().join("source.json")) else { continue };
            let (Some(name), Some(sha)) = (meta["file"].as_str(), meta["sha256"].as_str()) else { continue };
            let f = e.path().join(name);
            if let Ok(m) = fs::metadata(&f) {
                out.push((format!("session-buddy/{}", e.file_name().to_string_lossy()), f, sha.to_string(), m.len()));
            }
        }
        out.sort();
        out
    }

    /// Compress uncompressed Session Buddy sources to .zst (lossless, verified by sha256).
    /// With `mark`, only lists what would be compressed.
    pub fn compress_sources(&self, mark: bool) -> Result<Vec<Value>> {
        let mut out = Vec::new();
        for (id, f, sha, len) in self.uncompressed_sb() {
            if mark {
                out.push(json!({"source": id, "bytes": len, "compressed": null}));
                continue;
            }
            let t = std::time::Instant::now();
            let (orig, comp) = compress_archived(&f, &sha)?;
            eprintln!("ownurls: compressed {id}: {:.1} MB -> {:.1} MB in {:.1}s", orig as f64 / 1e6, comp as f64 / 1e6, t.elapsed().as_secs_f64());
            out.push(json!({"source": id, "bytes": orig, "compressed": comp}));
        }
        Ok(out)
    }

    /// Copy a Session Buddy backup into the space (skipped when an identical copy exists) and index it.
    pub fn add_session_buddy(&self, file: &Path) -> Result<(String, bool, Value)> {
        let r = self.add_session_buddy_no_seen(file)?;
        if r.1 {
            rebuild_seen(&mut self.connect()?)?;
        }
        Ok(r)
    }

    /// Several backups: the per-url `seen` summary scans every moment, so it is rebuilt once at the
    /// end instead of after each file (which made a batch O(files × moments)).
    pub fn add_session_buddies(&self, files: &[PathBuf], mut each: impl FnMut(&Path, &str, bool, &Value)) -> Result<()> {
        let mut any = false;
        for f in files {
            let (id, added, stats) = self.add_session_buddy_no_seen(f)?;
            any |= added;
            each(f, &id, added, &stats);
        }
        if any {
            rebuild_seen(&mut self.connect()?)?;
        }
        Ok(())
    }

    fn add_session_buddy_no_seen(&self, file: &Path) -> Result<(String, bool, Value)> {
        let tmp = self.sb_root().join(format!(".incoming-{}", std::process::id()));
        let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or("backup.json".into());
        let (_, sha) = crate::archive::copy_hash(file, &tmp.join(&name)).with_context(|| format!("copy {}", file.display()))?;
        let dir = self.sb_root().join(format!("{}-{}", &sha[..12], name.trim_end_matches(".json")));
        let id = format!("session-buddy/{}", dir.file_name().unwrap().to_string_lossy());
        if dir.exists() {
            fs::remove_dir_all(&tmp)?;
            return Ok((id, false, json!({})));
        }
        fs::rename(&tmp, &dir)?;
        let meta = json!({"kind": "session-buddy", "file": name, "sha256": sha, "origin": std::path::absolute(file).unwrap_or(file.to_path_buf()).to_string_lossy().replace('\\', "/"), "imported_at": now()});
        fs::write(dir.join("source.json"), serde_json::to_string_pretty(&meta)?)?;
        compress_archived(&dir.join(&name), &sha)?;
        let stats = index_sb(&mut self.connect()?, &id, &dir)?;
        Ok((id, true, stats))
    }

    /// Index a Chrome snapshot directory already written under `sources/chrome/`.
    pub fn add_chrome(&self, snapshot: &Path) -> Result<Value> {
        let id = format!("chrome/{}", snapshot.file_name().unwrap().to_string_lossy());
        let mut c = self.connect()?;
        let mut stats = index_chrome(&mut c, &id, &self.decoded(snapshot)?)?;
        rebuild_seen(&mut c)?;
        // Raw files compressed in place (raw/X -> raw/X.zst), each verified against the manifest.
        stats["packed"] = self.pack_chrome(snapshot)?;
        self.prune_decoded();
        Ok(stats)
    }

    /// The sources in data/, in indexing order: Chrome imports by stamp, then Session Buddy backups
    /// in import order, so the first source to bring a record stays its base after a reindex.
    fn source_dirs(&self) -> Vec<(String, PathBuf)> {
        let dirs = |root: PathBuf| -> Vec<PathBuf> {
            let mut v: Vec<PathBuf> = fs::read_dir(root)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir() && !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')))
                .collect();
            v.sort();
            v
        };
        let id = |kind: &str, d: &Path| format!("{kind}/{}", d.file_name().unwrap().to_string_lossy());
        let mut out: Vec<(String, PathBuf)> = dirs(self.chrome_root()).into_iter().map(|d| (id("chrome", &d), d)).collect();
        let mut sb: Vec<PathBuf> = dirs(self.sb_root()).into_iter().filter(|d| d.join("source.json").is_file()).collect();
        sb.sort_by_cached_key(|d| (read_json(&d.join("source.json")).and_then(|m| m["imported_at"].as_str().map(str::to_string)).unwrap_or_default(), d.clone()));
        out.extend(sb.into_iter().map(|d| (id("session-buddy", &d), d)));
        out
    }

    /// Why the index must be rebuilt, or None when it holds exactly the sources in data/.
    /// The index is derived, so a missing, stale or foreign cache must never hide data.
    pub fn index_out_of_date(&self) -> Result<Option<String>> {
        let on_disk: std::collections::BTreeSet<String> = self.source_dirs().into_iter().map(|(id, _)| id).collect();
        if !self.index_path().is_file() {
            return Ok((!on_disk.is_empty()).then(|| format!("no index at {}", self.index_path().display())));
        }
        let c = self.connect()?;
        let indexed: std::collections::BTreeSet<String> = c.prepare("SELECT id FROM sources")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        if indexed == on_disk {
            return Ok(None);
        }
        Ok(Some(format!(
            "the index holds {} of the {} sources in data/ ({} missing, {} no longer in data/)",
            indexed.intersection(&on_disk).count(),
            on_disk.len(),
            on_disk.difference(&indexed).count(),
            indexed.difference(&on_disk).count()
        )))
    }

    /// Open for a command line run: rebuild the index first when it doesn't match data/.
    pub fn open_synced(root: &Path) -> Result<Space> {
        let s = Space::open(root)?;
        if let Some(why) = s.index_out_of_date()? {
            eprintln!("ownurls: rebuilding the index from data/: {why}");
            crate::activity::start(None, s.root.display().to_string().replace('\\', "/"));
            let stats = s.reindex_with(false, |p| {
                eprintln!("ownurls: {}", p.line());
                crate::activity::status(&p.short());
            });
            crate::activity::stop();
            let stats = stats?;
            eprintln!("ownurls: index ready: {stats:?}");
        }
        Ok(s)
    }

    /// Rebuild the index from data/ into a fresh cache/, keeping the old one aside (see `reindex_with`).
    pub fn reindex(&self) -> Result<Stats> {
        self.reindex_with(false, |p| eprintln!("ownurls: {}", p.line()))
    }

    /// Rename cache/ to `cache-<now>-todelete` (nothing derived is deleted before the new cache is
    /// built). Returns the new name, or None when there was no cache.
    fn set_cache_aside(&self) -> Result<Option<PathBuf>> {
        let cache = self.cache_dir();
        if !cache.exists() {
            return Ok(None);
        }
        let stamp = chrono::Local::now().format("%Y-%m-%dT%H-%M-%S").to_string();
        let mut old = self.root.join(format!("cache-{stamp}-todelete"));
        let mut n = 2;
        while old.exists() {
            old = self.root.join(format!("cache-{stamp}-{n}-todelete"));
            n += 1;
        }
        fs::rename(&cache, &old).with_context(|| format!("rename {} to {} before rebuilding (is another ownurls serve running? stop it first)", cache.display(), old.display()))?;
        Ok(Some(old))
    }

    /// Rebuild the index from data/ in a fresh cache/, reporting each step (one per source, then the
    /// url summary). The previous cache/ is renamed to `cache-<now>-todelete` first; it is deleted
    /// after a successful rebuild when `delete_old` is set, otherwise kept and named in the log.
    pub fn reindex_with(&self, delete_old: bool, mut progress: impl FnMut(&Progress)) -> Result<Stats> {
        let old = self.set_cache_aside()?;
        if let Some(o) = &old {
            eprintln!("ownurls: previous cache moved to {}", o.display());
        }
        let stats = self.rebuild_index(&mut progress);
        match (&stats, &old) {
            (Ok(_), Some(o)) if delete_old => match fs::remove_dir_all(o) {
                Ok(()) => eprintln!("ownurls: deleted the previous cache {}", o.display()),
                Err(e) => eprintln!("ownurls: could not delete the previous cache {}: {e}; delete it by hand", o.display()),
            },
            (Ok(_), Some(o)) => eprintln!("ownurls: the previous cache is kept at {}; it is derived data, delete it when you like (or use --delete-old-cache next time)", o.display()),
            (Err(_), Some(o)) => eprintln!("ownurls: rebuild failed; the previous cache is untouched at {}", o.display()),
            _ => {}
        }
        stats
    }

    fn rebuild_index(&self, progress: &mut impl FnMut(&Progress)) -> Result<Stats> {
        let mut c = self.connect()?;
        // A rebuild writes a brand-new index; if it is interrupted, it is simply rebuilt again. So
        // no fsync while building (measured on a spinning disk: commits and checkpoints dominated).
        c.execute_batch("PRAGMA synchronous=OFF;")?;
        let sources = self.source_dirs();
        let sizes: Vec<u64> = sources.iter().map(|(_, d)| dir_bytes(d).max(1)).collect();
        // The url summary at the end costs about as much as an average source.
        let summary = sizes.iter().sum::<u64>() / sizes.len().max(1) as u64;
        let mut p = Progress { done: 0, total: sources.len() + 1, current: String::new(), started: std::time::Instant::now(), done_bytes: 0, total_bytes: sizes.iter().sum::<u64>() + summary };
        // Decoding a Chrome import from raw/ is the slow part and independent per import: a worker
        // decodes them ahead, while the index is filled in source order (the first source holding
        // a record is its base, so the order matters).
        let chrome: Vec<(usize, &PathBuf)> = sources.iter().enumerate().filter(|(_, (id, _))| id.starts_with("chrome/")).map(|(i, (_, d))| (i, d)).collect();
        // One worker: on a spinning disk several decodes at once thrash (measured: 6 at once was
        // slower than one after another); one ahead overlaps decoding with indexing.
        let workers = 1;
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|scope| -> Result<()> {
            let (tx, rx) = std::sync::mpsc::channel::<(usize, Result<PathBuf>)>();
            for _ in 0..workers {
                let (tx, next, chrome) = (tx.clone(), &next, &chrome);
                scope.spawn(move || {
                    while let Some((i, d)) = chrome.get(next.fetch_add(1, std::sync::atomic::Ordering::SeqCst)) {
                        if tx.send((*i, self.decoded(d))).is_err() {
                            return; // indexing stopped
                        }
                    }
                });
            }
            drop(tx);
            let mut ready: HashMap<usize, Result<PathBuf>> = HashMap::new();
            for (i, (id, d)) in sources.iter().enumerate() {
                p.current = id.clone();
                progress(&p);
                let t = std::time::Instant::now();
                let count = |c: &Connection| -> (i64, i64) { (c.query_row("SELECT count(*) FROM moments", [], |r| r.get(0)).unwrap_or(0), c.query_row("SELECT count(*) FROM items", [], |r| r.get(0)).unwrap_or(0)) };
                let before = count(&c);
                let mut waited = 0.0;
                if id.starts_with("chrome/") {
                    while !ready.contains_key(&i) {
                        let (j, r) = rx.recv().map_err(|_| anyhow::anyhow!("decoding {id} stopped"))?;
                        ready.insert(j, r);
                    }
                    waited = t.elapsed().as_secs_f64();
                    let dec = ready.remove(&i).unwrap()?;
                    index_chrome(&mut c, id, &dec)?;
                } else {
                    index_sb(&mut c, id, d)?;
                }
                let after = count(&c);
                let wait = if waited >= 0.1 { format!(" (waited {waited:.1}s for its decode)") } else { String::new() };
                eprintln!("ownurls:   indexed {id} ({:.1} MB) in {:.1}s{wait}: +{} moments, +{} items", sizes[i] as f64 / 1e6, t.elapsed().as_secs_f64(), after.0 - before.0, after.1 - before.1);
                p.done += 1;
                p.done_bytes += sizes[i];
            }
            Ok(())
        })?;
        p.current = "summary of urls (first/last seen)".into();
        progress(&p);
        let t = std::time::Instant::now();
        rebuild_seen(&mut c)?;
        eprintln!("ownurls:   summary of urls in {:.1}s", t.elapsed().as_secs_f64());
        p.done += 1;
        p.current.clear();
        progress(&p);
        self.prune_decoded();
        self.stats()
    }

    pub fn stats(&self) -> Result<Stats> {
        let c = self.connect()?;
        let n = |sql: &str| -> Result<i64> { Ok(c.query_row(sql, [], |r| r.get(0))?) };
        Ok(Stats { moments: n("SELECT count(*) FROM moments")?, items: n("SELECT count(*) FROM items")?, sources: n("SELECT count(*) FROM sources")? })
    }

    /// Prove a Session Buddy file can be deleted: an archived copy re-hashes to the same sha256, and
    /// every collection, snapshot, window and tab of the file is present in the index.
    pub fn verify_session_buddy(&self, file: &Path) -> Result<Value> {
        let (size, sha) = hash_file(file)?;
        let mut copy = None;
        for e in fs::read_dir(self.sb_root()).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().starts_with(&sha[..12]) {
                let meta: Value = serde_json::from_slice(&fs::read(e.path().join("source.json"))?)?;
                let archived = e.path().join(meta["file"].as_str().unwrap_or_default());
                // Re-hash the original bytes, decompressing when the copy is stored as .zst.
                let (asize, asha) = hash_reader(open_archived(&archived)?)?;
                let stored = if archived.is_file() { archived.clone() } else { zst_path(&archived) };
                copy = Some(json!({"path": stored.to_string_lossy(), "stored_bytes": fs::metadata(&stored)?.len(), "size": asize, "sha256": asha, "identical": asha == sha && asize == size}));
            }
        }
        let identical = copy.as_ref().is_some_and(|c| c["identical"] == true);
        let sb = read_sb(file)?;
        let c = self.connect()?;
        let mut missing: Vec<String> = Vec::new();
        let mut check = |ext: String, windows: Vec<MWindow>| -> Result<()> {
            // The moment itself or a variant kept because another source had other content under the same id.
            let rows: Vec<String> = c
                // Variants are `<ext>@<source>`: a range on the unique ext_id index ('@' < 'A'),
                // not substr(), which would scan every moment for every moment checked.
                .prepare_cached("SELECT data FROM moments WHERE ext_id = ?1 OR (ext_id >= ?1 || '@' AND ext_id < ?1 || 'A')")?
                .query_map([&ext], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            if rows.is_empty() {
                missing.push(format!("{ext}: not in index"));
            } else {
                let key = |ws: &[MWindow]| ws.iter().flat_map(|w| w.tabs.iter().map(|t| (t.url.clone(), t.title.clone(), t.group.clone(), t.pinned, t.active))).collect::<Vec<_>>();
                let found = rows.iter().filter_map(|d| serde_json::from_str::<Vec<MWindow>>(d).ok()).any(|stored| stored.len() == windows.len() && key(&stored) == key(&windows));
                if !found {
                    missing.push(format!("{ext}: windows/tabs differ from index"));
                }
            }
            Ok(())
        };
        for col in &sb.collections {
            check(format!("sb-collection:{}", col.id), sb_windows(&col.folders))?;
        }
        for s in &sb.history {
            check(format!("sb-snapshot:{}", id_str(&s.id)), sb_windows(&s.windows))?;
        }
        let tabs: usize = sb.collections.iter().flat_map(|c| &c.folders).chain(sb.history.iter().flat_map(|s| &s.windows)).map(|w| w.tabs.len()).sum();
        Ok(json!({
            "file": file.to_string_lossy(), "size": size, "sha256": sha,
            "archived_copy": copy,
            "collections": sb.collections.len(), "snapshots": sb.history.len(), "tabs": tabs,
            "content_missing": missing,
            "safe_to_delete": identical && missing.is_empty(),
        }))
    }
}

/// The `.zst` twin of an archived file.
fn zst_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".zst");
    PathBuf::from(s)
}

/// Read an archived source file, plain or stored compressed as `<path>.zst`, as its original bytes.
pub fn open_archived(path: &Path) -> Result<Box<dyn std::io::Read>> {
    if path.is_file() {
        let f = fs::File::open(path).with_context(|| format!("open {}", path.display()))?;
        return Ok(Box::new(std::io::BufReader::with_capacity(1 << 20, f)));
    }
    let z = zst_path(path);
    let f = fs::File::open(&z).with_context(|| format!("open {} (or {})", path.display(), z.display()))?;
    let mut d = zstd::stream::read::Decoder::new(f)?;
    d.window_log_max(31)?;
    Ok(Box::new(std::io::BufReader::with_capacity(1 << 20, d)))
}

/// Compress an archived file to `<path>.zst` and remove the original, but only after the
/// compressed file decompresses to the same sha256. Returns (original bytes, compressed bytes).
pub fn compress_archived(path: &Path, expected_sha: &str) -> Result<(u64, u64)> {
    let z = zst_path(path);
    let tmp = PathBuf::from(format!("{}.tmp", z.display()));
    zstd_compress(path, &tmp)?;
    let (size, sha) = hash_reader(zstd_reader(&tmp)?)?;
    if sha != expected_sha {
        let _ = fs::remove_file(&tmp);
        bail!("{}: compressed copy does not round-trip (sha256 {sha} != {expected_sha}); original kept", path.display());
    }
    fs::rename(&tmp, &z)?;
    fs::remove_file(path)?;
    Ok((size, fs::metadata(&z)?.len()))
}

/// zstd level 19, all cores, long-distance matching, with a checksum: the archive format of a space.
fn zstd_compress(src: &Path, dst: &Path) -> Result<()> {
    use std::io::Write;
    let mut input = std::io::BufReader::with_capacity(1 << 20, fs::File::open(src).with_context(|| format!("open {}", src.display()))?);
    let mut enc = zstd::stream::write::Encoder::new(std::io::BufWriter::new(fs::File::create(dst)?), 19)?;
    enc.multithread(std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(4))?;
    enc.long_distance_matching(true)?;
    enc.window_log(27)?;
    enc.include_checksum(true)?;
    std::io::copy(&mut input, &mut enc)?;
    enc.finish()?.flush()?;
    Ok(())
}

fn zstd_reader(path: &Path) -> Result<impl std::io::Read> {
    let mut d = zstd::stream::read::Decoder::new(fs::File::open(path).with_context(|| format!("open {}", path.display()))?)?;
    d.window_log_max(31)?;
    Ok(d)
}

fn hash_file(path: &Path) -> Result<(u64, String)> {
    hash_reader(fs::File::open(path).with_context(|| format!("open {}", path.display()))?)
}

fn hash_reader(mut f: impl std::io::Read) -> Result<(u64, String)> {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut n = 0u64;
    loop {
        let k = f.read(&mut buf)?;
        if k == 0 {
            break;
        }
        h.update(&buf[..k]);
        n += k as u64;
    }
    Ok((n, hex::encode(h.finalize())))
}

fn index_sb(c: &mut Connection, id: &str, dir: &Path) -> Result<Value> {
    let meta: Value = serde_json::from_slice(&fs::read(dir.join("source.json"))?)?;
    let file = dir.join(meta["file"].as_str().unwrap_or_default());
    let sb = read_sb(&file)?;
    let tx = c.transaction()?;
    let (mut new_moments, mut dup_moments, mut links) = (0, 0, 0);
    for col in &sb.collections {
        let windows = sb_windows(&col.folders);
        let time = col.created.and_then(ms_to_iso);
        let title = col.title.clone().unwrap_or_else(|| "(untitled collection)".into());
        match insert_moment(&tx, &format!("sb-collection:{}", col.id), id, "session-buddy", time.as_deref(), "collection", &title, &windows)? {
            Some(mid) => {
                new_moments += 1;
                for (wi, w) in windows.iter().enumerate() {
                    for t in &w.tabs {
                        let ctx = format!("collection {title} · window {}", wi + 1);
                        insert_item(&tx, id, "session-buddy", ItemRow { kind: "collection_link", url: &t.url, title: &t.title, time: time.as_deref(), context: &ctx, moment: Some(mid), data: None })?;
                        links += 1;
                    }
                }
            }
            None => dup_moments += 1,
        }
    }
    for s in &sb.history {
        let windows = sb_windows(&s.windows);
        let ty = format!("snapshot-{}", s.ty.clone().unwrap_or_default().trim_start_matches("snapshot-"));
        let title = format!("{} windows, {} tabs", windows.len(), windows.iter().map(|w| w.tabs.len()).sum::<usize>());
        match insert_moment(&tx, &format!("sb-snapshot:{}", id_str(&s.id)), id, "session-buddy", s.created.or_else(|| s.id.as_i64().filter(|&ms| ms > 1_000_000_000_000)).and_then(ms_to_iso).as_deref(), &ty, &title, &windows)? {
            Some(_) => new_moments += 1,
            None => dup_moments += 1,
        }
    }
    let stats = json!({"collections": sb.collections.len(), "snapshots": sb.history.len(), "new_moments": new_moments, "already_present": dup_moments, "collection_links": links});
    tx.execute(
        "INSERT OR REPLACE INTO sources(id, kind, label, imported_at, origin, sha256, stats) VALUES(?1,'session-buddy',?2,?3,?4,?5,?6)",
        params![id, meta["file"].as_str(), meta["imported_at"].as_str(), meta["origin"].as_str(), meta["sha256"].as_str(), stats.to_string()],
    )?;
    tx.commit()?;
    Ok(stats)
}

fn read_json(p: &Path) -> Option<Value> {
    fs::read(p).ok().and_then(|b| serde_json::from_slice(&b).ok())
}

fn read_jsonl(p: &Path) -> Vec<Value> {
    fs::read_to_string(p).map(|s| s.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()).unwrap_or_default()
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

/// Navigation list of a decoded tab -> moment history, marking the current entry.
/// The profile's History visit graph, used to rebuild back-history Chrome no longer keeps on disk.
/// Each visit points to the visit it came from (`from_visit`, or `opener_visit` for e.g. autoplay).
pub struct HistoryChains {
    /// visit id -> (url id, visit time, parent visit id)
    visits: HashMap<i64, (i64, i64, i64)>,
    /// url -> visits as (time, visit id)
    by_url: HashMap<String, Vec<(i64, i64)>>,
    /// url id -> (url, title)
    urls: HashMap<i64, (String, String)>,
}

impl HistoryChains {
    pub fn load(pdir: &Path) -> Option<Self> {
        let visits_path = pdir.join("history_visits.jsonl");
        if !visits_path.is_file() {
            return None;
        }
        let mut urls = HashMap::new();
        for u in read_jsonl(&pdir.join("history_urls.jsonl")) {
            if let Some(id) = u["id"].as_i64() {
                urls.insert(id, (s(&u, "url").to_string(), s(&u, "title").to_string()));
            }
        }
        let rows = read_jsonl(&visits_path);
        // Visits synced from another device keep that device's ids: (originator guid, originator visit id) -> local id.
        let mut by_origin: HashMap<(String, i64), i64> = HashMap::new();
        for v in &rows {
            if let (Some(g), Some(o), Some(id)) = (v["originator_cache_guid"].as_str().filter(|g| !g.is_empty()), v["originator_visit_id"].as_i64().filter(|o| *o != 0), v["id"].as_i64()) {
                by_origin.insert((g.to_string(), o), id);
            }
        }
        let nz = |v: &Value, k: &str| v[k].as_i64().filter(|p| *p != 0);
        let mut visits = HashMap::new();
        let mut by_url: HashMap<String, Vec<(i64, i64)>> = HashMap::new();
        for v in &rows {
            let (Some(id), Some(url), Some(time)) = (v["id"].as_i64(), v["url"].as_i64(), v["visit_time"].as_i64()) else { continue };
            let origin = |k: &str| nz(v, k).and_then(|o| by_origin.get(&(s(v, "originator_cache_guid").to_string(), o)).copied());
            let parent = nz(v, "from_visit").or(nz(v, "opener_visit")).or_else(|| origin("originator_from_visit")).or_else(|| origin("originator_opener_visit")).unwrap_or(0);
            visits.insert(id, (url, time, parent));
            if let Some((u, _)) = urls.get(&url) {
                by_url.entry(u.clone()).or_default().push((time, id));
            }
        }
        Some(Self { visits, by_url, urls })
    }

    /// Visit of `url` closest to `time` (within 5 s).
    fn find(&self, url: &str, time: i64) -> Option<i64> {
        self.by_url.get(url)?.iter().filter(|(t, _)| (t - time).abs() <= 5_000_000).min_by_key(|(t, _)| (t - time).abs()).map(|(_, id)| *id)
    }

    /// Prepend older entries reachable from the oldest persisted entry that has a matching visit.
    pub fn extend(&self, history: &mut Vec<MNav>) {
        let Some(anchor) = history.iter().find_map(|n| n.raw_time.and_then(|t| self.find(&n.url, t))) else { return };
        let mut older = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut cur = self.visits.get(&anchor).map(|v| v.2).unwrap_or(0);
        // Follow the chain to its start: every recorded ancestor visit is kept (the set guards against loops).
        while cur != 0 && seen.insert(cur) {
            let Some(&(url_id, time, parent)) = self.visits.get(&cur) else { break };
            let (url, title) = self.urls.get(&url_id).cloned().unwrap_or_default();
            let dup = history.iter().any(|n| n.url == url && n.raw_time.is_some_and(|t| (t - time).abs() <= 2_000_000));
            if !dup {
                older.push(MNav { time: crate::time::webkit_micros_to_iso(time), url, title, current: false, recovered: true, raw_time: Some(time) });
            }
            cur = parent;
        }
        older.reverse();
        older.append(history);
        *history = older;
    }
}

fn chrome_history(tab: &Value) -> Vec<MNav> {
    let cur = tab["current_navigation_index"].as_i64();
    tab["navigations"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|n| MNav {
            time: n["timestamp"].as_str().map(str::to_string),
            url: s(n, "url").into(),
            title: s(n, "title").into(),
            current: n["index"].as_i64() == cur,
            recovered: false,
            raw_time: n["timestamp_raw"].as_i64(),
        })
        .collect()
}

/// Decoded `sessions/Session_*.json` -> moment windows, plus the latest tab activity time.
pub fn chrome_session_windows(sess: &Value, chains: Option<&HistoryChains>) -> (Vec<MWindow>, Option<String>) {
    let mut latest: Option<String> = None;
    let mut windows = Vec::new();
    for w in sess["windows"].as_array().into_iter().flatten() {
        let groups: Vec<MGroup> = w["tab_groups"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|g| MGroup { id: s(g, "token").into(), title: g["title"].as_str().map(str::to_string), color: g["color_name"].as_str().map(str::to_string) })
            .collect();
        let selected = w["selected_tab_index"].as_i64();
        let mut tabs = Vec::new();
        for (ti, t) in w["tabs"].as_array().into_iter().flatten().enumerate() {
            let mut history = chrome_history(t);
            if let Some(ch) = chains {
                ch.extend(&mut history);
            }
            let cur = history.iter().find(|n| n.current).or(history.last()).cloned().unwrap_or_default();
            if let Some(la) = t["last_active_time"].as_str() {
                if latest.as_deref().is_none_or(|l| la > l) {
                    latest = Some(la.to_string());
                }
            }
            let last_active = t["last_active_time"].as_str().map(str::to_string);
            tabs.push(MTab { url: cur.url, title: cur.title, group: t["group"].as_str().map(str::to_string), pinned: t["pinned"].as_bool().unwrap_or(false), active: selected == Some(ti as i64), last_active, history });
        }
        let name = w["user_title"].as_str().filter(|t| !t.is_empty()).map(str::to_string);
        windows.push(MWindow { id: w["id"].to_string(), name, state: None, groups, tabs });
    }
    (windows, latest)
}

pub struct SyncDevice {
    pub tag: String,
    pub name: String,
    pub device_type: String,
    pub modified: Option<String>,
    pub windows: Vec<MWindow>,
    /// Tab records no window references any more (Chrome keeps a pool of them).
    pub unreferenced_tabs: usize,
}

fn arr(v: &Value) -> Vec<&Value> {
    match v {
        Value::Array(a) => a.iter().collect(),
        Value::Null => Vec::new(),
        other => vec![other],
    }
}

fn sync_tab(t: &Value, chains: Option<&HistoryChains>) -> MTab {
    let cur = t["4"].as_i64();
    let history: Vec<MNav> = arr(&t["7"])
        .into_iter()
        .enumerate()
        .map(|(i, n)| MNav {
            time: n["15"].as_i64().and_then(crate::time::webkit_micros_to_iso).or_else(|| n["9"].as_i64().and_then(ms_to_iso)),
            url: s(n, "2").into(),
            title: s(n, "4").into(),
            current: cur == Some(i as i64),
            recovered: false,
            raw_time: n["15"].as_i64(),
        })
        .collect();
    let mut history = history;
    if let Some(ch) = chains {
        ch.extend(&mut history);
    }
    let c = history.iter().find(|n| n.current).or(history.last()).cloned().unwrap_or_default();
    MTab { url: c.url, title: c.title, group: None, pinned: t["5"].as_u64() == Some(1), active: false, last_active: None, history }
}

/// Other devices from the profile's synced `sessions` entries (SessionSpecifics, decoded schema-less):
/// header = {1: tag, 2: {2: windows[{1: id, 4: tab ids}], 3: client name, 4: device type, 6: modified ms}},
/// tab = {1: tag, 3: {1: tab id, 2: window id, 4: current nav, 5: pinned, 7: navs[{2: url, 4: title, 15: webkit time}]}}.
pub fn sync_devices(pdir: &Path, chains: Option<&HistoryChains>) -> Vec<SyncDevice> {
    let rows = read_jsonl(&pdir.join("sync_url_entries.jsonl"));
    let mut tabs: HashMap<(String, i64), &Value> = HashMap::new();
    for r in rows.iter().filter(|r| s(r, "key").starts_with("sessions-dt")) {
        let d = &r["decoded"];
        if let (Some(tag), Some(id)) = (d["1"].as_str(), d["3"]["1"].as_i64()) {
            tabs.insert((tag.to_string(), id), &d["3"]);
        }
    }
    let kind = |n: i64| ["unknown", "windows", "mac", "linux", "chromeos", "other", "phone", "tablet"].get(n as usize).unwrap_or(&"unknown").to_string();
    let mut out = Vec::new();
    for r in rows.iter().filter(|r| s(r, "key").starts_with("sessions-dt")) {
        let d = &r["decoded"];
        let h = &d["2"];
        if !h.is_object() {
            continue;
        }
        let tag = s(d, "1").to_string();
        let mut used = std::collections::HashSet::new();
        let windows: Vec<MWindow> = arr(&h["2"])
            .into_iter()
            .map(|w| {
                let tabs_of: Vec<MTab> = arr(&w["4"])
                    .into_iter()
                    .filter_map(|tid| tid.as_i64())
                    .filter_map(|tid| {
                        used.insert(tid);
                        tabs.get(&(tag.clone(), tid)).map(|t| sync_tab(t, chains))
                    })
                    .collect();
                MWindow { id: w["1"].to_string(), name: None, state: None, groups: Vec::new(), tabs: tabs_of }
            })
            .collect();
        // Tab records the window list does not reference (phones keep many): shown, never dropped.
        let mut loose: Vec<(i64, MTab)> = tabs.iter().filter(|((t, id), _)| t == &tag && !used.contains(id)).map(|((_, id), t)| (*id, sync_tab(t, chains))).collect();
        let unreferenced_tabs = loose.len();
        let mut windows = windows;
        if !loose.is_empty() {
            // Newest first; the tab id breaks ties so the same input always gives the same moment
            // (HashMap order would make identical device states look like variants).
            let last = |t: &MTab| t.history.iter().filter_map(|n| n.time.clone()).max().unwrap_or_default();
            loose.sort_by_cached_key(|(id, t)| (std::cmp::Reverse(last(t)), *id));
            let loose: Vec<MTab> = loose.into_iter().map(|(_, t)| t).collect();
            windows.push(MWindow { id: "unreferenced".into(), name: None, state: Some("tab records not in the device's window list (older or closed tabs)".into()), groups: Vec::new(), tabs: loose });
        }
        out.push(SyncDevice { name: s(h, "3").to_string(), device_type: kind(h["4"].as_i64().unwrap_or(0)), modified: h["6"].as_i64().and_then(ms_to_iso), tag, windows, unreferenced_tabs });
    }
    out
}

pub struct Extra {
    pub kind: &'static str,
    pub url: String,
    pub title: String,
    pub time: Option<String>,
    pub context: String,
    /// Details shown as the entry's history (e.g. one row per search engine used for a term).
    pub details: Vec<(String, String, Option<String>)>,
}

/// Searches typed, downloads, omnibox shortcuts and top sites of one profile, newest first per kind.
pub fn profile_extras(pdir: &Path) -> Vec<Extra> {
    let mut out = Vec::new();
    let urls: HashMap<i64, Value> = read_jsonl(&pdir.join("history_urls.jsonl")).into_iter().filter_map(|u| Some((u["id"].as_i64()?, u))).collect();
    // One entry per normalized term; every engine/url it was searched on becomes a detail row.
    let mut by_term: Vec<(String, Extra)> = Vec::new();
    for k in read_jsonl(&pdir.join("history_keyword_search_terms.jsonl")) {
        let u = k["url_id"].as_i64().and_then(|id| urls.get(&id));
        let url = u.map(|u| s(u, "url").to_string()).unwrap_or_default();
        let time = u.and_then(|u| u["last_visit_time_iso"].as_str().map(str::to_string));
        let engine = url.split('/').nth(2).unwrap_or("").to_string();
        let key = s(&k, "normalized_term").to_string();
        let detail = (format!("{engine} · engine #{}", k["keyword_id"]), url.clone(), time.clone());
        match by_term.iter_mut().find(|(t, _)| *t == key) {
            Some((_, e)) => {
                e.details.push(detail);
                if time > e.time {
                    e.time = time;
                    e.url = url;
                }
            }
            None => by_term.push((key, Extra { kind: "search", url, title: s(&k, "term").to_string(), time, context: String::new(), details: vec![detail] })),
        }
    }
    let mut searches: Vec<Extra> = by_term
        .into_iter()
        .map(|(_, mut e)| {
            let mut engines: Vec<String> = e.details.iter().map(|d| d.0.split(" · ").next().unwrap_or("").to_string()).collect();
            engines.dedup();
            e.context = format!("searched on {}", engines.join(", "));
            e
        })
        .collect();
    searches.sort_by(|a, b| b.time.cmp(&a.time));
    out.extend(searches);
    let mut chains: HashMap<i64, Vec<String>> = HashMap::new();
    for c in read_jsonl(&pdir.join("history_downloads_url_chains.jsonl")) {
        if let Some(id) = c["id"].as_i64() {
            chains.entry(id).or_default().push(s(&c, "url").to_string());
        }
    }
    let mut downloads: Vec<Extra> = read_jsonl(&pdir.join("history_downloads.jsonl"))
        .iter()
        .map(|d| {
            let target = s(d, "target_path");
            let file = target.rsplit(['\\', '/']).next().unwrap_or(target).to_string();
            let url = chains.get(&d["id"].as_i64().unwrap_or(-1)).and_then(|c| c.last().cloned()).unwrap_or_else(|| s(d, "tab_url").to_string());
            let size = d["total_bytes"].as_i64().map(|b| format!("{:.1} MB", b as f64 / 1e6)).unwrap_or_default();
            let title = if file.is_empty() { format!("(not saved) {}", url.rsplit('/').find(|p| !p.is_empty()).unwrap_or(&url)) } else { file };
            Extra { kind: "download", url, title, time: d["start_time_iso"].as_str().map(str::to_string), context: format!("download {size} → {target} · from {}", s(d, "tab_url")), details: Vec::new() }
        })
        .collect();
    downloads.sort_by(|a, b| b.time.cmp(&a.time));
    out.extend(downloads);
    let mut shortcuts: Vec<Extra> = read_jsonl(&pdir.join("shortcuts_omni_box_shortcuts.jsonl"))
        .iter()
        .map(|x| Extra {
            kind: "shortcut",
            url: s(x, "url").to_string(),
            title: format!("“{}” → {}", s(x, "text"), s(x, "contents")),
            time: x["last_access_time_iso"].as_str().map(str::to_string),
            context: format!("omnibox shortcut · {} hits", x["number_of_hits"]),
            details: Vec::new(),
        })
        .collect();
    shortcuts.sort_by(|a, b| b.time.cmp(&a.time));
    out.extend(shortcuts);
    let mut tops: Vec<Value> = read_jsonl(&pdir.join("topsites_top_sites.jsonl"));
    tops.sort_by_key(|t| t["url_rank"].as_i64().unwrap_or(i64::MAX));
    out.extend(tops.iter().map(|t| Extra { kind: "top_site", url: s(t, "url").to_string(), title: s(t, "title").to_string(), time: None, context: format!("top site #{}", t["url_rank"]), details: Vec::new() }));
    out
}

/// Section timer for diagnosing slow indexing: prints with OWNURLS_PROFILE=1, silent otherwise.
struct Lap {
    t: std::time::Instant,
    label: String,
    on: bool,
}

impl Lap {
    fn new(label: String) -> Self {
        Lap { t: std::time::Instant::now(), label, on: std::env::var_os("OWNURLS_PROFILE").is_some() }
    }

    fn mark(&mut self, what: &str) {
        if self.on {
            eprintln!("ownurls:     {} {what}: {:.2}s", self.label, self.t.elapsed().as_secs_f64());
        }
        self.t = std::time::Instant::now();
    }
}

fn index_chrome(c: &mut Connection, id: &str, snap: &Path) -> Result<Value> {
    let tx = c.transaction()?;
    let (mut moments, mut navs, mut other) = (0, 0, 0);
    let (mut visits_new, mut visits_held) = (0, 0);
    for pdir in fs::read_dir(snap.join("profiles")).into_iter().flatten().flatten() {
        let pdir = pdir.path();
        let profile_dir = pdir.file_name().unwrap().to_string_lossy().into_owned();
        let pname = read_json(&pdir.join("profile.json")).and_then(|p| p["name"].as_str().map(str::to_string)).unwrap_or(profile_dir.clone());
        let mut lap = Lap::new(format!("{id} {profile_dir}"));
        let chains = HistoryChains::load(&pdir);
        lap.mark("history chains");
        // Session files -> moments (+ navigation items with their own timestamps).
        let mut files: Vec<PathBuf> = fs::read_dir(pdir.join("sessions")).into_iter().flatten().flatten().map(|e| e.path()).collect();
        files.sort();
        for f in files {
            let Some(sess) = read_json(&f) else { continue };
            let fname = f.file_stem().unwrap().to_string_lossy().into_owned();
            let (windows, latest) = chrome_session_windows(&sess, chains.as_ref());
            for (wi, w) in windows.iter().enumerate() {
                for t in &w.tabs {
                    let gtitle = t.group.as_ref().and_then(|g| w.groups.iter().find(|x| &x.id == g)).and_then(|g| g.title.clone());
                    let ctx = format!("{pname} · window {} · {}", wi + 1, gtitle.map(|g| format!("group {g}")).unwrap_or("no group".into()));
                    for n in &t.history {
                        insert_item(&tx, id, "chrome", ItemRow { kind: "navigation", url: &n.url, title: &n.title, time: n.time.as_deref(), context: &ctx, moment: None, data: None })?;
                        navs += 1;
                    }
                }
            }
            let stamp = fname.rsplit('_').next().and_then(|x| x.parse::<i64>().ok()).and_then(crate::time::webkit_micros_to_iso);
            let time = latest.or(stamp);
            let title = format!("{pname}: {} windows, {} tabs", windows.len(), windows.iter().map(|w| w.tabs.len()).sum::<usize>());
            if insert_moment(&tx, &format!("chrome:{profile_dir}:{fname}"), id, "chrome", time.as_deref(), "chrome-session", &title, &windows)?.is_some() {
                moments += 1;
            }
        }
        lap.mark("sessions");
        // Every History visit, kept across imports (Chrome deletes visits older than 90 days).
        {
            let devices: HashMap<String, String> = sync_devices(&pdir, None).into_iter().map(|d| (d.tag, d.name)).collect();
            let urls: HashMap<i64, (String, String)> =
                read_jsonl(&pdir.join("history_urls.jsonl")).iter().filter_map(|u| Some((u["id"].as_i64()?, (s(u, "url").to_string(), s(u, "title").to_string())))).collect();
            let by_visit = |file: &str| -> HashMap<i64, Value> { read_jsonl(&pdir.join(file)).into_iter().filter_map(|r| Some((r["visit_id"].as_i64()?, r))).collect() };
            let content = by_visit("history_content_annotations.jsonl");
            let context = by_visit("history_context_annotations.jsonl");
            let mut ins = tx.prepare_cached(
                "INSERT INTO visits(profile, time, url, title, transition, device, source_id, visit_id, tab_id, window_id, foreground_ms, response_code, language, search_terms, alt_title, related_searches)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)
                 ON CONFLICT(profile, visit_id, time, url) DO UPDATE SET
                   tab_id = coalesce(tab_id, excluded.tab_id), window_id = coalesce(window_id, excluded.window_id),
                   foreground_ms = coalesce(foreground_ms, excluded.foreground_ms), response_code = coalesce(response_code, excluded.response_code),
                   language = coalesce(language, excluded.language), search_terms = coalesce(search_terms, excluded.search_terms),
                   alt_title = coalesce(alt_title, excluded.alt_title), related_searches = coalesce(related_searches, excluded.related_searches)",
            )?;
            let nonempty = |v: Option<&Value>, k: &str| v.and_then(|x| x[k].as_str()).filter(|x| !x.is_empty()).map(str::to_string);
            for v in read_jsonl(&pdir.join("history_visits.jsonl")) {
                let (Some(t), Some((url, title))) = (v["visit_time"].as_i64(), v["url"].as_i64().and_then(|u| urls.get(&u))) else { continue };
                let guid = s(&v, "originator_cache_guid");
                let device = if guid.is_empty() { "This computer".to_string() } else { devices.get(guid).cloned().unwrap_or(format!("device {guid}")) };
                let vid = v["id"].as_i64();
                let (cn, cx) = (vid.and_then(|i| content.get(&i)), vid.and_then(|i| context.get(&i)));
                let pos = |k: &str| cx.and_then(|x| x[k].as_i64()).filter(|n| *n > 0);
                // An upsert that only updates leaves last_insert_rowid unchanged: the visit was already held.
                let before = tx.last_insert_rowid();
                ins.execute(params![
                    profile_dir, t, url, title, v["transition"].as_i64(), device, id, vid,
                    pos("tab_id"), pos("window_id"), pos("total_foreground_duration").map(|us| us / 1000), pos("response_code"),
                    nonempty(cn, "page_language"), nonempty(cn, "search_terms"), nonempty(cn, "alternative_title"), nonempty(cn, "related_searches")
                ])?;
                if tx.last_insert_rowid() == before {
                    visits_held += 1;
                } else {
                    visits_new += 1;
                }
                other += 1;
            }
            // Journeys (Chrome's topic clusters of visits), kept across imports like visits.
            let times: HashMap<i64, i64> = read_jsonl(&pdir.join("history_visits.jsonl")).iter().filter_map(|v| Some((v["id"].as_i64()?, v["visit_time"].as_i64()?))).collect();
            let mut kw: HashMap<i64, Vec<(f64, String)>> = HashMap::new();
            for k in read_jsonl(&pdir.join("history_cluster_keywords.jsonl")) {
                if let Some(cid) = k["cluster_id"].as_i64() {
                    kw.entry(cid).or_default().push((k["score"].as_f64().unwrap_or(0.0), s(&k, "keyword").to_string()));
                }
            }
            let mut jins = tx.prepare_cached("INSERT OR IGNORE INTO journeys(profile, cluster_id, keywords) VALUES(?1,?2,?3)")?;
            for c in read_jsonl(&pdir.join("history_clusters.jsonl")) {
                let Some(cid) = c["cluster_id"].as_i64() else { continue };
                let mut k = kw.remove(&cid).unwrap_or_default();
                k.sort_by(|a, b| b.0.total_cmp(&a.0));
                let label = s(&c, "label");
                let words = if label.is_empty() { k.iter().take(4).map(|x| x.1.clone()).collect::<Vec<_>>().join(", ") } else { label.to_string() };
                jins.execute(params![profile_dir, cid, words])?;
            }
            let mut jv = tx.prepare_cached("INSERT OR IGNORE INTO journey_visits(profile, cluster_id, visit_id, time, url, display, engagement) VALUES(?1,?2,?3,?4,?5,?6,?7)")?;
            for r in read_jsonl(&pdir.join("history_clusters_and_visits.jsonl")) {
                let (Some(cid), Some(vid)) = (r["cluster_id"].as_i64(), r["visit_id"].as_i64()) else { continue };
                jv.execute(params![profile_dir, cid, vid, times.get(&vid), s(&r, "normalized_url"), s(&r, "url_for_display"), r["engagement_score"].as_f64()])?;
            }
        }
        lap.mark("visits + journeys");
        // Other devices synced to this profile -> one moment per device state.
        for d in sync_devices(&pdir, chains.as_ref()) {
            let title = format!("{pname} · {}: {} windows, {} tabs", d.name, d.windows.len(), d.windows.iter().map(|w| w.tabs.len()).sum::<usize>());
            let ext = format!("chrome-sync:{profile_dir}:{}:{}", d.tag, d.modified.clone().unwrap_or_default());
            if insert_moment(&tx, &ext, id, "chrome", d.modified.as_deref(), "chrome-synced-device", &title, &d.windows)?.is_some() {
                moments += 1;
            }
        }
        lap.mark("synced devices");
        // Recently closed.
        for f in fs::read_dir(pdir.join("recently_closed")).into_iter().flatten().flatten() {
            let Some(rc) = read_json(&f.path()) else { continue };
            for e in rc["entries"].as_array().into_iter().flatten() {
                let tabs: Vec<&Value> = if e["kind"] == "tab" { vec![e] } else { e["tabs"].as_array().into_iter().flatten().collect() };
                for t in tabs {
                    let mut h = chrome_history(t);
                    if let Some(ch) = chains.as_ref() {
                        ch.extend(&mut h);
                    }
                    if let Some(n) = h.iter().find(|n| n.current).or(h.last()) {
                        let ctx = format!("{pname} · recently closed {}", e["kind"].as_str().unwrap_or(""));
                        let data = serde_json::to_string(&h).ok();
                        insert_item(&tx, id, "chrome", ItemRow { kind: "closed_tab", url: &n.url, title: &n.title, time: t["closed_at"].as_str().or(e["closed_at"].as_str()), context: &ctx, moment: None, data })?;
                        other += 1;
                    }
                }
            }
        }
        lap.mark("recently closed");
        // Saved / closed tab groups.
        if let Some(sg) = read_json(&pdir.join("saved_tab_groups.json")) {
            for g in sg["groups"].as_array().into_iter().flatten() {
                for t in g["tabs"].as_array().into_iter().flatten() {
                    let ctx = format!("{pname} · saved group {}", s(g, "title"));
                    insert_item(&tx, id, "chrome", ItemRow { kind: "saved_group_tab", url: s(t, "url"), title: s(t, "title"), time: t["updated"].as_str(), context: &ctx, moment: None, data: None })?;
                    other += 1;
                }
            }
        }
        lap.mark("saved groups");
        for b in read_jsonl(&pdir.join("bookmarks_flat.jsonl")) {
            let path: Vec<&str> = b["path"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            let ctx = format!("{pname} · bookmarks {}", path.join(" / "));
            insert_item(&tx, id, "chrome", ItemRow { kind: "bookmark", url: s(&b, "url"), title: s(&b, "name"), time: b["date_added"].as_str(), context: &ctx, moment: None, data: None })?;
            other += 1;
        }
        lap.mark("bookmarks");
        for e in profile_extras(&pdir) {
            let ctx = format!("{pname} · {}", e.context);
            insert_item(&tx, id, "chrome", ItemRow { kind: e.kind, url: &e.url, title: &e.title, time: e.time.as_deref(), context: &ctx, moment: None, data: None })?;
            other += 1;
        }
        lap.mark("extras");
        for h in read_jsonl(&pdir.join("history_urls.jsonl")) {
            let ctx = format!("{pname} · history · {} visits", h["visit_count"]);
            insert_item(&tx, id, "chrome", ItemRow { kind: "history", url: s(&h, "url"), title: s(&h, "title"), time: h["last_visit_time_iso"].as_str(), context: &ctx, moment: None, data: None })?;
            other += 1;
        }
        lap.mark("history urls");
    }
    let stats = json!({"new_moments": moments, "navigations": navs, "other_items": other, "visits_new": visits_new, "visits_already_held": visits_held});
    tx.execute(
        "INSERT OR REPLACE INTO sources(id, kind, label, imported_at, origin, sha256, stats) VALUES(?1,'chrome',?1,?2,?3,NULL,?4)",
        params![
            id,
            read_json(&snap.join("manifest.json"))
                .and_then(|m| m["created"].as_str().and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok()))
                .map(|t| t.with_timezone(&chrono::Utc).to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
                .unwrap_or_else(now),
            snap.to_string_lossy(),
            stats.to_string()
        ],
    )?;
    tx.commit()?;
    Ok(stats)
}

/// Recompute `seen` items: one per URL across every moment, with first/last time and count.
fn rebuild_seen(c: &mut Connection) -> Result<()> {
    struct Agg {
        title: String,
        first: String,
        last: String,
        count: i64,
        last_moment: i64,
        context: String,
    }
    let mut agg: HashMap<String, Agg> = HashMap::new();
    {
        let mut st = c.prepare("SELECT id, time, title, data FROM moments WHERE type != 'collection' ORDER BY time")?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let (mid, time, mtitle, data): (i64, Option<String>, String, String) = (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?);
            let time = time.unwrap_or_default();
            let windows: Vec<MWindow> = serde_json::from_str(&data)?;
            let mut once = std::collections::HashSet::new();
            for t in windows.iter().flat_map(|w| &w.tabs) {
                if t.url.is_empty() || !once.insert(t.url.clone()) {
                    continue;
                }
                let e = agg.entry(t.url.clone()).or_insert(Agg { title: String::new(), first: time.clone(), last: time.clone(), count: 0, last_moment: mid, context: String::new() });
                e.count += 1;
                e.last = time.clone();
                e.last_moment = mid;
                e.context = format!("open in {}", mtitle);
                if !t.title.is_empty() {
                    e.title = t.title.clone();
                }
            }
        }
    }
    let tx = c.transaction()?;
    tx.execute("DELETE FROM items WHERE kind='seen'", [])?;
    {
        let mut ins = tx.prepare("INSERT INTO items(source_id, source_kind, kind, url, title, time, first_seen, last_seen, seen, context, moment_id) VALUES('*','*','seen',?1,?2,?4,?3,?4,?5,?6,?7)")?;
        for (url, a) in &agg {
            ins.execute(params![url, a.title, a.first, a.last, a.count, format!("seen in {} moments · last {}", a.count, a.context), a.last_moment])?;
        }
    }
    tx.execute("INSERT INTO items_fts(items_fts) VALUES('rebuild')", [])?;
    tx.commit()?;
    Ok(())
}

// ---------- Queries used by the server ----------

/// Turn user text into an FTS5 query: every word must match as a prefix.
pub fn fts_query(q: &str) -> String {
    q.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| format!("\"{w}\"*"))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn search(c: &Connection, q: &str, kind: &str, source_kind: &str, sort: &str, limit: i64, offset: i64) -> Result<Value> {
    Ok(json!({"results": search_rows(c, q, kind, source_kind, sort, limit, offset)?, "facets": facets(c, q, source_kind)?}))
}

/// One page of search results (urls grouped per kind), without the facet counts.
pub fn search_rows(c: &Connection, q: &str, kind: &str, source_kind: &str, sort: &str, limit: i64, offset: i64) -> Result<Vec<Value>> {
    let fts = fts_query(q);
    // Only the columns used below: `data` (full histories as JSON) would be copied for every row.
    let cols = "i.kind, i.url, i.title, i.time, i.first_seen, i.last_seen, i.seen, i.context, i.moment_id, i.source_kind";
    let base = if fts.is_empty() {
        format!("SELECT {cols}, 0.0 AS r FROM items i")
    } else {
        format!("SELECT {cols}, bm25(items_fts) AS r FROM items_fts JOIN items i ON i.id = items_fts.rowid WHERE items_fts MATCH ?1")
    };
    // A literal `kind = ?2` (not `?2 = '' OR kind = ?2`) lets SQLite read one kind from the
    // (kind, url, ...) index instead of scanning every item.
    let kind_filter = if kind.is_empty() { "?2 = ''" } else { "kind = ?2" };
    let filter = format!("{kind_filter} AND (?3 = '' OR source_kind = ?3 OR source_kind = '*')");
    let order = if sort == "time" || fts.is_empty() { "t DESC" } else { "r ASC" };
    let select = "SELECT kind, url, max(title), max(coalesce(last_seen, time)) AS t, min(coalesce(first_seen, time)), sum(seen), count(*), max(context), min(r) AS r, max(moment_id)";
    let sql = if fts.is_empty() {
        format!("{select} FROM ({base}) WHERE {filter} GROUP BY kind, url ORDER BY {order} LIMIT ?4 OFFSET ?5")
    } else {
        format!("WITH m AS MATERIALIZED ({base}) {select} FROM m WHERE {filter} GROUP BY kind, url ORDER BY {order} LIMIT ?4 OFFSET ?5")
    };
    let mut st = c.prepare(&sql)?;
    let rows: Vec<Value> = st
        .query_map(params![fts, kind, source_kind, limit, offset], |r| {
            Ok(json!({"kind": r.get::<_, String>(0)?, "url": r.get::<_, String>(1)?, "title": r.get::<_, Option<String>>(2)?,
                "last": r.get::<_, Option<String>>(3)?, "first": r.get::<_, Option<String>>(4)?, "seen": r.get::<_, Option<i64>>(5)?,
                "rows": r.get::<_, i64>(6)?, "context": r.get::<_, Option<String>>(7)?, "moment": r.get::<_, Option<i64>>(9)?}))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

/// Distinct urls per kind for a query; independent of the kind filter, so callers can reuse it.
pub fn facets(c: &Connection, q: &str, source_kind: &str) -> Result<serde_json::Map<String, Value>> {
    let fts = fts_query(q);
    let source = "(?2 = '' OR source_kind = ?2 OR source_kind = '*')";
    let sql = if fts.is_empty() {
        format!("SELECT kind, count(DISTINCT url) FROM items WHERE {source} AND ?1 = '' GROUP BY kind")
    } else {
        format!("WITH m AS MATERIALIZED (SELECT i.kind, i.url, i.source_kind FROM items_fts JOIN items i ON i.id = items_fts.rowid WHERE items_fts MATCH ?1)
                 SELECT kind, count(DISTINCT url) FROM m WHERE {source} GROUP BY kind")
    };
    let mut st = c.prepare(&sql)?;
    let out = st.query_map(params![fts, source_kind], |r| Ok((r.get::<_, String>(0)?, json!(r.get::<_, i64>(1)?))))?.collect::<rusqlite::Result<_>>()?;
    Ok(out)
}

pub fn url_detail(c: &Connection, url: &str) -> Result<Value> {
    let mut st = c.prepare(
        "SELECT source_id, source_kind, kind, title, time, first_seen, last_seen, seen, context, moment_id, data,
                (SELECT group_concat(m.source_id, '\n') FROM mirrors m WHERE m.tbl='items' AND m.row_id=items.id)
         FROM items WHERE url = ?1 ORDER BY coalesce(time, last_seen) DESC LIMIT 500",
    )?;
    let rows: Vec<Value> = st
        .query_map([url], |r| {
            Ok(json!({"source": r.get::<_, String>(0)?, "source_kind": r.get::<_, String>(1)?, "kind": r.get::<_, String>(2)?, "title": r.get::<_, Option<String>>(3)?,
                "time": r.get::<_, Option<String>>(4)?, "first": r.get::<_, Option<String>>(5)?, "last": r.get::<_, Option<String>>(6)?, "seen": r.get::<_, Option<i64>>(7)?,
                "context": r.get::<_, Option<String>>(8)?, "moment": r.get::<_, Option<i64>>(9)?,
                "data": r.get::<_, Option<String>>(10)?.and_then(|d| serde_json::from_str::<Value>(&d).ok()),
                "mirrors": r.get::<_, Option<String>>(11)?.map(|m| m.split('\n').map(str::to_string).collect::<Vec<_>>()).unwrap_or_default()}))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let like = format!("%{}%", url.replace('%', ""));
    let mut ms = c.prepare("SELECT id, time, type, title FROM moments WHERE type != 'collection' AND instr(data, ?1) > 0 ORDER BY time")?;
    let needle = format!("\"url\":{}", serde_json::to_string(url)?);
    let moments: Vec<Value> = ms
        .query_map([needle], |r| Ok(json!({"id": r.get::<_, i64>(0)?, "time": r.get::<_, Option<String>>(1)?, "type": r.get::<_, String>(2)?, "title": r.get::<_, String>(3)?})))?
        .collect::<rusqlite::Result<_>>()?;
    let _ = like;
    Ok(json!({"url": url, "rows": rows, "moments": moments}))
}

pub fn moments(c: &Connection, source_kind: &str, ty: &str, limit: i64, offset: i64) -> Result<Value> {
    let mut st = c.prepare(
        "SELECT id, time, type, title, source_kind, source_id, windows, tabs FROM moments WHERE (?1 = '' OR source_kind = ?1) AND (?2 = '' OR type = ?2) ORDER BY time DESC LIMIT ?3 OFFSET ?4",
    )?;
    let rows: Vec<Value> = st
        .query_map(params![source_kind, ty, limit, offset], |r| {
            Ok(json!({"id": r.get::<_, i64>(0)?, "time": r.get::<_, Option<String>>(1)?, "type": r.get::<_, String>(2)?, "title": r.get::<_, String>(3)?,
                "source_kind": r.get::<_, String>(4)?, "source": r.get::<_, String>(5)?, "windows": r.get::<_, i64>(6)?, "tabs": r.get::<_, i64>(7)?}))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let total: i64 = c.query_row("SELECT count(*) FROM moments WHERE (?1 = '' OR source_kind = ?1) AND (?2 = '' OR type = ?2)", params![source_kind, ty], |r| r.get(0))?;
    let mut tst = c.prepare("SELECT type, count(*) FROM moments GROUP BY type")?;
    let types: serde_json::Map<String, Value> = tst.query_map([], |r| Ok((r.get::<_, String>(0)?, json!(r.get::<_, i64>(1)?))))?.collect::<rusqlite::Result<_>>()?;
    Ok(json!({"moments": rows, "total": total, "types": types}))
}

pub fn moment(c: &Connection, id: i64) -> Result<Value> {
    let (time, ty, title, sk, src, data): (Option<String>, String, String, String, String, String) =
        c.query_row("SELECT time, type, title, source_kind, source_id, data FROM moments WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?;
    let near = |cmp: &str, ord: &str| -> Result<Option<i64>> {
        Ok(c.query_row(&format!("SELECT id FROM moments WHERE type = ?2 AND source_kind = ?3 AND (time {cmp} ?1 OR (time = ?1 AND id {cmp} ?4)) ORDER BY time {ord}, id {ord} LIMIT 1"), params![time, ty, sk, id], |r| r.get(0)).optional()?)
    };
    Ok(json!({"id": id, "time": time, "type": ty, "title": title, "source_kind": sk, "source": src, "prev": near("<", "DESC")?, "next": near(">", "ASC")?, "windows": serde_json::from_str::<Value>(&data)?}))
}

impl Space {
    /// Newest Chrome import in the space (its folder in data/).
    pub fn latest_chrome(&self) -> Option<PathBuf> {
        let mut v: Vec<PathBuf> = fs::read_dir(self.chrome_root()).ok()?.flatten().map(|e| e.path()).filter(|p| p.join("manifest.json").is_file()).collect();
        v.sort();
        v.pop()
    }

    /// Decoded JSON of the newest Chrome import (a folder with manifest.json + profiles/).
    pub fn latest_decoded(&self) -> Result<Option<PathBuf>> {
        self.latest_chrome().map(|s| self.decoded(&s)).transpose()
    }

    // ---- raw files of a Chrome import: raw/<Chrome path>.zst, readable with plain zstd ----

    /// Decoded JSON of Chrome imports: derived from raw files, so it lives in cache/.
    pub fn decoded_root(&self) -> PathBuf {
        self.cache_dir().join("decoded").join("chrome")
    }

    /// Where an earlier ownurls version kept raw files once for all imports (only read to migrate).
    fn blobs_dir(&self) -> PathBuf {
        self.data_dir().join("blobs")
    }

    fn blob_path(&self, sha: &str) -> PathBuf {
        self.blobs_dir().join(&sha[..2]).join(format!("{sha}.zst"))
    }

    /// Every raw file of a Chrome import, wherever it is stored: plain or `.zst` under raw/, or (from an
    /// earlier version) in data/blobs listed by files.json. Sorted by path.
    fn raw_entries(&self, src: &Path) -> Result<Vec<RawEntry>> {
        let mut out = Vec::new();
        let raw = src.join("raw");
        let mut stack = vec![raw.clone()];
        while let Some(d) = stack.pop() {
            for e in fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                let rel = p.strip_prefix(&raw).unwrap().to_string_lossy().replace('\\', "/");
                if rel.contains(".tmp-") {
                    continue;
                }
                match rel.strip_suffix(".zst") {
                    Some(r) => out.push(RawEntry { rel: r.to_string(), at: RawAt::Zst(p) }),
                    None => out.push(RawEntry { rel, at: RawAt::Plain(p) }),
                }
            }
        }
        if src.join("files.json").is_file() {
            for f in stored_files(src)? {
                if !out.iter().any(|e| e.rel == f.path) {
                    out.push(RawEntry { rel: f.path.clone(), at: RawAt::Blob(f) });
                }
            }
        }
        // A plain file next to its own .zst (pack interrupted): the plain one is the original.
        out.sort_by(|a, b| a.rel.cmp(&b.rel).then(matches!(a.at, RawAt::Plain(_)).cmp(&matches!(b.at, RawAt::Plain(_))).reverse()));
        out.dedup_by(|b, a| a.rel == b.rel);
        Ok(out)
    }

    /// Write one raw file's original bytes to `dst`. Checked against the sha256 the manifest recorded
    /// at import time (and the blob's own sha256); a mismatch leaves `dst` untouched.
    fn restore_raw(&self, e: &RawEntry, expected: &HashMap<String, String>, dst: &Path) -> Result<()> {
        if let Some(p) = dst.parent() {
            fs::create_dir_all(p)?;
        }
        let blob = match &e.at {
            RawAt::Blob(f) => self.blob_path(&f.sha256),
            _ => PathBuf::new(),
        };
        let reader: Box<dyn std::io::Read> = match &e.at {
            RawAt::Plain(p) => Box::new(fs::File::open(p)?),
            RawAt::Zst(p) => Box::new(zstd_reader(p)?),
            RawAt::Blob(_) => Box::new(zstd_reader(&blob)?),
        };
        let tmp = unique_tmp(dst);
        let written = (|| -> Result<(u64, String)> {
            let mut w = std::io::BufWriter::new(fs::File::create(&tmp)?);
            let r = copy_hashing(reader, &mut w)?;
            use std::io::Write;
            w.flush()?;
            Ok(r)
        })();
        let (n, sha) = match written {
            Ok(x) => x,
            Err(err) => {
                let _ = fs::remove_file(&tmp);
                return Err(err.context(format!("read raw/{}", e.rel)));
            }
        };
        let want = match &e.at {
            RawAt::Blob(f) => Some(f.sha256.as_str()),
            _ => expected.get(&e.rel).map(String::as_str),
        };
        if let Some(w) = want {
            if w != sha {
                let _ = fs::remove_file(&tmp);
                bail!("raw/{}: restored to {n} bytes with sha256 {sha}, but {w} was recorded; refused", e.rel);
            }
        }
        if let Err(err) = fs::rename(&tmp, dst) {
            let _ = fs::remove_file(&tmp);
            if !dst.is_file() {
                return Err(err.into());
            }
        }
        Ok(())
    }

    /// Compress a Chrome import's raw files in place: raw/X -> raw/X.zst, so the folder stays readable
    /// with plain zstd. Each file must match the sha256 the manifest recorded, and X is removed only
    /// after X.zst decompresses to the same bytes. Blob-stored files (earlier version) are copied back
    /// to raw/X.zst the same way. Safe to run again after an interruption.
    pub fn pack_chrome(&self, src: &Path) -> Result<Value> {
        let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let t = std::time::Instant::now();
        let expected = manifest_shas(src);
        let (mut files, mut bytes, mut packed, mut from_blobs) = (0usize, 0u64, 0u64, 0usize);
        for e in self.raw_entries(src)? {
            let zst = safe_join(&src.join("raw"), &format!("{}.zst", e.rel))?;
            match &e.at {
                RawAt::Zst(p) => {
                    files += 1;
                    packed += fs::metadata(p)?.len();
                    continue;
                }
                RawAt::Plain(p) => {
                    let (size, sha) = hash_file(p)?;
                    if let Some(w) = expected.get(&e.rel) {
                        if w != &sha {
                            bail!("{}: raw/{} has sha256 {sha} but the manifest recorded {w}; not packed", src.display(), e.rel);
                        }
                    }
                    let tmp = unique_tmp(&zst);
                    zstd_compress(p, &tmp)?;
                    let back = hash_reader(zstd_reader(&tmp)?)?;
                    if back != (size, sha.clone()) {
                        let _ = fs::remove_file(&tmp);
                        bail!("{}: raw/{} does not round-trip through zstd; not packed", src.display(), e.rel);
                    }
                    fs::rename(&tmp, &zst)?;
                    fs::remove_file(p)?;
                    bytes += size;
                }
                RawAt::Blob(f) => {
                    let blob = self.blob_path(&f.sha256);
                    let back = hash_reader(zstd_reader(&blob)?).with_context(|| format!("blob of raw/{}", e.rel))?;
                    if back != (f.size, f.sha256.clone()) || expected.get(&e.rel).is_some_and(|w| w != &f.sha256) {
                        bail!("{}: the blob of raw/{} does not hold the recorded content; nothing changed", src.display(), e.rel);
                    }
                    if let Some(d) = zst.parent() {
                        fs::create_dir_all(d)?;
                    }
                    let tmp = unique_tmp(&zst);
                    fs::copy(&blob, &tmp)?;
                    fs::rename(&tmp, &zst)?;
                    bytes += f.size;
                    from_blobs += 1;
                }
            }
            files += 1;
            packed += fs::metadata(&zst)?.len();
        }
        if src.join("files.json").is_file() {
            fs::remove_file(src.join("files.json"))?;
        }
        let r = json!({"source": name, "files": files, "bytes_packed_now": bytes, "from_blobs": from_blobs, "zst_bytes": packed, "seconds": t.elapsed().as_secs_f64()});
        if bytes > 0 {
            eprintln!("ownurls: packed {name}: {files} raw files as .zst, {:.1} MB in raw/ ({:.1}s)", packed as f64 / 1e6, t.elapsed().as_secs_f64());
        }
        Ok(r)
    }

    /// Restore a Chrome import's original files: `<dest>/manifest.json` + `<dest>/raw/` laid out like
    /// Chrome's user-data dir, byte-identical (sha256 checked). Returns the number of raw files.
    pub fn extract_chrome(&self, src: &Path, dest: &Path) -> Result<usize> {
        let entries = self.raw_entries(src)?;
        let expected = manifest_shas(src);
        fs::create_dir_all(dest)?;
        fs::copy(src.join("manifest.json"), dest.join("manifest.json"))?;
        for e in &entries {
            self.restore_raw(e, &expected, &safe_join(&dest.join("raw"), &e.rel)?)?;
        }
        Ok(entries.len())
    }

    /// One raw file of a Chrome import as a plain file (SQLite can't read .zst): raw/X when plain,
    /// otherwise decompressed into cache/raw/<stamp>/ once.
    pub fn raw_file(&self, src: &Path, rel: &str) -> Result<Option<PathBuf>> {
        let plain = safe_join(&src.join("raw"), rel)?;
        if plain.is_file() {
            return Ok(Some(plain));
        }
        let cached = safe_join(&self.cache_dir().join("raw").join(src.file_name().unwrap()), rel)?;
        if cached.is_file() {
            return Ok(Some(cached));
        }
        let Some(e) = self.raw_entries(src)?.into_iter().find(|e| e.rel == rel) else { return Ok(None) };
        self.restore_raw(&e, &manifest_shas(src), &cached)?;
        Ok(Some(cached))
    }

    /// The decoded JSON of a Chrome import (a folder with manifest.json + profiles/). Imports decoded
    /// by an older version keep theirs in data/; otherwise cache/decoded/, regenerated when missing.
    pub fn decoded(&self, src: &Path) -> Result<PathBuf> {
        if src.join("profiles").is_dir() {
            return Ok(src.to_path_buf());
        }
        let out = self.decoded_root().join(src.file_name().unwrap());
        if !out.join(".complete").is_file() {
            self.redecode(src, &out)?;
        }
        Ok(out)
    }

    /// Decode a Chrome import again from its raw files into `out`.
    fn redecode(&self, src: &Path, out: &Path) -> Result<()> {
        let _ = fs::remove_dir_all(out);
        let manifest = read_json(&src.join("manifest.json")).with_context(|| format!("read {}/manifest.json", src.display()))?;
        let tmp = self.cache_dir().join("tmp").join(format!("raw-{}-{}", src.file_name().unwrap().to_string_lossy(), std::process::id()));
        let name = src.file_name().unwrap().to_string_lossy().into_owned();
        let all_plain = self.raw_entries(src)?.iter().all(|e| matches!(e.at, RawAt::Plain(_)));
        let t = std::time::Instant::now();
        let raw = if all_plain {
            src.join("raw")
        } else {
            let _ = fs::remove_dir_all(&tmp);
            self.extract_chrome(src, &tmp)?;
            eprintln!("ownurls:   chrome/{name}: raw/ {:.0} MB decompressed in {:.1}s", dir_bytes(&tmp) as f64 / 1e6, t.elapsed().as_secs_f64());
            tmp.join("raw")
        };
        let t = std::time::Instant::now();
        let mut report = Vec::new();
        for p in manifest["profiles"].as_array().into_iter().flatten() {
            let dir = p["profile"]["dir"].as_str().unwrap_or_default();
            let copied: Vec<String> = p["files"].as_array().into_iter().flatten().filter(|f| f["status"] == "copied").filter_map(|f| f["path"].as_str().map(str::to_string)).collect();
            let d = crate::importer::decode_profile(&raw, out, dir, &p["profile"], &copied, true);
            report.push(json!({"profile": dir, "summary": d.summary, "errors": d.errors}));
        }
        let _ = fs::remove_dir_all(&tmp);
        eprintln!("ownurls:   chrome/{name}: decoded to {:.0} MB of JSON in {:.1}s", dir_bytes(out) as f64 / 1e6, t.elapsed().as_secs_f64());
        fs::copy(src.join("manifest.json"), out.join("manifest.json"))?;
        fs::write(out.join("decode_report.json"), serde_json::to_vec_pretty(&report)?)?;
        fs::write(out.join(".complete"), b"")?;
        Ok(())
    }

    /// cache/ keeps decoded JSON and restored raw files for the newest import only (the tree and the
    /// icons use it); older ones are regenerated from the blob store when a reindex needs them.
    fn prune_decoded(&self) {
        let latest = self.latest_chrome().and_then(|p| p.file_name().map(|n| n.to_owned()));
        for root in [self.decoded_root(), self.cache_dir().join("raw")] {
            for e in fs::read_dir(root).into_iter().flatten().flatten() {
                if Some(e.file_name()) != latest {
                    let _ = fs::remove_dir_all(e.path());
                }
            }
        }
        let _ = fs::remove_dir_all(self.cache_dir().join("tmp"));
    }

    /// Bring Chrome imports stored by earlier versions to raw/<path>.zst: plain raw files are
    /// compressed in place, blob-stored ones (data/blobs + files.json) are copied back into raw/.
    /// Decoded JSON stored in data/ is decoded again and compared; it is dropped only when identical
    /// (otherwise it stays and the differences are reported). data/blobs is removed only for blobs
    /// that are now held, verified, in an import's raw/. With `mark`, only reports what would happen.
    pub fn migrate_chrome(&self, mark: bool) -> Result<Vec<Value>> {
        let mut out = Vec::new();
        let mut srcs: Vec<PathBuf> = fs::read_dir(self.chrome_root()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.join("manifest.json").is_file()).collect();
        srcs.sort();
        for src in &srcs {
            let entries = self.raw_entries(src)?;
            let to_pack = entries.iter().filter(|e| !matches!(e.at, RawAt::Zst(_))).count();
            let has_decoded = src.join("profiles").is_dir();
            if to_pack == 0 && !has_decoded {
                continue;
            }
            let name = src.file_name().unwrap().to_string_lossy().into_owned();
            if mark {
                let from_blobs = entries.iter().filter(|e| matches!(e.at, RawAt::Blob(_))).count();
                out.push(json!({"source": name, "to_pack": to_pack, "from_blobs": from_blobs, "decoded_bytes": dir_bytes(&src.join("profiles")), "done": false}));
                continue;
            }
            let mut r = json!({"source": name, "decoded_bytes": dir_bytes(&src.join("profiles"))});
            let differences = if has_decoded {
                eprintln!("ownurls: {name}: decoding again from the raw files to compare with the stored decoded JSON");
                let fresh = self.cache_dir().join("tmp").join(format!("redecode-{name}"));
                self.redecode(src, &fresh)?;
                let d = compare_decoded(&src.join("profiles"), &fresh.join("profiles"))?;
                let _ = fs::remove_dir_all(&fresh);
                d
            } else {
                Vec::new()
            };
            if to_pack > 0 {
                r["pack"] = self.pack_chrome(src)?;
            }
            if has_decoded && differences.is_empty() {
                fs::remove_dir_all(src.join("profiles"))?;
                r["decoded"] = json!("identical when decoded again from raw: removed from data/ (regenerated in cache/)");
            } else if has_decoded {
                r["decoded"] = json!("kept in data/: decoding again gives other output");
                r["differences"] = json!(differences);
                r["difference_count"] = json!(differences.len());
            }
            out.push(r);
        }
        if !mark && self.blobs_dir().is_dir() {
            // A blob may go only when its content now sits in some import's raw/ as .zst.
            let mut held = std::collections::HashSet::new();
            for src in &srcs {
                for (rel, sha) in manifest_shas(src) {
                    if safe_join(&src.join("raw"), &format!("{rel}.zst")).is_ok_and(|p| p.is_file()) {
                        held.insert(sha);
                    }
                }
            }
            let (mut removed, mut kept) = (0usize, Vec::new());
            for sub in fs::read_dir(self.blobs_dir())?.flatten() {
                for b in fs::read_dir(sub.path()).into_iter().flatten().flatten() {
                    let n = b.file_name().to_string_lossy().into_owned();
                    if n.strip_suffix(".zst").is_some_and(|sha| held.contains(sha)) {
                        fs::remove_file(b.path())?;
                        removed += 1;
                    } else {
                        kept.push(n);
                    }
                }
                let _ = fs::remove_dir(sub.path());
            }
            let _ = fs::remove_dir(self.blobs_dir());
            out.push(json!({"blobs_removed": removed, "blobs_kept": kept}));
        }
        self.prune_decoded();
        Ok(out)
    }
}

/// One raw file of a Chrome import and where its bytes are.
struct RawEntry {
    /// Path relative to raw/, as in Chrome's user-data dir (without .zst).
    rel: String,
    at: RawAt,
}

enum RawAt {
    Plain(PathBuf),
    Zst(PathBuf),
    /// data/blobs of an earlier version, listed in files.json.
    Blob(StoredFile),
}

/// One raw file in files.json (earlier versions stored raw files once in data/blobs).
#[derive(Serialize, Deserialize, Clone)]
struct StoredFile {
    path: String,
    size: u64,
    sha256: String,
}

fn stored_files(src: &Path) -> Result<Vec<StoredFile>> {
    let v = read_json(&src.join("files.json")).with_context(|| format!("{} is not packed (no readable files.json)", src.display()))?;
    Ok(serde_json::from_value(v["files"].clone())?)
}

/// path (relative to raw/) -> sha256 of every file the import recorded as copied.
fn manifest_shas(src: &Path) -> HashMap<String, String> {
    let m = read_json(&src.join("manifest.json")).unwrap_or(Value::Null);
    let mut out = HashMap::new();
    let files = std::iter::once(&m["local_state"]).chain(m["profiles"].as_array().into_iter().flatten().flat_map(|p| p["files"].as_array().into_iter().flatten()));
    for f in files {
        if let (Some(p), Some(s)) = (f["path"].as_str(), f["sha256"].as_str()) {
            out.insert(p.to_string(), s.to_string());
        }
    }
    out
}

/// `base/rel` for a relative path from a stored list, refusing `..`, absolute paths and drive prefixes.
fn safe_join(base: &Path, rel: &str) -> Result<PathBuf> {
    let p = Path::new(rel);
    if p.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
        bail!("refusing unsafe stored path {rel:?}");
    }
    Ok(base.join(p))
}

fn unique_tmp(dst: &Path) -> PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    PathBuf::from(format!("{}.tmp-{}-{}", dst.display(), std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)))
}

fn dir_bytes(d: &Path) -> u64 {
    let mut n = 0;
    let mut stack = vec![d.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            match e.metadata() {
                Ok(m) if m.is_dir() => stack.push(e.path()),
                Ok(m) => n += m.len(),
                Err(_) => {}
            }
        }
    }
    n
}

/// Differences between two decoded trees: files only on one side, and files whose content differs.
/// JSON is compared as values (key order doesn't matter), JSON lines line by line.
fn compare_decoded(stored: &Path, fresh: &Path) -> Result<Vec<String>> {
    let list = |root: &Path| -> std::collections::BTreeSet<String> {
        let mut out = std::collections::BTreeSet::new();
        let mut stack = vec![root.to_path_buf()];
        while let Some(d) = stack.pop() {
            for e in fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else {
                    out.insert(p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
                }
            }
        }
        out
    };
    let (a, b) = (list(stored), list(fresh));
    let mut diffs: Vec<String> = a.difference(&b).map(|f| format!("only stored: {f}")).chain(b.difference(&a).map(|f| format!("only new: {f}"))).collect();
    for f in a.intersection(&b) {
        let (x, y) = (fs::read(stored.join(f))?, fs::read(fresh.join(f))?);
        if x == y {
            continue;
        }
        let same = if f.ends_with(".jsonl") {
            let lines = |b: &[u8]| -> Vec<Option<Value>> { b.split(|&c| c == b'\n').filter(|l| !l.is_empty()).map(|l| serde_json::from_slice(l).ok()).collect() };
            let (lx, ly) = (lines(&x), lines(&y));
            lx.len() == ly.len() && lx.iter().zip(&ly).all(|(p, q)| p.is_some() && p == q)
        } else {
            matches!((serde_json::from_slice::<Value>(&x), serde_json::from_slice::<Value>(&y)), (Ok(p), Ok(q)) if p == q)
        };
        if !same {
            diffs.push(format!("differs: {f} ({} vs {} bytes)", x.len(), y.len()));
        }
    }
    Ok(diffs)
}

fn copy_hashing(mut r: impl std::io::Read, w: &mut impl std::io::Write) -> Result<(u64, String)> {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut n = 0u64;
    loop {
        let k = r.read(&mut buf)?;
        if k == 0 {
            break;
        }
        h.update(&buf[..k]);
        w.write_all(&buf[..k])?;
        n += k as u64;
    }
    Ok((n, hex::encode(h.finalize())))
}

fn latest_session(pdir: &Path) -> Option<(String, Value)> {
    let mut files: Vec<PathBuf> = fs::read_dir(pdir.join("sessions")).ok()?.flatten().map(|e| e.path()).collect();
    files.sort();
    let f = files.pop()?;
    Some((f.file_stem()?.to_string_lossy().into_owned(), read_json(&f)?))
}

fn latest_closed(pdir: &Path) -> Option<Value> {
    let mut files: Vec<PathBuf> = fs::read_dir(pdir.join("recently_closed")).ok()?.flatten().map(|e| e.path()).collect();
    files.sort();
    read_json(&files.pop()?)
}

/// Saved-group colors use the sync enum, where 0 is "unspecified" and grey is 1
/// (one more than the session file's local color ids).
pub fn sync_color_name(c: u64) -> String {
    ["unspecified", "grey", "blue", "red", "yellow", "green", "pink", "purple", "cyan", "orange"].get(c as usize).map(|s| s.to_string()).unwrap_or(format!("color_{c}"))
}

/// Tree node: k = kind, n = name, u = url, t = time, m = meta, c = children.
fn node(k: &str, n: impl Into<String>) -> serde_json::Map<String, Value> {
    let mut o = serde_json::Map::new();
    o.insert("k".into(), json!(k));
    o.insert("n".into(), json!(n.into()));
    o
}

fn with(mut o: serde_json::Map<String, Value>, key: &str, v: Value) -> serde_json::Map<String, Value> {
    if !v.is_null() && v != json!("") {
        o.insert(key.into(), v);
    }
    o
}

fn tab_node(t: &MTab, kind: &str) -> Value {
    let mut o = with(with(node(kind, if t.title.is_empty() { t.url.clone() } else { t.title.clone() }), "u", json!(t.url)), "m", json!([t.pinned.then_some("pinned"), t.active.then_some("active")].into_iter().flatten().collect::<Vec<_>>().join(" ")));
    let nav = t.history.iter().find(|n| n.current).and_then(|n| n.time.clone());
    let last = match (nav, t.last_active.clone()) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    };
    o = with(o, "t", json!(last));
    if t.history.len() > 1 {
        let navs: Vec<Value> = t
            .history
            .iter()
            .map(|n| Value::Object(with(with(with(node("nav", if n.title.is_empty() { n.url.clone() } else { n.title.clone() }), "u", json!(n.url)), "t", json!(n.time)), "m", json!(if n.current { "current" } else if n.recovered { "from History" } else { "" }))))
            .collect();
        o.insert("c".into(), Value::Array(navs));
    }
    Value::Object(o)
}

/// Windows -> groups -> tabs; `open_saved` labels groups that are the open copy of a saved group.
fn windows_nodes(windows: &[MWindow], open_label: impl Fn(&MGroup) -> String) -> Vec<Value> {
    windows
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let mut children: Vec<Value> = Vec::new();
            let mut i_tab = 0;
            while i_tab < w.tabs.len() {
                let t = &w.tabs[i_tab];
                match &t.group {
                    None => {
                        children.push(tab_node(t, "tab"));
                        i_tab += 1;
                    }
                    Some(gid) => {
                        let g = w.groups.iter().find(|g| &g.id == gid).cloned().unwrap_or(MGroup { id: gid.clone(), ..Default::default() });
                        let mut tabs = Vec::new();
                        while i_tab < w.tabs.len() && w.tabs[i_tab].group.as_ref() == Some(gid) {
                            tabs.push(tab_node(&w.tabs[i_tab], "tab"));
                            i_tab += 1;
                        }
                        let meta = format!("{} · {} tabs{}", g.color.clone().unwrap_or_default(), tabs.len(), open_label(&g));
                        let mut o = with(node("group", g.title.clone().unwrap_or(format!("group {gid}"))), "m", json!(meta));
                        o.insert("c".into(), Value::Array(tabs));
                        children.push(Value::Object(o));
                    }
                }
            }
            // When a window has groups, its ungrouped tabs go under one "no group" sibling so every
            // child of the window is a group; it sits where the first ungrouped tab was.
            if children.iter().any(|c| c["k"] == "group") && children.iter().any(|c| c["k"] == "tab") {
                let first = children.iter().position(|c| c["k"] == "tab").unwrap();
                let (loose, mut rest): (Vec<Value>, Vec<Value>) = children.into_iter().partition(|c| c["k"] == "tab");
                let n = loose.len();
                rest.insert(first.min(rest.len()), container("nogroup", "no group", format!("{n} tabs"), loose));
                children = rest;
            }
            let name = match (&w.name, w.id.as_str()) {
                (_, "unreferenced") => "Tabs not in a window list".to_string(),
                (Some(n), _) => format!("{n} (Window {})", i + 1),
                (None, _) => unnamed_window_label(&w.tabs).map(|l| format!("{l} (Window {})", i + 1)).unwrap_or(format!("Window {}", i + 1)),
            };
            let mut o = with(node("window", name), "m", json!(format!("{} tabs{}", w.tabs.len(), w.state.as_ref().map(|s| format!(" · {s}")).unwrap_or_default())));
            o.insert("c".into(), Value::Array(children));
            Value::Object(o)
        })
        .collect()
}

/// What Chrome shows for a window without a name ("Move tab to another window"): the active tab's
/// title, cut to ~55 characters (Chrome cuts by pixel width), then "and N other tabs".
fn unnamed_window_label(tabs: &[MTab]) -> Option<String> {
    let t = tabs.iter().find(|t| t.active).or(tabs.first())?;
    let title = if t.title.is_empty() { t.url.split('/').nth(2).unwrap_or(&t.url) } else { t.title.as_str() };
    let short: String = if title.chars().count() > 55 { format!("{}...", title.chars().take(55).collect::<String>().trim_end()) } else { title.to_string() };
    Some(match tabs.len() - 1 {
        0 => short,
        1 => format!("{short} and 1 other tab"),
        n => format!("{short} and {n} other tabs"),
    })
}

fn container(k: &str, n: impl Into<String>, meta: String, children: Vec<Value>) -> Value {
    let mut o = with(node(k, n), "m", json!(meta));
    o.insert("c".into(), Value::Array(children));
    Value::Object(o)
}

fn bookmark_nodes(n: &Value) -> Value {
    if let Some(u) = n["url"].as_str() {
        return Value::Object(with(with(node("bookmark", n["name"].as_str().unwrap_or(u)), "u", json!(u)), "t", n["date_added_iso"].clone()));
    }
    let ch: Vec<Value> = n["children"].as_array().into_iter().flatten().map(bookmark_nodes).collect();
    let count = ch.len();
    container("folder", n["name"].as_str().unwrap_or(""), format!("{count} items"), ch)
}

/// The whole space as one tree, for browsing and searching in the UI.
/// A device node: Current (its newest capture) and Archived (pages from its earlier captures that are
/// not in the newest). Either part is left out when empty.
fn device_node(name: String, meta: String, current: Vec<Value>, archived: Vec<Value>) -> Value {
    let mut parts = Vec::new();
    if !current.is_empty() {
        parts.push(container("current", "Current", format!("newest capture · {meta}"), current));
    }
    if !archived.is_empty() {
        let n = archived.len();
        parts.push(container("archived", "Archived", format!("{n} pages from earlier captures, not in the newest"), archived));
    }
    container("device", name, meta, parts)
}

/// The Archived part of a device: every page of its captures (snapshots whose ext_id matches
/// `ext_like`), newest capture first, each url once, minus the urls of `current`.
fn archived_nodes(c: &Connection, ext_like: &str, current: &[MWindow]) -> Result<Vec<Value>> {
    let now: std::collections::HashSet<&str> = current.iter().flat_map(|w| &w.tabs).map(|t| t.url.as_str()).collect();
    // Chrome captures in time order: a tab last seen in capture X was closed before the next one.
    let mut caps_st = c.prepare("SELECT id, imported_at FROM sources WHERE kind='chrome' ORDER BY id")?;
    let caps: Vec<(String, Option<String>)> = caps_st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.filter_map(|r| r.ok()).collect();
    let at = |id: &str| caps.iter().find(|(x, _)| x == id).and_then(|(_, t)| t.clone());
    let next_after = |id: &str| caps.iter().find(|(x, _)| x.as_str() > id).and_then(|(_, t)| t.clone());
    let mut st = c.prepare("SELECT source_id, data FROM moments WHERE ext_id LIKE ?1 ORDER BY source_id DESC, time DESC")?;
    let mut rows = st.query([ext_like])?;
    let mut once = std::collections::HashSet::new();
    let mut out = Vec::new();
    let (mut source, mut newer): (String, Option<String>) = (String::new(), None);
    while let Some(r) = rows.next()? {
        let src: String = r.get(0)?;
        if src != source {
            if !source.is_empty() {
                newer = Some(source.clone());
            }
            source = src.clone();
        }
        // Gone by: the device's next newer capture, else the next capture of any kind.
        let gone_by = newer.as_deref().and_then(at).or_else(|| next_after(&src));
        let ws: Vec<MWindow> = serde_json::from_str(&r.get::<_, String>(1)?).unwrap_or_default();
        for t in ws.iter().flat_map(|w| &w.tabs) {
            if !t.url.is_empty() && !now.contains(t.url.as_str()) && once.insert(t.url.clone()) {
                let mut v = tab_node(t, "tab");
                if let Some(g) = &gone_by {
                    v["cb"] = json!(g);
                }
                out.push(v);
            }
        }
    }
    Ok(out)
}

/// Synced devices that appear only in earlier captures of a profile: (device tag, name).
fn earlier_devices(c: &Connection, dir: &str, now: &std::collections::HashSet<String>) -> Result<Vec<(String, String)>> {
    let mut st = c.prepare("SELECT ext_id, title FROM moments WHERE type='chrome-synced-device' AND ext_id LIKE ?1 ORDER BY source_id DESC")?;
    let rows: Vec<(String, String)> = st.query_map([format!("chrome-sync:{dir}:%")], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    let mut out: Vec<(String, String)> = Vec::new();
    for (ext, title) in rows {
        let Some(tag) = ext.split(':').nth(2) else { continue };
        if now.contains(tag) || out.iter().any(|(t, _)| t == tag) {
            continue;
        }
        // "Person 1 · Oneplus Phone: 1 windows, 4975 tabs" -> "Oneplus Phone"
        let head = title.rsplit_once(": ").map(|(h, _)| h).unwrap_or(&title);
        let name = head.split_once(" · ").map(|(_, n)| n).unwrap_or(head);
        out.push((tag.to_string(), name.to_string()));
    }
    Ok(out)
}

/// Urls held by a tree: url nodes and the back/forward entries in their history.
fn tree_urls<'a>(v: &'a Value, out: &mut std::collections::HashSet<&'a str>) {
    if let (Some(k), Some(u)) = (v["k"].as_str(), v["u"].as_str()) {
        if crate::treeview::URL_KINDS.contains(&k) || k == "nav" {
            out.insert(u);
        }
    }
    for c in v["c"].as_array().into_iter().flatten() {
        tree_urls(c, out);
    }
}

/// Seconds a page must stay in front to count as active: `active_seconds` in the user config, 5 by
/// default. Loading alone doesn't count: Chrome adds foreground time only while a tab is visible.
pub fn active_seconds() -> f64 {
    crate::default_space::config()["active_seconds"].as_f64().filter(|s| *s >= 0.0).unwrap_or(5.0)
}

/// When each url was last active: a visit that stayed in the foreground at least `active_seconds`
/// (Chrome's context annotations, kept for recent visits), at the end of that time.
fn active_from_visits(c: &Connection) -> Result<HashMap<String, String>> {
    let min_ms = (active_seconds() * 1000.0) as i64;
    let mut st = c.prepare("SELECT url, max(time + foreground_ms * 1000) FROM visits WHERE foreground_ms >= ?1 AND foreground_ms > 0 GROUP BY url")?;
    let rows = st.query_map([min_ms], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
    Ok(rows.filter_map(|r| r.ok()).filter_map(|(u, t)| Some((u, crate::time::webkit_micros_to_iso(t)?))).collect())
}

/// Url nodes get `a`: the link's last active visit. It orders the Links list; each place keeps its
/// own time `t` (when it was opened or switched to there).
fn apply_active(v: &mut Value, active: &HashMap<String, String>) {
    if let (Some(k), Some(u)) = (v["k"].as_str(), v["u"].as_str()) {
        if crate::treeview::URL_KINDS.contains(&k) {
            if let Some(a) = active.get(u) {
                v["a"] = json!(a);
            }
        }
    }
    if let Some(kids) = v.get_mut("c").and_then(Value::as_array_mut) {
        for c in kids {
            apply_active(c, active);
        }
    }
}

/// Chrome item kinds kept from every capture, the tree section that shows them, and the node kind.
const ARCHIVED_SECTIONS: [(&str, &str, &str, &str); 7] = [
    ("bookmark", "bookmarks", "Bookmarks", "bookmark"),
    ("saved_group_tab", "saved_groups", "Saved tab groups", "tab"),
    ("closed_tab", "recently_closed", "Recently closed", "tab"),
    ("shortcut", "shortcuts", "Omnibox shortcuts", "shortcut"),
    ("search", "searchs", "Searches typed", "search"),
    ("download", "downloads", "Downloads", "download"),
    ("top_site", "top_sites", "Top sites", "top_site"),
];

/// Chrome's own bookkeeping lists, grouped per profile under "Internal": (section kind, name there).
const INTERNAL_SECTIONS: [(&str, &str); 4] =
    [("recently_closed", "Chrome recently closed"), ("searchs", "Chrome searches typed"), ("shortcuts", "Chrome omnibox shortcuts"), ("top_sites", "Chrome top sites")];

/// Move Chrome's internal lists of each profile under one "Internal" node, after the structure the
/// user made (devices, saved groups, bookmarks) and their browsing (history, journeys).
fn group_internal(roots: &mut [Value]) {
    for root in roots.iter_mut().filter(|r| r["m"].as_str().is_some_and(|m| m.starts_with("Chrome profile "))) {
        let Some(list) = root["c"].as_array_mut() else { continue };
        let mut internal = Vec::new();
        let mut keep = Vec::new();
        for mut k in std::mem::take(list) {
            match INTERNAL_SECTIONS.iter().find(|(kind, _)| k["k"] == *kind) {
                Some((_, name)) => {
                    k["n"] = json!(name);
                    internal.push(k);
                }
                None => keep.push(k),
            }
        }
        if !internal.is_empty() {
            let n = internal.len();
            keep.push(container("internal", "Internal", format!("{n} of Chrome's own lists"), internal));
        }
        *list = keep;
    }
}

/// Each profile section (bookmarks, saved groups, recently closed, ...) gets an Archived part: what
/// earlier captures held there and the newest no longer does (a deleted bookmark, an older closed
/// tab), newest first, each url once.
fn add_archived_sections(c: &Connection, roots: &mut [Value]) -> Result<()> {
    let kinds = ARCHIVED_SECTIONS.iter().map(|s| format!("'{}'", s.0)).collect::<Vec<_>>().join(",");
    let mut st = c.prepare(&format!("SELECT kind, url, title, coalesce(time, last_seen) AS t, context, data FROM items WHERE source_kind='chrome' AND url != '' AND kind IN ({kinds}) ORDER BY t DESC"))?;
    let rows: Vec<(String, String, Option<String>, Option<String>, Option<String>, Option<String>)> =
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?.filter_map(|r| r.ok()).collect();
    for root in roots.iter_mut().filter(|r| r["m"].as_str().is_some_and(|m| m.starts_with("Chrome profile "))) {
        // Item contexts start with the profile's name: "Person 1 · recently closed tab".
        let prefix = format!("{} · ", root["n"].as_str().unwrap_or("").split(" · ").next().unwrap_or(""));
        for (kind, section, title, node_kind) in ARCHIVED_SECTIONS {
            let kids = root["c"].as_array().cloned().unwrap_or_default();
            let at = kids.iter().position(|k| k["k"] == section);
            let held: std::collections::HashSet<String> = {
                let mut h = std::collections::HashSet::new();
                if let Some(i) = at {
                    tree_urls(&kids[i], &mut h);
                }
                h.into_iter().map(str::to_string).collect()
            };
            let mut once = std::collections::HashSet::new();
            let archived: Vec<Value> = rows
                .iter()
                .filter(|(k, u, _, _, ctx, _)| k == kind && ctx.as_deref().is_some_and(|x| x.starts_with(&prefix)) && !held.contains(u) && once.insert(u.clone()))
                .map(|(k, u, t, time, _, data)| {
                    let o = node(node_kind, t.clone().filter(|x| !x.is_empty()).unwrap_or(u.clone()));
                    if k == "closed_tab" {
                        // Closing is not activity: the place's time is its last navigation, the
                        // item time (Chrome's closed_at) goes to `c`.
                        let navs: Vec<MNav> = data.as_deref().and_then(|d| serde_json::from_str(d).ok()).unwrap_or_default();
                        let last_nav = navs.iter().filter_map(|n| n.time.clone()).max();
                        Value::Object(with(with(with(o, "u", json!(u)), "t", json!(last_nav)), "c", json!(time)))
                    } else {
                        Value::Object(with(with(o, "u", json!(u)), "t", json!(time)))
                    }
                })
                .collect();
            if archived.is_empty() {
                continue;
            }
            let n = archived.len();
            let part = container("archived", "Archived", format!("{n} from earlier captures, no longer in the newest"), archived);
            let list = root["c"].as_array_mut().expect("profile children");
            match at {
                Some(i) => match list[i]["c"].as_array_mut() {
                    Some(c) => c.push(part),
                    None => list[i]["c"] = json!([part]),
                },
                None => list.push(container(section, title, "only in earlier captures".into(), vec![part])),
            }
        }
    }
    Ok(())
}

pub fn full_tree(space: &Space, c: &Connection) -> Result<Value> {
    let started = std::time::Instant::now();
    let mut lap = std::time::Instant::now();
    let mut timing = |what: &str| {
        eprintln!("ownurls: tree {what}: {:.2}s", lap.elapsed().as_secs_f64());
        lap = std::time::Instant::now();
    };
    let mut roots = Vec::new();
    if let Some(snap) = space.latest_decoded()? {
        let host = read_json(&snap.join("manifest.json")).and_then(|m| m["host"].as_str().map(str::to_string)).unwrap_or_else(crate::importer::host_name);
        let mut dirs: Vec<PathBuf> = fs::read_dir(snap.join("profiles"))?.flatten().map(|e| e.path()).collect();
        dirs.sort();
        for pdir in dirs {
            let dir = pdir.file_name().unwrap().to_string_lossy().into_owned();
            let p = read_json(&pdir.join("profile.json")).unwrap_or(Value::Null);
            let mut kids = Vec::new();
            let chains = HistoryChains::load(&pdir);
            // Which saved groups are open right now, and where.
            let mut open: HashMap<String, String> = HashMap::new();
            if let Some((file, sess)) = latest_session(&pdir) {
                let (ws, latest) = chrome_session_windows(&sess, chains.as_ref());
                for (wi, w) in sess["windows"].as_array().into_iter().flatten().enumerate() {
                    for g in w["tab_groups"].as_array().into_iter().flatten() {
                        if let Some(guid) = g["saved_guid"].as_str() {
                            open.insert(guid.to_string(), format!("Window {}", wi + 1));
                        }
                    }
                }
                let saved_of: HashMap<String, String> = sess["windows"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .flat_map(|w| w["tab_groups"].as_array().into_iter().flatten())
                    .filter_map(|g| Some((g["token"].as_str()?.to_string(), g["saved_guid"].as_str()?.to_string())))
                    .collect();
                let label = |g: &MGroup| if saved_of.contains_key(&g.id) { " · open, saved".to_string() } else { " · open".to_string() };
                let meta = format!("{} windows · {} tabs · {} · {}", ws.len(), count_tabs(&ws), latest.map(|t| t[..16].replace('T', " ")).unwrap_or_default(), file);
                let local = if host.is_empty() { "This computer".to_string() } else { format!("This computer · {host}") };
                let archived = archived_nodes(c, &format!("chrome:{dir}:%"), &ws)?;
                kids.push(device_node(local, meta, windows_nodes(&ws, label), archived));
            }
            let mut tags_now = std::collections::HashSet::new();
            for d in sync_devices(&pdir, chains.as_ref()) {
                // Chrome's device header date can stay old while its tabs keep syncing: use the newer
                // of the header and the newest tab time.
                let newest_tab = d.windows.iter().flat_map(|w| &w.tabs).flat_map(|t| &t.history).filter_map(|n| n.time.clone()).max();
                let updated = d.modified.clone().into_iter().chain(newest_tab).max().unwrap_or_default();
                let meta = format!("{} · synced · {} windows · {} tabs · updated {}", d.device_type, d.windows.len(), count_tabs(&d.windows), updated.get(..16).unwrap_or("").replace('T', " "));
                let name = if !host.is_empty() && d.name.eq_ignore_ascii_case(&host) { format!("{} · this computer as stored in Google Sync (updated {})", d.name, updated.get(..10).unwrap_or("?")) } else { d.name.clone() };
                let archived = archived_nodes(c, &format!("chrome-sync:{dir}:{}:%", d.tag), &d.windows)?;
                tags_now.insert(d.tag.clone());
                kids.push(device_node(name, meta, windows_nodes(&d.windows, |_| String::new()), archived));
            }
            for (tag, name) in earlier_devices(c, &dir, &tags_now)? {
                let archived = archived_nodes(c, &format!("chrome-sync:{dir}:{tag}:%"), &[])?;
                kids.push(device_node(name, "synced · only in earlier captures".into(), Vec::new(), archived));
            }
            if let Some(sg) = read_json(&pdir.join("saved_tab_groups.json")) {
                let dev_names: HashMap<String, String> = sync_devices(&pdir, None)
                    .into_iter()
                    .map(|d| { let n = if !host.is_empty() && d.name.eq_ignore_ascii_case(&host) { format!("This computer ({})", d.name) } else { d.name }; (d.tag, n) })
                    .collect();
                // SavedTabGroupSpecifics may be wrapped (field 2) next to local data (field 3).
                let spec = |g: &Value| -> Value { let d = &g["decoded"]; if d["2"]["1"].is_string() { d["2"].clone() } else { d.clone() } };
                let by = |sp: &Value, f: &str| sp["6"][f]["1"]["1"].as_str().map(|t| dev_names.get(t).cloned().unwrap_or(t.to_string()));
                let mut sorted: Vec<&Value> = sg["groups"].as_array().into_iter().flatten().collect();
                sorted.sort_by_key(|g| spec(g)["4"]["4"].as_i64().unwrap_or(i64::MAX));
                let groups: Vec<Value> = sorted
                    .into_iter()
                    .map(|g| {
                        let sp = spec(g);
                        let who = match (by(&sp, "1"), by(&sp, "2")) {
                            (Some(a), Some(b)) if a == b => format!(" · by {a}"),
                            (a, b) => format!("{}{}", a.map(|a| format!(" · created on {a}")).unwrap_or_default(), b.map(|b| format!(" · updated on {b}")).unwrap_or_default()),
                        };
                        let pos = sp["4"]["4"].as_i64().map(|p| format!(" · position {p}")).unwrap_or_default();
                        let status = match g["guid"].as_str().and_then(|id| open.get(id)) {
                            Some(w) => format!("open in This computer · {w}"),
                            None => "closed".to_string(),
                        };
                        let tabs: Vec<Value> = g["tabs"].as_array().into_iter().flatten().map(|t| Value::Object(with(with(node("tab", t["title"].as_str().unwrap_or("")), "u", t["url"].clone()), "t", t["updated"].clone()))).collect();
                        let meta = format!("{} · {status} · {} tabs · created {} · updated {}{who}{pos}", g["color"].as_u64().map(sync_color_name).unwrap_or_default(), tabs.len(), g["created"].as_str().unwrap_or("").get(..10).unwrap_or(""), g["updated"].as_str().unwrap_or("").get(..10).unwrap_or(""));
                        container("saved_group", g["title"].as_str().unwrap_or("(untitled)"), meta, tabs)
                    })
                    .collect();
                if !groups.is_empty() {
                    let open_n = sg["groups"].as_array().into_iter().flatten().filter(|g| g["guid"].as_str().is_some_and(|id| open.contains_key(id))).count();
                    kids.push(container("saved_groups", "Saved tab groups", format!("{} groups · {open_n} open · {} closed", groups.len(), groups.len() - open_n), groups));
                }
            }
            if let Some(b) = read_json(&pdir.join("bookmarks.json")) {
                let roots_b: Vec<Value> = b["roots"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .filter(|(_, v)| v.is_object())
                    .map(|(k, v)| {
                        let mut n = bookmark_nodes(v);
                        if v["name"].as_str().is_none_or(str::is_empty) {
                            n["n"] = json!(k);
                        }
                        n
                    })
                    .collect();
                let total = read_jsonl(&pdir.join("bookmarks_flat.jsonl")).len();
                if total > 0 {
                    kids.push(container("bookmarks", "Bookmarks", format!("{total} urls"), roots_b));
                }
            }
            if let Some(rc) = latest_closed(&pdir) {
                let entries: Vec<Value> = rc["entries"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|e| {
                        let tabs: Vec<&Value> = if e["kind"] == "tab" { vec![e] } else { e["tabs"].as_array().into_iter().flatten().collect() };
                        let closed = e["closed_at"].as_str().or(tabs.first().and_then(|t| t["closed_at"].as_str())).unwrap_or("");
                        let tab_nodes: Vec<Value> = tabs
                            .iter()
                            .map(|t| {
                                let mut h = chrome_history(t);
                                if let Some(ch) = chains.as_ref() {
                                    ch.extend(&mut h);
                                }
                                let cur = h.iter().find(|n| n.current).or(h.last()).cloned().unwrap_or_default();
                                let mut v = tab_node(&MTab { url: cur.url, title: cur.title, history: h, ..Default::default() }, "tab");
                                if let Some(cl) = t["closed_at"].as_str().or(Some(closed).filter(|x| !x.is_empty())) {
                                    v["c"] = json!(cl);
                                }
                                v
                            })
                            .collect();
                        container("closed", format!("closed {} {}", e["kind"].as_str().unwrap_or(""), closed.get(..16).unwrap_or("").replace('T', " ")), format!("{} tabs", tab_nodes.len()), tab_nodes)
                    })
                    .collect();
                if !entries.is_empty() {
                    kids.push(container("recently_closed", "Recently closed", format!("{} entries", entries.len()), entries));
                }
            }
            timing(&format!("{dir} devices, saved groups, bookmarks, recently closed"));
            if let Some(h) = history_node(c, &dir)? {
                kids.push(h);
            }
            timing(&format!("{dir} history"));
            if let Some(h) = history_tabs_node(c, &dir)? {
                kids.push(h);
            }
            timing(&format!("{dir} tabs from history"));
            if let Some(h) = journeys_node(c, &dir)? {
                kids.push(h);
            }
            timing(&format!("{dir} journeys"));
            let extras = profile_extras(&pdir);
            for (kind, title) in [("search", "Searches typed"), ("download", "Downloads"), ("shortcut", "Omnibox shortcuts"), ("top_site", "Top sites")] {
                let nodes: Vec<Value> = extras
                    .iter()
                    .filter(|e| e.kind == kind)
                    .map(|e| {
                        let mut o = with(with(with(node(kind, e.title.clone()), "u", json!(e.url)), "t", json!(e.time)), "m", json!(e.context));
                        if e.details.len() > 1 {
                            let d: Vec<Value> = e.details.iter().map(|(label, u, t)| Value::Object(with(with(node("nav", label.clone()), "u", json!(u)), "t", json!(t)))).collect();
                            o.insert("c".into(), Value::Array(d));
                        }
                        Value::Object(o)
                    })
                    .collect();
                if !nodes.is_empty() {
                    let n = nodes.len();
                    kids.push(container(&format!("{kind}s"), title, format!("{n} entries"), nodes));
                }
            }
            if kids.is_empty() {
                continue;
            }
            let name = format!("{}{}", p["name"].as_str().unwrap_or(&dir), p["user_name"].as_str().filter(|u| !u.is_empty()).map(|u| format!(" · {u}")).unwrap_or_default());
            roots.push(container("profile", name, format!("Chrome profile {dir}"), kids));
        }
    }
    // Session Buddy: latest snapshot + saved collections.
    let latest: Option<(Option<String>, String)> =
        c.query_row("SELECT time, data FROM moments WHERE source_kind='session-buddy' AND type LIKE 'snapshot-%' ORDER BY time DESC LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
    if let Some((time, data)) = latest {
        let ws: Vec<MWindow> = serde_json::from_str(&data)?;
        // Archived: pages last seen in an earlier Session Buddy snapshot (the per-url summary), minus
        // the latest snapshot's pages; pages seen later in Chrome are under the Chrome devices.
        let now: std::collections::HashSet<&str> = ws.iter().flat_map(|w| &w.tabs).map(|t| t.url.as_str()).collect();
        let mut st = c.prepare("SELECT i.url, i.title, i.last_seen FROM items i JOIN moments m ON m.id = i.moment_id WHERE i.kind='seen' AND m.source_kind='session-buddy' ORDER BY i.last_seen DESC")?;
        let archived: Vec<Value> = st
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?.unwrap_or_default(), r.get::<_, Option<String>>(2)?)))?
            .filter_map(|r| r.ok())
            .filter(|(u, _, _)| !now.contains(u.as_str()))
            .map(|(u, title, t)| Value::Object(with(with(node("tab", if title.is_empty() { u.clone() } else { title }), "u", json!(u)), "t", json!(t))))
            .collect();
        let latest_at = time.clone().unwrap_or_default().get(..16).unwrap_or("").replace('T', " ");
        let mut kids = vec![device_node(format!("Snapshots · latest {latest_at}"), format!("{} windows · {} tabs", ws.len(), count_tabs(&ws)), windows_nodes(&ws, |_| String::new()), archived)];
        let mut st = c.prepare("SELECT time, title, data FROM moments WHERE type='collection' ORDER BY time DESC")?;
        let cols: Vec<Value> = st
            .query_map([], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?
            .filter_map(|r| r.ok())
            .map(|(t, title, data)| {
                let ws: Vec<MWindow> = serde_json::from_str(&data).unwrap_or_default();
                container("collection", title, format!("{} · {} windows · {} tabs", t.unwrap_or_default().get(..10).unwrap_or(""), ws.len(), count_tabs(&ws)), windows_nodes(&ws, |_| String::new()))
            })
            .collect();
        let n = cols.len();
        kids.push(container("collections", "Saved collections", format!("{n} collections"), cols));
        roots.push(container("profile", "Session Buddy", "backups".into(), kids));
    }
    timing("session buddy");
    add_archived_sections(c, &mut roots)?;
    group_internal(&mut roots);
    timing("archived sections");
    // Every url ever is somewhere in the tree: what the nodes above don't hold (bookmarks deleted
    // since, older closed tabs, ...) goes under "Other pages", newest first.
    let others: Vec<Value> = {
        let mut held = std::collections::HashSet::new();
        for r in &roots {
            tree_urls(r, &mut held);
        }
        let mut st = c.prepare("SELECT url, max(coalesce(last_seen, time)) AS t, title FROM items WHERE url != '' GROUP BY url ORDER BY t DESC")?;
        let rows: Vec<(String, Option<String>, Option<String>)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.filter_map(|r| r.ok()).collect();
        rows.into_iter()
            .filter(|(u, _, _)| !held.contains(u.as_str()))
            .map(|(u, t, title)| Value::Object(with(with(node("page", title.filter(|x| !x.is_empty()).unwrap_or(u.clone())), "u", json!(u)), "t", json!(t))))
            .collect()
    };
    if !others.is_empty() {
        let n = others.len();
        roots.push(container("others", "Other pages", format!("{n} urls no other node holds"), others));
    }
    timing("other pages");
    let active = active_from_visits(c)?;
    for r in &mut roots {
        apply_active(r, &active);
    }
    timing("last active");
    eprintln!("ownurls: tree built in {:.2}s", started.elapsed().as_secs_f64());
    Ok(json!({"source": space.latest_chrome().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()), "roots": roots}))
}

/// Columns read by `visit_meta`, in order.
const VISIT_META_SQL: &str = "transition, language, foreground_ms, response_code, search_terms, alt_title, tab_id";

/// Short annotation line for a visit: transition · language · foreground time · response · search · tab.
fn visit_meta(r: &rusqlite::Row, at: usize) -> rusqlite::Result<String> {
    let mut parts = Vec::new();
    if let Some(tr) = r.get::<_, Option<i64>>(at)? {
        parts.push(crate::navigation::transition_name(tr as u32));
    }
    if let Some(l) = r.get::<_, Option<String>>(at + 1)? {
        parts.push(format!("lang {l}"));
    }
    if let Some(ms) = r.get::<_, Option<i64>>(at + 2)? {
        let s = ms / 1000;
        parts.push(if s >= 60 { format!("{}m{:02}s in front", s / 60, s % 60) } else { format!("{s}s in front") });
    }
    if let Some(code) = r.get::<_, Option<i64>>(at + 3)? {
        if code != 200 {
            parts.push(format!("HTTP {code}"));
        }
    }
    if let Some(q) = r.get::<_, Option<String>>(at + 4)? {
        parts.push(format!("search “{q}”"));
    }
    if let Some(a) = r.get::<_, Option<String>>(at + 5)? {
        parts.push(format!("alt title “{a}”"));
    }
    if let Some(tab) = r.get::<_, Option<i64>>(at + 6)? {
        parts.push(format!("tab {tab}"));
    }
    Ok(parts.join(" · "))
}

fn iso_day(t: i64) -> String {
    crate::time::webkit_micros_to_iso(t).unwrap_or_default().get(..16).unwrap_or("").replace('T', " ")
}

/// Every tab seen in History (context annotations carry tab and window ids), with its full visit
/// sequence: Tabs from History > window > tab > visits. Includes tabs that are closed now.
fn history_tabs_node(c: &Connection, profile: &str) -> Result<Option<Value>> {
    let mut st = c.prepare(&format!("SELECT window_id, tab_id, time, url, title, {VISIT_META_SQL} FROM visits WHERE profile = ?1 AND tab_id IS NOT NULL ORDER BY window_id, tab_id, time"))?;
    let rows: Vec<(i64, i64, i64, String, String, String)> =
        st.query_map([profile], |r| Ok((r.get::<_, Option<i64>>(0)?.unwrap_or(0), r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, visit_meta(r, 5)?)))?.collect::<rusqlite::Result<_>>()?;
    if rows.is_empty() {
        return Ok(None);
    }
    let mut windows: Vec<(i64, Value)> = Vec::new();
    let (mut i, mut tab_total) = (0, 0);
    while i < rows.len() {
        let w = rows[i].0;
        let mut tabs: Vec<(i64, Value)> = Vec::new();
        let (mut w_first, mut w_last) = (i64::MAX, 0);
        while i < rows.len() && rows[i].0 == w {
            let t = rows[i].1;
            let start = i;
            while i < rows.len() && rows[i].0 == w && rows[i].1 == t {
                i += 1;
            }
            let visits = &rows[start..i];
            let last = visits.last().unwrap();
            let navs: Vec<Value> = visits
                .iter()
                .map(|v| {
                    let label = if v.4.is_empty() { v.3.clone() } else { v.4.clone() };
                    let m = if std::ptr::eq(v, last) { format!("last · {}", v.5) } else { v.5.clone() };
                    Value::Object(with(with(with(node("nav", label), "u", json!(v.3)), "t", json!(crate::time::webkit_micros_to_iso(v.2))), "m", json!(m)))
                })
                .collect();
            let label = if last.4.is_empty() { last.3.clone() } else { last.4.clone() };
            let meta = format!("{} visits · {} → {}", visits.len(), iso_day(visits[0].2), iso_day(last.2));
            let mut o = with(with(with(with(node("tab", label), "u", json!(last.3)), "t", json!(crate::time::webkit_micros_to_iso(last.2))), "m", json!(meta)), "x", json!(t));
            o.insert("c".into(), Value::Array(navs));
            w_first = w_first.min(visits[0].2);
            w_last = w_last.max(last.2);
            tabs.push((last.2, Value::Object(o)));
        }
        tabs.sort_by_key(|x| std::cmp::Reverse(x.0));
        tab_total += tabs.len();
        let n = tabs.len();
        let name = if w == 0 { "unknown window".to_string() } else { format!("window {w}") };
        windows.push((w_last, container("hwindow", name, format!("{n} tabs · {} → {}", iso_day(w_first), iso_day(w_last)), tabs.into_iter().map(|x| x.1).collect())));
    }
    windows.sort_by_key(|x| std::cmp::Reverse(x.0));
    let n = windows.len();
    Ok(Some(container("htabs", "Tabs from History", format!("{tab_total} tabs in {n} windows · every visit, including tabs closed since"), windows.into_iter().map(|x| x.1).collect())))
}

/// Chrome Journeys: clusters of related visits. Named by their keywords, else their main sites.
fn journeys_node(c: &Connection, profile: &str) -> Result<Option<Value>> {
    let mut st = c.prepare(
        "SELECT j.cluster_id, j.keywords, v.time, v.url, v.display, coalesce(h.title, ''), v.engagement FROM journeys j JOIN journey_visits v ON v.profile = j.profile AND v.cluster_id = j.cluster_id
         LEFT JOIN visits h ON h.profile = v.profile AND h.visit_id = v.visit_id WHERE j.profile = ?1 ORDER BY j.cluster_id, v.time",
    )?;
    let rows: Vec<(i64, String, Option<i64>, String, String, String, Option<f64>)> =
        st.query_map([profile], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?.collect::<rusqlite::Result<_>>()?;
    if rows.is_empty() {
        return Ok(None);
    }
    let mut out: Vec<(i64, Value)> = Vec::new();
    let mut i = 0;
    while i < rows.len() {
        let cid = rows[i].0;
        let start = i;
        while i < rows.len() && rows[i].0 == cid {
            i += 1;
        }
        let vs = &rows[start..i];
        let mut hosts: HashMap<String, usize> = HashMap::new();
        for v in vs {
            *hosts.entry(v.4.split('/').next().unwrap_or("").to_string()).or_default() += 1;
        }
        let mut top: Vec<(String, usize)> = hosts.into_iter().collect();
        top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let name = if vs[0].1.is_empty() { top.iter().take(3).map(|x| x.0.clone()).collect::<Vec<_>>().join(", ") } else { vs[0].1.clone() };
        let (first, last) = (vs.iter().filter_map(|v| v.2).min().unwrap_or(0), vs.iter().filter_map(|v| v.2).max().unwrap_or(0));
        let visits: Vec<Value> = vs
            .iter()
            .map(|v| {
                let label = if v.5.is_empty() { v.4.clone() } else { v.5.clone() };
                Value::Object(with(with(with(node("visit", label), "u", json!(v.3)), "t", json!(v.2.and_then(crate::time::webkit_micros_to_iso))), "m", json!(v.6.map(|e| format!("engagement {e:.1}")).unwrap_or_default())))
            })
            .collect();
        out.push((last, container("journey", name, format!("{} visits · {} → {}", visits.len(), iso_day(first), iso_day(last)), visits)));
    }
    out.sort_by_key(|x| std::cmp::Reverse(x.0));
    let n = out.len();
    Ok(Some(container("journeys", "Journeys", format!("{n} journeys (Chrome's topic clusters)"), out.into_iter().map(|x| x.1).collect())))
}

/// All accumulated visits of a profile as History > device > month > day > visit.
fn history_node(c: &Connection, profile: &str) -> Result<Option<Value>> {
    let mut st = c.prepare(&format!("SELECT time, url, title, {VISIT_META_SQL}, device FROM visits WHERE profile = ?1 ORDER BY device, time DESC"))?;
    let rows: Vec<(i64, String, String, String, String)> = st.query_map([profile], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, visit_meta(r, 3)?, r.get(10)?)))?.collect::<rusqlite::Result<_>>()?;
    if rows.is_empty() {
        return Ok(None);
    }
    let total = rows.len();
    let (first, last) = (rows.iter().map(|r| r.0).min().unwrap(), rows.iter().map(|r| r.0).max().unwrap());
    let iso = |t: i64| crate::time::webkit_micros_to_iso(t).unwrap_or_default();
    let mut devices: Vec<Value> = Vec::new();
    let mut i = 0;
    while i < rows.len() {
        let dev = rows[i].4.clone();
        let mut months: Vec<Value> = Vec::new();
        let mut dev_n = 0;
        while i < rows.len() && rows[i].4 == dev {
            let month = iso(rows[i].0).get(..7).unwrap_or("").to_string();
            let mut days: Vec<Value> = Vec::new();
            let mut month_n = 0;
            while i < rows.len() && rows[i].4 == dev && iso(rows[i].0).get(..7) == Some(month.as_str()) {
                let day = iso(rows[i].0).get(..10).unwrap_or("").to_string();
                let mut visits = Vec::new();
                while i < rows.len() && rows[i].4 == dev && iso(rows[i].0).get(..10) == Some(day.as_str()) {
                    let (t, url, title, meta, _) = &rows[i];
                    let label = if title.is_empty() { url.clone() } else { title.clone() };
                    visits.push(Value::Object(with(with(with(node("visit", label), "u", json!(url)), "t", json!(iso(*t))), "m", json!(meta))));
                    i += 1;
                }
                month_n += visits.len();
                days.push(container("day", day, format!("{} visits", visits.len()), visits));
            }
            dev_n += month_n;
            months.push(container("month", month, format!("{month_n} visits"), days));
        }
        devices.push(container("hdevice", dev, format!("{dev_n} visits"), months));
    }
    let meta = format!("{total} visits · {} → {} · kept across imports", iso(first).get(..10).unwrap_or(""), iso(last).get(..10).unwrap_or(""));
    Ok(Some(container("history", "History", meta, devices)))
}

fn count_tabs(ws: &[MWindow]) -> usize {
    ws.iter().map(|w| w.tabs.len()).sum()
}

/// Smallest stored bitmap close to 16px for a page url, from the newest import's Favicons DB.
/// Falls back to any page of the same site, and to other profiles when `profile` has none.
pub fn favicon(space: &Space, profile: &str, url: &str) -> Result<Option<Vec<u8>>> {
    let Some(snap) = space.latest_chrome() else { return Ok(None) };
    let manifest = read_json(&snap.join("manifest.json")).unwrap_or(Value::Null);
    let mut profiles: Vec<String> = manifest["profiles"].as_array().into_iter().flatten().filter_map(|p| p["profile"]["dir"].as_str().map(str::to_string)).collect();
    profiles.sort_by_key(|p| p != profile);
    let site = url.split('/').take(3).collect::<Vec<_>>().join("/") + "/";
    for p in profiles {
        let Ok(Some(db)) = space.raw_file(&snap, &format!("{p}/Favicons")) else { continue };
        let conn = crate::history::open(&db)?;
        let q = "SELECT b.image_data FROM icon_mapping m JOIN favicon_bitmaps b ON b.icon_id = m.icon_id WHERE m.page_url = ?1 ORDER BY abs(b.width - 16) LIMIT 1";
        let found: Option<Vec<u8>> = conn.query_row(q, [url], |r| r.get(0)).optional()?;
        if found.is_some() {
            return Ok(found);
        }
        let q2 = "SELECT b.image_data FROM icon_mapping m JOIN favicon_bitmaps b ON b.icon_id = m.icon_id WHERE substr(m.page_url, 1, length(?1)) = ?1 ORDER BY abs(b.width - 16) LIMIT 1";
        let found: Option<Vec<u8>> = conn.query_row(q2, [&site], |r| r.get(0)).optional()?;
        if found.is_some() {
            return Ok(found);
        }
    }
    Ok(None)
}

/// `sources/<kind>/<name>/...` -> `<kind>/<name>` (the source id used in the index).
fn source_of(space: &Space, p: &Path) -> String {
    let rel = p.strip_prefix(space.sources_dir()).unwrap_or(p);
    rel.components().take(2).map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
}

/// git-gc style storage dedup: byte-identical files under sources/ (same size and sha256) are
/// replaced by hard links to one copy (the base: first path in sorted order). Content is unchanged;
/// nothing that differs is touched. With `mark`, nothing on disk changes: the duplicate groups are
/// only recorded (file_dups) so the app shows bases and mirrors. Returns the per-source report.
pub fn gc(space: &Space, mark: bool) -> Result<Value> {
    let chrome = space.migrate_chrome(mark)?;
    let compressed = space.compress_sources(mark)?;
    let c = space.connect()?;
    let was_linked: HashMap<String, bool> =
        c.prepare("SELECT path, linked FROM file_dups")?.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? == 1)))?.collect::<rusqlite::Result<_>>()?;
    let mut rows: Vec<(String, String, String, String, u64, String, bool)> = Vec::new();
    let mut files: Vec<PathBuf> = Vec::new();
    let mut stack = vec![space.sources_dir()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d)?.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                files.push(p);
            }
        }
    }
    files.sort();
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    for f in files {
        let len = fs::metadata(&f)?.len();
        if len > 0 {
            by_size.entry(len).or_default().push(f);
        }
    }
    let (mut linked, mut bytes) = (0u64, 0u64);
    for (len, group) in by_size.into_iter().filter(|(_, g)| g.len() > 1) {
        let mut first_of: HashMap<String, PathBuf> = HashMap::new();
        for f in group {
            let (_, sha) = hash_file(&f)?;
            match first_of.get(&sha) {
                None => {
                    first_of.insert(sha, f);
                }
                Some(orig) => {
                    // Relative to data/, so recorded paths read `sources/...`.
                    let rel = |p: &Path| p.strip_prefix(space.data_dir()).unwrap_or(p).to_string_lossy().replace('\\', "/");
                    let path = rel(&f);
                    let mut done = was_linked.get(&path).copied().unwrap_or(false);
                    if !mark && !done {
                        let tmp = f.with_extension("gc-link");
                        let _ = fs::remove_file(&tmp);
                        fs::hard_link(orig, &tmp)?;
                        fs::rename(&tmp, &f)?;
                        linked += 1;
                        bytes += len;
                        done = true;
                    }
                    rows.push((path, source_of(space, &f), rel(orig), source_of(space, orig), len, sha.clone(), done));
                }
            }
        }
    }
    let tx = c.unchecked_transaction()?;
    tx.execute("DELETE FROM file_dups", [])?;
    {
        let mut ins = tx.prepare("INSERT INTO file_dups(path, source_id, base_path, base_source, size, sha256, linked, marked_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)")?;
        let at = now();
        for (path, src, base, base_src, len, sha, done) in &rows {
            ins.execute(params![path, src, base, base_src, *len as i64, sha, *done as i64, at])?;
        }
    }
    tx.commit()?;
    Ok(json!({"mode": if mark { "mark (nothing changed on disk)" } else { "link" }, "duplicate_files": rows.len(),
        "linked_now": linked, "bytes_linked_now": bytes, "compressed": compressed, "chrome_raw": chrome, "sources": duplicate_report(&c)?}))
}

/// Human-readable gc report: one block per source.
pub fn gc_text(r: &Value) -> String {
    let mb = |b: &Value| format!("{:.1} MB", b.as_f64().unwrap_or(0.0) / 1e6);
    let mut s = format!(
        "gc {}: {} duplicate files, linked now {} ({})\n",
        r["mode"].as_str().unwrap_or(""),
        r["duplicate_files"],
        r["linked_now"],
        mb(&r["bytes_linked_now"])
    );
    let comp: Vec<&Value> = r["compressed"].as_array().into_iter().flatten().collect();
    if !comp.is_empty() {
        let sum = |k: &str| comp.iter().filter_map(|x| x[k].as_f64()).sum::<f64>();
        if comp.iter().all(|x| x["compressed"].is_null()) {
            s += &format!("would compress {} Session Buddy sources ({:.1} MB) to .zst\n", comp.len(), sum("bytes") / 1e6);
        } else {
            s += &format!("compressed {} Session Buddy sources: {:.1} MB -> {:.1} MB (verified by sha256)\n", comp.len(), sum("bytes") / 1e6, sum("compressed") / 1e6);
        }
    }
    for x in r["chrome_raw"].as_array().into_iter().flatten() {
        if let Some(n) = x["blobs_removed"].as_u64() {
            s += &format!("data/blobs: {n} blobs removed (each now in an import's raw/ as .zst)\n");
            for k in x["blobs_kept"].as_array().into_iter().flatten() {
                s += &format!("  kept {} (not held by any import's raw/)\n", k.as_str().unwrap_or(""));
            }
            continue;
        }
        let src = x["source"].as_str().unwrap_or("");
        if x["done"] == false {
            s += &format!("would compress chrome/{src}: {} raw files to raw/**.zst ({} from data/blobs); stored decoded JSON {}\n", x["to_pack"], x["from_blobs"], mb(&x["decoded_bytes"]));
            continue;
        }
        if x["pack"].is_object() {
            s += &format!("packed chrome/{src}: {} raw files, {} -> {} in raw/**.zst ({} from data/blobs; sha256 checked)\n", x["pack"]["files"], mb(&x["pack"]["bytes_packed_now"]), mb(&x["pack"]["zst_bytes"]), x["pack"]["from_blobs"]);
        }
        if let Some(d) = x["decoded"].as_str() {
            s += &format!("  decoded JSON ({}): {d}\n", mb(&x["decoded_bytes"]));
        }
        for d in x["differences"].as_array().into_iter().flatten().take(20) {
            s += &format!("    {}\n", d.as_str().unwrap_or(""));
        }
        if x["difference_count"].as_u64().unwrap_or(0) > 20 {
            s += &format!("    ... {} differences in all\n", x["difference_count"]);
        }
    }
    for x in r["sources"].as_array().into_iter().flatten() {
        let (i, m, f) = (&x["items"], &x["moments"], &x["files"]);
        s += &format!("\n{}\n", x["source"].as_str().unwrap_or(""));
        s += &format!("  records  base {} ({} also elsewhere) · mirror {} (identical to another source, stored once)\n", i["base"], i["base_with_mirrors"], i["mirror"]);
        s += &format!("  moments  base {} ({} also elsewhere) · mirror {}", m["base"], m["base_with_mirrors"], m["mirror"]);
        if x["moments_same_id_other_content"].as_i64().unwrap_or(0) > 0 {
            s += &format!(" · {} same id but other content (kept as variants, counted in base)", x["moments_same_id_other_content"]);
        }
        s += "\n";
        if !x["visits"]["new"].is_null() {
            s += &format!("  visits   new {} · already held {}\n", x["visits"]["new"], x["visits"]["already_held"]);
        }
        s += &format!("  files    mirror {} ({}, {} linked) · base for {}\n", f["mirror"], mb(&f["mirror_bytes"]), f["mirror_linked"], f["base_with_mirrors"]);
    }
    s
}

/// Per source: what it holds itself (base) and what was identical to another source (mirror).
pub fn duplicate_report(c: &Connection) -> Result<Vec<Value>> {
    let ids: Vec<(String, Option<String>)> =
        c.prepare("SELECT id, stats FROM sources ORDER BY imported_at")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    // One grouped pass per measure (not one scan per source): key -> source -> count.
    let mut by: HashMap<String, HashMap<String, i64>> = HashMap::new();
    let mut grouped = |key: &str, sql: &str| -> Result<()> {
        let mut st = c.prepare(sql)?;
        let m = st.query_map([], |r| Ok((r.get::<_, Option<String>>(0)?.unwrap_or_default(), r.get::<_, i64>(1)?)))?.collect::<rusqlite::Result<HashMap<_, _>>>()?;
        by.insert(key.to_string(), m);
        Ok(())
    };
    for tbl in ["items", "moments"] {
        grouped(&format!("{tbl}.base"), &format!("SELECT source_id, count(*) FROM {tbl} GROUP BY source_id"))?;
        grouped(&format!("{tbl}.base_with_mirrors"), &format!("SELECT t.source_id, count(DISTINCT m.row_id) FROM mirrors m JOIN {tbl} t ON t.id=m.row_id WHERE m.tbl='{tbl}' GROUP BY t.source_id"))?;
        grouped(&format!("{tbl}.mirror"), &format!("SELECT source_id, count(*) FROM mirrors WHERE tbl='{tbl}' GROUP BY source_id"))?;
    }
    grouped("moments_differs", "SELECT source_id, count(*) FROM mirrors WHERE tbl='moments_differs' GROUP BY source_id")?;
    grouped("files.mirror", "SELECT source_id, count(*) FROM file_dups GROUP BY source_id")?;
    grouped("files.mirror_bytes", "SELECT source_id, sum(size) FROM file_dups GROUP BY source_id")?;
    grouped("files.mirror_linked", "SELECT source_id, count(*) FROM file_dups WHERE linked=1 GROUP BY source_id")?;
    grouped("files.base_with_mirrors", "SELECT base_source, count(DISTINCT base_path) FROM file_dups GROUP BY base_source")?;
    let n = |key: &str, id: &str| by.get(key).and_then(|m| m.get(id)).copied().unwrap_or(0);
    let mut out = Vec::new();
    for (id, stats) in ids {
        let stats: Value = stats.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
        let records = |tbl: &str| json!({"base": n(&format!("{tbl}.base"), &id), "base_with_mirrors": n(&format!("{tbl}.base_with_mirrors"), &id), "mirror": n(&format!("{tbl}.mirror"), &id)});
        out.push(json!({
            "source": id,
            "items": records("items"),
            "moments": records("moments"),
            "moments_same_id_other_content": n("moments_differs", &id),
            "visits": {"new": stats["visits_new"], "already_held": stats["visits_already_held"]},
            "files": {
                "mirror": n("files.mirror", &id),
                "mirror_bytes": n("files.mirror_bytes", &id),
                "mirror_linked": n("files.mirror_linked", &id),
                "base_with_mirrors": n("files.base_with_mirrors", &id),
            },
        }));
    }
    Ok(out)
}

/// One source: its report and a page of its records that are mirrors (with their base and copy count)
/// or bases with mirrors elsewhere.
pub fn source_detail(c: &Connection, id: &str, limit: i64, reports: &[Value]) -> Result<Value> {
    let report = reports.iter().find(|r| r["source"] == id);
    let q = |sql: &str| -> Result<Vec<Value>> {
        let mut st = c.prepare(sql)?;
        let rows = st
            .query_map(params![id, limit], |r| {
                Ok(json!({"kind": r.get::<_, String>(0)?, "url": r.get::<_, String>(1)?, "title": r.get::<_, Option<String>>(2)?, "time": r.get::<_, Option<String>>(3)?,
                    "context": r.get::<_, Option<String>>(4)?, "base": r.get::<_, String>(5)?, "copies": r.get::<_, i64>(6)?}))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    };
    let mirrors = q("SELECT i.kind, i.url, i.title, i.time, i.context, i.source_id, (SELECT count(*) FROM mirrors x WHERE x.tbl='items' AND x.row_id=i.id)
                     FROM mirrors m JOIN items i ON i.id=m.row_id WHERE m.tbl='items' AND m.source_id=?1 ORDER BY i.time DESC LIMIT ?2")?;
    let bases = q("SELECT i.kind, i.url, i.title, i.time, i.context, i.source_id, count(*) FROM items i JOIN mirrors m ON m.tbl='items' AND m.row_id=i.id
                   WHERE i.source_id=?1 GROUP BY i.id ORDER BY i.time DESC LIMIT ?2")?;
    let files: Vec<Value> = c
        .prepare("SELECT path, base_path, base_source, size, linked FROM file_dups WHERE source_id=?1 OR base_source=?1 ORDER BY path LIMIT ?2")?
        .query_map(params![id, limit], |r| {
            Ok(json!({"path": r.get::<_, String>(0)?, "base_path": r.get::<_, String>(1)?, "base": r.get::<_, String>(2)?, "size": r.get::<_, i64>(3)?, "linked": r.get::<_, i64>(4)? == 1}))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(json!({"source": id, "report": report, "mirrors": mirrors, "bases": bases, "files": files}))
}

pub fn sources(c: &Connection) -> Result<Value> {
    let mut st = c.prepare("SELECT id, kind, label, imported_at, origin, sha256, stats FROM sources ORDER BY imported_at")?;
    let rows: Vec<Value> = st
        .query_map([], |r| {
            let kind = r.get::<_, String>(1)?;
            let origin = r.get::<_, Option<String>>(4)?;
            Ok(json!({"id": r.get::<_, String>(0)?, "kind": kind, "label": r.get::<_, Option<String>>(2)?, "imported_at": r.get::<_, Option<String>>(3)?,
                "origin_state": origin_state(&kind, origin.as_deref()),
                "origin": origin, "sha256": r.get::<_, Option<String>>(5)?, "stats": r.get::<_, Option<String>>(6)?.and_then(|s| serde_json::from_str::<Value>(&s).ok())}))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(json!(rows))
}

/// Where the original of a source is now (only whether it exists: comparing contents is `space verify`):
/// "live" (a snapshot of Chrome: the space owns the copy), "gone" (the space holds the only copy),
/// "present" (the original file is still at its path), "unknown" (imported by a relative name).
fn origin_state(kind: &str, origin: Option<&str>) -> &'static str {
    if kind == "chrome" {
        return "live";
    }
    match origin.map(Path::new) {
        Some(p) if p.is_absolute() => {
            if p.exists() {
                "present"
            } else {
                "gone"
            }
        }
        _ => "unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SB: &str = r#"{"format":"nxs.json.v2","collections":[{"id":"c1","created":1757147913421,"title":"all","folders":[{"id":"w1","state":"maximized","links":[{"url":"https://a.example/","title":"A","groupId":7,"id":"x"}]}]}],
      "history":[{"id":1,"created":1757146938734,"type":"snapshot-scheduled","windows":[{"id":5,"tabs":[{"url":"https://a.example/","title":"A","active":true,"id":1},{"url":"https://b.example/x","title":"Bee","groupId":-1,"id":2}]}]},
                 {"id":2,"created":1757146999000,"type":"browser-closed","windows":[{"id":5,"tabs":[{"url":"https://b.example/x","title":"Bee","id":2}]}]}]}"#;

    #[test]
    fn a_source_is_owned_when_its_original_is_gone() {
        let dir = crate::testdir::tempdir().unwrap();
        let f = dir.path().join("backup.json");
        fs::write(&f, "{}").unwrap();
        let p = f.to_string_lossy().into_owned();
        assert_eq!(origin_state("session-buddy", Some(&p)), "present");
        fs::remove_file(&f).unwrap();
        assert_eq!(origin_state("session-buddy", Some(&p)), "gone");
        assert_eq!(origin_state("session-buddy", Some("backup.json")), "unknown", "relative name");
        assert_eq!(origin_state("chrome", Some("C:/Users/x/AppData/Local/Google/Chrome/User Data")), "live");
    }

    #[test]
    fn session_buddy_v1_backups_with_byte_order_marks_are_indexed() {
        let dir = crate::testdir::tempdir().unwrap();
        let space = Space::create(&dir.path().join("sp"), Some("t")).unwrap();
        let file = dir.path().join("session_buddy_backup_2018_05_08_16_36_40.json");
        let v1 = r#"{"format":"nxs.json.v1","created":"2018-05-08T13:36:40.750Z","sessions":[
          {"type":"current","generated":"2018-05-08T13:36:40.700Z","id":1,"gid":"cur","windows":[{"id":5,"state":"normal","tabs":[{"url":"https://a.example/","title":"A","active":true}]}]},
          {"type":"saved","name":"keep","created":"2018-05-01T10:00:00.000Z","generated":"2018-05-01T09:59:00.000Z","id":2,"gid":"g2","windows":[{"id":6,"tabs":[{"url":"https://b.example/","title":"Bee","pinned":true}]}]},
          {"type":"previous","generated":"2018-05-07T20:00:00.000Z","id":3,"gid":"g3","windows":[{"id":7,"tabs":[{"url":"https://c.example/","title":"C"}]}]}]}"#;
        let mut bytes = b"\xEF\xBB\xBF\xEF\xBB\xBF".to_vec();
        bytes.extend_from_slice(v1.as_bytes());
        fs::write(&file, &bytes).unwrap();
        assert!(crate::detect::is_session_buddy(&file));
        let (_, added, stats) = space.add_session_buddy(&file).unwrap();
        assert!(added);
        assert_eq!(stats["new_moments"], 3, "{stats}");
        let c = space.connect().unwrap();
        for q in ["bee", "c.example", "a.example"] {
            assert!(!search(&c, q, "", "", "rel", 10, 0).unwrap()["results"].as_array().unwrap().is_empty(), "{q}");
        }
        let v = space.verify_session_buddy(&file).unwrap();
        assert_eq!((v["collections"].as_i64(), v["snapshots"].as_i64(), v["safe_to_delete"].as_bool()), (Some(1), Some(2), Some(true)), "{v}");
    }

    #[test]
    fn session_buddy_import_dedups_searches_and_verifies() {
        let dir = crate::testdir::tempdir().unwrap();
        let space = Space::create(&dir.path().join("sp"), Some("t")).unwrap();
        let file = dir.path().join("backup.json");
        fs::write(&file, SB).unwrap();
        let other = dir.path().join("other.json");
        fs::write(&other, SB.replace("Bee", "Bea")).unwrap();
        assert_eq!(space.new_session_buddies(&[file.clone(), other.clone()]).unwrap().len(), 2, "nothing held yet");
        let (id, added, stats) = space.add_session_buddy(&file).unwrap();
        assert!(added);
        assert_eq!(space.new_session_buddies(&[file.clone(), other.clone()]).unwrap(), vec![other.clone()], "the scan skips what the space holds");
        let stored = space.sources_dir().join(&id);
        assert!(stored.join("backup.json.zst").is_file() && !stored.join("backup.json").exists(), "stored compressed only");
        assert_eq!(stats["new_moments"], 3);
        assert!(!space.add_session_buddy(&file).unwrap().1, "identical file is not added twice");
        let c = space.connect().unwrap();
        let r = search(&c, "bee", "", "", "rel", 10, 0).unwrap();
        let seen = r["results"].as_array().unwrap().iter().find(|x| x["kind"] == "seen").unwrap();
        assert_eq!(seen["url"], "https://b.example/x");
        assert_eq!(seen["seen"], 2);
        assert_eq!(r["results"].as_array().unwrap().iter().filter(|x| x["kind"] == "collection_link").count(), 0);
        let all = search(&c, "", "collection_link", "", "time", 10, 0).unwrap();
        assert_eq!(all["results"][0]["url"], "https://a.example/");
        let m = moments(&c, "", "", 10, 0).unwrap();
        assert_eq!(m["total"], 3);
        let first = m["moments"].as_array().unwrap().iter().find(|x| x["type"] == "snapshot-scheduled").unwrap()["id"].as_i64().unwrap();
        let mo = moment(&c, first).unwrap();
        assert_eq!(mo["windows"][0]["tabs"][0]["url"], "https://a.example/");
        assert!(mo["windows"][0]["tabs"][1]["group"].is_null(), "groupId -1 means no group");
        let v = space.verify_session_buddy(&file).unwrap();
        assert_eq!(v["safe_to_delete"], true, "{v}");
        // Reindex from sources reproduces the same counts.
        drop(c);
        let before = space.stats().unwrap();
        let after = space.reindex().unwrap();
        assert_eq!((before.moments, before.items), (after.moments, after.items));
        // A deleted cache is noticed and rebuilt, not replaced by an empty index.
        assert_eq!(space.index_out_of_date().unwrap(), None);
        fs::rename(space.cache_dir(), dir.path().join("sp").join("cache2")).unwrap();
        assert!(space.index_out_of_date().unwrap().unwrap().starts_with("no index"));
        let reopened = Space::open_synced(&dir.path().join("sp")).unwrap();
        let rebuilt = reopened.stats().unwrap();
        assert_eq!((rebuilt.moments, rebuilt.items, rebuilt.sources), (after.moments, after.items, after.sources));
        // An index that lacks a source in data/ (here: an emptied one) is out of date too.
        reopened.connect().unwrap().execute("DELETE FROM sources", []).unwrap();
        assert!(reopened.index_out_of_date().unwrap().unwrap().contains("1 missing"));
        // A file whose content is not in the space is not safe.
        let other = dir.path().join("other.json");
        fs::write(&other, SB.replace("Bee", "Wasp")).unwrap();
        let v = space.verify_session_buddy(&other).unwrap();
        assert_eq!(v["safe_to_delete"], false);
        assert!(!v["content_missing"].as_array().unwrap().is_empty());
    }

    /// A Chrome import as `import` leaves it in a space before packing: raw/ + manifest.json.
    fn fake_chrome_import(space: &Space, stamp: &str, bookmarks: &str) -> PathBuf {
        let src = space.chrome_root().join(stamp);
        let raw = src.join("raw");
        fs::create_dir_all(raw.join("Default")).unwrap();
        fs::write(raw.join("Local State"), "{}").unwrap();
        fs::write(raw.join("Default/Bookmarks"), bookmarks).unwrap();
        fs::write(raw.join("Default/Preferences"), r#"{"same":1}"#).unwrap();
        let file = |rel: &str| {
            let (size, sha) = hash_file(&raw.join(rel)).unwrap();
            json!({"path": rel, "status": "copied", "size": size, "sha256": sha})
        };
        let manifest = json!({"tool": "ownurls", "created": "2026-11-30T10:00:00Z", "host": "test", "local_state": file("Local State"),
            "profiles": [{"profile": {"dir": "Default", "name": "P"}, "files": [file("Default/Bookmarks"), file("Default/Preferences")], "summary": {}, "warnings": [], "errors": []}]});
        fs::write(src.join("manifest.json"), serde_json::to_vec_pretty(&manifest).unwrap()).unwrap();
        src
    }

    fn bookmarks_with(url: &str) -> String {
        format!(r#"{{"roots":{{"bookmark_bar":{{"type":"folder","name":"Bar","children":[{{"type":"url","name":"A","url":"{url}","id":"1"}}]}}}}}}"#)
    }

    fn count_files(d: &Path) -> usize {
        fs::read_dir(d).into_iter().flatten().flatten().map(|e| if e.path().is_dir() { count_files(&e.path()) } else { 1 }).sum()
    }

    #[test]
    fn chrome_imports_keep_a_readable_raw_tree_of_zst_files_and_decode_into_cache() {
        let dir = crate::testdir::tempdir().unwrap();
        let space = Space::create(&dir.path().join("sp"), None).unwrap();
        let a = fake_chrome_import(&space, "2026-11-30T10-00-00", &bookmarks_with("https://a.example/"));
        let b = fake_chrome_import(&space, "2026-11-30T11-00-00", &bookmarks_with("https://b.example/"));
        let sa = space.add_chrome(&a).unwrap();
        assert_eq!(sa["packed"]["files"], 3);
        space.add_chrome(&b).unwrap();
        // Each import stands alone: Chrome's layout, every file a plain zstd frame, nothing else.
        for s in [&a, &b] {
            assert_eq!(count_files(&s.join("raw")), 3);
            assert!(s.join("raw/Local State.zst").is_file() && !s.join("raw/Local State").exists() && !s.join("files.json").exists());
        }
        assert!(!space.data_dir().join("blobs").exists());
        let plain = zstd::decode_all(fs::File::open(a.join("raw/Default/Bookmarks.zst")).unwrap()).unwrap();
        assert_eq!(String::from_utf8(plain).unwrap(), bookmarks_with("https://a.example/"));
        // Decoded JSON is in cache/, for the newest import only.
        assert!(!a.join("profiles").exists() && !space.decoded_root().join("2026-11-30T10-00-00").exists());
        let latest = space.latest_decoded().unwrap().unwrap();
        assert!(latest.starts_with(space.cache_dir()));
        assert!(fs::read_to_string(latest.join("profiles/Default/bookmarks_flat.jsonl")).unwrap().contains("https://b.example/"));
        let c = space.connect().unwrap();
        let r = search(&c, "example", "", "", "rel", 20, 0).unwrap();
        let urls: Vec<&str> = r["results"].as_array().unwrap().iter().filter_map(|x| x["url"].as_str()).collect();
        assert!(urls.contains(&"https://a.example/") && urls.contains(&"https://b.example/"), "{urls:?}");
        // The original files come back byte-identical.
        let out = dir.path().join("restored");
        assert_eq!(space.extract_chrome(&a, &out).unwrap(), 3);
        assert_eq!(fs::read_to_string(out.join("raw/Default/Bookmarks")).unwrap(), bookmarks_with("https://a.example/"));
        assert!(out.join("manifest.json").is_file());
        // A reindex decodes the older import again from its raw/: same counts.
        drop(c);
        let before = space.stats().unwrap();
        let after = space.reindex().unwrap();
        assert_eq!((before.moments, before.items, before.sources), (after.moments, after.items, after.sources));
        // One raw file on demand (the icons read Favicons this way).
        let p = space.raw_file(&b, "Default/Preferences").unwrap().unwrap();
        assert_eq!(fs::read_to_string(p).unwrap(), r#"{"same":1}"#);
        // A file whose content is not what the manifest recorded is refused, not restored.
        let other = dir.path().join("other.zst");
        fs::write(dir.path().join("other"), bookmarks_with("https://evil.example/")).unwrap();
        zstd_compress(&dir.path().join("other"), &other).unwrap();
        fs::copy(&other, a.join("raw/Default/Bookmarks.zst")).unwrap();
        assert!(space.extract_chrome(&a, &dir.path().join("r2")).is_err());
        // Packing again is a no-op.
        assert_eq!(space.pack_chrome(&b).unwrap()["bytes_packed_now"], 0);
    }

    #[test]
    fn reindex_keeps_the_old_cache_aside_unless_asked_to_delete_it_after_success() {
        let dir = crate::testdir::tempdir().unwrap();
        let space = Space::create(&dir.path().join("sp"), None).unwrap();
        let a = fake_chrome_import(&space, "2026-11-30T10-00-00", &bookmarks_with("https://a.example/"));
        let stats = space.add_chrome(&a).map(|_| space.stats().unwrap()).unwrap();
        let aside = |sp: &Space| -> Vec<PathBuf> {
            fs::read_dir(&sp.root).unwrap().flatten().map(|e| e.path()).filter(|p| p.file_name().unwrap().to_string_lossy().ends_with("-todelete")).collect()
        };
        let again = space.reindex_with(false, |_| {}).unwrap();
        assert_eq!((again.moments, again.items, again.sources), (stats.moments, stats.items, stats.sources));
        let kept = aside(&space);
        assert_eq!(kept.len(), 1);
        assert!(kept[0].join("index.sqlite").is_file(), "the old cache is kept whole");
        space.reindex_with(true, |_| {}).unwrap();
        assert_eq!(aside(&space), kept, "the cache set aside this time is deleted after success; earlier ones stay");
        assert!(space.index_path().is_file());
    }

    #[test]
    fn older_chrome_imports_are_compressed_in_place_and_keep_decoded_json_that_differs() {
        let dir = crate::testdir::tempdir().unwrap();
        let space = Space::create(&dir.path().join("sp"), None).unwrap();
        let a = fake_chrome_import(&space, "2026-11-30T10-00-00", &bookmarks_with("https://a.example/"));
        let b = fake_chrome_import(&space, "2026-11-30T11-00-00", &bookmarks_with("https://b.example/"));
        // The first layout: plain raw/ with decoded JSON next to it in data/.
        for s in [&a, &b] {
            let t = dir.path().join("t").join(s.file_name().unwrap());
            space.redecode(s, &t).unwrap();
            fs::rename(t.join("profiles"), s.join("profiles")).unwrap();
        }
        // b's stored decoded JSON has a line that decoding the raw files again doesn't give.
        let f = b.join("profiles/Default/bookmarks_flat.jsonl");
        fs::write(&f, fs::read_to_string(&f).unwrap() + "{\"url\":\"https://extra.example/\"}\n").unwrap();
        let marked = space.migrate_chrome(true).unwrap();
        assert_eq!(marked.len(), 2);
        assert!(a.join("raw/Local State").is_file(), "mark changes nothing");
        let r = space.migrate_chrome(false).unwrap();
        assert!(!a.join("profiles").exists() && a.join("raw/Local State.zst").is_file() && !a.join("raw/Local State").exists(), "{r:?}");
        assert!(b.join("profiles").is_dir() && b.join("raw/Default/Bookmarks.zst").is_file(), "differing decoded JSON is kept");
        assert_eq!(r[1]["difference_count"], 1, "{r:?}");
        assert_eq!(space.decoded(&b).unwrap(), b, "b keeps decoding from its stored JSON");
        assert!(space.migrate_chrome(false).unwrap().iter().all(|x| x["pack"].is_null()), "nothing left to pack");
    }

    #[test]
    fn imports_stored_in_data_blobs_move_back_into_their_own_raw_tree() {
        let dir = crate::testdir::tempdir().unwrap();
        let space = Space::create(&dir.path().join("sp"), None).unwrap();
        let a = fake_chrome_import(&space, "2026-11-30T10-00-00", &bookmarks_with("https://a.example/"));
        let b = fake_chrome_import(&space, "2026-11-30T11-00-00", &bookmarks_with("https://b.example/"));
        // The blob layout of the previous version: raw files once in data/blobs, files.json per import.
        for s in [&a, &b] {
            let mut files = Vec::new();
            for rel in ["Local State", "Default/Bookmarks", "Default/Preferences"] {
                let (size, sha) = hash_file(&s.join("raw").join(rel)).unwrap();
                let blob = space.blob_path(&sha);
                fs::create_dir_all(blob.parent().unwrap()).unwrap();
                zstd_compress(&s.join("raw").join(rel), &blob).unwrap();
                files.push(json!({"path": rel, "size": size, "sha256": sha}));
            }
            fs::write(s.join("files.json"), serde_json::to_vec(&json!({"format": "ownurls.files.v1", "files": files})).unwrap()).unwrap();
            fs::remove_dir_all(s.join("raw")).unwrap();
        }
        // An unrelated blob that no import refers to is never deleted.
        let stray = space.blobs_dir().join("ff").join(format!("{}.zst", "f".repeat(64)));
        fs::create_dir_all(stray.parent().unwrap()).unwrap();
        fs::write(&stray, b"x").unwrap();
        assert_eq!(count_files(&space.blobs_dir()), 5);
        // Readable before migrating too.
        assert_eq!(fs::read_to_string(space.raw_file(&a, "Default/Bookmarks").unwrap().unwrap()).unwrap(), bookmarks_with("https://a.example/"));
        let r = space.migrate_chrome(false).unwrap();
        for s in [&a, &b] {
            assert_eq!(count_files(&s.join("raw")), 3, "{r:?}");
            assert!(!s.join("files.json").exists());
        }
        let last = r.last().unwrap();
        assert_eq!(last["blobs_removed"], 4, "{r:?}");
        assert!(stray.is_file(), "a blob not held by any raw/ stays");
        let out = dir.path().join("x");
        space.extract_chrome(&b, &out).unwrap();
        assert_eq!(fs::read_to_string(out.join("raw/Default/Bookmarks")).unwrap(), bookmarks_with("https://b.example/"));
    }

    #[test]
    fn a_synced_device_state_always_gives_the_same_moment() {
        let dir = crate::testdir::tempdir().unwrap();
        let header = json!({"key": "sessions-dt-h", "decoded": {"1": "dev", "2": {"2": [], "3": "Phone", "4": 6, "6": 1700000000000i64}}});
        let mut lines = vec![header.to_string()];
        // Unreferenced tabs without times: only the tab id can order them.
        for id in 1..=40 {
            lines.push(json!({"key": format!("sessions-dt-t{id}"), "decoded": {"1": "dev", "3": {"1": id, "7": [{"2": format!("https://t{id}.example/")}]}}}).to_string());
        }
        fs::write(dir.path().join("sync_url_entries.jsonl"), lines.join("\n")).unwrap();
        let once = || serde_json::to_string(&sync_devices(dir.path(), None)[0].windows).unwrap();
        let first = once();
        for _ in 0..5 {
            assert_eq!(once(), first);
        }
    }

    #[test]
    fn identical_records_from_a_second_source_are_mirrors() {
        let dir = crate::testdir::tempdir().unwrap();
        let space = Space::create(&dir.path().join("sp"), None).unwrap();
        let (a, b) = (dir.path().join("a.json"), dir.path().join("b.json"));
        fs::write(&a, SB).unwrap();
        // Same backup plus a newer snapshot, and snapshot 2 changed (same id, other content).
        let newer = SB.replace(r#"{"id":2,"created":1757146999000,"type":"browser-closed","windows":[{"id":5,"tabs":[{"url":"https://b.example/x","title":"Bee","id":2}]}]}"#,
            r#"{"id":2,"created":1757146999000,"type":"browser-closed","windows":[{"id":5,"tabs":[{"url":"https://b.example/x","title":"Bee 2","id":2}]}]},{"id":3,"created":1757147999000,"type":"snapshot-scheduled","windows":[]}"#);
        assert_ne!(newer, SB);
        fs::write(&b, newer).unwrap();
        let (ida, ..) = space.add_session_buddy(&a).unwrap();
        let (idb, ..) = space.add_session_buddy(&b).unwrap();
        let c = space.connect().unwrap();
        let rep = duplicate_report(&c).unwrap();
        let ra = rep.iter().find(|r| r["source"] == ida.as_str()).unwrap();
        let rb = rep.iter().find(|r| r["source"] == idb.as_str()).unwrap();
        // The collection (with its link) is identical, so it is a mirror as a whole moment.
        assert_eq!((ra["items"]["base"].as_i64(), rb["items"]["base"].as_i64()), (Some(1), Some(0)), "{rb}");
        assert_eq!(rb["moments"]["mirror"], 2, "collection + snapshot 1: {rb}");
        assert_eq!(ra["moments"]["base_with_mirrors"], 2);
        assert_eq!(rb["moments_same_id_other_content"], 1, "snapshot 2 changed");
        assert_eq!(rb["moments"]["base"], 2, "snapshot 3 is new, snapshot 2 is kept as a variant");
        let variant: String = c.query_row("SELECT data FROM moments WHERE ext_id = ?1", [format!("sb-snapshot:2@{idb}")], |r| r.get(0)).unwrap();
        assert!(variant.contains("Bee 2"));
        // Reindex reproduces the same bases and mirrors.
        drop(c);
        space.reindex().unwrap();
        let c = space.connect().unwrap();
        assert_eq!(duplicate_report(&c).unwrap(), rep);
        // An identical record from another source is a mirror of its base.
        let (url, title, time, context) = c.query_row("SELECT url, title, time, context FROM items WHERE kind='collection_link'", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, String>(3)?))).unwrap();
        insert_item(&c, &idb, "session-buddy", ItemRow { kind: "collection_link", url: &url, title: &title, time: time.as_deref(), context: &context, moment: None, data: None }).unwrap();
        let d = source_detail(&c, &idb, 10, &duplicate_report(&c).unwrap()).unwrap();
        assert_eq!(d["mirrors"][0]["base"], ida.as_str(), "{d}");
        assert_eq!(d["mirrors"][0]["copies"], 1);
        assert_eq!(url_detail(&c, &url).unwrap()["rows"][0]["mirrors"][0], idb.as_str());
    }

    #[test]
    fn old_layout_moves_to_data_and_cache() {
        let dir = crate::testdir::tempdir().unwrap();
        let root = dir.path().join("sp");
        fs::create_dir_all(root.join("sources/session-buddy/x")).unwrap();
        fs::write(root.join("sources/session-buddy/x/f.json.zst"), "z").unwrap();
        fs::write(root.join("space.json"), r#"{"name":"old"}"#).unwrap();
        fs::write(root.join("index.sqlite"), "").unwrap();
        let s = Space::open(&root).unwrap();
        assert_eq!(s.name(), "old");
        assert!(s.sources_dir().join("session-buddy/x/f.json.zst").is_file());
        assert!(s.index_path().is_file() && !root.join("index.sqlite").exists() && !root.join("sources").exists());
        assert!(Space::open(&root).is_ok(), "opening again is a no-op");
        assert!(Space::create(&root, None).is_err());
    }

    #[test]
    fn unnamed_window_is_labelled_like_chrome() {
        let tab = |title: &str, active: bool| MTab { url: "https://shop.example/x".into(), title: title.into(), active, ..Default::default() };
        assert_eq!(unnamed_window_label(&[tab("a", false), tab("shop.example", true), tab("b", false)]).unwrap(), "shop.example and 2 other tabs");
        assert_eq!(unnamed_window_label(&[tab("", true)]).unwrap(), "shop.example");
        let long = "An example of a long article title that would be cut off by the label";
        assert_eq!(unnamed_window_label(&[tab(long, true), tab("x", false)]).unwrap(), "An example of a long article title that would be cut of... and 1 other tab");
        assert!(unnamed_window_label(&[]).is_none());
    }

    #[test]
    fn history_chain_recovers_all_older_entries() {
        let dir = crate::testdir::tempdir().unwrap();
        let urls = (1..=5).map(|i| format!(r#"{{"id":{i},"url":"https://e/{i}","title":"T{i}"}}"#)).collect::<Vec<_>>().join("\n");
        fs::write(dir.path().join("history_urls.jsonl"), urls).unwrap();
        // Chain 1 <- 2 (opener) <- 3 (from) <- 4 <- 5; visit times 100..500 s.
        let visits = [(1, 0, 0), (2, 0, 1), (3, 2, 0), (4, 3, 0), (5, 4, 0)]
            .iter()
            .map(|(id, from, opener)| format!(r#"{{"id":{id},"url":{id},"visit_time":{},"from_visit":{from},"opener_visit":{opener}}}"#, id * 100_000_000))
            .collect::<Vec<_>>()
            .join("\n");
        fs::write(dir.path().join("history_visits.jsonl"), visits).unwrap();
        let chains = HistoryChains::load(dir.path()).unwrap();
        // Chrome kept only entries 4 and 5 on disk.
        let mut h = vec![
            MNav { url: "https://e/4".into(), raw_time: Some(400_000_000), ..Default::default() },
            MNav { url: "https://e/5".into(), raw_time: Some(500_000_000), current: true, ..Default::default() },
        ];
        chains.extend(&mut h);
        let urls: Vec<_> = h.iter().map(|n| (n.url.as_str(), n.recovered)).collect();
        assert_eq!(urls, vec![("https://e/1", true), ("https://e/2", true), ("https://e/3", true), ("https://e/4", false), ("https://e/5", false)]);
        assert!(h[4].current);
    }

    #[test]
    fn gc_links_only_identical_files() {
        let dir = crate::testdir::tempdir().unwrap();
        let space = Space::create(&dir.path().join("sp"), None).unwrap();
        let src = space.sources_dir().join("chrome");
        for (d, body) in [("a", "same bytes"), ("b", "same bytes"), ("c", "same bytez")] {
            fs::create_dir_all(src.join(d)).unwrap();
            fs::write(src.join(d).join("Bookmarks"), body).unwrap();
        }
        let m = gc(&space, true).unwrap();
        assert_eq!((m["duplicate_files"].as_u64(), m["linked_now"].as_u64()), (Some(1), Some(0)), "mark changes nothing on disk");
        let c = space.connect().unwrap();
        let row: (String, String, i64) = c.query_row("SELECT path, base_source, linked FROM file_dups", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        assert_eq!(row, ("sources/chrome/b/Bookmarks".to_string(), "chrome/a".to_string(), 0));
        let r = gc(&space, false).unwrap();
        assert_eq!(r["linked_now"], 1);
        assert_eq!(gc(&space, false).unwrap()["linked_now"], 0, "already linked files are not linked again");
        assert_eq!(fs::read_to_string(src.join("b/Bookmarks")).unwrap(), "same bytes");
        assert_eq!(fs::read_to_string(src.join("c/Bookmarks")).unwrap(), "same bytez");
        assert!(!src.join("b/Bookmarks.gc-link").exists());
    }

    #[test]
    fn fts_query_quotes_words_as_prefixes() {
        assert_eq!(fts_query("git hub/x"), "\"git\"* \"hub\"* \"x\"*");
        assert_eq!(fts_query("  "), "");
    }
}
}

pub mod extension {
//! A tiny unpacked Chrome extension that lets the ownurls page focus an already open tab.
//! Load it once per profile from chrome://extensions (Developer mode -> Load unpacked).

pub const MANIFEST: &str = r#"{
  "manifest_version": 3,
  "name": "ownurls focus",
  "version": "0.1",
  "description": "Lets the local ownurls page focus an already open tab.",
  "permissions": ["tabs"],
  "background": { "service_worker": "background.js" },
  "content_scripts": [{ "matches": ["http://127.0.0.1/*", "http://localhost/*"], "js": ["content.js"] }]
}
"#;

pub const BACKGROUND: &str = r#"// Find a tab with the url in this profile, focus its window and activate it.
chrome.runtime.onMessage.addListener((msg, sender, reply) => {
  if (!msg || msg.type !== 'focus') return;
  const norm = u => (u || '').replace(/#.*$/, '');
  chrome.tabs.query({}, tabs => {
    const t = tabs.find(t => t.url === msg.url) || tabs.find(t => norm(t.url) === norm(msg.url));
    if (!t) return reply({ found: false, tabs: tabs.length });
    chrome.windows.update(t.windowId, { focused: true }, () =>
      chrome.tabs.update(t.id, { active: true }, () => reply({ found: true, windowId: t.windowId, index: t.index })));
  });
  return true;
});
"#;

pub const CONTENT: &str = r#"// Bridge between the ownurls page and the extension.
document.documentElement.dataset.ownurlsExtension = '1';
window.addEventListener('message', e => {
  if (e.source !== window || !e.data || e.data.type !== 'ownurls-focus') return;
  chrome.runtime.sendMessage({ type: 'focus', url: e.data.url }, r =>
    window.postMessage(Object.assign({ type: 'ownurls-focus-result', id: e.data.id }, r || { found: false }), '*'));
});
"#;

pub fn write(dir: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join("manifest.json"), MANIFEST)?;
    std::fs::write(dir.join("background.js"), BACKGROUND)?;
    std::fs::write(dir.join("content.js"), CONTENT)
}
}


pub mod treeview {
//! Server-side view of the space tree, so the browser loads only what it shows:
//! containers for the tree, one page of urls for the selected node, a url's history on demand,
//! and search hits computed here.

use serde_json::{Value, json};
use std::collections::HashMap;

/// Leaf kinds shown as urls in the right panel; `nav` entries are their history.
pub const URL_KINDS: [&str; 8] = ["tab", "bookmark", "visit", "search", "download", "shortcut", "top_site", "page"];

pub struct Node {
    pub k: String,
    pub n: String,
    pub u: Option<String>,
    pub t: Option<String>,
    pub m: Option<String>,
    pub parent: Option<usize>,
    /// End of this node's subtree in pre-order (exclusive).
    pub end: usize,
    pub kids: Vec<usize>,
    /// Url places in the subtree (a url in three tabs counts three times).
    pub cnt: usize,
    /// Different urls in the subtree: what the Links list shows for this node.
    pub links: usize,
    /// The same without archived places (the Archived switch off).
    pub links_now: usize,
    /// Inside an Archived part: from earlier captures, no longer in the newest.
    pub archived: bool,
    /// The link's last active visit (History foreground time), when later than any place's time.
    pub a: Option<String>,
    /// Closed here at (exact, Chrome's recently closed), or gone by (absent from the next capture).
    pub c: Option<String>,
    pub cb: Option<String>,
    /// Inside a Current part: open in a device's newest capture.
    pub current: bool,
    /// Identity of the path to this node (its ancestors' names): identical copies of the same place
    /// from different exports share it, so they count as one place.
    pub path: u64,
    /// Lowercase text searched: own name/url, plus history entries for urls.
    pub q: String,
    pub profile: usize,
}

pub struct Flat {
    /// Different urls in the whole tree (the "All links" count), and without archived places.
    pub links: usize,
    pub links_now: usize,
    pub nodes: Vec<Node>,
    pub roots: Vec<usize>,
    pub profiles: Vec<String>,
    pub source: Option<String>,
}

fn is_url(k: &str) -> bool {
    URL_KINDS.contains(&k)
}

fn is_box(k: &str) -> bool {
    !is_url(k) && k != "nav"
}

/// A place of a link: a url node, or an entry in a tab's back/forward history.
fn is_place(k: &str) -> bool {
    is_url(k) || k == "nav"
}

impl Flat {
    pub fn from_tree(tree: &Value) -> Flat {
        let mut f = Flat { links: 0, links_now: 0, nodes: Vec::new(), roots: Vec::new(), profiles: Vec::new(), source: tree["source"].as_str().map(str::to_string) };
        for r in tree["roots"].as_array().into_iter().flatten() {
            let profile = r["m"].as_str().and_then(|m| m.strip_prefix("Chrome profile ")).unwrap_or("").to_string();
            f.profiles.push(profile);
            let p = f.profiles.len() - 1;
            let id = f.add(r, None, p);
            f.roots.push(id);
        }
        f.count_links();
        f
    }

    /// Different urls under each container: one pass over each subtree with a reused set
    /// (about nodes × depth work, done once per tree).
    fn count_links(&mut self) {
        let mut ids: HashMap<&str, u32> = HashMap::new();
        let url_id: Vec<u32> = self
            .nodes
            .iter()
            .map(|n| match (is_place(&n.k), n.u.as_deref()) {
                (true, Some(u)) => {
                    let next = ids.len() as u32 + 1;
                    *ids.entry(u).or_insert(next)
                }
                _ => 0,
            })
            .collect();
        drop(ids);
        let archived: Vec<bool> = self.nodes.iter().map(|n| n.archived).collect();
        let mut set = std::collections::HashSet::new();
        let mut count = |lo: usize, hi: usize, with_archived: bool| {
            set.clear();
            set.extend((lo..hi).filter(|&j| url_id[j] != 0 && (with_archived || !archived[j])).map(|j| url_id[j]));
            set.len()
        };
        let counts: Vec<(usize, usize)> = (0..self.nodes.len())
            .map(|i| if is_box(&self.nodes[i].k) { (count(i, self.nodes[i].end, true), count(i, self.nodes[i].end, false)) } else { (self.nodes[i].links, self.nodes[i].links_now) })
            .collect();
        let (all, now) = (count(0, self.nodes.len(), true), count(0, self.nodes.len(), false));
        for (n, (l, ln)) in self.nodes.iter_mut().zip(counts) {
            n.links = l;
            n.links_now = ln;
        }
        self.links = all;
        self.links_now = now;
    }

    fn add(&mut self, v: &Value, parent: Option<usize>, profile: usize) -> usize {
        let s = |k: &str| v[k].as_str().filter(|x| !x.is_empty()).map(str::to_string);
        let k = s("k").unwrap_or_default();
        let n = v["n"].as_str().unwrap_or("").to_string();
        let mut q = format!("{} {}", n, s("u").unwrap_or_default()).to_lowercase();
        if is_url(&k) {
            for c in v["c"].as_array().into_iter().flatten() {
                q.push(' ');
                q.push_str(&format!("{} {}", c["n"].as_str().unwrap_or(""), c["u"].as_str().unwrap_or("")).to_lowercase());
            }
        }
        let id = self.nodes.len();
        let archived = k == "archived" || parent.is_some_and(|p| self.nodes[p].archived);
        let current = k == "current" || parent.is_some_and(|p| self.nodes[p].current);
        let one = usize::from(is_url(&k));
        let path = parent.map(|p| {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (self.nodes[p].path, &self.nodes[p].n).hash(&mut h);
            h.finish()
        });
        self.nodes.push(Node { k: k.clone(), n, u: s("u"), t: s("t"), m: s("m"), parent, end: 0, kids: Vec::new(), cnt: one, links: one, links_now: if archived { 0 } else { one }, archived, a: s("a"), c: s("c"), cb: s("cb"), current, path: path.unwrap_or(0), q, profile });
        for c in v["c"].as_array().into_iter().flatten() {
            let cid = self.add(c, Some(id), profile);
            self.nodes[id].kids.push(cid);
            self.nodes[id].cnt += self.nodes[cid].cnt;
        }
        self.nodes[id].end = self.nodes.len();
        id
    }

    /// Containers only, nested, for the tree.
    pub fn containers(&self) -> Value {
        fn box_json(f: &Flat, i: usize) -> Value {
            let n = &f.nodes[i];
            let kids: Vec<Value> = n.kids.iter().filter(|&&c| is_box(&f.nodes[c].k)).map(|&c| box_json(f, c)).collect();
            let mut o = json!({"i": i, "k": n.k, "n": n.n, "cnt": n.links, "now": n.links_now, "places": n.cnt});
            if let Some(m) = &n.m {
                o["m"] = json!(m);
            }
            if !kids.is_empty() {
                o["c"] = Value::Array(kids);
            }
            o
        }
        json!({"source": self.source, "links": self.links, "links_now": self.links_now, "roots": self.roots.iter().map(|&r| box_json(self, r)).collect::<Vec<_>>()})
    }

    /// Urls matching `q` in pre-order. A container whose name matches contributes all its urls.
    /// `scope` limits the search to one subtree (the scope's own name does not count as a match).
    pub fn hits(&self, q: &str, scope: Option<usize>, archived: bool) -> Vec<usize> {
        let q = q.to_lowercase();
        let (lo, hi) = scope.map(|s| (s, self.nodes[s].end)).unwrap_or((0, self.nodes.len()));
        let mut out = Vec::new();
        let mut i = lo;
        while i < hi {
            let n = &self.nodes[i];
            if is_box(&n.k) && Some(i) != scope && n.n.to_lowercase().contains(&q) {
                out.extend((i..n.end).filter(|&j| is_url(&self.nodes[j].k)));
                i = n.end;
                continue;
            }
            if is_url(&n.k) && n.q.contains(&q) {
                out.push(i);
            }
            i += 1;
        }
        if !archived {
            out.retain(|&i| !self.nodes[i].archived);
        }
        out
    }

    /// Hit counts per container and the ordered hits (url, its container) for find mode.
    pub fn hits_json(&self, q: &str, scope: Option<usize>, archived: bool) -> Value {
        let hits = self.hits(q, scope, archived);
        let mut counts: HashMap<usize, usize> = HashMap::new();
        for &h in &hits {
            let mut p = self.nodes[h].parent;
            while let Some(x) = p {
                *counts.entry(x).or_default() += 1;
                p = self.nodes[x].parent;
            }
        }
        let order: Vec<Value> = hits.iter().take(20_000).map(|&h| json!([h, self.nodes[h].parent])).collect();
        json!({"total": hits.len(), "counts": counts.into_iter().map(|(k, v)| (k.to_string(), json!(v))).collect::<serde_json::Map<_, _>>(), "order": order})
    }

    /// How strongly a place represents its link, lower first: 0 your structure (saved group,
    /// bookmark), 1 an open tab on this computer, 2 an open tab elsewhere, 3 archived,
    /// 4 history and journeys, 5 Chrome's internal lists, 6 other pages. A back/forward entry ranks
    /// after the tab that shows the page.
    fn rank(&self, i: usize) -> (u8, bool) {
        let nav = self.nodes[i].k == "nav";
        let (mut structure, mut current, mut local, mut internal, mut others) = (false, false, false, false, false);
        let mut p = self.nodes[i].parent;
        while let Some(x) = p {
            let n = &self.nodes[x];
            match n.k.as_str() {
                // Saved tab groups and bookmarks are the user's intentional structure; Session Buddy
                // collections are snapshots (user, 2026-12-05), ranked with history.
                "saved_group" | "saved_groups" | "bookmarks" | "folder" => structure = true,
                "current" => current = true,
                "device" if current => local = n.n.starts_with("This computer"),
                "internal" => internal = true,
                "others" => others = true,
                _ => {}
            }
            p = n.parent;
        }
        let r = if others {
            6
        } else if internal {
            5
        } else if self.nodes[i].archived {
            3
        } else if structure {
            0
        } else if current {
            if local { 1 } else { 2 }
        } else {
            4
        };
        (r, nav)
    }

    fn host(u: &str) -> String {
        u.split('/').nth(2).unwrap_or("(no host)").to_string()
    }

    fn crumbs(&self, i: usize, stop: Option<usize>) -> String {
        let mut parts = Vec::new();
        let mut p = self.nodes[i].parent;
        while let Some(x) = p {
            if Some(x) == stop {
                break;
            }
            parts.push(self.nodes[x].n.as_str());
            p = self.nodes[x].parent;
        }
        parts.reverse();
        parts.join(" › ")
    }

    /// One page of urls under `node` (all when None), filtered by `q`, in tree / time / host order.
    /// With `focus`, the page containing that url is returned.
    #[allow(clippy::too_many_arguments)]
    pub fn urls(&self, node: Option<usize>, q: &str, scope: Option<usize>, order: &str, offset: usize, limit: usize, focus: Option<usize>, archived: bool) -> Value {
        let (lo, hi) = node.map(|s| (s, self.nodes[s].end)).unwrap_or((0, self.nodes.len()));
        let mut list: Vec<usize> = if q.is_empty() { (lo..hi).filter(|&i| is_url(&self.nodes[i].k)).collect() } else { self.hits(q, scope, archived).into_iter().filter(|&i| i >= lo && i < hi).collect() };
        // Links (last active) also lists pages seen only in a tab's back/forward history.
        if order == "time" {
            if q.is_empty() {
                list.extend((lo..hi).filter(|&i| self.nodes[i].k == "nav"));
            } else {
                let q = q.to_lowercase();
                list.extend((lo..hi).filter(|&i| self.nodes[i].k == "nav" && format!("{} {}", self.nodes[i].n, self.nodes[i].u.as_deref().unwrap_or("")).to_lowercase().contains(&q)));
            }
        }
        match order {
            "time" => list.sort_by(|a, b| self.nodes[*b].t.cmp(&self.nodes[*a].t)),
            "host" => list.sort_by_key(|&i| (Self::host(self.nodes[i].u.as_deref().unwrap_or("")), i)),
            _ => {}
        }
        if !archived {
            list.retain(|&i| !self.nodes[i].archived);
        }
        // Last active first lists each link once, at its main place (see `rank`), with the number of
        // distinct places: identical copies of a place from different exports count once.
        let mut places: HashMap<&str, usize> = HashMap::new();
        let mut copies: HashMap<&str, usize> = HashMap::new();
        let mut active: HashMap<&str, &str> = HashMap::new();
        // Per link: first seen, closed exactly, gone by, and whether it is open somewhere now.
        let mut opened: HashMap<&str, &str> = HashMap::new();
        let mut closed: HashMap<&str, &str> = HashMap::new();
        let mut gone: HashMap<&str, &str> = HashMap::new();
        let mut open_now: std::collections::HashSet<&str> = std::collections::HashSet::new();
        if order == "time" {
            let url = |i: usize| self.nodes[i].u.as_deref().unwrap_or("");
            let mut distinct = std::collections::HashSet::new();
            let mut best: HashMap<&str, usize> = HashMap::new();
            for &i in &list {
                let (u, n) = (url(i), &self.nodes[i]);
                *copies.entry(u).or_default() += 1;
                if distinct.insert((u, n.path)) {
                    *places.entry(u).or_default() += 1;
                }
                for t in [n.t.as_deref(), n.a.as_deref()].into_iter().flatten() {
                    let e = active.entry(u).or_insert(t);
                    if t > *e {
                        *e = t;
                    }
                }
                if let Some(t) = n.t.as_deref() {
                    let e = opened.entry(u).or_insert(t);
                    if t < *e {
                        *e = t;
                    }
                }
                for (m, t) in [(&mut closed, n.c.as_deref()), (&mut gone, n.cb.as_deref())] {
                    if let Some(t) = t {
                        let e = m.entry(u).or_insert(t);
                        if t > *e {
                            *e = t;
                        }
                    }
                }
                if n.current && !n.archived {
                    open_now.insert(u);
                }
                let key = |j: usize| (self.rank(j), std::cmp::Reverse(self.nodes[j].t.clone()), j);
                match best.get(u) {
                    Some(&b) if key(b) <= key(i) => {}
                    _ => {
                        best.insert(u, i);
                    }
                }
            }
            list = best.into_values().collect();
            list.sort_by(|&x, &y| active.get(url(y)).cmp(&active.get(url(x))).then(x.cmp(&y)));
        }
        let mut hosts: Vec<(String, usize)> = Vec::new();
        if order == "host" {
            for &i in &list {
                let h = Self::host(self.nodes[i].u.as_deref().unwrap_or(""));
                match hosts.last_mut() {
                    Some((last, n)) if *last == h => *n += 1,
                    _ => hosts.push((h, 1)),
                }
            }
        }
        let offset = focus.and_then(|f| list.iter().position(|&i| i == f)).map(|p| p / limit * limit).unwrap_or(offset);
        let rows: Vec<Value> = list
            .iter()
            .skip(offset)
            .take(limit)
            .map(|&i| {
                let n = &self.nodes[i];
                let navs = n.kids.len();
                let rec = n.kids.iter().filter(|&&c| self.nodes[c].m.as_deref() == Some("from History")).count();
                let u = n.u.as_deref().unwrap_or("");
                // Last active orders and labels the row; `pt` is this place's own time.
                let t = active.get(u).map(|s| s.to_string()).or(n.t.clone());
                let shut = !open_now.contains(u);
                // A close before the last activity is not the link's close (it was used again later).
                let last = active.get(u).copied().unwrap_or("");
                let closed = closed.get(u).copied().filter(|c| *c >= last);
                let gone = gone.get(u).copied().filter(|g| *g >= last);
                json!({"i": i, "k": n.k, "n": n.n, "u": n.u, "t": t, "pt": n.t, "m": n.m, "crumbs": self.crumbs(i, node), "navs": navs, "rec": rec,
                       "opened": opened.get(u), "closed": closed.filter(|_| shut), "gone_by": gone.filter(|_| shut && closed.is_none()), "open": !shut,
                       "profile": self.profiles.get(n.profile), "host": Self::host(n.u.as_deref().unwrap_or("")),
                       "places": places.get(u).copied().unwrap_or(1), "copies": copies.get(u).copied().unwrap_or(1)})
            })
            .collect();
        json!({"total": list.len(), "offset": offset, "rows": rows, "hosts": hosts})
    }

    /// History entries of one url.
    pub fn nav(&self, i: usize) -> Value {
        let Some(n) = self.nodes.get(i) else { return json!([]) };
        Value::Array(n.kids.iter().map(|&c| { let x = &self.nodes[c]; json!({"n": x.n, "u": x.u, "t": x.t, "m": x.m}) }).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_tree_pages_and_hits() {
        let tree = json!({"source": "s", "roots": [{"k": "profile", "n": "P", "m": "Chrome profile Default", "c": [
            {"k": "window", "n": "Main", "c": [
                {"k": "group", "n": "work", "c": [{"k": "tab", "n": "A", "u": "https://a.ro/x", "t": "2026-01-02", "c": [
                    {"k": "nav", "n": "old", "u": "https://old.ro/", "m": "from History"}, {"k": "nav", "n": "A", "u": "https://a.ro/x", "m": "current"}]}]},
                {"k": "tab", "n": "B", "u": "https://b.com/y", "t": "2026-01-03"}]}]}]});
        let f = Flat::from_tree(&tree);
        let c = f.containers();
        assert_eq!(c["roots"][0]["cnt"], 3, "a.ro, b.com and old.ro from A's back/forward history");
        assert_eq!(c["roots"][0]["places"], 2);
        assert_eq!(c["roots"][0]["c"][0]["c"][0]["n"], "work");
        assert!(c["roots"][0]["c"][0]["c"][0].get("c").is_none(), "urls are not in the container tree");
        // A container name match brings its urls; history text matches the tab.
        assert_eq!(f.hits("wor", None, true).len(), 1);
        assert_eq!(f.hits("old.ro", None, true).len(), 1);
        let r = f.urls(None, "", None, "time", 0, 10, None, true);
        assert_eq!(r["rows"][0]["n"], "B");
        assert_eq!(r["rows"][0]["places"], 1);
        assert_eq!(r["rows"][1]["rec"], 1);
        assert_eq!(r["rows"][1]["profile"], "Default");
        assert_eq!(r["rows"][1]["crumbs"], "P › Main › work");
        let h = f.urls(None, "", None, "host", 0, 10, None, true);
        assert_eq!(h["hosts"][0][0], "a.ro");
        let a = r["rows"][1]["i"].as_u64().unwrap() as usize;
        assert_eq!(f.nav(a).as_array().unwrap().len(), 2);
        let p = f.urls(None, "", None, "tree", 0, 1, Some(a + 3), true);
        assert_eq!(p["offset"], 1, "focus selects the page that holds the url");
    }

    #[test]
    fn the_main_place_is_chosen_by_meaning_and_identical_copies_count_once() {
        let tree = json!({"roots": [{"k": "profile", "n": "P", "c": [
            {"k": "device", "n": "Phone copy of this computer", "c": [{"k": "current", "n": "Current", "c": [{"k": "tab", "n": "x stale", "u": "https://x.example/", "t": "2026-08-07T00:00:00Z", "a": "2026-12-05T09:00:00Z"}]}]},
            {"k": "device", "n": "This computer · HOST", "c": [{"k": "current", "n": "Current", "c": [{"k": "tab", "n": "x here", "u": "https://x.example/", "t": "2026-12-01T00:00:00Z", "a": "2026-12-05T09:00:00Z"}]}]},
            {"k": "collections", "n": "Saved collections", "c": [
                {"k": "collection", "n": "Reading", "c": [{"k": "tab", "n": "y v1", "u": "https://y.example/", "t": "2026-01-01T00:00:00Z"}]},
                {"k": "collection", "n": "Reading", "c": [{"k": "tab", "n": "y v2", "u": "https://y.example/", "t": "2026-02-01T00:00:00Z"},
                                                         {"k": "tab", "n": "x in a collection", "u": "https://x.example/", "t": "2026-12-04T00:00:00Z"}]}]}]}]});
        let f = Flat::from_tree(&tree);
        let r = f.urls(None, "", None, "time", 0, 10, None, true);
        let rows = r["rows"].as_array().unwrap();
        assert_eq!(rows[0]["n"], "x here", "this computer's open tab, not the stale copy, although both carry the same last active");
        assert_eq!((rows[0]["t"].as_str(), rows[0]["pt"].as_str()), (Some("2026-12-05T09:00:00Z"), Some("2026-12-01T00:00:00Z")), "row time = last active; pt = the place's own time");
        assert_eq!(rows[1]["n"], "y v2", "newest copy within the same rank");
        assert_eq!(rows[1]["places"], 1, "the same collection from two exports is one place");
        assert_eq!(rows[1]["copies"], 2, "and two copies");
        assert_eq!(rows[0]["places"], 3);
    }

    #[test]
    fn a_link_shows_when_it_opened_and_closed_but_closing_is_not_activity() {
        let tree = json!({"roots": [{"k": "profile", "n": "P", "c": [
            {"k": "device", "n": "This computer", "c": [
                {"k": "current", "n": "Current", "c": [{"k": "tab", "n": "open", "u": "https://open.example/", "t": "2026-12-01T00:00:00Z", "cb": "2026-12-02T00:00:00Z"}]},
                {"k": "archived", "n": "Archived", "c": [
                    {"k": "tab", "n": "gone", "u": "https://gone.example/", "t": "2026-11-20T00:00:00Z", "cb": "2026-11-28T00:00:00Z"},
                    {"k": "tab", "n": "open before", "u": "https://open.example/", "t": "2026-11-01T00:00:00Z", "cb": "2026-11-05T00:00:00Z"}]}]},
            {"k": "internal", "n": "Internal", "c": [{"k": "recently_closed", "n": "Chrome recently closed", "c": [
                {"k": "tab", "n": "bulk closed", "u": "https://bulk.example/", "t": "2026-10-01T00:00:00Z", "c": "2026-12-04T19:00:00Z"}]}]}]}]});
        let f = Flat::from_tree(&tree);
        let r = f.urls(None, "", None, "time", 0, 10, None, true);
        let rows = r["rows"].as_array().unwrap();
        let by = |n: &str| rows.iter().find(|x| x["u"].as_str().unwrap().contains(n)).unwrap().clone();
        assert_eq!(rows.last().unwrap()["u"], "https://bulk.example/", "a bulk close does not move a link up");
        let b = by("bulk");
        assert_eq!((b["closed"].as_str(), b["opened"].as_str()), (Some("2026-12-04T19:00:00Z"), Some("2026-10-01T00:00:00Z")));
        let g = by("gone");
        assert_eq!((g["gone_by"].as_str(), g["closed"].as_str()), (Some("2026-11-28T00:00:00Z"), None));
        let o = by("open.example");
        assert_eq!((o["open"].as_bool(), o["gone_by"].as_str(), o["opened"].as_str()), (Some(true), None, Some("2026-11-01T00:00:00Z")), "open now: no close time; opened = first seen anywhere");
    }

    #[test]
    fn last_active_lists_each_url_once_with_its_places() {
        let tree = json!({"roots": [{"k": "profile", "n": "P", "c": [
            {"k": "current", "n": "Current", "c": [{"k": "tab", "n": "A now", "u": "https://a.example/", "t": "2026-12-05T10:00:00Z"}]},
            {"k": "archived", "n": "Archived", "c": [{"k": "tab", "n": "A before", "u": "https://a.example/", "t": "2026-11-01T10:00:00Z"},
                                                     {"k": "tab", "n": "B", "u": "https://b.example/", "t": "2026-11-20T10:00:00Z"}]},
            {"k": "others", "n": "Other pages", "c": [{"k": "page", "n": "C", "u": "https://c.example/", "t": "2025-01-01T00:00:00Z"}]}]}]});
        let f = Flat::from_tree(&tree);
        let r = f.urls(None, "", None, "time", 0, 10, None, true);
        let names: Vec<&str> = r["rows"].as_array().unwrap().iter().map(|x| x["n"].as_str().unwrap()).collect();
        assert_eq!(names, ["A now", "B", "C"], "newest place of each url, newest first");
        assert_eq!((r["total"].as_u64(), r["rows"][0]["places"].as_u64()), (Some(3), Some(2)));
        assert_eq!(f.urls(None, "", None, "tree", 0, 10, None, true)["total"], 4, "tree order keeps every place");
        let c = f.containers();
        assert_eq!((c["roots"][0]["cnt"].as_u64(), c["roots"][0]["places"].as_u64()), (Some(3), Some(4)), "the tree counts links like the list");
        assert_eq!(c["links"], 3, "All links: different urls of the whole tree");
        assert_eq!(c["links_now"], 2, "without archived places: A (current) and C (Other pages is not archived)");
        let off = f.urls(None, "", None, "time", 0, 10, None, false);
        let names: Vec<&str> = off["rows"].as_array().unwrap().iter().map(|x| x["n"].as_str().unwrap()).collect();
        assert_eq!(names, ["A now", "C"], "Archived off hides archived places");
    }
}
}

pub mod server {
//! Minimal std HTTP server (localhost only) with a JSON API and one embedded page.

use crate::space::{self, Space};
use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() + 0 && i + 2 <= b.len() - 1 => {
                match u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
                    Ok(v) => {
                        out.push(v);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn parse_query(q: &str) -> HashMap<String, String> {
    q.split('&').filter(|p| !p.is_empty()).map(|p| {
        let (k, v) = p.split_once('=').unwrap_or((p, ""));
        (decode(k), decode(v))
    }).collect()
}

fn respond(stream: &mut TcpStream, status: &str, ctype: &str, body: &[u8]) -> std::io::Result<()> {
    write!(stream, "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", body.len())?;
    stream.write_all(body)
}

fn respond_cached(stream: &mut TcpStream, ctype: &str, body: &[u8]) -> std::io::Result<()> {
    write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: max-age=86400\r\nConnection: close\r\n\r\n", body.len())?;
    stream.write_all(body)
}

fn handle(space_root: &std::path::Path, mut stream: TcpStream) -> Result<()> {
    let mut line = String::new();
    let mut reader = BufReader::new(stream.try_clone()?);
    reader.read_line(&mut line)?;
    let mut ownurls_header = false;
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h)? == 0 || h == "\r\n" || h == "\n" {
            break;
        }
        ownurls_header |= h.to_ascii_lowercase().starts_with("x-ownurls:");
    }
    let method = line.split_whitespace().next().unwrap_or("GET").to_string();
    let target = line.split_whitespace().nth(1).unwrap_or("/");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let q = parse_query(query);
    let get = |k: &str| q.get(k).cloned().unwrap_or_default();
    let num = |k: &str, d: i64| q.get(k).and_then(|v| v.parse().ok()).unwrap_or(d);
    if path == "/log" {
        return Ok(respond(&mut stream, "200 OK", "text/html; charset=utf-8", LOG_PAGE.as_bytes())?);
    }
    if path == "/api/log" {
        let (lines, next) = crate::log::since(num("after", 0).max(0) as u64);
        let file = crate::log::file().map(|p| p.display().to_string());
        let body = json!({"lines": lines, "next": next, "file": file, "version": crate::full_version()});
        return Ok(respond(&mut stream, "200 OK", "application/json", body.to_string().as_bytes())?);
    }
    let rebuilding = REBUILD.lock().unwrap().clone();
    if let Some(status) = rebuilding {
        return Ok(if path == "/" {
            respond(&mut stream, "200 OK", "text/html; charset=utf-8", rebuild_page(&status).as_bytes())?
        } else {
            respond(&mut stream, "503 Service Unavailable", "application/json", json!({"rebuilding": status}).to_string().as_bytes())?
        });
    }
    if path == "/" {
        return Ok(respond(&mut stream, "200 OK", "text/html; charset=utf-8", PAGE.as_bytes())?);
    }
    if path == "/api/icon" {
        let space = Space::open(space_root)?;
        return Ok(match space::favicon(&space, &get("profile"), &get("url")) {
            Ok(Some(png)) => respond_cached(&mut stream, "image/png", &png)?,
            _ => respond(&mut stream, "404 Not Found", "text/plain", b"")?,
        });
    }
    if path == "/api/job" && method == "POST" {
        // Side effect: POST with the custom header only, like /api/open.
        if !ownurls_header {
            return Ok(respond(&mut stream, "403 Forbidden", "text/plain", b"POST with X-Ownurls header required")?);
        }
        let body = match start_job(space_root, &get("kind")) {
            Ok(v) => v.to_string(),
            Err(e) => json!({"error": format!("{e:#}")}).to_string(),
        };
        return Ok(respond(&mut stream, "200 OK", "application/json", body.as_bytes())?);
    }
    if path == "/api/job" {
        let body = JOB.lock().unwrap().clone().unwrap_or(Value::Null).to_string();
        return Ok(respond(&mut stream, "200 OK", "application/json", body.as_bytes())?);
    }
    if path == "/api/open" {
        // Side effect: only POST with the custom header, which a cross-site page cannot send without CORS.
        if method != "POST" || !ownurls_header {
            return Ok(respond(&mut stream, "403 Forbidden", "text/plain", b"POST with X-Ownurls header required")?);
        }
        let r = open_in_chrome(&get("profile"), &get("url"));
        let body = match r {
            Ok(v) => v.to_string(),
            Err(e) => json!({"error": format!("{e:#}")}).to_string(),
        };
        return Ok(respond(&mut stream, "200 OK", "application/json", body.as_bytes())?);
    }
    let space = Space::open(space_root)?;
    let c = space.connect()?;
    let result: Result<Value> = match path {
        "/api/search" => cached_search(&space, &c, &get("q"), &get("kind"), &get("source"), &get("sort"), num("limit", 50).min(500), num("offset", 0)),
        "/api/url" => space::url_detail(&c, &get("url")),
        "/api/moments" => space::moments(&c, &get("source"), &get("type"), num("limit", 100).min(1000), num("offset", 0)),
        "/api/moment" => space::moment(&c, num("id", 0)),
        "/api/tree" => {
            let v = cached_view(&space, &c)?;
            return Ok(respond(&mut stream, "200 OK", "application/json", v.containers.as_bytes())?);
        }
        "/api/urls" => {
            let v = cached_view(&space, &c)?;
            let id = |k: &str| q.get(k).and_then(|x| x.parse::<usize>().ok()).filter(|&i| i < v.flat.nodes.len());
            Ok(v.flat.urls(id("node"), &get("q"), id("scope"), &get("order"), num("offset", 0).max(0) as usize, num("limit", 300).clamp(1, 2000) as usize, id("focus"), get("archived") != "0"))
        }
        "/api/nav" => {
            let v = cached_view(&space, &c)?;
            Ok(v.flat.nav(num("node", -1).max(0) as usize))
        }
        "/api/hits" => {
            let v = cached_view(&space, &c)?;
            let scope = q.get("scope").and_then(|x| x.parse::<usize>().ok()).filter(|&i| i < v.flat.nodes.len());
            Ok(if get("q").is_empty() { json!({"total": 0, "counts": {}, "order": []}) } else { v.flat.hits_json(&get("q"), scope, get("archived") != "0") })
        }
        "/api/fulltree" => {
            let body = cached_tree(&space, &c)?;
            return Ok(respond(&mut stream, "200 OK", "application/json", body.as_bytes())?);
        }
        "/api/sources" => space::sources(&c).map(|s| json!({"name": space.name(), "version": crate::full_version(), "sources": s, "stats": space.stats().ok(), "dups": cached_report(&space, &c).ok().map(|r| (*r).clone())})),
        "/api/source" => cached_report(&space, &c).and_then(|r| space::source_detail(&c, &get("id"), num("limit", 300).min(2000), &r)),
        _ => {
            return Ok(respond(&mut stream, "404 Not Found", "text/plain", b"not found")?);
        }
    };
    match result {
        Ok(v) => respond(&mut stream, "200 OK", "application/json", v.to_string().as_bytes())?,
        Err(e) => respond(&mut stream, "500 Internal Server Error", "application/json", json!({"error": format!("{e:#}")}).to_string().as_bytes())?,
    }
    Ok(())
}

fn chrome_exe() -> Option<std::path::PathBuf> {
    let mut c = vec![
        std::path::PathBuf::from(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
        std::path::PathBuf::from(r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe"),
        std::path::PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),
        std::path::PathBuf::from("/usr/bin/google-chrome"),
    ];
    if let Some(l) = std::env::var_os("LOCALAPPDATA") {
        c.push(std::path::PathBuf::from(l).join(r"Google\Chrome\Application\chrome.exe"));
    }
    c.into_iter().find(|p| p.is_file())
}

/// Open `url` as a new tab in the given Chrome profile (Chrome reuses the running instance).
fn open_in_chrome(profile: &str, url: &str) -> Result<Value> {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        anyhow::bail!("only http(s) urls can be opened");
    }
    if profile.chars().any(|c| c == '"' || c == '/' || c == '\\' || c.is_control()) {
        anyhow::bail!("invalid profile name");
    }
    let exe = chrome_exe().ok_or_else(|| anyhow::anyhow!("chrome executable not found"))?;
    let mut cmd = std::process::Command::new(exe);
    if !profile.is_empty() {
        cmd.arg(format!("--profile-directory={profile}"));
    }
    cmd.arg(url).spawn()?;
    Ok(json!({"opened": url, "profile": profile}))
}

/// Bumped after the page's import jobs, so the in-memory caches don't serve the index from before.
static GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn generation() -> u64 {
    GENERATION.load(std::sync::atomic::Ordering::SeqCst)
}

/// The page's import job (one at a time): {kind, label, running, started, finished, ok, summary}.
static JOB: std::sync::Mutex<Option<Value>> = std::sync::Mutex::new(None);

/// Start "chrome" (snapshot this user's Chrome into the space) or "session-buddy" (scan the known
/// folders and import new backups) in the background; progress goes to the log and the tray.
fn start_job(space_root: &std::path::Path, kind: &str) -> Result<Value> {
    let label = match kind {
        "chrome" => "Chrome snapshot",
        "session-buddy" => "Session Buddy scan",
        "backup" => "Backup",
        _ => anyhow::bail!("unknown job {kind:?}"),
    };
    {
        let mut g = JOB.lock().unwrap();
        if let Some(j) = g.as_ref().filter(|j| j["running"] == true) {
            anyhow::bail!("{} is still running", j["label"].as_str().unwrap_or("a job"));
        }
        *g = Some(json!({"kind": kind, "label": label, "running": true, "started": chrono::Local::now().to_rfc3339()}));
    }
    let (root, kind) = (space_root.to_path_buf(), kind.to_string());
    std::thread::spawn(move || {
        eprintln!("ownurls: {label} started");
        crate::activity::status(&format!("{label} running"));
        let r = run_job(&root, &kind);
        GENERATION.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let (ok, summary) = match r {
            Ok(s) => (true, s),
            Err(e) => (false, format!("{e:#}")),
        };
        eprintln!("ownurls: {label} {}: {summary}", if ok { "done" } else { "FAILED" });
        crate::activity::status(&format!("{label} {}: {summary}", if ok { "done" } else { "failed" }));
        if let Some(j) = JOB.lock().unwrap().as_mut() {
            j["running"] = false.into();
            j["ok"] = ok.into();
            j["summary"] = summary.into();
            j["finished"] = chrono::Local::now().to_rfc3339().into();
        }
    });
    Ok(JOB.lock().unwrap().clone().unwrap_or_default())
}

fn run_job(root: &std::path::Path, kind: &str) -> Result<String> {
    if kind == "backup" {
        // The remembered destination, never --mirror: the page doesn't delete on the backup side.
        if crate::backup::target(root).is_none() {
            anyhow::bail!("no backup destination yet: run `ownurls space backup --to <user@host:dir | dir>` once (it is remembered)");
        }
        let o = crate::backup::Options { to: None, rsh: None, rsync_path: None, mirror: false, yes: false, dry_run: false };
        return crate::backup::run(root, &o);
    }
    let sp = Space::open_synced(root)?;
    let summary = if kind == "chrome" {
        let ud = crate::default_chrome_user_data().context("cannot find Chrome's user-data folder")?;
        crate::import_chrome(ud, &[], Some(&sp), std::path::Path::new("snapshots"))?;
        String::new()
    } else {
        let (new, found, dirs) = crate::scan_session_buddy(&sp)?;
        if !new.is_empty() {
            crate::add_session_buddies(&sp, &new)?;
        }
        format!("{}; ", crate::scan_summary(new.len(), found, &dirs))
    };
    // Write the WAL into the index file, so its time changes for every cache keyed on it.
    let _ = sp.connect().and_then(|c| Ok(c.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")?));
    let st = sp.stats()?;
    Ok(format!("{summary}space: {} sources, {} moments, {} items", st.sources, st.moments, st.items))
}

/// The full tree is costly to build (session, bookmarks, sync files); rebuild only when the index changes.
/// Built once per index state and kept in memory and in `<space>/cache/tree.json`, so restarts
/// don't rebuild it. Concurrent requests wait for the one build instead of starting their own.
fn cached_tree(space: &Space, c: &rusqlite::Connection) -> Result<std::sync::Arc<String>> {
    use std::sync::{Arc, Mutex};
    static CACHE: Mutex<Option<(String, Arc<String>)>> = Mutex::new(None);
    let key = format!("{:?}|{:?}|active {}|{}", space.latest_chrome(), std::fs::metadata(space.index_path()).and_then(|m| m.modified()).ok(), space::active_seconds(), crate::full_version());
    let mut guard = CACHE.lock().unwrap();
    if let Some((k, v)) = guard.as_ref() {
        if *k == key {
            return Ok(v.clone());
        }
    }
    let dir = space.cache_dir();
    if std::fs::read_to_string(dir.join("tree.key")).ok().as_deref() == Some(key.as_str()) {
        if let Ok(body) = std::fs::read_to_string(dir.join("tree.json")) {
            let v = Arc::new(body);
            *guard = Some((key, v.clone()));
            return Ok(v);
        }
    }
    let v = Arc::new(space::full_tree(space, c)?.to_string());
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("tree.json"), v.as_bytes())?;
    std::fs::write(dir.join("tree.key"), &key)?;
    *guard = Some((key, v.clone()));
    Ok(v)
}

pub struct View {
    pub flat: crate::treeview::Flat,
    pub containers: String,
}

/// Flat tree view for the lazy UI, rebuilt only when the index changes.
/// Browsing without a query aggregates every item (~0.6 s on 100k items), so those pages are kept
/// until the index file changes. Queries with words go through FTS and are fast uncached.
#[allow(clippy::too_many_arguments)]
fn cached_search(space: &Space, c: &rusqlite::Connection, q: &str, kind: &str, source: &str, sort: &str, limit: i64, offset: i64) -> Result<Value> {
    use std::sync::Mutex;
    if !q.trim().is_empty() {
        return space::search(c, q, kind, source, sort, limit, offset);
    }
    static PAGES: Mutex<Option<(String, HashMap<String, Value>)>> = Mutex::new(None);
    let key = format!("{:?}|{}", std::fs::metadata(space.index_path()).and_then(|m| m.modified()).ok(), generation());
    // Without a query the order is always newest first, whatever `sort` says. Facet counts don't
    // depend on the kind filter, so they are kept once per source filter.
    let get = |entry: &str, compute: &dyn Fn() -> Result<Value>| -> Result<Value> {
        if let Some((k, m)) = PAGES.lock().unwrap().as_ref() {
            if *k == key {
                if let Some(v) = m.get(entry) {
                    return Ok(v.clone());
                }
            }
        }
        let v = compute()?;
        let mut guard = PAGES.lock().unwrap();
        match guard.as_mut() {
            Some((k, m)) if *k == key => {
                m.insert(entry.to_string(), v.clone());
            }
            _ => *guard = Some((key.clone(), HashMap::from([(entry.to_string(), v.clone())]))),
        }
        Ok(v)
    };
    let _ = sort;
    let rows = get(&format!("rows|{kind}|{source}|{limit}|{offset}"), &|| Ok(json!(space::search_rows(c, "", kind, source, "", limit, offset)?)))?;
    let facets = get(&format!("facets|{source}"), &|| Ok(Value::Object(space::facets(c, "", source)?)))?;
    Ok(json!({"results": rows, "facets": facets}))
}

/// Per-source base/mirror report, recomputed only when the index file changes (import, reindex, gc).
fn cached_report(space: &Space, c: &rusqlite::Connection) -> Result<std::sync::Arc<Vec<Value>>> {
    use std::sync::{Arc, Mutex};
    static REPORT: Mutex<Option<(String, Arc<Vec<Value>>)>> = Mutex::new(None);
    let key = format!("{:?}|{}", std::fs::metadata(space.index_path()).and_then(|m| m.modified()).ok(), generation());
    let mut guard = REPORT.lock().unwrap();
    if let Some((k, v)) = guard.as_ref() {
        if *k == key {
            return Ok(v.clone());
        }
    }
    let v = Arc::new(space::duplicate_report(c)?);
    *guard = Some((key, v.clone()));
    Ok(v)
}

fn cached_view(space: &Space, c: &rusqlite::Connection) -> Result<std::sync::Arc<View>> {
    use std::sync::{Arc, Mutex};
    static VIEW: Mutex<Option<(String, Arc<View>)>> = Mutex::new(None);
    let key = format!("{:?}|{:?}|{}|active {}", space.latest_chrome(), std::fs::metadata(space.index_path()).and_then(|m| m.modified()).ok(), generation(), space::active_seconds());
    let mut guard = VIEW.lock().unwrap();
    if let Some((k, v)) = guard.as_ref() {
        if *k == key {
            return Ok(v.clone());
        }
    }
    let body = cached_tree(space, c)?;
    let tree: Value = serde_json::from_str(&body)?;
    let flat = crate::treeview::Flat::from_tree(&tree);
    let containers = flat.containers().to_string();
    let v = Arc::new(View { flat, containers });
    *guard = Some((key, v.clone()));
    Ok(v)
}

pub struct ServeOptions {
    pub port: u16,
    /// Show the tray icon (Windows only).
    pub tray: bool,
    /// When ownurls already serves this port, open it in the browser and return instead of failing.
    pub open_if_running: bool,
}

/// Is an ownurls server answering on this port? Reads only the start of the page.
fn ownurls_answers(port: u16) -> bool {
    use std::io::{Read, Write};
    let Ok(mut s) = std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), std::time::Duration::from_secs(2)) else { return false };
    let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(5)));
    if s.write_all(b"GET / HTTP/1.0\r\nHost: 127.0.0.1\r\n\r\n").is_err() {
        return false;
    }
    let mut buf = vec![0u8; 8192];
    let mut n = 0;
    while n < buf.len() {
        match s.read(&mut buf[n..]) {
            Ok(0) | Err(_) => break,
            Ok(k) => n += k,
        }
    }
    String::from_utf8_lossy(&buf[..n]).contains("<title>ownurls</title>")
}

pub fn open_in_browser(url: &str) {
    #[cfg(windows)]
    crate::tray::open_url(url);
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

/// Some(progress) while the index is being rebuilt; requests then get a progress page or 503.
static REBUILD: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn rebuild_page(status: &str) -> String {
    let esc = status.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let refresh = if status.starts_with("FAILED") { "" } else { r#"<meta http-equiv="refresh" content="2">"# };
    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8">{refresh}<title>ownurls</title>
<style>body{{font:15px/1.5 system-ui,sans-serif;max-width:46rem;margin:12vh auto;padding:0 16px;color:#1f2328;background:#fbfaf8}}
@media (prefers-color-scheme:dark){{body{{color:#e6e6e3;background:#16181b}}}}code{{font-size:13px}}</style></head>
<body><h1>ownurls is rebuilding its index</h1><p>The index is derived from the sources in <code>data/</code>; nothing there is changed.
This page reloads by itself and shows your data when the rebuild is done.</p><p><code>{esc}</code></p>
<p><a href="/log">log</a></p></body></html>"#
    )
}

pub fn serve(space_root: &std::path::Path, opts: &ServeOptions) -> Result<()> {
    let port = opts.port;
    Space::open(space_root)?;
    let url = format!("http://127.0.0.1:{port}/");
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(l) => l,
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && ownurls_answers(port) => {
            if opts.open_if_running {
                println!("ownurls: already running at {url}; opened it in the browser");
                open_in_browser(&url);
                return Ok(());
            }
            anyhow::bail!("ownurls already runs at {url} (port {port} is taken); open it, or pass --port");
        }
        Err(e) => return Err(e).with_context(|| format!("listen on 127.0.0.1:{port}")),
    };
    let log_file = crate::log::to_file();
    println!("ownurls: serving {} at {url}", space_root.display());
    eprintln!("ownurls {}", crate::full_version());
    match &log_file {
        Some(f) => eprintln!("ownurls: log in {} and at {url}log", f.display()),
        None => eprintln!("ownurls: log at {url}log (no log file: no writable state folder)"),
    }
    let (backup_age, remind) = crate::backup::age(space_root);
    eprintln!("ownurls: {backup_age}");
    #[cfg(windows)]
    crate::tray::set_backup_space(space_root);
    if opts.tray {
        crate::activity::start(Some(url.clone()), space_root.display().to_string().replace('\\', "/"));
    }
    // A missing or stale index (the cache is derived) is rebuilt from data/ in the background; until
    // it is ready the page shows the progress and the API answers 503.
    let why = Space::open(space_root)?.index_out_of_date()?;
    if let Some(why) = &why {
        eprintln!("ownurls: rebuilding the index from data/: {why}");
        eprintln!("ownurls: {url} shows the progress and the data once the rebuild is done");
        *REBUILD.lock().unwrap() = Some(format!("starting: {why}"));
    }
    // Then build (or load) the tree now, not on the first browser request.
    let root = space_root.to_path_buf();
    let tray_on = opts.tray;
    std::thread::spawn(move || {
        if why.is_some() {
            let r = Space::open(&root).and_then(|s| {
                s.reindex_with(false, |p| {
                    eprintln!("ownurls: {}", p.line());
                    crate::activity::status(&p.short());
                    *REBUILD.lock().unwrap() = Some(p.line());
                })
            });
            match r {
                Ok(stats) => {
                    eprintln!("ownurls: index ready: {stats:?}; the data is at http://127.0.0.1:{port}/");
                    crate::activity::status(&format!("index ready: {} sources, {} moments, {} items", stats.sources, stats.moments, stats.items));
                    #[cfg(windows)]
                    if tray_on {
                        crate::tray::balloon("ownurls index ready", &format!("{} sources, {} moments: http://127.0.0.1:{port}/", stats.sources, stats.moments));
                    }
                    *REBUILD.lock().unwrap() = None;
                }
                Err(e) => {
                    eprintln!("ownurls: rebuilding the index failed: {e:#}");
                    crate::activity::status(&format!("index rebuild FAILED: {e:#}"));
                    *REBUILD.lock().unwrap() = Some(format!("FAILED: {e:#}. Fix it and restart ownurls, or run `ownurls space reindex`."));
                    return;
                }
            }
        }
        #[cfg(windows)]
        if tray_on && remind {
            crate::tray::balloon("ownurls: back up your space", &format!("{backup_age}. Run: ownurls space backup"));
        }
        let _ = (tray_on, remind);
        let t = std::time::Instant::now();
        let r = Space::open(&root).and_then(|s| {
            let c = s.connect()?;
            cached_report(&s, &c)?;
            cached_search(&s, &c, "", "", "", "", 50, 0)?;
            cached_view(&s, &c).map(|v| (v.flat.nodes.len(), v.containers.len()))
        });
        match r {
            Ok((n, b)) => eprintln!("ownurls: tree ready: {n} nodes, containers {b} bytes, in {:.2}s", t.elapsed().as_secs_f64()),
            Err(e) => eprintln!("ownurls: tree failed: {e:#}"),
        }
    });
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let root = space_root.to_path_buf();
        std::thread::spawn(move || {
            if let Err(e) = handle(&root, stream) {
                eprintln!("ownurls: request failed: {e:#}");
            }
        });
    }
    Ok(())
}

/// The log page: follows `/api/log`, also while the index is being rebuilt.
const LOG_PAGE: &str = r##"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>ownurls log</title>
<style>:root{--bg:#fbfaf8;--fg:#1f2328;--muted:#6b7280;--line:#e5e2dc;--accent:#2f6f5e}
@media (prefers-color-scheme:dark){:root{--bg:#16181b;--fg:#e6e6e3;--muted:#9aa0a6;--line:#2c3035;--accent:#7cc4ad}}
body{margin:0;background:var(--bg);color:var(--fg);font:14px/1.45 system-ui,-apple-system,Segoe UI,sans-serif}
header{position:sticky;top:0;background:var(--bg);border-bottom:1px solid var(--line);padding:10px 16px;display:flex;gap:12px;align-items:baseline;flex-wrap:wrap}
h1{font-size:16px;margin:0}a{color:var(--accent)}.m{color:var(--muted);font-size:12px;overflow-wrap:anywhere}
pre{margin:0;padding:10px 16px;font:12px/1.5 ui-monospace,Consolas,monospace;white-space:pre-wrap;overflow-wrap:anywhere}</style></head>
<body><header><h1>ownurls log</h1><a href="/">back to ownurls</a><label class="m"><input type="checkbox" id="follow" checked> follow</label><span class="m" id="file"></span></header>
<pre id="log"></pre>
<script>
let after=0;const pre=document.getElementById('log'),info=document.getElementById('file');
async function tick(){
  try{
    const j=await (await fetch('/api/log?after='+after)).json();
    if(j.next<=after){pre.textContent='';after=0}  // ownurls restarted
    info.textContent=(j.file?'file: '+j.file+' · ':'')+'version '+j.version;
    if(j.lines.length){
      pre.append(document.createTextNode(j.lines.map(l=>l[1]).join('\n')+'\n'));
      after=j.lines[j.lines.length-1][0];
      if(document.getElementById('follow').checked)window.scrollTo(0,document.body.scrollHeight);
    }
  }catch(e){info.textContent='ownurls is not answering (stopped?)'}
  setTimeout(tick,1500);
}
tick();
</script></body></html>"##;

const PAGE: &str = r##"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>ownurls</title>
<style>
:root{--bg:#fbfaf8;--fg:#1f2328;--muted:#6b7280;--line:#e5e2dc;--accent:#2f6f5e;--chip:#efece6;--hover:#f3f1ec}
@media (prefers-color-scheme:dark){:root{--bg:#16181b;--fg:#e6e6e3;--muted:#9aa0a6;--line:#2c3035;--accent:#7cc4ad;--chip:#23272b;--hover:#1e2226}}
*{box-sizing:border-box}html,body{height:100%}body{display:flex;flex-direction:column;margin:0;background:var(--bg);color:var(--fg);font:14px/1.45 system-ui,-apple-system,Segoe UI,sans-serif}
header{position:sticky;top:0;background:var(--bg);border-bottom:1px solid var(--line);padding:10px 16px;display:flex;gap:12px;align-items:center;flex-wrap:wrap;z-index:2}
h1{font-size:16px;margin:0 8px 0 0}nav button{background:none;border:0;color:var(--muted);font:inherit;padding:6px 10px;border-radius:6px;cursor:pointer}
nav button.on{color:var(--fg);background:var(--chip)}input,select{font:inherit;padding:7px 10px;border:1px solid var(--line);border-radius:6px;background:var(--bg);color:var(--fg)}
#q{flex:1;min-width:200px}main{flex:1;min-height:0;display:grid;grid-template-columns:var(--left,40%) 7px minmax(0,1fr);gap:0}
#list{overflow:auto;min-height:0}
#split{cursor:col-resize;background:linear-gradient(var(--line),var(--line)) center/1px 100% no-repeat}#split:hover,#split.drag{background:linear-gradient(var(--accent),var(--accent)) center/3px 100% no-repeat}#detail{overflow:auto;min-height:0;padding:0 18px 14px}
.phead{position:sticky;top:0;background:var(--bg);padding:12px 0 8px;border-bottom:1px solid var(--line);z-index:1}.pctl{display:flex;gap:6px;flex-wrap:wrap;margin-top:6px}
.url{padding:6px 0;border-bottom:1px solid var(--line)}.url.cur{background:var(--hover);outline:2px solid var(--accent)}.url a{color:var(--fg);text-decoration:none}.url a:hover{text-decoration:underline}
.fav{width:16px;height:16px;vertical-align:-3px;margin-right:4px}.tgt{border:0;background:none;cursor:pointer;padding:0 4px 0 0;font-size:13px}#toast{position:fixed;right:16px;bottom:16px;background:var(--fg);color:var(--bg);padding:8px 12px;border-radius:6px;opacity:0;transition:opacity .3s;z-index:9;max-width:60ch}
.hgrp{margin:6px 0}.hgrp>summary{cursor:pointer;padding:4px 0}header{position:static}
.chips{display:flex;gap:6px;flex-wrap:wrap;padding:10px 16px;border-bottom:1px solid var(--line)}.chip{background:var(--chip);border:0;border-radius:999px;padding:3px 10px;font:inherit;font-size:12px;color:var(--fg);cursor:pointer}.chip.on{background:var(--accent);color:var(--bg)}
.row{padding:8px 16px;border-bottom:1px solid var(--line);cursor:pointer}.row:hover,.row.sel{background:var(--hover)}
.t{font-weight:500;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}.u{color:var(--accent);font-size:12px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.m{color:var(--muted);font-size:12px}.dup{color:#2f7d4a}.mir{color:#8a6d1f}.warn{color:#b3261e}.k{font-size:11px;text-transform:uppercase;letter-spacing:.04em;color:var(--muted);margin-right:6px}
.win{border:1px solid var(--line);border-radius:8px;margin:10px 0;padding:8px 10px}.grp{border-left:3px solid var(--accent);padding-left:8px;margin:6px 0}
.tab{padding:3px 0}.tab a{color:var(--fg);text-decoration:none}.tab a:hover{text-decoration:underline}.hist{margin:2px 0 4px 16px;font-size:12px;color:var(--muted)}.hist .cur{color:var(--fg);font-weight:500}
.tn.scope{outline:1px dashed var(--accent)}#treeCtl{display:flex;gap:4px;align-items:center}
.tn{padding:3px 12px;cursor:pointer;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.tn:hover,.tn.sel{background:var(--hover)}.tg{display:inline-block;width:22px;height:22px;line-height:22px;text-align:center;color:var(--muted);border-radius:5px;vertical-align:middle;margin:-3px 2px -3px -4px}.tg.tgl{cursor:pointer}.tg.tgl:hover{background:var(--chip);color:var(--fg);box-shadow:inset 0 0 0 1px var(--line)}mark{background:#f5d76e;color:inherit;border-radius:2px}.tab.cur{font-weight:600}
.pager{display:flex;gap:8px;padding:10px 16px}button.b{font:inherit;padding:5px 10px;border:1px solid var(--line);background:var(--bg);color:var(--fg);border-radius:6px;cursor:pointer}
.empty{color:var(--muted);padding:24px 16px}.menu{position:absolute;right:0;top:calc(100% + 6px);min-width:220px;background:var(--bg);border:1px solid var(--line);border-radius:8px;padding:10px;display:flex;flex-direction:column;gap:6px;z-index:9;box-shadow:0 6px 24px rgba(0,0,0,.18)}.menu[hidden]{display:none}.menu .mh{font-size:11px;text-transform:uppercase;letter-spacing:.04em;color:var(--muted);margin-top:6px}.menu button,.menu select{text-align:left}.dayh{position:sticky;top:0;background:var(--bg);font-weight:600;font-size:13px;padding:10px 0 4px;border-bottom:1px solid var(--line);z-index:1}a{color:var(--accent)}
@media (max-width:760px){main{grid-template-columns:1fr;grid-template-rows:40% 60%}#split{display:none}#list{border-bottom:1px solid var(--line)}}
</style></head><body>
<header><h1 id="name" role="link" tabindex="0" style="cursor:pointer;line-height:1.1" title="home: all links"><svg width="22" height="22" viewBox="0 0 32 32" aria-hidden="true" style="vertical-align:-5px;margin-right:6px"><circle cx="16" cy="16" r="16" fill="#2f6f5e"/><circle cx="16" cy="16" r="8.75" fill="none" stroke="#fff" stroke-width="3.5"/><circle cx="16" cy="16" r="3.5" fill="#fff"/></svg>ownurls<div id="ver" style="font-size:11px;font-weight:400;color:var(--muted);margin-left:28px"></div></h1><nav hidden><button id="tSpace" class="on">Links</button><button id="tSearch">Search</button></nav>
<input id="q" placeholder="Search urls, titles, groups, folders…" autofocus>
<span id="treeCtl"><select id="mode" title="Filter hides non-matching nodes; Find keeps the tree and steps through matches"><option value="filter">filter tree</option><option value="find">find in tree</option></select>
<button class=b id="prevM" title="previous match">‹</button><span id="mpos" class=m></span><button class=b id="nextM" title="next match (Enter)">›</button></span>
<span style="margin-left:auto;position:relative"><button class=b id="cog" title="settings: raw data, import, backup, log" aria-haspopup="true">⚙</button>
<div id="menu" class="menu" hidden>
<div class="m" id="spaceName"></div>
<div class="mh">Raw data</div>
<button class=b id="tMoments" title="every capture of what was open, as captured">Snapshots</button>
<button class=b id="tSources" title="the imports the space holds byte for byte">Captures<span id="nSources" class="m"></span></button>
<select id="src" title="snapshots of"><option value="">all sources</option><option value="chrome">chrome</option><option value="session-buddy">session-buddy</option></select>
<div class="mh">Import</div>
<button class=b id="jChrome" title="Import this user's Chrome now (all profiles) into the space">Snapshot Chrome</button>
<button class=b id="jSb" title="Look for new Session Buddy backups in Downloads and the folders you imported from, and import them">Scan Session Buddy</button>
<div class="mh">Safety</div>
<button class=b id="jBackup" title="Copy data/ to the remembered backup destination (ownurls space backup; never deletes on the backup side)">Backup</button>
<a href="/log" target="_blank" title="what ownurls printed: index progress, errors">Log ↗</a>
</div></span>
<select id="sort" hidden><option value="rel">relevance</option><option value="time">newest</option></select></header>
<div class="chips" id="chips"></div>
<main><section id="list"></section><div id="split" title="drag to resize; double-click to reset"></div><section id="detail"><div class="empty">Select a result or a moment.</div></section></main>
<script>
const $=s=>document.querySelector(s), esc=s=>String(s??'').replace(/[&<>"]/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;'}[c]));
const api=async(p,o={})=>{const u=new URL(p,location);for(const[k,v]of Object.entries(o))u.searchParams.set(k,v);const r=await fetch(u);return r.json()};
const S={view:'space',kind:'',offset:0,mtype:''};const day=t=>t?t.replace('T',' ').slice(0,16):'';
function tabs(v){$('#treeCtl').style.display=v==='space'?'':'none';for(const b of ['Space','Search','Moments','Sources'])$('#t'+b).classList.toggle('on',v===b.toLowerCase());S.view=v;S.offset=0;render()}
$('#tSpace').onclick=()=>tabs('space');$('#tSearch').onclick=()=>tabs('search');$('#tMoments').onclick=()=>tabs('moments');$('#tSources').onclick=()=>tabs('sources');
let timer;$('#q').oninput=()=>{clearTimeout(timer);timer=setTimeout(()=>{S.offset=0;FI=0;OFF=0;if(S.view!=='space')return tabs('space');spaceView()},180)};
$('#src').onchange=$('#sort').onchange=()=>{S.offset=0;render()};
async function render(){if(S.view==='space')return spaceView();if(S.view==='search')return search();if(S.view==='moments')return momentsList();return sourcesView()}
async function search(){const r=await api('/api/search',{q:$('#q').value,kind:S.kind,source:$('#src').value,sort:$('#sort').value,offset:S.offset,limit:50});
 if(r.error){$('#list').innerHTML='<div class=empty>'+esc(r.error)+'</div>';return}
 const total=Object.values(r.facets).reduce((a,b)=>a+b,0);
 $('#chips').innerHTML=['',...Object.keys(r.facets).sort()].map(k=>`<button class="chip ${S.kind===k?'on':''}" data-k="${k}">${k||'all'} ${k?r.facets[k]:total}</button>`).join('');
 $('#chips').querySelectorAll('.chip').forEach(b=>b.onclick=()=>{S.kind=b.dataset.k;S.offset=0;search()});
 $('#list').innerHTML=r.results.map((x,i)=>`<div class=row data-i=${i}><div class=t><span class=k>${esc(x.kind)}</span>${esc(x.title||x.url)}</div><div class=u>${esc(x.url)}</div><div class=m>${day(x.last)}${x.seen>1?' · seen '+x.seen+'×':''} · ${esc(x.context)}</div></div>`).join('')||'<div class=empty>No results.</div>';
 $('#list').insertAdjacentHTML('beforeend',pager(r.results.length,50));
 $('#list').querySelectorAll('.row').forEach(el=>el.onclick=()=>{sel(el);urlDetail(r.results[el.dataset.i].url)})}
function pager(n,size){return `<div class=pager>${S.offset?'<button class=b onclick="S.offset-='+size+';render()">← prev</button>':''}${n===size?'<button class=b onclick="S.offset+='+size+';render()">next →</button>':''}</div>`}
function sel(el){document.querySelectorAll('.row.sel').forEach(x=>x.classList.remove('sel'));el.classList.add('sel')}
async function urlDetail(url){const d=await api('/api/url',{url});
 $('#detail').innerHTML=`<h2 style="font-size:15px;word-break:break-all"><a href="${esc(url)}" target=_blank rel=noopener>${esc(url)}</a></h2>
 <h3 style="font-size:13px">Open in ${d.moments.length} moments</h3>${d.moments.length?`<div class=m>${day(d.moments[0].time)} → ${day(d.moments.at(-1).time)}</div>`:''}
 <div>${d.moments.slice(-40).reverse().map(m=>`<div class=tab><a href="#" data-m=${m.id}>${day(m.time)} · ${esc(m.type)} · ${esc(m.title)}</a></div>`).join('')}</div>
 <h3 style="font-size:13px">Records</h3>${d.rows.map(x=>`<div class=tab><span class=k>${esc(x.kind)}</span>${esc(x.title)}<div class=m>${day(x.time||x.last)} · ${esc(x.context)} · ${esc(x.source)}${x.mirrors&&x.mirrors.length?` · <span class=dup title="${esc(x.mirrors.join('\n'))}">base · ${x.mirrors.length} duplicate${x.mirrors.length>1?'s':''} elsewhere</span>`:''}</div>${Array.isArray(x.data)?hist(x.data):''}</div>`).join('')}`;
 $('#detail').querySelectorAll('[data-m]').forEach(a=>a.onclick=e=>{e.preventDefault();momentDetail(+a.dataset.m)})}
function hist(h){return h.length>1?`<div class=hist>${h.map(n=>`<div class="${n.current?'cur':''}">${day(n.time)} <a href="${esc(n.url)}" target=_blank rel=noopener>${esc(n.title||n.url)}</a></div>`).join('')}</div>`:''}
async function momentsList(){const r=await api('/api/moments',{source:$('#src').value,type:S.mtype,offset:S.offset,limit:100});
 $('#chips').innerHTML=['',...Object.keys(r.types).sort()].map(k=>`<button class="chip ${S.mtype===k?'on':''}" data-k="${k}">${k||'all'} ${k?r.types[k]:''}</button>`).join('');
 $('#chips').querySelectorAll('.chip').forEach(b=>b.onclick=()=>{S.mtype=b.dataset.k;S.offset=0;momentsList()});
 $('#list').innerHTML=r.moments.map(m=>`<div class=row data-id=${m.id}><div class=t>${day(m.time)} · ${esc(m.title)}</div><div class=m>${esc(m.type)} · ${m.windows} windows · ${m.tabs} tabs · ${esc(m.source)}</div></div>`).join('')+pager(r.moments.length,100);
 $('#list').querySelectorAll('.row').forEach(el=>el.onclick=()=>{sel(el);momentDetail(+el.dataset.id)})}
function filt(){return $('#q').value.toLowerCase()}
function renderWindows(windows){const f=filt();
 return windows.map((w,i)=>{const groups=Object.fromEntries((w.groups||[]).map(g=>[g.id,g]));const parts=[];let cur=null,buf=[];
  const flush=()=>{if(!buf.length)return;const g=groups[cur];parts.push(cur?`<div class=grp><div class=m>group ${esc(g&&g.title||cur)}${g&&g.color?' · '+esc(g.color):''}</div>${buf.join('')}</div>`:buf.join(''));buf=[]};
  for(const t of w.tabs){if(f&&!(t.url+' '+t.title+' '+(t.history||[]).map(n=>n.url+' '+n.title).join(' ')).toLowerCase().includes(f))continue;if((t.group||null)!==cur){flush();cur=t.group||null}
   buf.push(`<div class=tab>${t.active?'▸ ':''}${t.pinned?'📌 ':''}<a href="${esc(t.url)}" target=_blank rel=noopener>${esc(t.title||t.url)}</a><div class=u>${esc(t.url)}</div>${hist(t.history||[])}</div>`)}
  flush();return parts.length?`<div class=win><div class=m>window ${i+1} · ${w.tabs.length} tabs${w.state?' · '+esc(w.state):''}</div>${parts.join('')}</div>`:''}).join('')}
async function momentDetail(id){const m=await api('/api/moment',{id});S.last=()=>momentDetail(id);const f=filt();
 const nav=`<div class=pager>${m.prev?`<button class=b data-go=${m.prev}>← earlier</button>`:''}${m.next?`<button class=b data-go=${m.next}>later →</button>`:''}</div>`;
 $('#detail').innerHTML=`<h2 style="font-size:15px">${day(m.time)} · ${esc(m.title)}</h2><div class=m>${esc(m.type)} · ${esc(m.source)}${f?' · filtered by “'+esc(f)+'”':''}</div>${nav}${renderWindows(m.windows)}${nav}`;
 $('#detail').querySelectorAll('[data-go]').forEach(b=>b.onclick=()=>momentDetail(+b.dataset.go));$('#detail').scrollTop=0}
const ICON={internal:'⚙️',current:'🟢',archived:'🗄️',others:'🗂️',page:'📄',profile:'👤',device:'🖥️',window:'🪟',group:'🏷️',nogroup:'▫️',tab:'📄',nav:'↳',saved_groups:'🗃️',saved_group:'🏷️',bookmarks:'⭐',folder:'📁',bookmark:'🔖',recently_closed:'↩️',closed:'🗑️',collections:'📚',collection:'📚',history:'🕘',hdevice:'🖥️',month:'🗓️',day:'📅',visit:'🕘',searchs:'🔎',search:'🔎',htabs:'🗂️',hwindow:'🪟',journeys:'🧭',journey:'🧭',downloads:'⬇️',download:'⬇️',shortcuts:'⌨️',shortcut:'⌨️',top_sites:'🏆',top_site:'🏆'};
const icon=n=>n.k==='device'&&/^(phone|tablet)/.test(n.m||'')?'📱':n.k==='saved_group'?(/· open/.test(n.m||'')?'🟢':'⚪'):(ICON[n.k]||'•');
let T=null;const OPEN=new Set();let SEL=null;let SCOPE=null;let FI=0;let HIT=null;let HQ=null;let CUR=null;let LIMIT=300;let OFF=0;S.order='time';let ARCH=true;try{ARCH=localStorage.getItem('ownurls.archived')!=='0'}catch(e){}
// The tree holds containers only; urls, histories and search hits come from the server.
async function loadTree(){if(T)return T;$('#list').innerHTML='<div class=empty>Loading tree…</div>';const r=await api('/api/tree');const byId=new Map();
 const walk=(n,p,d)=>{n.p=p;n.d=d;byId.set(n.i,n);(n.c||[]).forEach(c=>walk(c,n,d+1))};r.roots.forEach(n=>walk(n,null,0));r.roots.forEach(n=>OPEN.add(n.i));T={roots:r.roots,byId,source:r.source,links:r.links,links_now:r.links_now};return T}
const pathOf=n=>{const a=[];for(let x=n;x;x=x.p)a.unshift(x.n);return a.join(' › ')};
function mark(text,f){text=String(text??'');if(!f)return esc(text);const i=text.toLowerCase().indexOf(f);return i<0?esc(text):esc(text.slice(0,i))+'<mark>'+esc(text.slice(i,i+f.length))+'</mark>'+esc(text.slice(i+f.length))}
async function getHits(f){const key=f+'|'+(SCOPE?SCOPE.i:'')+'|'+ARCH;if(HQ!==key){HIT=f?await api('/api/hits',{q:f,scope:SCOPE?SCOPE.i:'',archived:ARCH?1:0}):null;HQ=key}return HIT}
async function spaceView(){await loadTree();S.last=spaceView;const f=filt();const find=$('#mode').value==='find';const h=await getHits(f);
 CUR=null;if(find&&h&&h.order.length){FI=Math.min(FI,h.order.length-1);const [leaf,box]=h.order[FI];CUR=leaf;const b=T.byId.get(box);for(let x=b;x;x=x.p){OPEN.add(x.i);OPEN.delete(-1-x.i)}SEL=b;OFF=0}
 $('#mpos').textContent=f&&h?(find?(h.order.length?`${FI+1}/${h.total}`:'0/0'):`${h.total} urls`):'';
 const scope=SCOPE?` <button class=chip id=scopeX title="search the whole space again">within: ${esc(SCOPE.n)} ✕</button>`:'';
 $('#chips').innerHTML=(f&&h?`<span class=m>${h.total} urls match${find?' · Enter / ‹ › step through them':''}</span>`:'')+scope;
 $('#chips').insertAdjacentHTML('afterbegin',`<button class="chip${ARCH?' on':''}" id=archT title="Archived: pages from earlier captures that the newest no longer has (devices, bookmarks, saved groups, ...)">archived: ${ARCH?'on':'off'}</button> `);
 $('#archT').onclick=()=>{ARCH=!ARCH;try{localStorage.setItem('ownurls.archived',ARCH?'1':'0')}catch(e){}HQ=null;OFF=0;CUR=null;if(SEL&&!ARCH){for(let x=SEL;x;x=x.p)if(x.k==='archived'){SEL=null;break}}spaceView()};
 const sx=$('#scopeX');if(sx)sx.onclick=()=>{SCOPE=null;FI=0;spaceView()};
 const counts=h?h.counts:null;const filtering=f&&!find;const out=[];
 const render=n=>{if(filtering&&!counts[n.i])return;if(!ARCH&&n.k==='archived')return;const kids=(n.c||[]).filter(c=>(!filtering||counts[c.i])&&(ARCH||c.k!=='archived'));
  const open=OPEN.has(n.i)||(filtering&&!OPEN.has(-1-n.i));const total=ARCH?n.cnt:(n.now??n.cnt);const cnt=f&&counts?`${counts[n.i]||0}/${total}`:total;
  out.push(`<div class="tn${SEL===n?' sel':''}${SCOPE===n?' scope':''}" data-i=${n.i} title="${n.cnt} links in ${n.places||n.cnt} places" style="padding-left:${8+n.d*16}px">${kids.length?`<span class="tg tgl" data-t=${n.i} title="${open?'collapse':'expand'}">${open?'▾':'▸'}</span>`:'<span class=tg>&nbsp;</span>'}${icon(n)} ${mark(n.n,f)} <span class=m>${cnt} · ${esc(n.m||'')}</span></div>`);
  if(open)kids.forEach(render)};
 T.roots.forEach(render);
 const allCnt=f&&h?h.total+' places match':((ARCH?T.links:T.links_now)??'');
 out.unshift(`<div class="tn${!SEL?' sel':''}" data-all=1 style="padding-left:8px" title="every profile and device of the space${SPACE?' “'+esc(SPACE)+'”':''}: what the search covers when this is selected"><span class=tg>&nbsp;</span>🔗 All links${SPACE?' · '+esc(SPACE):''} <span class=m>${allCnt}</span></div>`);
 $('#list').innerHTML=out.join('')||'<div class=empty>No matches.</div>';
 const all=$('#list').querySelector('[data-all]');if(all)all.onclick=()=>{SEL=null;SCOPE=null;OFF=0;CUR=null;spaceView()};
 $('#list').querySelectorAll('.tn[data-i]').forEach(el=>el.onclick=e=>{const n=T.byId.get(+el.dataset.i);
  if(e.target.dataset.t!==undefined){if(OPEN.has(n.i)){OPEN.delete(n.i);OPEN.add(-1-n.i)}else{OPEN.add(n.i);OPEN.delete(-1-n.i)}return spaceView()}
  SEL=n;OFF=0;CUR=null;$('#list').querySelectorAll('.tn.sel').forEach(x=>x.classList.remove('sel'));el.classList.add('sel');urlPanel()});
 await urlPanel();if(CUR&&SEL){const el=$('#list').querySelector(`[data-i="${SEL.i}"]`);if(el)el.scrollIntoView({block:'nearest'})}}
function histHtml(list,f){return list.map(c=>`<div class="${c.m==='current'?'cur':''}">${day(c.t)} <a href="${esc(c.u)}" target=_blank rel=noopener>${mark(c.n||c.u,f)}</a>${c.m&&c.m!=='current'?` <span class=m>· ${esc(c.m)}</span>`:''}</div>`).join('')}
function urlRow(x,f){return `<div class="url${x.i===CUR?' cur':''}" data-i=${x.i}><img class=fav loading=lazy alt="" src="/api/icon?${new URLSearchParams({profile:x.profile||'',url:x.u||''})}" onerror="this.style.visibility='hidden'"><button class=tgt data-u="${esc(x.u)}" data-p="${esc(x.profile||'')}" title="focus in Chrome if open, else open it in profile ${esc(x.profile||'')}">🎯</button>${icon(x)} <a href="${esc(x.u)}" target=_blank rel=noopener>${mark(x.n||x.u,f)}</a>${x.m?` <span class=m>${esc(x.m)}</span>`:''}${x.t?` <span class=m title="last active: opened, switched to, or in front for a few seconds">active ${day(x.t)}</span>`:''}
  <div class=u>${mark(x.u,f)}</div><div class=m>${esc(x.crumbs)}${x.opened&&x.opened!==x.t?` · opened ${day(x.opened)}`:''}${x.closed?` · closed ${day(x.closed)}`:x.gone_by?` · <span title="absent from the capture of that time">gone by ${day(x.gone_by)}</span>`:''}${x.places>1?` · in ${x.places} places`:''}${(x.copies||1)>(x.places||1)?` · ${x.copies} copies`:''}</div>
  ${x.navs>1?`<details class=hd data-h=${x.i}><summary class=m>history · ${x.navs} entries${x.rec?` · ${x.rec} recovered from History`:''}</summary><div class=hist></div></details>`:''}</div>`}
async function urlPanel(){const f=filt();const node=SEL;
 const r=await api('/api/urls',{node:node?node.i:'',q:f,scope:SCOPE?SCOPE.i:'',order:S.order,offset:OFF,limit:LIMIT,focus:CUR??'',archived:ARCH?1:0});
 if(r.error){$('#detail').innerHTML='<div class=empty>'+esc(r.error)+'</div>';return}OFF=r.offset;
 const page=r.total>LIMIT?`<div class=pctl><span class=m>${r.offset+1}–${Math.min(r.offset+LIMIT,r.total)} of ${r.total}</span>${r.offset?'<button class=chip id=pgP>← previous</button>':''}${r.offset+LIMIT<r.total?'<button class=chip id=pgN>next →</button>':''}</div>`:'';
 const head=`<div class=phead><div class=m>${node?esc(pathOf(node.p)):''}</div><h2 style="font-size:15px;margin:2px 0">${node?icon(node)+' '+esc(node.n):'All links'} <span class=m>${r.total} ${S.order==='time'?'links':'places'}${f?' matching “'+esc(f)+'”':''}</span></h2>
  <div class=pctl><button class="chip${S.order==='time'?' on':''}" data-o=time title="each url once, by when it was last active: opened, switched to, or in front for 5 s">last active</button><button class="chip${S.order==='tree'?' on':''}" data-o=tree title="every place of every url, in tree order">tree order</button><button class="chip${S.order==='host'?' on':''}" data-o=host>by hostname</button>
  ${S.order==='host'?'<span class=m>hosts:</span><button class=chip id=hostO>open</button><button class=chip id=hostC>close</button>':''}<span class=m>histories:</span><button class=chip id=histO>show</button><button class=chip id=histC>hide</button>
  ${node&&node!==SCOPE?'<button class=chip id=scopeB title="limit the search to this node">🔍 search within this</button>':''}</div>${page}</div>`;
 let body;
 if(S.order==='host'){const total=new Map(r.hosts.map(([h,n])=>[h,n]));const groups=[];for(const x of r.rows){const g=groups.at(-1);if(g&&g.h===x.host)g.rows.push(x);else groups.push({h:x.host,rows:[x]})}
  body=groups.map(g=>`<details ${groups.length<=3||f?'open':''} class=hgrp><summary><b>${esc(g.h)}</b> <span class=m>${total.get(g.h)||g.rows.length}</span></summary>${g.rows.map(x=>urlRow(x,f)).join('')}</details>`).join('')}
 else if(S.order==='time'){let d0=null;body=r.rows.map(x=>{const d=(x.t||'').slice(0,10);const h=d!==d0?`<div class=dayh>${d?esc(d)+' · '+new Date(d+'T12:00:00').toLocaleDateString(undefined,{weekday:'long'}):'no date'}</div>`:'';d0=d;return h+urlRow(x,f)}).join('')}
 else body=r.rows.map(x=>urlRow(x,f)).join('');
 $('#detail').innerHTML=head+(body||'<div class=empty>No urls here.</div>');
 $('#detail').querySelectorAll('[data-o]').forEach(b=>b.onclick=()=>{S.order=b.dataset.o;OFF=0;urlPanel()});
 const pp=$('#pgP'),pn=$('#pgN');if(pp)pp.onclick=()=>{OFF=Math.max(0,OFF-LIMIT);CUR=null;urlPanel()};if(pn)pn.onclick=()=>{OFF+=LIMIT;CUR=null;urlPanel()};
 const fillH=async d=>{const box=d.querySelector('.hist');if(d.open&&!box.childElementCount){box.innerHTML='<span class=m>loading…</span>';const list=await api('/api/nav',{node:d.dataset.h});box.innerHTML=histHtml(list,filt())}};
 $('#detail').querySelectorAll('details.hd').forEach(d=>d.addEventListener('toggle',()=>fillH(d)));
 const hostSet=o=>$('#detail').querySelectorAll('details.hgrp').forEach(d=>d.open=o);
 if($('#hostO')){$('#hostO').onclick=()=>hostSet(true);$('#hostC').onclick=()=>hostSet(false)}
 const histSet=o=>$('#detail').querySelectorAll('details.hd').forEach(d=>{const p=d.closest('details.hgrp');if(!p||p.open)d.open=o});
 $('#histO').onclick=()=>histSet(true);$('#histC').onclick=()=>histSet(false);
 const sb=$('#scopeB');if(sb)sb.onclick=()=>{SCOPE=node;FI=0;$('#q').focus();$('#q').select();spaceView()};
 $('#detail').querySelectorAll('.tgt').forEach(b=>b.onclick=()=>target(b.dataset.u,b.dataset.p));
 const c=$('#detail').querySelector('.url.cur');if(c){const d=c.querySelector('details.hd');if(d)d.open=true;c.scrollIntoView({block:'center'})}else $('#detail').scrollTop=0}
let FOCUS_ID=0;function toast(t){let el=$('#toast');if(!el){el=document.createElement('div');el.id='toast';document.body.appendChild(el)}el.textContent=t;el.style.opacity=1;clearTimeout(el._t);el._t=setTimeout(()=>el.style.opacity=0,3500)}
// 🎯: focus the open tab through the "ownurls focus" extension, else open it in the url's profile.
async function target(url,prof){const ext=document.documentElement.dataset.ownurlsExtension;
 if(ext){const id=++FOCUS_ID;
  const r=await new Promise(res=>{const h=e=>{if(e.data&&e.data.type==='ownurls-focus-result'&&e.data.id===id){removeEventListener('message',h);res(e.data)}};addEventListener('message',h);postMessage({type:'ownurls-focus',url,id},'*');setTimeout(()=>{removeEventListener('message',h);res({found:false})},2000)});
  if(r.found)return toast('Focused the open tab in Chrome')}
 const r=await fetch('/api/open?'+new URLSearchParams({profile:prof,url}),{method:'POST',headers:{'X-Ownurls':'1'}}).then(r=>r.json()).catch(e=>({error:String(e)}));
 toast(r.error?('Could not open: '+r.error):(ext?'Not open in this profile; opened':'Opened')+` in Chrome profile ${prof||'(default)'}`+(ext?'':' · install the ownurls focus extension to focus open tabs'))}
// Import jobs: one at a time on the server; progress in the log; the views reload when done.
const JOBS={chrome:['#jChrome','Snapshot Chrome'],'session-buddy':['#jSb','Scan Session Buddy'],backup:['#jBackup','Backup']};
let JOB_SEEN;
async function job(kind){const r=await fetch('/api/job?kind='+kind,{method:'POST',headers:{'X-Ownurls':'1'}}).then(r=>r.json()).catch(e=>({error:String(e)}));
 if(r.error)return toast(r.error);toast(r.label+' started · progress in the log');watchJob()}
async function watchJob(){const j=await api('/api/job').catch(()=>null);const busy=!!(j&&j.running);
 for(const [b,label] of Object.values(JOBS)){$(b).disabled=busy;$(b).style.opacity=busy?.5:1;$(b).textContent=label}
 if(busy){$(JOBS[j.kind][0]).textContent=j.label+'…';return setTimeout(watchJob,2000)}
 const fin=j&&j.finished||null;
 if(JOB_SEEN!==undefined&&fin&&fin!==JOB_SEEN){toast(j.label+(j.ok?' done: ':' FAILED: ')+j.summary);if(j.ok&&j.kind!=='backup'){T=null;HQ=null;render()}}
 JOB_SEEN=fin}
for(const [k,[b]] of Object.entries(JOBS))$(b).onclick=()=>job(k);watchJob();
function step(d){if(!HIT||!HIT.order.length)return;$('#mode').value='find';FI=(FI+d+HIT.order.length)%HIT.order.length;spaceView()}
$('#prevM').onclick=()=>step(-1);$('#nextM').onclick=()=>step(1);
$('#mode').onchange=()=>{FI=0;spaceView()};
$('#q').onkeydown=e=>{if(e.key==='Enter'&&S.view==='space'){e.preventDefault();step(e.shiftKey?-1:1)}};
function dupLine(d){if(!d)return'';const i=d.items,m=d.moments,f=d.files;
 return `<div class=m>records: <b>${i.base}</b> base${i.base_with_mirrors?` (<span class=dup>${i.base_with_mirrors} with duplicates elsewhere</span>)`:''} · <span class=mir>${i.mirror} mirror</span>
 · moments: <b>${m.base}</b> base · <span class=mir>${m.mirror} mirror</span>${d.moments_same_id_other_content?` · <span class=warn>${d.moments_same_id_other_content} same id, other content (kept as variants)</span>`:''}
 ${d.visits&&d.visits.new!=null?` · visits: <b>${d.visits.new}</b> new · <span class=mir>${d.visits.already_held} already held</span>`:''}
 · files: <span class=mir>${f.mirror} mirror (${(f.mirror_bytes/1e6).toFixed(1)} MB, ${f.mirror_linked} linked)</span>${f.base_with_mirrors?` · base for ${f.base_with_mirrors}`:''}</div>`}
function originLine(s){const o=esc(s.origin||'');
 if(s.origin_state==='live')return `<div class=m><span class=dup>owned</span> · a snapshot of Chrome (${o})</div>`;
 if(s.origin_state==='gone')return `<div class=m><span class=dup>owned</span> · the original (${o}) is no longer there: the space holds the only copy</div>`;
 if(s.origin_state==='present')return `<div class=m><span class=mir>original still at ${o}</span> · safe to delete once <code>ownurls space verify</code> says SAFE TO DELETE</div>`;
 return `<div class=m>imported from ${o||'?'} (relative name: where the original is now is unknown)</div>`}
function countSources(list){const by={};for(const s of list)by[s.kind]=(by[s.kind]||0)+1;
 const owned=list.filter(s=>s.origin_state==='gone'||s.origin_state==='live').length,present=list.filter(s=>s.origin_state==='present').length;
 $('#nSources').textContent=' ('+list.length+')';
 return `${list.length} sources (${Object.entries(by).map(([k,n])=>n+' '+k).join(', ')}) · <span class=dup>${owned} owned</span>${present?` · <span class=mir>${present} originals still on disk</span>`:''}`}
api('/api/sources').then(r=>r.sources&&countSources(r.sources)).catch(()=>{});
async function sourcesView(){const r=await api('/api/sources');$('#chips').innerHTML=`<span class=m>${countSources(r.sources)}${r.stats?' · '+r.stats.moments+' moments · '+r.stats.items+' items':''}</span>`;
 const dups=Object.fromEntries((r.dups||[]).map(d=>[d.source,d]));
 $('#list').innerHTML=r.sources.map(s=>`<div class=row data-id="${esc(s.id)}"><div class=t><span class=k>${esc(s.kind)}</span>${esc(s.label)}</div><div class=m>${day(s.imported_at)} · ${esc(JSON.stringify(s.stats))}</div>${dupLine(dups[s.id])}<div class=u>kept in the space at <b>sources/${esc(s.id)}/</b>${s.sha256?' · sha256 '+s.sha256.slice(0,16)+'…':''}</div>${originLine(s)}</div>`).join('')||'<div class=empty>No sources yet.</div>';
 $('#detail').innerHTML='<div class=empty>Sources are kept verbatim under sources/; the index is rebuilt from them with <code>ownurls space reindex</code>. Identical records are stored once: the first source holding one is its <b>base</b>, every other source holding it is a <b>mirror</b>. <code>ownurls space gc --mark</code> records identical files; <code>space gc</code> also hard-links them. Select a source to see its mirrors.</div>';
 $('#list').querySelectorAll('.row').forEach(el=>el.onclick=()=>{sel(el);sourceDetail(el.dataset.id)})}
async function sourceDetail(id){const d=await api('/api/source',{id});
 const rec=(x,mirror)=>`<div class=tab><span class=k>${esc(x.kind)}</span>${esc(x.title||x.url)}<div class=u>${esc(x.url)}</div><div class=m>${day(x.time)} · ${esc(x.context||'')} · ${mirror?`<span class=mir>mirror of ${esc(x.base)} (${x.copies} cop${x.copies>1?'ies':'y'})</span>`:`<span class=dup>base · ${x.copies} duplicate${x.copies>1?'s':''} elsewhere</span>`}</div></div>`;
 $('#detail').innerHTML=`<h2 style="font-size:15px">${esc(id)}</h2>${dupLine(d.report)}
 <h3 style="font-size:13px">Mirrors: records identical to another source (first ${d.mirrors.length})</h3>${d.mirrors.map(x=>rec(x,true)).join('')||'<div class=m>none</div>'}
 <h3 style="font-size:13px">Bases with duplicates elsewhere (first ${d.bases.length})</h3>${d.bases.map(x=>rec(x,false)).join('')||'<div class=m>none</div>'}
 <h3 style="font-size:13px">Identical files (first ${d.files.length})</h3>${d.files.map(f=>`<div class=tab><div class=u>${esc(f.path)}</div><div class=m>${f.base_path===f.path?'':`<span class=mir>mirror of ${esc(f.base_path)}</span>`} · ${(f.size/1e3).toFixed(0)} kB · ${f.linked?'hard-linked':'marked'}</div></div>`).join('')||'<div class=m>none recorded; run <code>ownurls space gc --mark</code></div>'}`}
let SPACE='';api('/api/sources').then(r=>{SPACE=r.name||'';
 // 0.1.0-20261205T103826.37.main.g542096e.h58ac311abf47+scoopix -> 0.1.0 · 2026-12-05 10:38 · g542096e
 const v=r.version||'',m=v.match(/^([^-]+)-(\d{4})(\d{2})(\d{2})T(\d{2})(\d{2})\d*(?:\.\d+\.[^.]+\.(g[0-9a-f]+))?/);
 $('#ver').textContent=m?`${m[1]} · ${m[2]}-${m[3]}-${m[4]} ${m[5]}:${m[6]}${m[7]?' · '+m[7]:''}`:v;$('#ver').title=v;if(S.view==='space'&&T)spaceView();$('#spaceName').textContent='space: '+(r.name||'');$('#name').title='space: '+(r.name||'');document.title='ownurls · '+(r.name||'')});render();
// The separator between the tree and the links: drag to resize, remembered in this browser.
(()=>{const main=document.querySelector('main'),sp=$('#split');
 const set=px=>{if(px)main.style.setProperty('--left',px+'px');else main.style.removeProperty('--left')};
 try{set(+localStorage.getItem('ownurls.left')||0)}catch(e){}
 sp.onpointerdown=e=>{e.preventDefault();sp.setPointerCapture(e.pointerId);sp.classList.add('drag');
  const x0=main.getBoundingClientRect().left;
  sp.onpointermove=ev=>{const w=main.getBoundingClientRect().width;set(Math.round(Math.min(Math.max(ev.clientX-x0,160),w-240)))};
  sp.onpointerup=ev=>{sp.classList.remove('drag');sp.onpointermove=sp.onpointerup=null;const v=parseInt(main.style.getPropertyValue('--left'))||0;try{localStorage.setItem('ownurls.left',v)}catch(e){}}};
 sp.ondblclick=()=>{set(0);try{localStorage.removeItem('ownurls.left')}catch(e){}}})();
// Home: all links, no search, nothing selected.
const home=()=>{$('#q').value='';SEL=null;SCOPE=null;FI=0;OFF=0;CUR=null;HQ=null;HIT=null;tabs('space')};
$('#name').onclick=home;$('#name').onkeydown=e=>{if(e.key==='Enter')home()};
// Settings menu: opens on the cog, closes on a choice, outside click or Escape.
$('#cog').onclick=e=>{e.stopPropagation();$('#menu').hidden=!$('#menu').hidden};
document.addEventListener('click',e=>{if(!$('#menu').hidden&&!$('#menu').contains(e.target))$('#menu').hidden=true});
document.addEventListener('keydown',e=>{if(e.key==='Escape')$('#menu').hidden=true});
$('#menu').querySelectorAll('button').forEach(b=>b.addEventListener('click',()=>{$('#menu').hidden=true}));
</script></body></html>"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_query_strings() {
        let q = parse_query("q=git+hub%2Fx&kind=&url=https%3A%2F%2Fa.b%2F%3Fc%3D1");
        assert_eq!(q["q"], "git hub/x");
        assert_eq!(q["kind"], "");
        assert_eq!(q["url"], "https://a.b/?c=1");
    }
}
}

/// Windows tray icon for `serve`: the acknowledgement that ownurls runs. Plain Win32 calls, no crate
/// (rbang DEPS can't declare Windows-only dependencies, and the tray crates pull in an event loop).
#[cfg(windows)]
mod tray {
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicUsize, Ordering};

    type Handle = *mut c_void;
    type WndProc = unsafe extern "system" fn(Handle, u32, usize, isize) -> isize;

    #[repr(C)]
    struct WndClassW {
        style: u32,
        wnd_proc: Option<WndProc>,
        cls_extra: i32,
        wnd_extra: i32,
        instance: Handle,
        icon: Handle,
        cursor: Handle,
        background: Handle,
        menu_name: *const u16,
        class_name: *const u16,
    }
    #[repr(C)]
    #[derive(Default)]
    struct Point {
        x: i32,
        y: i32,
    }
    #[repr(C)]
    struct Msg {
        hwnd: Handle,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        pt: Point,
    }
    /// NOTIFYICONDATAW (Vista+ layout, natural alignment as in the 64-bit SDK).
    #[repr(C)]
    struct NotifyIconDataW {
        size: u32,
        hwnd: Handle,
        id: u32,
        flags: u32,
        callback_message: u32,
        icon: Handle,
        tip: [u16; 128],
        state: u32,
        state_mask: u32,
        info: [u16; 256],
        version_or_timeout: u32,
        info_title: [u16; 64],
        info_flags: u32,
        guid: [u32; 4],
        balloon_icon: Handle,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterClassW(c: *const WndClassW) -> u16;
        fn CreateWindowExW(ex: u32, class: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: Handle, menu: Handle, inst: Handle, param: *mut c_void) -> Handle;
        fn DefWindowProcW(h: Handle, m: u32, w: usize, l: isize) -> isize;
        fn GetMessageW(m: *mut Msg, h: Handle, min: u32, max: u32) -> i32;
        fn TranslateMessage(m: *const Msg) -> i32;
        fn DispatchMessageW(m: *const Msg) -> isize;
        fn CreatePopupMenu() -> Handle;
        fn AppendMenuW(m: Handle, flags: u32, id: usize, text: *const u16) -> i32;
        fn SetMenuDefaultItem(m: Handle, item: u32, by_pos: u32) -> i32;
        fn TrackPopupMenu(m: Handle, flags: u32, x: i32, y: i32, reserved: i32, h: Handle, rect: *const c_void) -> i32;
        fn DestroyMenu(m: Handle) -> i32;
        fn SetForegroundWindow(h: Handle) -> i32;
        fn PostMessageW(h: Handle, m: u32, w: usize, l: isize) -> i32;
        fn GetCursorPos(p: *mut Point) -> i32;
        fn RegisterWindowMessageW(s: *const u16) -> u32;
        fn CreateIcon(inst: Handle, w: i32, h: i32, planes: u8, bits: u8, and: *const u8, xor: *const u8) -> Handle;
        fn LoadImageW(inst: Handle, name: *const u16, kind: u32, w: i32, h: i32, flags: u32) -> Handle;
        fn GetSystemMetrics(index: i32) -> i32;
        fn MessageBoxW(h: Handle, text: *const u16, caption: *const u16, kind: u32) -> i32;
    }
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn Shell_NotifyIconW(msg: u32, data: *const NotifyIconDataW) -> i32;
        fn ShellExecuteW(h: Handle, op: *const u16, file: *const u16, params: *const u16, dir: *const u16, show: i32) -> Handle;
        fn SHGetKnownFolderPath(id: *const [u32; 4], flags: u32, token: Handle, path: *mut *mut u16) -> i32;
    }
    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoTaskMemFree(p: *mut c_void);
    }

    /// The user's Downloads folder as Windows knows it (FOLDERID_Downloads), also when it was moved.
    pub fn downloads_dir() -> Option<std::path::PathBuf> {
        // {374DE290-123F-4565-9164-39C4925E467B} as the GUID struct's bytes, little-endian fields.
        let id: [u32; 4] = [0x374DE290, 0x4565_123F, u32::from_le_bytes([0x91, 0x64, 0x39, 0xC4]), u32::from_le_bytes([0x92, 0x5E, 0x46, 0x7B])];
        let mut p: *mut u16 = null_mut();
        unsafe {
            let ok = SHGetKnownFolderPath(&id, 0, null_mut(), &mut p) == 0 && !p.is_null();
            let path = ok.then(|| {
                let n = (0..).take_while(|&i| *p.add(i) != 0).count();
                std::path::PathBuf::from(String::from_utf16_lossy(std::slice::from_raw_parts(p, n)))
            });
            if !p.is_null() {
                CoTaskMemFree(p as *mut c_void);
            }
            path
        }
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> Handle;
        fn GetConsoleProcessList(list: *mut u32, count: u32) -> u32;
        fn FreeConsole() -> i32;
        fn GetConsoleWindow() -> Handle;
        fn SetConsoleCtrlHandler(handler: Option<unsafe extern "system" fn(u32) -> i32>, add: i32) -> i32;
    }

    const NIM_ADD: u32 = 0;
    const NIM_DELETE: u32 = 2;
    const NIF_MESSAGE: u32 = 1;
    const NIF_ICON: u32 = 2;
    const NIF_TIP: u32 = 4;
    const NIF_INFO: u32 = 0x10;
    const NIIF_INFO: u32 = 1;
    const WM_NULL: u32 = 0;
    const WM_COMMAND: u32 = 0x111;
    const WM_CONTEXTMENU: u32 = 0x7B;
    const WM_LBUTTONDBLCLK: u32 = 0x203;
    const WM_RBUTTONUP: u32 = 0x205;
    const NIN_BALLOONUSERCLICK: u32 = 0x405;
    const WM_TRAY: u32 = 0x8001; // WM_APP + 1
    const WM_QUERYENDSESSION: u32 = 0x11;
    const WM_ENDSESSION: u32 = 0x16;
    const MF_STRING: u32 = 0;
    const MF_GRAYED: u32 = 1;
    const MF_SEPARATOR: u32 = 0x800;
    const TPM_RIGHTBUTTON: u32 = 2;
    const ID_OPEN: usize = 1;
    const ID_QUIT: usize = 2;
    const ID_LOG: usize = 3;
    const ID_LOG_DIR: usize = 4;

    struct State {
        url: Option<String>,
        space: String,
        icon: usize,
        taskbar_created: u32,
    }
    static STATE: OnceLock<State> = OnceLock::new();
    static HWND: AtomicUsize = AtomicUsize::new(0);
    /// The space whose backup state the menu shows (serve sets it); computed when the menu opens.
    static BACKUP_SPACE: std::sync::Mutex<Option<std::path::PathBuf>> = std::sync::Mutex::new(None);

    pub fn set_backup_space(space: &std::path::Path) {
        if let Ok(mut g) = BACKUP_SPACE.lock() {
            *g = Some(space.to_path_buf());
        }
    }

    /// What ownurls is doing now (index progress, ready, failed): tooltip and menu.
    static STATUS: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

    fn status_text() -> String {
        STATUS.lock().map(|s| s.clone()).unwrap_or_default()
    }

    fn tip(st: &State) -> String {
        let s = status_text();
        let what = if s.is_empty() { st.url.clone().unwrap_or_else(|| st.space.clone()) } else { s };
        // The tooltip holds 127 characters.
        format!("ownurls: {what}").chars().take(127).collect()
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    fn fill(dst: &mut [u16], s: &str) {
        let n = dst.len() - 1;
        for (d, c) in dst.iter_mut().take(n).zip(s.encode_utf16()) {
            *d = c;
        }
    }

    pub fn open_url(url: &str) {
        unsafe { ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(url).as_ptr(), null(), null(), 1) };
    }

    pub fn message_box(text: &str) {
        unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide("ownurls").as_ptr(), 0x10) };
    }

    /// Started by double-click, Windows gave us a console of our own: release it (the tray is the UI).
    /// A console shared with a shell (count > 1) stays.
    pub fn has_console() -> bool {
        unsafe { !GetConsoleWindow().is_null() }
    }

    pub fn release_own_console() -> bool {
        let mut ids = [0u32; 2];
        unsafe { GetConsoleProcessList(ids.as_mut_ptr(), 2) == 1 && FreeConsole() != 0 }
    }

    /// The icon: a target in the UI accent colour, 32x32, transparent outside the disc.
    fn icon_pixels() -> (Vec<u8>, Vec<u8>) {
        const N: usize = 32;
        let mut and = vec![0u8; N * N / 8];
        let mut xor = vec![0u8; N * N * 4];
        for y in 0..N {
            for x in 0..N {
                let (dx, dy) = (x as f32 - 15.5, y as f32 - 15.5);
                let r = (dx * dx + dy * dy).sqrt();
                let i = y * N + x;
                if r > 15.5 {
                    and[i / 8] |= 0x80 >> (x % 8);
                } else if (7.0..=10.5).contains(&r) || r <= 3.5 {
                    xor[i * 4..i * 4 + 4].copy_from_slice(&[0xff, 0xff, 0xff, 0xff]);
                } else {
                    xor[i * 4..i * 4 + 4].copy_from_slice(&[0x5e, 0x6f, 0x2f, 0xff]); // BGRA of #2f6f5e
                }
            }
        }
        (and, xor)
    }

    fn notify(hwnd: Handle, op: u32, balloon: bool) {
        let Some(st) = STATE.get() else { return };
        let mut d: NotifyIconDataW = unsafe { std::mem::zeroed() };
        d.size = size_of::<NotifyIconDataW>() as u32;
        d.hwnd = hwnd;
        d.id = 1;
        d.flags = NIF_MESSAGE | NIF_ICON | NIF_TIP | if balloon { NIF_INFO } else { 0 };
        d.callback_message = WM_TRAY;
        d.icon = st.icon as Handle;
        fill(&mut d.tip, &tip(st));
        if balloon {
            fill(&mut d.info_title, if st.url.is_some() { "ownurls is running" } else { "ownurls is working" });
            fill(&mut d.info, &format!("{}\n{}", st.url.as_deref().unwrap_or(&status_text()), st.space));
            d.info_flags = NIIF_INFO;
        }
        if unsafe { Shell_NotifyIconW(op, &d) } == 0 && op == NIM_ADD {
            eprintln!("ownurls: Windows refused the tray icon (Shell_NotifyIconW failed)");
        }
    }

    /// A later balloon on the existing icon (e.g. "index ready").
    pub fn balloon(title: &str, text: &str) {
        let h = HWND.load(Ordering::SeqCst);
        if h == 0 {
            return;
        }
        let mut d: NotifyIconDataW = unsafe { std::mem::zeroed() };
        d.size = size_of::<NotifyIconDataW>() as u32;
        d.hwnd = h as Handle;
        d.id = 1;
        d.flags = NIF_INFO;
        fill(&mut d.info_title, title);
        fill(&mut d.info, text);
        d.info_flags = NIIF_INFO;
        unsafe { Shell_NotifyIconW(1, &d) }; // NIM_MODIFY
    }

    /// Show `s` in the tooltip and the menu (any thread; before the icon exists it is kept for it).
    pub fn status(s: &str) {
        if let Ok(mut g) = STATUS.lock() {
            *g = s.to_string();
        }
        let h = HWND.load(Ordering::SeqCst);
        let Some(st) = STATE.get() else { return };
        if h == 0 {
            return;
        }
        let mut d: NotifyIconDataW = unsafe { std::mem::zeroed() };
        d.size = size_of::<NotifyIconDataW>() as u32;
        d.hwnd = h as Handle;
        d.id = 1;
        d.flags = NIF_TIP;
        fill(&mut d.tip, &tip(st));
        unsafe { Shell_NotifyIconW(1, &d) }; // NIM_MODIFY
    }

    /// Take the icon away (end of a command line run).
    pub fn remove() {
        remove_icon();
    }

    fn remove_icon() {
        let h = HWND.swap(0, Ordering::SeqCst);
        if h != 0 {
            notify(h as Handle, NIM_DELETE, false);
        }
    }

    unsafe fn menu(hwnd: Handle, st: &State) {
        unsafe {
            let m = CreatePopupMenu();
            if let Some(url) = &st.url {
                AppendMenuW(m, MF_STRING, ID_OPEN, wide(&format!("Open {url}")).as_ptr());
                AppendMenuW(m, MF_STRING, ID_LOG, wide("Show log").as_ptr());
            }
            if let Some(d) = crate::log::dir().filter(|d| d.is_dir()) {
                AppendMenuW(m, MF_STRING, ID_LOG_DIR, wide(&format!("Open log folder {}", d.display())).as_ptr());
            }
            let s = status_text();
            if !s.is_empty() {
                AppendMenuW(m, MF_STRING | MF_GRAYED, 0, wide(&s).as_ptr());
            }
            AppendMenuW(m, MF_STRING | MF_GRAYED, 0, wide(&format!("Space: {}", st.space)).as_ptr());
            let space = BACKUP_SPACE.lock().ok().and_then(|g| g.clone());
            if let Some(space) = space {
                let (b, _) = crate::backup::age(&space);
                // A long destination would make the menu very wide: the line before "; to" is enough.
                let short = b.split("; to ").next().unwrap_or(&b);
                AppendMenuW(m, MF_STRING | MF_GRAYED, 0, wide(&format!("Backup: {short}")).as_ptr());
            }
            AppendMenuW(m, MF_STRING | MF_GRAYED, 0, wide(&format!("Version: {}", crate::full_version())).as_ptr());
            AppendMenuW(m, MF_SEPARATOR, 0, null());
            AppendMenuW(m, MF_STRING, ID_QUIT, wide("Quit ownurls").as_ptr());
            if st.url.is_some() {
                SetMenuDefaultItem(m, ID_OPEN as u32, 0);
            }
            let mut p = Point::default();
            GetCursorPos(&mut p);
            SetForegroundWindow(hwnd); // otherwise the menu stays open when clicking elsewhere
            TrackPopupMenu(m, TPM_RIGHTBUTTON, p.x, p.y, 0, hwnd, null());
            PostMessageW(hwnd, WM_NULL, 0, 0);
            DestroyMenu(m);
        }
    }

    unsafe extern "system" fn wnd_proc(hwnd: Handle, msg: u32, w: usize, l: isize) -> isize {
        let Some(st) = STATE.get() else { return unsafe { DefWindowProcW(hwnd, msg, w, l) } };
        match msg {
            // Logoff or shutdown: Windows ends the process without the console handler (released
            // after a double-click start), so take the icon away here or it stays as a ghost.
            WM_QUERYENDSESSION => return 1,
            WM_ENDSESSION => {
                if w != 0 {
                    remove_icon();
                }
            }
            WM_TRAY => match l as u32 & 0xffff {
                WM_LBUTTONDBLCLK | NIN_BALLOONUSERCLICK => {
                    if let Some(u) = &st.url {
                        open_url(u)
                    }
                }
                WM_RBUTTONUP | WM_CONTEXTMENU => unsafe { menu(hwnd, st) },
                _ => {}
            },
            WM_COMMAND => match w & 0xffff {
                ID_OPEN => {
                    if let Some(u) = &st.url {
                        open_url(u)
                    }
                }
                ID_LOG => {
                    if let Some(u) = &st.url {
                        open_url(&format!("{u}log"))
                    }
                }
                ID_LOG_DIR => {
                    if let Some(d) = crate::log::dir() {
                        open_url(&d.to_string_lossy())
                    }
                }
                ID_QUIT => {
                    remove_icon();
                    std::process::exit(0);
                }
                _ => {}
            },
            m if m == st.taskbar_created => notify(hwnd, NIM_ADD, false), // Explorer restarted
            _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
        }
        0
    }

    /// Ctrl+C or closing the console: take the icon away first, then let Windows end the process.
    unsafe extern "system" fn on_console_close(_kind: u32) -> i32 {
        remove_icon();
        0
    }

    /// Show the icon and a balloon; runs its own message loop on a background thread. `url` is what
    /// Open and a double-click open (none for command line work such as `space reindex`).
    pub fn spawn(url: Option<String>, space: String) {
        std::thread::spawn(move || unsafe {
            let inst = GetModuleHandleW(null());
            let class = wide("ownurls_tray");
            let wc = WndClassW { style: 0, wnd_proc: Some(wnd_proc), cls_extra: 0, wnd_extra: 0, instance: inst, icon: null_mut(), cursor: null_mut(), background: null_mut(), menu_name: null(), class_name: class.as_ptr() };
            RegisterClassW(&wc);
            // The exe's own icon (resource 1, embedded by rbang from //ICON), so the tray matches
            // Explorer; drawn in code when the build has none (plain rustc or cargo).
            let mut icon = LoadImageW(inst, 1 as *const u16, 1 /* IMAGE_ICON */, GetSystemMetrics(49 /* SM_CXSMICON */), GetSystemMetrics(50), 0);
            if icon.is_null() {
                let (and, xor) = icon_pixels();
                icon = CreateIcon(inst, 32, 32, 1, 32, and.as_ptr(), xor.as_ptr());
            }
            let taskbar_created = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
            let _ = STATE.set(State { url, space, icon: icon as usize, taskbar_created });
            let hwnd = CreateWindowExW(0, class.as_ptr(), wide("ownurls").as_ptr(), 0, 0, 0, 0, 0, null_mut(), null_mut(), inst, null_mut());
            if hwnd.is_null() {
                eprintln!("ownurls: no tray icon (CreateWindowExW failed)");
                return;
            }
            HWND.store(hwnd as usize, Ordering::SeqCst);
            SetConsoleCtrlHandler(Some(on_console_close), 1);
            notify(hwnd, NIM_ADD, true);
            let mut msg: Msg = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn windows_knows_the_downloads_folder() {
            let d = super::downloads_dir().expect("FOLDERID_Downloads");
            assert!(d.is_absolute() && d.to_string_lossy().to_lowercase().contains("download"), "{d:?}");
        }

        #[test]
        fn notify_icon_data_has_the_sdk_size() {
            let expected = if cfg!(target_pointer_width = "64") { 976 } else { 956 };
            assert_eq!(size_of::<super::NotifyIconDataW>(), expected);
        }

        #[test]
        fn icon_is_transparent_outside_the_disc_only() {
            let (and, xor) = super::icon_pixels();
            assert_eq!((and.len(), xor.len()), (128, 4096));
            assert_eq!(and[0] & 0x80, 0x80, "corner is transparent");
            let centre = (16 * 32 + 16) * 4;
            assert_eq!(&xor[centre..centre + 4], &[0xff; 4], "centre dot is white");
        }
    }
}
