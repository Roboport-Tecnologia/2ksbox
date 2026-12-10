//! The machine library (doc 07): a directory of bundle subdirectories,
//! each holding one `machine.toml`. "A plain, documented directory layout
//! the user can back up" (doc 07's settings taxonomy). No database, no
//! hidden index; the grid is a scan.

use crate::bundle::{Family, Machine};
use std::path::{Path, PathBuf};

pub const BUNDLE_FILE: &str = "machine.toml";

/// Help's item that opens `dir()` in the file manager.
pub const OPEN_FOLDER: &str = "Open Machines Folder";

/// Help's item that picks the machines folder again (`choose_dir`).
pub const CHOOSE_FOLDER: &str = "Choose Machines Folder…";

/// The library directory: the folder the user chose (`chosen_dir`), or
/// none until one is. `LAUNCHER_LIBRARY_DIR` overrides it for development
/// and tests, like the player's `PLAYER_*` knobs.
///
/// There is no default folder (user decision, 2026-12-10, 1.3.0): with
/// none chosen the library is empty and a new machine waits for a pick.
/// Until then a launcher outside the sandbox offered "Use Default
/// Folder", the platform data dir's `machines`, and the App Store build
/// "Later", the container's, which macOS's open panel never shows, so a
/// machine there could not have its disk browsed to (2026-10-18).
pub fn dir() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("LAUNCHER_LIBRARY_DIR") {
        return Some(dir.into());
    }
    chosen_dir()
}

/// The machines folder the user chose (`choose_dir`), if it is still there.
///
/// Every launcher asks at start until one is chosen (`needs_dir`, user
/// decisions 2026-10-18 and 2026-12-10), and Help's `CHOOSE_FOLDER` asks
/// again, so machines can live on another disk or in a folder the user
/// backs up. In the App Store build a pick is kept with a
/// security-scoped bookmark (`grants`). Nothing is moved into a chosen
/// folder (user decision).
pub fn chosen_dir() -> Option<PathBuf> {
    let text = std::fs::read_to_string(chosen_file()?).ok()?;
    let dir = PathBuf::from(text.trim_end_matches(['\r', '\n']));
    (!dir.as_os_str().is_empty() && dir.is_dir()).then_some(dir)
}

/// `<data dir>/library.txt`: the one line `choose_dir` writes.
fn chosen_file() -> Option<PathBuf> {
    crate::paths::data_dir().map(|d| d.join("library.txt"))
}

/// Whether to ask at start: until a folder is chosen (and again if it
/// went away), unless `LAUNCHER_LIBRARY_DIR` names the library.
pub fn needs_dir() -> bool {
    std::env::var_os("LAUNCHER_LIBRARY_DIR").is_none() && chosen_dir().is_none()
}

/// Keep `dir`, picked in a folder dialog, as the library from now on,
/// with its access for later runs in the sandbox.
pub fn choose_dir(dir: &Path) -> std::io::Result<()> {
    let file = chosen_file().ok_or_else(|| std::io::Error::other("no data directory"))?;
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&file, format!("{}\n", dir.display()))?;
    crate::grants::keep(dir);
    Ok(())
}

/// Where the folder dialog opens: beside the chosen folder, so it shows
/// in the list, else the user's real home folder. In the macOS sandbox
/// `$HOME` is the container, which the dialog does not show.
pub fn choose_start() -> Option<PathBuf> {
    if let Some(parent) = chosen_dir().as_deref().and_then(Path::parent) {
        return Some(parent.to_path_buf());
    }
    #[cfg(unix)]
    {
        // SAFETY: getpwuid's record is read at once, on this thread, and
        // pw_dir checked for null.
        let home = unsafe {
            let pw = libc::getpwuid(libc::getuid());
            if pw.is_null() || (*pw).pw_dir.is_null() {
                return None;
            }
            std::ffi::CStr::from_ptr((*pw).pw_dir).to_string_lossy().into_owned()
        };
        Some(PathBuf::from(home))
    }
    #[cfg(not(unix))]
    {
        directories::BaseDirs::new().map(|d| d.home_dir().to_path_buf())
    }
}

