//! Which of mitsuami's two Windows toolkits a start uses, where WinUI
//! does not work.
//!
//! mitsuami takes WinUI 3 wherever the Windows App Runtime is installed
//! and can join the program, and the Win32 controls elsewhere (an
//! unpackaged start before Windows 11 24H2 among them, since its 2.7.0).
//! A PC whose runtime is there but crashes gets neither: WinUI ends the
//! process with a fail-fast (`0xC0000409`), which no panic hook or handler
//! sees, on every start.
//!
//! So a start leaves its version in `winui-start` in the data directory
//! ([`choose`]) and empties the file once its window has stayed up
//! ([`up`]). A start that finds a version there follows one that died,
//! and takes the Win32 controls. The version is the point: the next
//! release tries WinUI again.
//!
//! The file is locked while a start is under way, and Windows drops the
//! lock with the process, so a second launcher opened meanwhile can tell
//! a start in progress from one that died.
//!
//! `MITSUAMI_BACKEND` is mitsuami's own switch and wins: `win32` is left
//! alone, `winui` tries WinUI whatever the file says, and forgets the
//! crash if it comes up. The choice is handed over in that variable, so
//! the player a launcher starts inherits it.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const BACKEND: &str = "MITSUAMI_BACKEND";
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// How long a window stays up before its toolkit counts as working: XAML
/// draws its first frames after the window's content is made.
pub const SETTLE: std::time::Duration = std::time::Duration::from_secs(3);

/// This start's file, open and locked until [`up`].
static STARTING: Mutex<Option<File>> = Mutex::new(None);

fn file() -> Option<PathBuf> {
    crate::paths::data_dir().map(|d| d.join("winui-start"))
}

/// The launcher's, before the toolkit is first asked for: pick Win32 if
/// the last start of this version died in WinUI, else mark this one as
/// under way. Does nothing off Windows.
pub fn choose() {
    let asked = std::env::var(BACKEND).ok();
    if !cfg!(windows) || asked.as_deref() == Some("win32") {
        return;
    }
    let Some(path) = file() else { return };
    match begin(&path, asked.as_deref() == Some("winui")) {
        Ok(true) => {}
        Ok(false) => {
            crate::fatal::note(
                "WinUI did not come up last time: the Win32 controls, until the next version (MITSUAMI_BACKEND=winui tries again)",
            );
            use_win32();
        }
        // A data directory that can't be written only costs the fallback.
        Err(e) => crate::fatal::note(&format!("{}: {e}", path.display())),
    }
}

/// The player's: the launcher's verdict, for a player started without
/// one. It never marks a start of its own, because a machine that fails
/// to start ends the process too, and that says nothing about WinUI.
pub fn follow() {
    if !cfg!(windows) || std::env::var_os(BACKEND).is_some() {
        return;
    }
    if file().is_some_and(|p| died(&p)) {
        eprintln!("[window] WinUI did not come up last time: the Win32 controls");
        use_win32();
    }
}

/// The window stayed up, or the program is ending in good order: this
/// start did not die. Safe to call again.
pub fn up() {
    if let Some(file) = STARTING.lock().ok().and_then(|mut f| f.take()) {
        // Emptied, not deleted: a launcher waiting on this very file must
        // not read the version once the lock is gone.
        if let Err(e) = file.set_len(0) {
            crate::fatal::note(&format!("winui-start not emptied: {e}"));
        }
    }
}

/// Whether WinUI may be tried, and if so this start marked in `path`.
fn begin(path: &Path, retry: bool) -> std::io::Result<bool> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(path)?;
    match file.try_lock() {
        Ok(()) => {}
        // Another launcher is starting: its outcome is its own to record.
        Err(TryLockError::WouldBlock) => return Ok(true),
        Err(TryLockError::Error(e)) => return Err(e),
    }
    let mut died = String::new();
    file.read_to_string(&mut died)?;
    if died.trim() == VERSION && !retry {
        return Ok(false);
    }
    file.set_len(0)?;
    file.seek(SeekFrom::Start(0))?;
    file.write_all(VERSION.as_bytes())?;
    if let Ok(mut starting) = STARTING.lock() {
        *starting = Some(file);
    }
    Ok(true)
}

/// Whether the last start marked in `path` died. One still under way
/// holds the lock (a machine started in the launcher's first seconds).
fn died(path: &Path) -> bool {
    let Ok(mut file) = File::open(path) else { return false };
    let mut version = String::new();
    file.try_lock_shared().is_ok() && file.read_to_string(&mut version).is_ok() && version.trim() == VERSION
}

fn use_win32() {
    // SAFETY: Windows' own environment calls are thread safe, and this
    // runs nowhere else (`choose`, `follow`).
    unsafe { std::env::set_var(BACKEND, "win32") };
}
