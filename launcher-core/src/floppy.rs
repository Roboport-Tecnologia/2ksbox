//! The machine's floppy drive: the Floppy menu, the player's for the
//! machine it runs and the launcher's for any machine, running or not
//! (doc 07, "The Floppy menu").
//!
//! There is no floppy shelf (user, 2026-12-26): a machine names one image
//! (`Machine::floppy`, the form's own field), and the menu shows that one,
//! ejects it, or puts another picked file in its place. As with the CD
//! drive (`shelf.rs`), a change swaps the running drive through the
//! machine's monitor and is written to the bundle, so the drive holds the
//! same floppy after a restart.
//!
//! A guest cannot eject a floppy, and QEMU reports no tray event for a
//! drive that has no tray, so the bundle's file is all a front end needs
//! to follow.

use crate::bundle::Machine;
use crate::control::{self, Control};
use std::path::{Path, PathBuf};

/// The menu's title, its items, its dialog's title and the headline over
/// a change that failed.
pub const MENU: &str = "Floppy";
pub const EJECT_ITEM: &str = "Eject";
pub const INSERT_ITEM: &str = "Insert Floppy Image…";
pub const PICK_TITLE: &str = "Insert a floppy image";
pub const FAILED: &str = "The floppy was not changed";

/// The menu's line for a drive holding `image`: the file's name.
pub fn menu_label(image: Option<&Path>) -> String {
    match image {
        Some(path) => path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned(),
        None => "No floppy in the drive.".to_owned(),
    }
}

#[derive(Default)]
pub struct Floppy {
    bundle_path: PathBuf,
    /// The floppy in the drive: what the running machine holds, or what a
    /// stopped one starts with.
    drive: Option<PathBuf>,
    error: Option<String>,
}

impl Floppy {
    /// The drive of the machine at `bundle_path`.
    pub fn open(bundle_path: &Path) -> Floppy {
        let mut floppy = Floppy { bundle_path: bundle_path.to_path_buf(), ..Floppy::default() };
        match Machine::load(bundle_path) {
            Ok(machine) => floppy.drive = machine.floppy,
            Err(e) => floppy.error = Some(format!("{}: {e}", bundle_path.display())),
        }
        // A machine that does not answer is stopped or busy: the bundle's
        // floppy then stands, which every change here writes too.
        if let Ok(live) = Control::connect_poll(&floppy.socket()).and_then(|mut c| c.floppy_medium()) {
            floppy.drive = live;
        }
        floppy
    }

    /// Whether the machine at `bundle_path` has a floppy drive to show a
    /// menu for.
    pub fn applies(bundle_path: &Path) -> bool {
        Machine::load(bundle_path).is_ok_and(|m| m.family.has_floppy())
    }

    /// Whether the player's menu offers Insert Floppy Image…: where the player can
    /// open a file dialog, as for discs.
    pub fn menu_can_pick() -> bool {
        crate::shelf::Shelf::menu_can_pick()
    }

    pub fn drive(&self) -> Option<&Path> {
        self.drive.as_deref()
    }

    /// The menu's line for the drive.
    pub fn menu_label(&self) -> String {
        menu_label(self.drive())
    }

    /// Put `image` in the drive, now and at the next start.
    pub fn insert(&mut self, image: &Path) {
        self.change(Some(image));
    }

    /// Empty the drive, now and at the next start.
    pub fn eject(&mut self) {
        self.change(None);
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn change(&mut self, image: Option<&Path>) {
        if let Err(e) = self.try_change(image) {
            // what the drive holds after a change that failed part way
            *self = Floppy::open(&self.bundle_path);
            self.error = Some(e);
        } else {
            self.error = None;
        }
    }

    fn try_change(&mut self, image: Option<&Path>) -> Result<(), String> {
        match Control::connect(&self.socket()) {
            Ok(mut c) => match image {
                Some(image) => c.insert_floppy(image)?,
                None => c.eject_floppy()?,
            },
            // busy, not stopped: writing only the bundle would show a
            // floppy the guest does not have
            Err(e) if e == control::TIMED_OUT => return Err(e),
            Err(_) => {}
        }
        self.drive = image.map(Path::to_path_buf);
        // Read again rather than kept from `open`: the form may have saved
        // the bundle since, and only the floppy is this menu's to change.
        let mut machine = Machine::load(&self.bundle_path).map_err(|e| e.to_string())?;
        machine.floppy = self.drive.clone();
        machine.save(&self.bundle_path).map_err(|e| e.to_string())
    }

    fn socket(&self) -> PathBuf {
        control::socket_path(self.bundle_path.parent().unwrap_or(Path::new("")))
    }
}

/// Whether `image` is there and this user cannot write it, which makes it
/// a write-protected floppy.
pub(crate) fn write_protected(image: &Path) -> bool {
    image.is_file() && std::fs::OpenOptions::new().write(true).open(image).is_err()
}

/// The two sizes of floppy drive. QEMU picks one when the machine starts,
/// from the image then in the drive (3.5-inch with none), and keeps it.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Size {
    Inch35,
    Inch525,
}

impl Size {
    /// The drive's, from its `drive-type` property.
    pub(crate) fn of_drive(drive_type: &str) -> Option<Size> {
        match drive_type {
            "144" | "288" => Some(Size::Inch35),
            "120" => Some(Size::Inch525),
            _ => None,
        }
    }

    /// The image's, from its length, where only one of the drives reads
    /// that length right (QEMU's `fd_formats`, `hw/block/fdc.c`). The
    /// other would read it with a wrong geometry, and write it so.
    pub(crate) fn of_image(bytes: u64) -> Option<Size> {
        if bytes % 512 != 0 {
            return None;
        }
        match bytes / 512 {
            // 160, 180, 320 and 360 KB and 1.2 MB, with their odd formats
            320 | 360 | 640 | 720 | 820 | 840 | 1760 | 2400 | 2952 | 2988 => Some(Size::Inch525),
            // 1.68 MB (Microsoft's setup disks), 2.88 MB and the like
            1600 | 1640 | 1660 | 2080 | 2240 | 3360 | 3444 | 3486 | 3520 | 3680 | 3840 | 5760 | 6240 | 6400 | 7040
            | 7680 => Some(Size::Inch35),
            // 720 KB, 1.44 MB and 1.6 MB are formats of both
            _ => None,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Size::Inch35 => "3.5-inch",
            Size::Inch525 => "5.25-inch",
        }
    }
}
