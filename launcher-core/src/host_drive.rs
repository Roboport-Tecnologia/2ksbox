//! The host's own optical drives (track M5h).
//!
//! A machine can have one as a second CD-ROM (`bundle::Machine::host_drive`),
//! apart from the drive the shelf fills: QEMU opens it as `hostcd:/dev/sr0`,
//! libdisc reads the disc in it through SCSI pass-through, and QEMU's
//! `hostcd` driver turns a disc put in or taken out of the real drive into
//! the guest's medium change (doc 17 §9).
//!
//! Linux (`/sys/class/block/sr*`, `SG_IO`), Windows (the CD-ROM drive
//! letters, `\\.\D:`, SPTI or the CD-ROM IOCTLs) and macOS (IOKit's
//! drives, named by model, `DKIOCCDREAD` on the disc's node; the App
//! Store build too, whose sandbox lets a disc's node through). Other
//! hosts list no drives.
//!
//! The Flatpak's sandbox shows `/sys` but no `/dev/sr*` unless the app has
//! every device (its manifest's `--device=all`, which a user can take
//! away), so a drive is listed
//! only when its node is there, and `closed_by_sandbox` says when one is
//! hidden that way.

use std::path::PathBuf;

/// The prefix QEMU's `hostcd` driver is named with (libdisc's `drive::PREFIX`).
pub const PREFIX: &str = "hostcd:";

/// The read speeds the form offers, in CD x, fastest first; before them
/// the drive's own fastest (`None`). A drive takes the nearest it has.
pub const SPEEDS: [u16; 7] = [48, 32, 24, 16, 8, 4, 2];

/// How a speed reads in the form and the machine's details.
pub fn speed_label(x: Option<u16>) -> String {
    x.map_or_else(|| "Fastest".to_string(), |x| format!("{x}x"))
}

/// A drive the host has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostDrive {
    /// The device: `/dev/sr0`, `\\.\D:`.
    pub path: PathBuf,
    /// The drive's model as it reports it (`DVDRAM GT50N`), or the device name.
    pub name: String,
}

/// The host's optical drives this process can open, in device order
/// (`libdisc::drive::list`).
pub fn list() -> Vec<HostDrive> {
    all().into_iter().filter(reachable).collect()
}

/// Whether the drive a machine saved (`Machine::host_drive`) is one this
/// host has right now: a USB drive unplugged, or a laptop away from its
/// dock, is not, and the machine then starts without it
/// (`player::spawn`) rather than QEMU failing to open it.
pub fn connected(path: &std::path::Path) -> bool {
    list().iter().any(|d| d.path == path)
}

/// Whether the Flatpak's sandbox keeps the host's drives from this
/// process: it grants no `all` devices (the manifest asks for them, and a
/// user took them away), so no `/dev/sr*` is there whether or not the host
/// has a drive.
pub fn closed_by_sandbox() -> bool {
    cfg!(target_os = "linux") && crate::grants::device_closed("all")
}

fn all() -> Vec<HostDrive> {
    libdisc::drive::list().into_iter().map(|d| HostDrive { path: PathBuf::from(d.path), name: d.name }).collect()
}

/// On Linux the drive's `/dev` node is there (elsewhere the list is the
/// system's own and always openable by path).
fn reachable(d: &HostDrive) -> bool {
    !cfg!(target_os = "linux") || d.path.exists()
}