/// The question at start (`needs_dir`), and the folder dialog's prompt.
/// The words are here, not in a front end, like `firstrun`'s. Its one
/// answer is the folder dialog; cancelling that leaves the library
/// without a folder (`NoFolder`).
pub struct Question {
    pub headline: &'static str,
    pub detail: &'static str,
    /// The one button: pick a folder now.
    pub choose: &'static str,
    /// The folder dialog's message line.
    pub prompt: &'static str,
    /// The alert's headline when the pick cannot be kept.
    pub failed: &'static str,
}

pub const PROMPT: &str = "Choose or make the folder for your 2ksbox machines";
pub const FAILED: &str = "Couldn't use that folder for your machines.";
pub const CHOOSE: &str = "Choose Folder…";

pub fn question() -> Question {
    Question {
        headline: "Choose a folder for your machines",
        detail: "2ksbox keeps each machine's settings and disk in a folder, one per machine, all inside \
                 the machines folder. Choose one, or make a new one, for example \"2ksbox\" in your \
                 home folder or on another disk.",
        choose: CHOOSE,
        prompt: PROMPT,
        failed: FAILED,
    }
}

/// What the library shows with no folder chosen (the question
/// cancelled): no machines, and its button asks again (`CHOOSE`).
pub struct NoFolder {
    pub headline: &'static str,
    pub detail: &'static str,
    pub choose: &'static str,
}

pub fn no_folder() -> NoFolder {
    NoFolder {
        headline: "No machines folder",
        detail: "Choose a folder for your machines to make one.",
        choose: CHOOSE,
    }
}

pub struct LibraryEntry {
    pub dir: PathBuf,
    pub machine: Machine,
}

/// A directory name from a machine name: lowercase, non-alphanumerics
/// collapsed to `-`, deduplicated against what's already in `dir`.
fn slug(dir: &Path, name: &str) -> String {
    let mut base: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    while base.contains("--") {
        base = base.replace("--", "-");
    }
    let base = base.trim_matches('-');
    let base = if base.is_empty() { "machine" } else { base };
    let mut candidate = base.to_string();
    let mut n = 2;
    while dir.join(&candidate).exists() {
        candidate = format!("{base}-{n}");
        n += 1;
    }
    candidate
}

/// Reserve a fresh bundle subdirectory for `name` under `dir` (creating
/// both) without writing a `machine.toml` yet. The wizard needs the
/// directory first, to create a disk image inside it before the bundle
/// that references that disk can be written.
///
/// The folder is one this call made (`create_dir`, not `create_dir_all`):
/// a caller that fails removes it whole, which must never be another
/// machine's that a second launcher reserved under the same name.
pub fn reserve_dir(dir: &Path, name: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    loop {
        let machine_dir = dir.join(slug(dir, name));
        match std::fs::create_dir(&machine_dir) {
            Ok(()) => return Ok(machine_dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
}

/// Create a new bundle under `dir` from doc 06's reference defaults,
/// returning the path to its `machine.toml`.
pub fn create(dir: &Path, family: Family, name: String, disk: PathBuf) -> std::io::Result<PathBuf> {
    let machine_dir = reserve_dir(dir, &name)?;
    let bundle_path = machine_dir.join(BUNDLE_FILE);
    Machine::reference(family, name, disk).save(&bundle_path)?;
    Ok(bundle_path)
}

/// Every bundle directly under `dir` (one level, not recursive). A
/// subdirectory without a readable `machine.toml` is skipped, so one
/// corrupt bundle doesn't take down the whole grid.
pub fn scan(dir: &Path) -> Vec<LibraryEntry> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries: Vec<LibraryEntry> = read
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .filter_map(|e| {
            let dir = e.path();
            match Machine::load(&dir.join(BUNDLE_FILE)) {
                Ok(machine) => Some(LibraryEntry { dir, machine }),
                Err(err) => {
                    eprintln!("[library] skipping {}: {err}", dir.display());
                    None
                }
            }
        })
        .collect();
    // By name, ignoring case ("doom" beside "Diablo", not after "Zork");
    // names equal but for case keep a fixed order.
    entries.sort_by(|a, b| {
        let (a, b) = (&a.machine.name, &b.machine.name);
        a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b))
    });
    entries
}
