//! A host's own optical drive as the disc (`hostcd:/dev/sr0`, track M5h,
//! doc 17 §9).
//!
//! The model is built from the drive's TOC when the disc is opened, like
//! a CloneCD image's from its `[Entry]` records, and every sector is read
//! from the drive when the guest asks for it, through SCSI pass-through:
//! `READ CD` for a CD's raw 2352 bytes and its raw P-W subchannel, `READ
//! (10)` for a DVD's 2048. So CD audio plays, raw reads return what is on
//! the disc, and a sector the drive cannot read fails as the drive failed
//! it, at its LBA, with no annotation anywhere: the real drive *is* the
//! drive model the images need EDC/ECC checks for.
//!
//! A disc in the drive is a snapshot, like an image: the opener reads the
//! TOC once. A disc taken out and another put in is a new `Disc`; the
//! QEMU driver watches the drive (`ready`) and swaps them (doc 17 §9).
//!
//! Linux (`SG_IO`), Windows (SPTI, or the CD-ROM IOCTLs without an
//! administrator) and macOS (the CD driver's `DKIOCCDREAD` family on the
//! disc's raw node, which the console user owns; no unmount).

use std::collections::VecDeque;
use std::sync::{mpsc, Arc, Mutex};

use crate::{msf, Disc, Error, Extent, Result, Session, Source, TocEntry, Track, TrackMode};

/// The prefix a host drive is named with, everywhere a medium is a string.
pub const PREFIX: &str = "hostcd:";

/// Sectors one read asks for on a data track: a guest's 64 KiB read in one
/// command. Every command is a USB round trip on a portable drive.
const READ_AHEAD: u32 = 32;

/// Sectors one read asks for on an audio track: two seconds of CD audio.
/// Music is read at 75 sectors a second, and each read can cost a seek back
/// from the game's data track (0.2 s on the first drive) and a change of
/// spin speed (2.7 s). `read_window` splits it into commands the host takes.
const AUDIO_AHEAD: u32 = 150;

/// Data windows the sector cache keeps, most recently used first.
const CACHE_WINDOWS: usize = 16;

/// Audio windows, kept apart from the data ones: a game loading a level
/// reads more than sixteen data windows, which pushed the music's out of
/// one shared cache before it was played, and its fetch again, and the
/// music never played while the game read its disc (Moto Racer's race on
/// Win98, user 2026-11-26). Four is eight seconds of music.
const AUDIO_WINDOWS: usize = 4;

/// A sector read's timeout. A weak sector makes a drive retry for seconds
/// before it gives up, and that failure is the answer the guest wants.
const READ_TIMEOUT_MS: u32 = 60_000;

/// The result of one command that did not succeed.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Sense {
    pub key: u8,
    pub asc: u8,
    pub ascq: u8,
}

impl Sense {
    fn error(self, what: &str) -> Error {
        match self.key {
            /* MEDIUM ERROR / HARDWARE ERROR: the sector, as the drive saw it. */
            0x3 | 0x4 => Error::Medium,
            /* NOT READY / UNIT ATTENTION: the disc went away or changed
               under us. The disc this model describes is not there. */
            0x2 | 0x6 => Error::Medium,
            /* ILLEGAL REQUEST on a sector: an LBA past the readable area
               (the run-out of a TAO track). */
            0x5 if self.asc == 0x21 || self.asc == 0x64 => Error::Medium,
            _ => Error::Io(format!("{what}: sense {:x}/{:02x}/{:02x}", self.key, self.asc, self.ascq)),
        }
    }
}

#[derive(Debug)]
pub(crate) enum CmdError {
    /// The drive answered CHECK CONDITION.
    Sense(Sense),
    /// The host could not send the command (no permission, gone).
    Host(String),
}

impl CmdError {
    fn error(self, what: &str) -> Error {
        match self {
            CmdError::Sense(s) => s.error(what),
            CmdError::Host(m) => Error::Io(format!("{what}: {m}")),
        }
    }
}

#[cfg(target_os = "linux")]
mod sys {
    use super::{CmdError, Sense};
    use std::fs::File;
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::OpenOptionsExt;

    #[repr(C)]
    struct SgIoHdr {
        interface_id: i32,
        dxfer_direction: i32,
        cmd_len: u8,
        mx_sb_len: u8,
        iovec_count: u16,
        dxfer_len: u32,
        dxferp: *mut u8,
        cmdp: *const u8,
        sbp: *mut u8,
        timeout: u32,
        flags: u32,
        pack_id: i32,
        usr_ptr: *mut u8,
        status: u8,
        masked_status: u8,
        msg_status: u8,
        sb_len_wr: u8,
        host_status: u16,
        driver_status: u16,
        resid: i32,
        duration: u32,
        info: u32,
    }

    const SG_IO: std::ffi::c_ulong = 0x2285;
    const SG_DXFER_NONE: i32 = -1;
    const SG_DXFER_FROM_DEV: i32 = -3;
    const O_NONBLOCK: i32 = 0o4000;
    const CDROMEJECT: std::ffi::c_ulong = 0x5309;
    const BLKSECTGET: std::ffi::c_ulong = 0x1267;

    extern "C" {
        fn ioctl(fd: i32, request: std::ffi::c_ulong, ...) -> i32;
    }

    pub struct Handle(File);

    impl Handle {
        /// O_NONBLOCK: an empty drive opens instead of failing with
        /// ENOMEDIUM. Read-write when this user may: the kernel passes
        /// SET CD SPEED only on a writable handle (EPERM on a read-only
        /// one; learnt from PR #4). Nothing is ever written to the disc.
        pub fn open(path: &str) -> Result<Handle, String> {
            let open = |write: bool| {
                std::fs::OpenOptions::new().read(true).write(write).custom_flags(O_NONBLOCK).open(path)
            };
            open(true).or_else(|_| open(false)).map(Handle).map_err(|e| format!("{path}: {e}"))
        }

        pub fn command(&self, cdb: &[u8], buf: &mut [u8], timeout_ms: u32) -> Result<(), CmdError> {
            let mut sense = [0u8; 32];
            let mut h = SgIoHdr {
                interface_id: b'S' as i32,
                dxfer_direction: if buf.is_empty() { SG_DXFER_NONE } else { SG_DXFER_FROM_DEV },
                cmd_len: cdb.len() as u8,
                mx_sb_len: sense.len() as u8,
                iovec_count: 0,
                dxfer_len: buf.len() as u32,
                dxferp: buf.as_mut_ptr(),
                cmdp: cdb.as_ptr(),
                sbp: sense.as_mut_ptr(),
                timeout: timeout_ms,
                flags: 0,
                pack_id: 0,
                usr_ptr: std::ptr::null_mut(),
                status: 0,
                masked_status: 0,
                msg_status: 0,
                sb_len_wr: 0,
                host_status: 0,
                driver_status: 0,
                resid: 0,
                duration: 0,
                info: 0,
            };
            // SAFETY: `h` points at live buffers of the lengths it states for the call.
            if unsafe { ioctl(self.0.as_raw_fd(), SG_IO, &mut h as *mut SgIoHdr) } < 0 {
                return Err(CmdError::Host(std::io::Error::last_os_error().to_string()));
            }
            if h.status == 0 && h.host_status == 0 && (h.driver_status & 0xf) == 0 {
                return Ok(());
            }
            if h.sb_len_wr >= 3 {
                /* fixed (0x70/0x71) or descriptor (0x72/0x73) format */
                let s = if sense[0] & 0x7f >= 0x72 {
                    Sense { key: sense[1] & 0xf, asc: sense[2], ascq: sense[3] }
                } else {
                    Sense { key: sense[2] & 0xf, asc: sense[12], ascq: sense[13] }
                };
                return Err(CmdError::Sense(s));
            }
            Err(CmdError::Host(format!("status {:#x}, host {:#x}, driver {:#x}", h.status, h.host_status, h.driver_status)))
        }

        /// The most bytes one command may move: the block queue's
        /// `max_sectors`, 120 KiB on the first drive (USB). A larger
        /// transfer fails with EIO before it reaches the drive.
        pub fn max_transfer(&self) -> usize {
            let mut sectors: u16 = 0;
            // SAFETY: BLKSECTGET writes one unsigned short.
            if unsafe { ioctl(self.0.as_raw_fd(), BLKSECTGET, &mut sectors as *mut u16) } < 0 || sectors == 0 {
                return 64 * 1024;
            }
            sectors as usize * 512
        }

        pub fn eject(&self) -> Result<(), String> {
            // SAFETY: CDROMEJECT takes no argument.
            if unsafe { ioctl(self.0.as_raw_fd(), CDROMEJECT, 0usize) } < 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            Ok(())
        }
    }
}

/// Windows (ported from PR #4's `drive::win`): the drive letter's device,
/// `\\.\D:`. SCSI pass-through (SPTI) when the device answers it, which on
/// most installs takes an administrator: every command, as on Linux.
/// Otherwise the CD-ROM class driver's own IOCTLs, which any user may
/// send, with the commands `Drive` sends translated onto them: data and
/// CD audio. A raw data read and the subchannel are refused there, so the
/// opener's probes read data cooked and synthesize the subchannel.
#[cfg(windows)]
mod sys {
    use super::{CmdError, Sense};
    use std::ffi::c_void;

    type H = *mut c_void;
    const INVALID: H = -1isize as H;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileW(name: *const u16, access: u32, share: u32, sa: *const c_void, disposition: u32, flags: u32, template: H) -> H;
        fn CloseHandle(h: H) -> i32;
        fn DeviceIoControl(h: H, code: u32, inb: *const c_void, inlen: u32, outb: *mut c_void, outlen: u32, got: *mut u32, ov: *mut c_void) -> i32;
        fn ReadFile(h: H, buf: *mut c_void, len: u32, got: *mut u32, ov: *mut c_void) -> i32;
        fn SetFilePointerEx(h: H, to: i64, new: *mut i64, how: u32) -> i32;
        fn GetLastError() -> u32;
    }

    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const SHARE_RW: u32 = 3;
    const OPEN_EXISTING: u32 = 3;
    const IOCTL_SCSI_PASS_THROUGH_DIRECT: u32 = 0x4D014;
    const IOCTL_STORAGE_CHECK_VERIFY2: u32 = 0x2D0800;
    const IOCTL_STORAGE_EJECT_MEDIA: u32 = 0x2D4808;
    const IOCTL_CDROM_READ_TOC_EX: u32 = 0x24054;
    const IOCTL_CDROM_RAW_READ: u32 = 0x2403E;
    const IOCTL_CDROM_SET_SPEED: u32 = 0x24060;
    const IOCTL_CDROM_GET_CONFIGURATION: u32 = 0x24058;
    const IOCTL_DISK_GET_LENGTH_INFO: u32 = 0x7405C;

    /// `SCSI_PASS_THROUGH_DIRECT` and its sense buffer.
    #[repr(C)]
    struct Sptd {
        length: u16,
        scsi_status: u8,
        path_id: u8,
        target_id: u8,
        lun: u8,
        cdb_length: u8,
        sense_info_length: u8,
        data_in: u8,
        data_transfer_length: u32,
        timeout_value: u32,
        data_buffer: *mut c_void,
        sense_info_offset: u32,
        cdb: [u8; 16],
    }
    #[repr(C)]
    struct SptdSense {
        sptd: Sptd,
        sense: [u8; 32],
    }

    pub struct Handle {
        h: H,
        /// SPTI answered; else the IOCTLs.
        spti: bool,
        path: String,
    }

    // SAFETY: a device handle; synchronous I/O on it is serialised by the system.
    unsafe impl Send for Handle {}
    unsafe impl Sync for Handle {}

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: our own handle, closed once.
            unsafe { CloseHandle(self.h) };
        }
    }

    /// `D:`, `d`, `\\.\D:` all name the drive's device.
    fn device(path: &str) -> String {
        let p = path.trim_start_matches(r"\\.\").trim_end_matches(['\\', '/']);
        let letter = p.trim_end_matches(':');
        if letter.len() == 1 && letter.as_bytes()[0].is_ascii_alphabetic() {
            format!(r"\\.\{}:", letter.to_ascii_uppercase())
        } else {
            path.to_string()
        }
    }

    fn create(path: &str, access: u32) -> Option<H> {
        let w: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
        // SAFETY: a NUL-terminated name, no security attributes or template.
        let h = unsafe { CreateFileW(w.as_ptr(), access, SHARE_RW, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut()) };
        (h != INVALID && !h.is_null()).then_some(h)
    }

    /// A transfer buffer aligned for any adapter's alignment mask.
    fn aligned(len: usize) -> Vec<u128> {
        vec![0u128; len.div_ceil(16).max(1)]
    }

    fn sense(key: u8, asc: u8, ascq: u8) -> CmdError {
        CmdError::Sense(Sense { key, asc, ascq })
    }

    /// A failed IOCTL as the sense a drive would have answered.
    fn win_error(path: &str, what: &str) -> CmdError {
        // SAFETY: no arguments.
        match unsafe { GetLastError() } {
            21 => sense(2, 0x3A, 0),                          // ERROR_NOT_READY: no disc
            1110 => sense(6, 0x28, 0),                        // ERROR_MEDIA_CHANGED
            23 | 27 | 30 | 1117 => sense(3, 0x11, 0),         // CRC, sector not found, read fault, I/O device
            1 | 50 | 87 => sense(5, 0x20, 0),                 // not supported, invalid parameter
            e => CmdError::Host(format!("{path}: {what}: Windows error {e}")),
        }
    }

    impl Handle {
        pub fn open(path: &str) -> Result<Handle, String> {
            let path = device(path);
            if let Some(h) = create(&path, GENERIC_READ | GENERIC_WRITE) {
                let mut handle = Handle { h, spti: true, path: path.clone() };
                // INQUIRY answers with no disc in: SPTI works for this user
                if handle.spti_command(&[0x12, 0, 0, 0, 36, 0], &mut [0u8; 36], 10).is_ok() {
                    return Ok(handle);
                }
                handle.spti = false;
                return Ok(handle);
            }
            match create(&path, GENERIC_READ) {
                Some(h) => Ok(Handle { h, spti: false, path }),
                // SAFETY: no arguments.
                None => Err(format!("{path}: cannot open (Windows error {})", unsafe { GetLastError() })),
            }
        }

        fn ioctl(&self, code: u32, inb: &[u8], out: &mut [u8], what: &str) -> Result<usize, CmdError> {
            let mut got = 0u32;
            // SAFETY: buffers of the lengths given, synchronous call.
            let ok = unsafe {
                DeviceIoControl(self.h, code, inb.as_ptr() as *const c_void, inb.len() as u32, out.as_mut_ptr() as *mut c_void, out.len() as u32, &mut got, std::ptr::null_mut())
            };
            if ok == 0 {
                return Err(win_error(&self.path, what));
            }
            Ok(got as usize)
        }

        fn spti_command(&self, cdb: &[u8], buf: &mut [u8], timeout_s: u32) -> Result<(), CmdError> {
            let mut data = aligned(buf.len());
            let mut p = SptdSense {
                sptd: Sptd {
                    length: std::mem::size_of::<Sptd>() as u16,
                    scsi_status: 0,
                    path_id: 0,
                    target_id: 0,
                    lun: 0,
                    cdb_length: cdb.len() as u8,
                    sense_info_length: 32,
                    data_in: if buf.is_empty() { 2 } else { 1 }, // SCSI_IOCTL_DATA_UNSPECIFIED / _IN
                    data_transfer_length: buf.len() as u32,
                    timeout_value: timeout_s.max(1),
                    data_buffer: if buf.is_empty() { std::ptr::null_mut() } else { data.as_mut_ptr() as *mut c_void },
                    sense_info_offset: std::mem::offset_of!(SptdSense, sense) as u32,
                    cdb: [0; 16],
                },
                sense: [0; 32],
            };
            p.sptd.cdb[..cdb.len()].copy_from_slice(cdb);
            let size = std::mem::size_of::<SptdSense>() as u32;
            let pp = &mut p as *mut SptdSense as *mut c_void;
            let mut got = 0u32;
            // SAFETY: the request is read and written in place; its data buffer outlives the call.
            if unsafe { DeviceIoControl(self.h, IOCTL_SCSI_PASS_THROUGH_DIRECT, pp, size, pp, size, &mut got, std::ptr::null_mut()) } == 0 {
                return Err(win_error(&self.path, "SCSI pass-through"));
            }
            if p.sptd.scsi_status != 0 {
                let s = &p.sense;
                return Err(if s[0] & 0x7f >= 0x72 { sense(s[1] & 0xf, s[2], s[3]) } else { sense(s[2] & 0xf, s[12], s[13]) });
            }
            let n = (p.sptd.data_transfer_length as usize).min(buf.len());
            // SAFETY: `data` holds at least `n` bytes.
            let bytes = unsafe { std::slice::from_raw_parts(data.as_ptr() as *const u8, n) };
            buf[..n].copy_from_slice(bytes);
            Ok(())
        }

        /// The commands `Drive` sends, onto the CD-ROM IOCTLs.
        fn ioctl_command(&self, cdb: &[u8], buf: &mut [u8]) -> Result<(), CmdError> {
            let be32 = |b: &[u8]| u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
            match cdb[0] {
                0x00 => self.ioctl(IOCTL_STORAGE_CHECK_VERIFY2, &[], &mut [], "TEST UNIT READY").map(|_| ()),
                0x46 => {
                    // GET_CONFIGURATION_IOCTL_INPUT: feature 0, request type ONE (2), two reserved pointers
                    let mut input = [0u8; 8 + 2 * std::mem::size_of::<usize>()];
                    input[4..8].copy_from_slice(&2u32.to_le_bytes());
                    self.ioctl(IOCTL_CDROM_GET_CONFIGURATION, &input, buf, "GET CONFIGURATION").map(|_| ())
                }
                0x25 => {
                    let mut len = [0u8; 8];
                    self.ioctl(IOCTL_DISK_GET_LENGTH_INFO, &[], &mut len, "READ CAPACITY")?;
                    let sectors = (i64::from_le_bytes(len) / 2048) as u32;
                    buf[..4].copy_from_slice(&sectors.saturating_sub(1).to_be_bytes());
                    buf[4..8].copy_from_slice(&2048u32.to_be_bytes());
                    Ok(())
                }
                0x43 => {
                    // CDROM_READ_TOC_EX: format in the low nibble, MSF in bit 7, session 1
                    let format = cdb[2] & 0x0F;
                    let tries: &[u8] = if format == 2 { &[0x82, 0x02] } else { &[format | (cdb[1] & 2) << 6] };
                    let mut last = sense(5, 0x24, 0);
                    for &b0 in tries {
                        match self.ioctl(IOCTL_CDROM_READ_TOC_EX, &[b0, cdb[6].max(1), 0, 0], buf, "READ TOC") {
                            Ok(_) => return Ok(()),
                            Err(e) => last = e,
                        }
                    }
                    Err(last)
                }
                0xBE if cdb[1] & 0x1C == 1 << 2 && cdb[9] == 0x10 && cdb[10] == 0 => {
                    // CD audio: RAW_READ_INFO {DiskOffset as if cooked, SectorCount, TrackMode CDDA}
                    let (lba, n) = (be32(&cdb[2..6]) as i64, u32::from_be_bytes([0, cdb[6], cdb[7], cdb[8]]));
                    let mut info = [0u8; 16];
                    info[..8].copy_from_slice(&(lba * 2048).to_le_bytes());
                    info[8..12].copy_from_slice(&n.to_le_bytes());
                    info[12..16].copy_from_slice(&2i32.to_le_bytes());
                    let mut data = aligned(buf.len());
                    // SAFETY: `data` is `buf.len()` bytes or more.
                    let out = unsafe { std::slice::from_raw_parts_mut(data.as_mut_ptr() as *mut u8, buf.len()) };
                    let got = self.ioctl(IOCTL_CDROM_RAW_READ, &info, out, "CD audio read")?;
                    if got < buf.len() {
                        return Err(sense(3, 0x11, 0));
                    }
                    buf.copy_from_slice(out);
                    Ok(())
                }
                0x28 => {
                    let lba = be32(&cdb[2..6]) as i64;
                    let mut data = aligned(buf.len());
                    let mut got = 0u32;
                    // SAFETY: a synchronous read into `data`, at least `buf.len()` bytes.
                    let ok = unsafe {
                        SetFilePointerEx(self.h, lba * 2048, std::ptr::null_mut(), 0) != 0
                            && ReadFile(self.h, data.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut got, std::ptr::null_mut()) != 0
                    };
                    if !ok {
                        return Err(win_error(&self.path, "READ(10)"));
                    }
                    if (got as usize) < buf.len() {
                        return Err(sense(3, 0x11, 0));
                    }
                    // SAFETY: `data` holds `buf.len()` bytes.
                    buf.copy_from_slice(unsafe { std::slice::from_raw_parts(data.as_ptr() as *const u8, buf.len()) });
                    Ok(())
                }
                0xBB => {
                    // CDROM_SET_SPEED: CdromSetSpeed, read speed, write speed (max), default rotation
                    let mut req = [0u8; 12];
                    req[4..6].copy_from_slice(&u16::from_be_bytes([cdb[2], cdb[3]]).to_le_bytes());
                    req[6..8].copy_from_slice(&0xFFFFu16.to_le_bytes());
                    self.ioctl(IOCTL_CDROM_SET_SPEED, &req, &mut [], "SET CD SPEED").map(|_| ())
                }
                /* a raw data read, the subchannel, READ SUB-CHANNEL: not through
                   the class driver; the opener reads cooked and synthesizes */
                _ => Err(sense(5, 0x20, 0)),
            }
        }

        pub fn command(&self, cdb: &[u8], buf: &mut [u8], timeout_ms: u32) -> Result<(), CmdError> {
            if self.spti {
                self.spti_command(cdb, buf, timeout_ms.div_ceil(1000))
            } else {
                self.ioctl_command(cdb, buf)
            }
        }

        /// What one command may move. Windows' storage stack takes 64 KiB on
        /// every adapter; many take more.
        pub fn max_transfer(&self) -> usize {
            64 * 1024
        }

        pub fn eject(&self) -> Result<(), String> {
            self.ioctl(IOCTL_STORAGE_EJECT_MEDIA, &[], &mut [], "eject").map(|_| ()).map_err(|e| format!("{e:?}"))
        }
    }
}

/// macOS: the CD driver's own commands on the disc's raw device node
/// (`IOCDMediaBSDClient`: `DKIOCCDREAD` and friends), with the commands
/// `Drive` sends translated onto them, as Windows' IOCTL path does. macOS
/// gives the console user the node of a disc put in, so no administrator,
/// no IOKit exclusive access and no unmount: Finder keeps the disc while
/// the guest reads it. The node (`/dev/rdisk5`) exists only while a disc
/// is in, and its number changes from disc to disc, so a drive is named
/// by its model (`iokit::drives`) and the node found on every open. The
/// node is opened for each command and closed after it: macOS refuses to
/// eject a disc whose node any process holds open (Finder's eject, the
/// drive's button; user, 2026-12-03), which Linux does not. Each command
/// checks that the node is still the disc this handle was opened on (the
/// media's registry entry ID, new for every disc put in), since the next
/// disc can get the same number. The App Sandbox lets a disc's node
/// through with no entitlement beyond the store build's (the user's run,
/// 2026-12-03, audio CD included), so the App Store build reads it too.
#[cfg(target_os = "macos")]
mod sys {
    use super::{iokit, CmdError, Sense};
    use std::ffi::{c_ulong, c_void};
    use std::fs::File;
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::FileExt;

    extern "C" {
        fn ioctl(fd: i32, request: c_ulong, ...) -> i32;
    }

    /// `_IOC(dir, 'd', num, size)` from `<sys/ioccom.h>`.
    const fn ioc(dir: c_ulong, num: c_ulong, size: usize) -> c_ulong {
        dir | ((size as c_ulong & 0x1fff) << 16) | ((b'd' as c_ulong) << 8) | num
    }
    const IOC_VOID: c_ulong = 0x2000_0000;
    const IOC_OUT: c_ulong = 0x4000_0000;
    const IOC_IN: c_ulong = 0x8000_0000;
    const IOC_INOUT: c_ulong = IOC_IN | IOC_OUT;

    /// `dk_cd_read_t` (LP64).
    #[repr(C)]
    struct CdRead {
        offset: u64,
        sector_area: u8,
        sector_type: u8,
        reserved: [u8; 10],
        buffer_length: u32,
        buffer: *mut c_void,
    }
    /// `dk_cd_read_toc_t` (LP64).
    #[repr(C)]
    struct CdReadToc {
        format: u8,
        format_as_time: u8,
        reserved0016: [u8; 5],
        address: u8,
        reserved0064: [u8; 6],
        buffer_length: u16,
        buffer: *mut c_void,
    }
    /// `dk_cd_read_mcn_t`.
    #[repr(C)]
    struct CdReadMcn {
        mcn: [u8; 14],
        reserved: [u8; 2],
    }
    const _: () = assert!(std::mem::size_of::<CdRead>() == 32 && std::mem::size_of::<CdReadToc>() == 24);

    const DKIOCEJECT: c_ulong = ioc(IOC_VOID, 21, 0);
    const DKIOCGETBLOCKSIZE: c_ulong = ioc(IOC_OUT, 24, 4);
    const DKIOCGETBLOCKCOUNT: c_ulong = ioc(IOC_OUT, 25, 8);
    const DKIOCGETMAXBYTECOUNTREAD: c_ulong = ioc(IOC_OUT, 70, 8);
    const DKIOCCDREAD: c_ulong = ioc(IOC_INOUT, 96, std::mem::size_of::<CdRead>());
    const DKIOCCDREADMCN: c_ulong = ioc(IOC_INOUT, 98, std::mem::size_of::<CdReadMcn>());
    const DKIOCCDSETSPEED: c_ulong = ioc(IOC_IN, 99, 2);
    const DKIOCCDREADTOC: c_ulong = ioc(IOC_INOUT, 100, std::mem::size_of::<CdReadToc>());

    /// `CDSectorType`: any (the drive's), CD-DA, Mode 1.
    const TYPE_ANY: u8 = 0;
    const TYPE_CDDA: u8 = 1;
    const TYPE_MODE1: u8 = 2;

    fn sense(key: u8, asc: u8, ascq: u8) -> CmdError {
        CmdError::Sense(Sense { key, asc, ascq })
    }

    /// A failed call as the sense a drive would have answered.
    fn errno(path: &str, what: &str) -> CmdError {
        let e = std::io::Error::last_os_error();
        match e.raw_os_error() {
            Some(6 | 19 | 2) => sense(2, 0x3A, 0), // ENXIO, ENODEV, ENOENT: the disc went out
            Some(5) => sense(3, 0x11, 0),          // EIO: the sector, as the drive saw it
            Some(22 | 25 | 45) => sense(5, 0x24, 0), // EINVAL, ENOTTY, ENOTSUP: not this disc's
            _ => CmdError::Host(format!("{path}: {what}: {e}")),
        }
    }

    pub struct Handle {
        /// The drive's name, as `iokit::drives` lists it.
        path: String,
        /// The disc's whole-media node (`disk5`) and its media's registry
        /// entry ID, or none with the drive empty.
        disc: Option<(String, u64)>,
        /// The media's block size: 2352 a CD, 2048 a DVD or above.
        block: u32,
    }

    impl Handle {
        pub fn open(path: &str) -> Result<Handle, String> {
            let drive = iokit::drives()
                .into_iter()
                .find(|d| d.name == path)
                .ok_or_else(|| format!("{path}: no such drive (not plugged in?)"))?;
            let empty = || Handle { path: path.to_string(), disc: None, block: 0 };
            let Some(bsd) = drive.bsd else { return Ok(empty()) };
            /* the disc went out between the listing and here: an empty drive */
            let Some(id) = iokit::media_id(&bsd) else { return Ok(empty()) };
            let node = format!("/dev/r{bsd}");
            let file = File::open(&node).map_err(|e| format!("{path}: {node}: {e}"))?;
            let mut block = 0u32;
            // SAFETY: DKIOCGETBLOCKSIZE writes one u32.
            unsafe { ioctl(file.as_raw_fd(), DKIOCGETBLOCKSIZE, &mut block as *mut u32) };
            Ok(Handle { path: path.to_string(), disc: Some((bsd, id)), block })
        }

        /// The disc's node, opened for one command: NOT READY with the drive
        /// empty, UNIT ATTENTION once another disc is in.
        fn node(&self) -> Result<File, CmdError> {
            let (bsd, id) = self.disc.as_ref().ok_or(sense(2, 0x3A, 0))?;
            match iokit::media_id(bsd) {
                None => return Err(sense(2, 0x3A, 0)),
                Some(now) if now != *id => return Err(sense(6, 0x28, 0)),
                Some(_) => {}
            }
            File::open(format!("/dev/r{bsd}")).map_err(|e| match e.raw_os_error() {
                Some(2 | 6 | 19) => sense(2, 0x3A, 0),
                _ => CmdError::Host(format!("{}: /dev/r{bsd}: {e}", self.path)),
            })
        }

        fn call<T>(&self, request: c_ulong, arg: &mut T, what: &str) -> Result<(), CmdError> {
            let f = self.node()?;
            // SAFETY: `arg` is the structure `request` names, and any buffer it points at outlives the call.
            if unsafe { ioctl(f.as_raw_fd(), request, arg as *mut T) } < 0 {
                return Err(errno(&self.path, what));
            }
            Ok(())
        }

        /// `count` sectors of `area` from `lba` (`DKIOCCDREAD`, whose offset
        /// is the LBA times the bytes one sector of that area holds).
        fn read_cd(&self, lba: u32, area: u8, ty: u8, size: usize, buf: &mut [u8]) -> Result<(), CmdError> {
            /* the driver wants the buffer aligned (IOMinimumSegmentAlignmentByteCount) */
            let mut data = vec![0u128; buf.len().div_ceil(16).max(1)];
            let mut r = CdRead {
                offset: lba as u64 * size as u64,
                sector_area: area,
                sector_type: ty,
                reserved: [0; 10],
                buffer_length: buf.len() as u32,
                buffer: data.as_mut_ptr() as *mut c_void,
            };
            self.call(DKIOCCDREAD, &mut r, "read")?;
            if (r.buffer_length as usize) < buf.len() {
                return Err(sense(3, 0x11, 0));
            }
            // SAFETY: `data` holds at least `buf.len()` bytes.
            buf.copy_from_slice(unsafe { std::slice::from_raw_parts(data.as_ptr() as *const u8, buf.len()) });
            Ok(())
        }

        pub fn command(&self, cdb: &[u8], buf: &mut [u8], _timeout_ms: u32) -> Result<(), CmdError> {
            let be32 = |b: &[u8]| u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
            let cd = self.block == 2352;
            match cdb[0] {
                0x00 => self.node().map(|_| ()),
                0x46 => {
                    /* GET CONFIGURATION: the current profile, from the media's kind */
                    self.node()?;
                    let profile: u16 = if cd { 0x08 } else { 0x10 };
                    if buf.len() >= 8 {
                        buf[..8].fill(0);
                        buf[6..8].copy_from_slice(&profile.to_be_bytes());
                    }
                    Ok(())
                }
                0x25 => {
                    let mut count = 0u64;
                    self.call(DKIOCGETBLOCKCOUNT, &mut count, "READ CAPACITY")?;
                    buf[..4].copy_from_slice(&(count as u32).saturating_sub(1).to_be_bytes());
                    buf[4..8].copy_from_slice(&2048u32.to_be_bytes());
                    Ok(())
                }
                0x43 => {
                    let mut data = vec![0u128; buf.len().min(u16::MAX as usize).div_ceil(16).max(1)];
                    let mut t = CdReadToc {
                        format: cdb[2] & 0x0F,
                        format_as_time: (cdb[1] & 2 != 0) as u8,
                        reserved0016: [0; 5],
                        address: cdb[6],
                        reserved0064: [0; 6],
                        buffer_length: buf.len().min(u16::MAX as usize) as u16,
                        buffer: data.as_mut_ptr() as *mut c_void,
                    };
                    self.call(DKIOCCDREADTOC, &mut t, "READ TOC")?;
                    let n = (t.buffer_length as usize).min(buf.len());
                    // SAFETY: `data` holds at least `n` bytes.
                    buf[..n].copy_from_slice(unsafe { std::slice::from_raw_parts(data.as_ptr() as *const u8, n) });
                    Ok(())
                }
                0xBE if cd => {
                    /* READ CD: MMC's byte 9 is CDSectorArea's bits; the
                       subchannel (byte 10) is raw P-W or formatted Q */
                    let (lba, n) = (be32(&cdb[2..6]), u32::from_be_bytes([0, cdb[6], cdb[7], cdb[8]]) as usize);
                    let ty = match (cdb[1] >> 2) & 7 {
                        0 => TYPE_ANY,
                        1 => TYPE_CDDA,
                        _ => return Err(sense(5, 0x24, 0)),
                    };
                    let (sub_area, sub_len) = match cdb[10] & 7 {
                        0 => (0, 0),
                        1 => (0x01, 96),
                        2 => (0x04, 16),
                        _ => return Err(sense(5, 0x24, 0)),
                    };
                    /* the whole 2352 (CD-DA's samples, or any sector raw): the two reads `Drive` makes */
                    let whole = if ty == TYPE_CDDA { cdb[9] == 0x10 } else { cdb[9] == 0xF8 };
                    if !whole {
                        return Err(sense(5, 0x24, 0));
                    }
                    let size = 2352 + sub_len;
                    if buf.len() < n * size {
                        return Err(sense(5, 0x24, 0));
                    }
                    self.read_cd(lba, cdb[9] | sub_area, ty, size, &mut buf[..n * size])
                }
                0x28 => {
                    let (lba, n) = (be32(&cdb[2..6]), u16::from_be_bytes([cdb[7], cdb[8]]) as usize);
                    let buf = &mut buf[..n * 2048];
                    if cd {
                        return self.read_cd(lba, 0x10, TYPE_MODE1, 2048, buf);
                    }
                    let f = self.node()?;
                    match f.read_exact_at(buf, lba as u64 * 2048) {
                        Ok(()) => Ok(()),
                        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Err(sense(5, 0x21, 0)),
                        Err(e) => match e.raw_os_error() {
                            Some(6 | 19) => Err(sense(2, 0x3A, 0)),
                            Some(5) => Err(sense(3, 0x11, 0)),
                            _ => Err(CmdError::Host(format!("{}: READ(10): {e}", self.path))),
                        },
                    }
                }
                0x42 if cdb[3] == 2 && cd => {
                    /* READ SUB-CHANNEL, the catalogue number */
                    let mut m = CdReadMcn { mcn: [0; 14], reserved: [0; 2] };
                    self.call(DKIOCCDREADMCN, &mut m, "MCN")?;
                    if buf.len() >= 22 {
                        buf[..22].fill(0);
                        buf[8] = 0x80;
                        buf[9..22].copy_from_slice(&m.mcn[..13]);
                    }
                    Ok(())
                }
                0xBB if cd => {
                    let mut kbps = u16::from_be_bytes([cdb[2], cdb[3]]);
                    self.call(DKIOCCDSETSPEED, &mut kbps, "SET CD SPEED")
                }
                _ => Err(sense(5, 0x20, 0)),
            }
        }

        /// What one command may move: the driver's own limit, 128 KiB on
        /// the first drive (USB).
        pub fn max_transfer(&self) -> usize {
            let mut n = 0u64;
            match self.call(DKIOCGETMAXBYTECOUNTREAD, &mut n, "max transfer") {
                Ok(()) if n >= 2448 => n.min(1 << 20) as usize,
                _ => 64 * 1024,
            }
        }

        /// The driver's eject. It refuses (EBUSY) while macOS has a volume
        /// of the disc mounted, which is nearly always; no `diskutil`
        /// behind it (user, 2026-12-03: not in the App Store build).
        pub fn eject(&self) -> Result<(), String> {
            if self.disc.is_none() {
                return Err(format!("{}: no disc in the drive", self.path));
            }
            let mut none = 0u8;
            self.call(DKIOCEJECT, &mut none, "eject").map_err(|e| format!("{e:?}"))
        }
    }
}

/// The host's optical drives through IOKit (macOS): every
/// `IOCDBlockStorageDevice` (a CD, DVD or BD drive), named by its model,
/// and the disc in it by its whole-media node.
#[cfg(target_os = "macos")]
mod iokit {
    use std::ffi::{c_char, c_void, CStr};

    type CFTypeRef = *const c_void;
    type IoObject = u32;

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFStringCreateWithCString(alloc: CFTypeRef, s: *const c_char, encoding: u32) -> CFTypeRef;
        fn CFStringGetCString(s: CFTypeRef, buf: *mut c_char, len: isize, encoding: u32) -> u8;
        fn CFStringGetTypeID() -> usize;
        fn CFDictionaryGetTypeID() -> usize;
        fn CFGetTypeID(v: CFTypeRef) -> usize;
        fn CFDictionaryGetValue(d: CFTypeRef, key: CFTypeRef) -> CFTypeRef;
        fn CFRelease(v: CFTypeRef);
    }
    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOServiceMatching(name: *const c_char) -> CFTypeRef;
        fn IOServiceGetMatchingServices(main: u32, matching: CFTypeRef, it: *mut IoObject) -> i32;
        fn IOIteratorNext(it: IoObject) -> IoObject;
        fn IOObjectRelease(o: IoObject) -> i32;
        fn IORegistryEntryCreateCFProperty(e: IoObject, key: CFTypeRef, alloc: CFTypeRef, options: u32) -> CFTypeRef;
        fn IORegistryEntrySearchCFProperty(e: IoObject, plane: *const c_char, key: CFTypeRef, alloc: CFTypeRef, options: u32) -> CFTypeRef;
        fn IOBSDNameMatching(main: u32, options: u32, name: *const c_char) -> CFTypeRef;
        fn IOServiceGetMatchingService(main: u32, matching: CFTypeRef) -> IoObject;
        fn IORegistryEntryGetRegistryEntryID(e: IoObject, id: *mut u64) -> i32;
    }
    const UTF8: u32 = 0x0800_0100;
    const ITERATE_RECURSIVELY: u32 = 1;

    /// An owned CF object, released on drop.
    struct Cf(CFTypeRef);
    impl Drop for Cf {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: an object we own one reference to.
                unsafe { CFRelease(self.0) };
            }
        }
    }

    fn cfstr(s: &CStr) -> Cf {
        // SAFETY: a NUL-terminated UTF-8 string.
        Cf(unsafe { CFStringCreateWithCString(std::ptr::null(), s.as_ptr(), UTF8) })
    }

    /// A CFString's text; `None` for anything else.
    fn text(v: CFTypeRef) -> Option<String> {
        // SAFETY: `v` is a live CF object; the buffer's length is given.
        unsafe {
            if v.is_null() || CFGetTypeID(v) != CFStringGetTypeID() {
                return None;
            }
            let mut buf = [0 as c_char; 256];
            (CFStringGetCString(v, buf.as_mut_ptr(), buf.len() as isize, UTF8) != 0)
                .then(|| CStr::from_ptr(buf.as_ptr()).to_string_lossy().trim().to_string())
        }
    }

    pub struct Found {
        /// `<vendor> <product>`, with ` #2` after a second drive of one model.
        pub name: String,
        /// The disc's whole-media node (`disk5`), with one in.
        pub bsd: Option<String>,
    }

    fn model(drive: IoObject) -> String {
        let key = cfstr(c"Device Characteristics");
        // SAFETY: a live registry entry; the property comes back owned.
        let chars = Cf(unsafe { IORegistryEntryCreateCFProperty(drive, key.0, std::ptr::null(), 0) });
        // SAFETY: a live CF object.
        if chars.0.is_null() || unsafe { CFGetTypeID(chars.0) } != unsafe { CFDictionaryGetTypeID() } {
            return String::new();
        }
        let field = |name: &CStr| {
            let k = cfstr(name);
            // SAFETY: a live dictionary; the value is borrowed from it.
            text(unsafe { CFDictionaryGetValue(chars.0, k.0) }).unwrap_or_default()
        };
        [field(c"Vendor Name"), field(c"Product Name")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ")
    }

    /// The first BSD name below the drive (its media, or a partition of
    /// it), cut to the whole media's: `disk5s1s2` is `disk5`.
    fn whole_media(drive: IoObject) -> Option<String> {
        let key = cfstr(c"BSD Name");
        // SAFETY: a live registry entry; the property comes back owned.
        let v = Cf(unsafe { IORegistryEntrySearchCFProperty(drive, c"IOService".as_ptr(), key.0, std::ptr::null(), ITERATE_RECURSIVELY) });
        let name = text(v.0)?;
        let digits = name.strip_prefix("disk")?.bytes().take_while(u8::is_ascii_digit).count();
        (digits > 0).then(|| name[..4 + digits].to_string())
    }

    /// The registry entry ID of the media whose node is `bsd` (`disk5`):
    /// a new one for every disc put in, whatever node number it gets.
    /// `None` with no such media (the disc went out).
    pub fn media_id(bsd: &str) -> Option<u64> {
        let name = std::ffi::CString::new(bsd).ok()?;
        // SAFETY: the matching dictionary is consumed by the lookup; the
        // service found is released once.
        unsafe {
            let svc = IOServiceGetMatchingService(0, IOBSDNameMatching(0, 0, name.as_ptr()));
            if svc == 0 {
                return None;
            }
            let mut id = 0u64;
            let rc = IORegistryEntryGetRegistryEntryID(svc, &mut id);
            IOObjectRelease(svc);
            (rc == 0).then_some(id)
        }
    }

    /// The host's optical drives, in registry order.
    pub fn drives() -> Vec<Found> {
        let mut found: Vec<Found> = Vec::new();
        let mut it: IoObject = 0;
        // SAFETY: the matching dictionary is consumed by the call.
        if unsafe { IOServiceGetMatchingServices(0, IOServiceMatching(c"IOCDBlockStorageDevice".as_ptr()), &mut it) } != 0 {
            return found;
        }
        loop {
            // SAFETY: our own iterator.
            let drive = unsafe { IOIteratorNext(it) };
            if drive == 0 {
                break;
            }
            let mut name = model(drive);
            if name.is_empty() {
                name = "CD/DVD drive".to_string();
            }
            let same = found.iter().filter(|f| f.name == name || f.name.starts_with(&format!("{name} #"))).count();
            if same > 0 {
                name = format!("{name} #{}", same + 1);
            }
            found.push(Found { name, bsd: whole_media(drive) });
            // SAFETY: released once.
            unsafe { IOObjectRelease(drive) };
        }
        // SAFETY: released once.
        unsafe { IOObjectRelease(it) };
        found
    }
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
mod sys {
    use super::CmdError;

    pub struct Handle;

    impl Handle {
        pub fn open(path: &str) -> Result<Handle, String> {
            Err(format!("{path}: a host drive is not supported on this system yet"))
        }
        pub fn command(&self, _cdb: &[u8], _buf: &mut [u8], _timeout_ms: u32) -> Result<(), CmdError> {
            Err(CmdError::Host("not supported".into()))
        }
        pub fn max_transfer(&self) -> usize {
            64 * 1024
        }
        pub fn eject(&self) -> Result<(), String> {
            Err("not supported".into())
        }
    }
}

/// The drive a disc is read from: the host's (`sys`), or a simulated one
/// answering the same commands from an image (`sim:<image>`).
pub(crate) enum Dev {
    Os(sys::Handle),
    Sim(sim::Sim),
}

impl Dev {
    fn open(path: &str) -> std::result::Result<Dev, String> {
        match path.strip_prefix("sim:") {
            Some(image) => Ok(Dev::Sim(sim::Sim::open(image))),
            None => sys::Handle::open(path).map(Dev::Os),
        }
    }

    fn command(&self, cdb: &[u8], buf: &mut [u8], timeout_ms: u32) -> std::result::Result<(), CmdError> {
        match self {
            Dev::Os(h) => h.command(cdb, buf, timeout_ms),
            Dev::Sim(s) => s.command(cdb, buf),
        }
    }

    fn max_transfer(&self) -> usize {
        match self {
            Dev::Os(h) => h.max_transfer(),
            Dev::Sim(_) => sim::MAX_TRANSFER,
        }
    }

    fn eject(&self) -> std::result::Result<(), String> {
        match self {
            Dev::Os(h) => h.eject(),
            Dev::Sim(_) => Ok(()),
        }
    }
}

/// A simulated drive (`hostcd:sim:<image>`, learnt from PR #4): the SCSI
/// commands `Drive` sends, answered by `mmc` from an image, so the whole
/// path (TOC parsing, raw reads in runs split at the transfer limit, the
/// pregap search, the read-ahead worker, and in QEMU the watch's swaps)
/// runs on a host with no drive. The disc is in the drive while the image
/// file exists: renaming it away is taking the disc out, and back is
/// putting it in (the `hostcd-sim` check).
mod sim {
    use super::{CmdError, Sense};
    use crate::{mmc, Disc, Error};
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};

    /// What one command may move: a USB drive's 120 KiB, a little less,
    /// so long runs are split as on the first real drive.
    pub const MAX_TRANSFER: usize = 64 * 1024;

    pub struct Sim {
        image: PathBuf,
        disc: Mutex<Option<Arc<Disc>>>,
    }

    fn sense(key: u8, asc: u8, ascq: u8) -> CmdError {
        CmdError::Sense(Sense { key, asc, ascq })
    }

    fn error(e: Error) -> CmdError {
        match e {
            Error::Range => sense(5, 0x21, 0),
            Error::Medium => sense(3, 0x11, 5),
            Error::Mode => sense(5, 0x64, 0),
            Error::Invalid(_) => sense(5, 0x24, 0),
            Error::Io(_) => sense(4, 0x08, 0),
        }
    }

    fn put(buf: &mut [u8], v: &[u8]) {
        let n = v.len().min(buf.len());
        buf[..n].copy_from_slice(&v[..n]);
    }

    fn be32(b: &[u8]) -> u32 {
        u32::from_be_bytes([b[0], b[1], b[2], b[3]])
    }

    impl Sim {
        pub fn open(image: &str) -> Sim {
            Sim { image: PathBuf::from(image), disc: Mutex::new(None) }
        }

        /// The disc while the image is there, opened once per insertion.
        fn disc(&self) -> Result<Arc<Disc>, CmdError> {
            let mut d = self.disc.lock().unwrap_or_else(|e| e.into_inner());
            if !Path::new(&self.image).exists() {
                *d = None;
                return Err(sense(2, 0x3A, 0));
            }
            if d.is_none() {
                *d = Some(Arc::new(Disc::open(&self.image).map_err(|_| sense(3, 0x30, 0))?));
            }
            Ok(d.clone().unwrap())
        }

        pub fn command(&self, cdb: &[u8], buf: &mut [u8]) -> Result<(), CmdError> {
            let d = match cdb[0] {
                0xBB | 0x1B => return Ok(()), /* SET CD SPEED, START STOP UNIT */
                _ => self.disc()?,
            };
            let mut out = Vec::new();
            match cdb[0] {
                0x00 => {}
                0x46 => {
                    /* GET CONFIGURATION: the current profile, a CD or a DVD-ROM */
                    let profile: u16 = if d.sector_count() > 360_000 { 0x10 } else { 0x08 };
                    let mut r = [0u8; 8];
                    r[6..8].copy_from_slice(&profile.to_be_bytes());
                    put(buf, &r);
                }
                0x25 => {
                    let mut r = [0u8; 8];
                    r[..4].copy_from_slice(&d.sector_count().saturating_sub(1).to_be_bytes());
                    r[4..].copy_from_slice(&2048u32.to_be_bytes());
                    put(buf, &r);
                }
                0x43 => {
                    mmc::read_toc(&d, cdb[2] & 0x0F, cdb[1] & 2 != 0, cdb[6], &mut out).map_err(error)?;
                    put(buf, &out);
                }
                0x42 => {
                    mmc::read_subchannel(&d, 0, cdb[1] & 2 != 0, cdb[2] & 0x40 != 0, cdb[3], cdb[6], 0x15, &mut out)
                        .map_err(error)?;
                    put(buf, &out);
                }
                0x28 => {
                    let (lba, n) = (be32(&cdb[2..6]) as i32, u16::from_be_bytes([cdb[7], cdb[8]]) as usize);
                    for i in 0..n {
                        let mut c = [0u8; 2048];
                        d.read_cooked(lba + i as i32, &mut c).map_err(error)?;
                        buf[i * 2048..(i + 1) * 2048].copy_from_slice(&c);
                    }
                }
                0xBE => {
                    let lba = be32(&cdb[2..6]) as i32;
                    let n = u32::from_be_bytes([0, cdb[6], cdb[7], cdb[8]]) as usize;
                    let (ty, b9, b10) = ((cdb[1] >> 2) & 7, cdb[9], cdb[10]);
                    let len = mmc::read_cd_length(ty, b9, b10).map_err(error)?;
                    for i in 0..n {
                        mmc::read_cd_sector(&d, lba + i as i32, ty, b9, b10, &mut buf[i * len..(i + 1) * len])
                            .map_err(error)?;
                    }
                }
                _ => return Err(sense(5, 0x20, 0)),
            }
            Ok(())
        }
    }
}

/// Sectors read ahead, all from one track: `first..first + count`.
struct Window {
    first: i32,
    count: u32,
    stride: usize,
    /// Read from an audio track: kept in the cache's own audio list.
    audio: bool,
    data: Vec<u8>,
}

impl Window {
    fn get(&self, lba: i32) -> Option<&[u8]> {
        if lba >= self.first && lba < self.first + self.count as i32 {
            let at = (lba - self.first) as usize * self.stride;
            Some(&self.data[at..at + self.stride])
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sub {
    /// READ CD's raw P-W (96 bytes, interleaved as on the disc).
    Raw,
    /// Formatted Q only (16 bytes: the 12 of the Q frame, CRC included).
    /// P and R-W are synthesized from the TOC.
    Q,
    /// Neither: all of it synthesized.
    None,
}

/// The sectors read ahead: data and audio windows apart, each most
/// recently used first, and the ranges the worker is fetching.
#[derive(Default)]
struct Cache {
    windows: VecDeque<Window>,
    audio: VecDeque<Window>,
    pending: Vec<(i32, u32)>,
    /// First sectors of fetches that failed, for `try_read_raw` to report once.
    failed: Vec<i32>,
}

impl Cache {
    fn get(&mut self, lba: i32) -> Option<&Window> {
        for list in [&mut self.audio, &mut self.windows] {
            if let Some(at) = list.iter().position(|w| w.get(lba).is_some()) {
                if at > 0 {
                    let w = list.remove(at).unwrap();
                    list.push_front(w);
                }
                return list.front();
            }
        }
        None
    }

    fn contains(&self, lba: i32) -> bool {
        self.audio.iter().chain(&self.windows).any(|w| w.get(lba).is_some())
    }

    fn insert(&mut self, w: Window) {
        let (list, max) = if w.audio { (&mut self.audio, AUDIO_WINDOWS) } else { (&mut self.windows, CACHE_WINDOWS) };
        list.push_front(w);
        list.truncate(max);
    }

    fn pending(&self, lba: i32) -> bool {
        self.pending.iter().any(|&(f, n)| lba >= f && lba < f + n as i32)
    }
}

/// A read for the worker thread: `count` sectors from `first`, all one track's.
struct Fetch {
    first: i32,
    count: u32,
    audio: bool,
}

/// The drive behind a disc: the handle, what it can do, and the sectors read ahead.
pub struct Drive {
    handle: Arc<Dev>,
    /// What READ CD gives of the subchannel on this drive.
    sub: Sub,
    sectors: Arc<Mutex<Cache>>,
    subs: Mutex<Option<Window>>,
    /// The worker that reads ahead for `try_read_raw` (CD audio), started on
    /// its first use; it ends when the drive is dropped and this goes with it.
    worker: Mutex<Option<mpsc::Sender<Fetch>>>,
    /// Hard sectors (`read`): how many more sectors to read one at a time
    /// after a run failed, and how many the next failure will ask for.
    singles: Mutex<(u32, u32)>,
}

impl std::fmt::Debug for Drive {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Drive").field("sub", &self.sub).finish()
    }
}

fn cdb_lba(cdb: &mut [u8], at: usize, lba: i32) {
    cdb[at..at + 4].copy_from_slice(&(lba as u32).to_be_bytes());
}

/// READ CD: `count` sectors from `lba`, each `stride` bytes. `audio` asks
/// for CD-DA (2352 bytes of samples); otherwise any sector type with sync,
/// headers, user data and EDC/ECC (the raw 2352). `sub` = 1 appends raw P-W.
fn read_cd_cdb(lba: i32, count: u32, audio: bool, sub: u8) -> [u8; 12] {
    let mut cdb = [0u8; 12];
    cdb[0] = 0xBE;
    cdb[1] = if audio { 1 << 2 } else { 0 };
    cdb_lba(&mut cdb, 2, lba);
    cdb[6..9].copy_from_slice(&count.to_be_bytes()[1..]);
    cdb[9] = if audio { 0x10 } else { 0xF8 };
    cdb[10] = sub;
    cdb
}

/// `count` sectors from `lba` in one command: READ CD's raw 2352 (or the
/// subchannel alone, `sub`), or READ(10)'s 2048 (`cooked`).
fn read_window(handle: &Dev, sub_mode: Sub, lba: i32, count: u32, audio: bool, sub: bool, cooked: bool) -> std::result::Result<Window, CmdError> {
    let sub_len = match sub_mode { Sub::Raw => 96, _ => 16 };
    let stride = if sub { sub_len } else if cooked { 2048 } else { 2352 };
    /* what one sector moves over the wire, and how many fit in a command */
    let wire = if sub { 2352 + sub_len } else { stride };
    let per_cmd = (handle.max_transfer() / wire).max(1) as u32;
    let mut data = vec![0u8; count as usize * stride];
    let mut done = 0u32;
    while done < count {
        let n = per_cmd.min(count - done);
        let at = lba + done as i32;
        let mut buf = vec![0u8; n as usize * wire];
        if cooked {
            let mut cdb = [0u8; 10];
            cdb[0] = 0x28;
            cdb_lba(&mut cdb, 2, at);
            cdb[7..9].copy_from_slice(&(n as u16).to_be_bytes());
            handle.command(&cdb, &mut buf, READ_TIMEOUT_MS)?;
        } else {
            let code = if !sub { 0 } else if sub_mode == Sub::Raw { 1 } else { 2 };
            handle.command(&read_cd_cdb(at, n, audio, code), &mut buf, READ_TIMEOUT_MS)?;
        }
        for i in 0..n as usize {
            /* the subchannel bytes after each sector, or the sector itself */
            let from = if sub { i * wire + 2352 } else { i * wire };
            let to = (done as usize + i) * stride;
            data[to..to + stride].copy_from_slice(&buf[from..from + stride]);
        }
        done += n;
    }
    Ok(Window { first: lba, count, stride, audio, data })
}

/// `read_window`, and a run that fails retried as its first sector alone, so
/// a bad sector fails alone, at its LBA.
fn read_run(handle: &Dev, sub_mode: Sub, lba: i32, count: u32, audio: bool, sub: bool, cooked: bool) -> Result<Window> {
    match read_window(handle, sub_mode, lba, count, audio, sub, cooked) {
        Ok(w) => Ok(w),
        Err(_) if count > 1 => read_window(handle, sub_mode, lba, 1, audio, sub, cooked).map_err(|e| e.error(&format!("sector {lba}"))),
        Err(e) => Err(e.error(&format!("sector {lba}"))),
    }
}

/// How many sectors to read from `lba` of track `t` in one command.
fn run_length(t: &Track, lba: i32) -> u32 {
    let ahead = if t.mode == TrackMode::Audio { AUDIO_AHEAD } else { READ_AHEAD };
    ahead.min((t.end_lba - lba) as u32).max(1)
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Drive {
    fn new(handle: Dev) -> Drive {
        Drive {
            handle: Arc::new(handle),
            sub: Sub::None,
            sectors: Arc::default(),
            subs: Mutex::new(None),
            worker: Mutex::new(None),
            singles: Mutex::new((0, 0)),
        }
    }

    fn read_window(&self, lba: i32, count: u32, audio: bool, sub: bool, cooked: bool) -> std::result::Result<Window, CmdError> {
        read_window(&self.handle, self.sub, lba, count, audio, sub, cooked)
    }

    /// One sector of track `t` into `out` (`stride` bytes), through the cache.
    /// The drive is asked without the cache's lock held, so the worker's
    /// reads and this one only wait for each other at the drive.
    fn read(&self, t: &Track, lba: i32, out: &mut [u8], sub: bool, cooked: bool) -> Result<()> {
        let audio = t.mode == TrackMode::Audio;
        if sub {
            let mut win = lock(&self.subs);
            if let Some(s) = win.as_ref().and_then(|w| w.get(lba)) {
                out.copy_from_slice(s);
                return Ok(());
            }
            let w = read_run(&self.handle, self.sub, lba, READ_AHEAD.min((t.end_lba - lba) as u32).max(1), audio, true, false)?;
            out.copy_from_slice(w.get(lba).unwrap());
            *win = Some(w);
            return Ok(());
        }
        if let Some(w) = lock(&self.sectors).get(lba).filter(|w| w.stride == out.len()) {
            out.copy_from_slice(w.get(lba).unwrap());
            return Ok(());
        }
        let w = self.read_adaptive(t, lba, audio, cooked)?;
        out.copy_from_slice(w.get(lba).unwrap());
        lock(&self.sectors).insert(w);
        Ok(())
    }

    /// A run from `lba`, its length adapting to the disc. A copy protection's
    /// weak sectors (SafeDisc 2) read, but a run over them fails whole after
    /// the drive has retried for seconds (7 s on the first drive), while
    /// each alone reads in a fraction of one: 8 s a sector through runs, as
    /// at first, made the band of an Age of Mythology disc an hour's rip.
    /// So after a failed run the next 64 sectors are read one at a time, a
    /// stretch that doubles (to 4096) each time a run fails again and is
    /// forgotten when a run reads. A single sector that fails is the drive's
    /// answer for it, as before.
    fn read_adaptive(&self, t: &Track, lba: i32, audio: bool, cooked: bool) -> Result<Window> {
        let single = {
            let mut s = lock(&self.singles);
            if s.0 > 0 {
                s.0 -= 1;
                true
            } else {
                false
            }
        };
        let count = if single { 1 } else { run_length(t, lba) };
        match read_window(&self.handle, self.sub, lba, count, audio, false, cooked) {
            Ok(w) => {
                if count > 1 {
                    lock(&self.singles).1 = 0;
                }
                Ok(w)
            }
            Err(_) if count > 1 => {
                {
                    let mut s = lock(&self.singles);
                    s.1 = (s.1 * 2).clamp(64, 4096);
                    s.0 = s.1;
                }
                read_window(&self.handle, self.sub, lba, 1, audio, false, cooked).map_err(|e| e.error(&format!("sector {lba}")))
            }
            Err(e) => Err(e.error(&format!("sector {lba}"))),
        }
    }

    /// Queue a read of the run from `first` for the worker, unless it is
    /// being fetched already. Starts the worker on first use.
    fn fetch(&self, cache: &mut Cache, t: &Track, first: i32) {
        if cache.pending(first) {
            return;
        }
        let f = Fetch { first, count: run_length(t, first), audio: t.mode == TrackMode::Audio };
        let mut worker = lock(&self.worker);
        let tx = worker.get_or_insert_with(|| {
            let (tx, rx) = mpsc::channel::<Fetch>();
            let (handle, sub, cache) = (self.handle.clone(), self.sub, self.sectors.clone());
            std::thread::Builder::new()
                .name("libdisc-drive".into())
                .spawn(move || {
                    for f in rx {
                        let r = read_run(&handle, sub, f.first, f.count, f.audio, false, false);
                        let mut c = lock(&cache);
                        c.pending.retain(|&(p, _)| p != f.first);
                        match r {
                            Ok(w) => c.insert(w),
                            Err(_) => c.failed.push(f.first),
                        }
                    }
                })
                .expect("start the drive's read-ahead thread");
            tx
        });
        if tx.send(Fetch { ..f }).is_ok() {
            cache.pending.push((f.first, f.count));
        }
    }

    /// The raw sector at `lba` of track `t` if it is read already: `Ok(true)`
    /// with it in `out`, `Ok(false)` when the drive is still fetching it (a
    /// fetch is queued). Never waits for the drive, so CD audio, which
    /// QEMU plays from its main loop, never stalls the machine: past the
    /// middle of a window the next one is fetched, so music stays a window
    /// ahead. A fetch that failed is reported once, as an I/O error (CD
    /// audio plays it as silence and goes on).
    pub(crate) fn try_read_raw(&self, t: &Track, lba: i32, out: &mut [u8; 2352]) -> Result<bool> {
        let mut c = lock(&self.sectors);
        if let Some(w) = c.get(lba).filter(|w| w.stride == 2352) {
            out.copy_from_slice(w.get(lba).unwrap());
            let (first, count) = (w.first, w.count);
            let next = first + count as i32;
            if lba - first >= count as i32 / 2 && next < t.end_lba && !c.contains(next) {
                self.fetch(&mut c, t, next);
            }
            return Ok(true);
        }
        if let Some(at) = c.failed.iter().position(|&f| f == lba) {
            c.failed.swap_remove(at);
            return Err(Error::Io(format!("sector {lba}: the drive could not read it")));
        }
        self.fetch(&mut c, t, lba);
        Ok(false)
    }

    pub(crate) fn read_raw(&self, t: &Track, lba: i32, out: &mut [u8; 2352]) -> Result<()> {
        self.read(t, lba, out, false, false)
    }

    pub(crate) fn read_cooked(&self, t: &Track, lba: i32, out: &mut [u8; 2048]) -> Result<()> {
        self.read(t, lba, out, false, true)
    }

    /// The subchannel of `lba` into `out` (deinterleaved P..W, as `Disc::read_sub`
    /// gives it) from a drive that returns raw P-W; `None` from any other, whose
    /// subchannel is synthesized from the TOC. A drive's formatted Q is not
    /// served: this project's first drive returns the next frame's Q, and some
    /// frames with bits flipped under a CRC that does not match them, where
    /// Q synthesized from the TOC is what a good drive reads. It does find
    /// pregaps (`find_pregap`), by the address in each frame.
    pub(crate) fn read_sub(&self, t: &Track, lba: i32, out: &mut [u8; 96]) -> Option<Result<()>> {
        if self.sub != Sub::Raw {
            return None;
        }
        let mut inter = [0u8; 96];
        Some(self.read(t, lba, &mut inter, true, false).map(|()| crate::subq::deinterleave(&inter, out)))
    }

    /// Sector `lba` of track `t` read again, past the cache and, as far as a
    /// drive allows, past its own buffer: a sector far away is read first.
    /// For a rip's second pass over the sectors whose parity came back wrong
    /// in a run (the first drive returns the odd one so, and the same bytes
    /// again from its buffer when asked at once).
    pub(crate) fn reread_raw(&self, t: &Track, lba: i32, out: &mut [u8; 2352]) -> Result<()> {
        let away = if lba > t.first_lba() + 4000 { lba - 4000 } else { (lba + 4000).min(t.end_lba - 1) };
        let _ = self.read_window(away, 1, t.mode == TrackMode::Audio, false, false);
        let w = self.read_window(lba, 1, t.mode == TrackMode::Audio, false, false).map_err(|e| e.error(&format!("sector {lba}")))?;
        out.copy_from_slice(w.get(lba).unwrap());
        Ok(())
    }

    /// Whether the subchannel comes off the disc (raw P-W): what a rip
    /// keeps for a protection that reads it. Otherwise it is synthesized
    /// from the TOC, and such a protection does not see its marks.
    pub fn raw_subchannel(&self) -> bool {
        self.sub == Sub::Raw
    }

    /// Open the tray (QEMU's eject, the guest's START STOP UNIT).
    pub fn eject(&self) -> Result<()> {
        self.handle.eject().map_err(Error::Io)
    }
}

/// What follows `hostcd:` in a medium's name: an optional read speed
/// (`8x:`, `max:`), then the device. `(None, name)` when there is no speed,
/// which reads at the drive's fastest.
pub fn split_speed(name: &str) -> (Option<u16>, &str) {
    if let Some((speed, dev)) = name.split_once(':') {
        if speed == "max" {
            return (None, dev);
        }
        if let Some(x) = speed.strip_suffix(['x', 'X']).and_then(|n| n.parse::<u16>().ok()).filter(|&x| x > 0) {
            return (Some(x), dev);
        }
    }
    (None, name)
}

/// SET CD SPEED: `x` times 1x (176 kB/s), or the drive's fastest. A
/// drive takes the nearest speed it has; one that refuses, or a host that
/// will not pass the command (a read-only handle), keeps its own.
fn set_speed(h: &Dev, x: Option<u16>) {
    let kbps = x.map_or(0xFFFF, |x| x.saturating_mul(176));
    let mut cdb = [0u8; 12];
    cdb[0] = 0xBB;
    cdb[2..4].copy_from_slice(&kbps.to_be_bytes());
    cdb[4..6].copy_from_slice(&[0xFF, 0xFF]);
    let _ = h.command(&cdb, &mut [], 10_000);
}

/// An optical drive the host has, for a picker: the launcher's Real CD/DVD
/// drive setting and the ripper's drive list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostDrive {
    /// The device: `/dev/sr0`, `\\.\D:`. What `hostcd:` takes.
    pub path: String,
    /// The drive's model as it reports it (`DVDRAM GT50N`, `D: <model>`),
    /// or the device's name.
    pub name: String,
}

/// The host's optical drives, in device order.
#[cfg(target_os = "linux")]
pub fn list() -> Vec<HostDrive> {
    let Ok(dir) = std::fs::read_dir("/sys/class/block") else { return Vec::new() };
    let mut drives: Vec<HostDrive> = dir
        .flatten()
        .filter_map(|e| {
            let dev = e.file_name().to_string_lossy().into_owned();
            /* the SCSI CD-ROM driver's devices: every optical drive, USB or SATA */
            dev.strip_prefix("sr")?.parse::<u32>().ok()?;
            let attr = |name: &str| {
                std::fs::read_to_string(e.path().join("device").join(name)).map(|s| s.trim().to_string()).unwrap_or_default()
            };
            let model = attr("model");
            Some(HostDrive { path: format!("/dev/{dev}"), name: if model.is_empty() { dev } else { model } })
        })
        .collect();
    drives.sort_by_key(|d| d.path.trim_start_matches("/dev/sr").parse::<u32>().unwrap_or(u32::MAX));
    drives
}

/// The drive letters Windows says are CD-ROM drives, as `\\.\D:`, named
/// `D: <vendor product>` (`IOCTL_STORAGE_QUERY_PROPERTY` on a handle opened
/// for queries only, which any user may; ported from PR #4).
#[cfg(windows)]
pub fn list() -> Vec<HostDrive> {
    use std::ffi::c_void;
    type H = *mut c_void;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLogicalDriveStringsW(len: u32, buf: *mut u16) -> u32;
        fn GetDriveTypeW(root: *const u16) -> u32;
        fn CreateFileW(name: *const u16, access: u32, share: u32, sa: *const c_void, disposition: u32, flags: u32, template: H) -> H;
        fn DeviceIoControl(h: H, code: u32, inb: *const c_void, inlen: u32, outb: *mut c_void, outlen: u32, got: *mut u32, ov: *mut c_void) -> i32;
        fn CloseHandle(h: H) -> i32;
    }
    const DRIVE_CDROM: u32 = 5;
    const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x002D_1400;
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();

    /* "vendor product" from STORAGE_DEVICE_DESCRIPTOR: its strings are
       offsets into the same buffer (vendor at 12, product at 16) */
    let model = |path: &str| -> String {
        let w = wide(path);
        // SAFETY: a NUL-terminated name; access 0 is a query-only handle.
        let h = unsafe { CreateFileW(w.as_ptr(), 0, 3, std::ptr::null(), 3, 0, std::ptr::null_mut()) };
        if h.is_null() || h == -1isize as H {
            return String::new();
        }
        let query = [0u8; 12]; // StorageDeviceProperty, PropertyStandardQuery
        let mut buf = vec![0u8; 1024];
        let mut got = 0u32;
        // SAFETY: buffers of the lengths given; our own handle, closed after.
        let ok = unsafe {
            let ok = DeviceIoControl(h, IOCTL_STORAGE_QUERY_PROPERTY, query.as_ptr() as *const c_void, 12, buf.as_mut_ptr() as *mut c_void, 1024, &mut got, std::ptr::null_mut());
            CloseHandle(h);
            ok
        };
        let got = got as usize;
        if ok == 0 || got < 20 {
            return String::new();
        }
        let at = |field: usize| -> String {
            let off = u32::from_le_bytes(buf[field..field + 4].try_into().unwrap()) as usize;
            if off == 0 || off >= got {
                return String::new();
            }
            let end = buf[off..got].iter().position(|&b| b == 0).map_or(got, |n| off + n);
            String::from_utf8_lossy(&buf[off..end]).trim().to_string()
        };
        [at(12), at(16)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ")
    };

    let mut buf = vec![0u16; 512];
    // SAFETY: a buffer of the length given.
    let n = unsafe { GetLogicalDriveStringsW(buf.len() as u32, buf.as_mut_ptr()) } as usize;
    buf[..n.min(buf.len())]
        .split(|&c| c == 0)
        .filter(|r| !r.is_empty())
        .map(String::from_utf16_lossy) // "D:\"
        // SAFETY: a NUL-terminated root path.
        .filter(|root| unsafe { GetDriveTypeW(wide(root).as_ptr()) } == DRIVE_CDROM)
        .map(|root| {
            let letter = root.trim_end_matches('\\').to_string();
            let path = format!(r"\\.\{letter}");
            let m = model(&path);
            HostDrive { name: if m.is_empty() { letter.clone() } else { format!("{letter} {m}") }, path }
        })
        .collect()
}

/// The host's optical drives (`iokit::drives`), each named by its model,
/// which is what `hostcd:` takes: the disc's node changes from disc to disc.
#[cfg(target_os = "macos")]
pub fn list() -> Vec<HostDrive> {
    iokit::drives().into_iter().map(|d| HostDrive { path: d.name.clone(), name: d.name }).collect()
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
pub fn list() -> Vec<HostDrive> {
    Vec::new()
}

/// Is there a readable disc in the drive at `path` (TEST UNIT READY)?
/// `Err` when the drive cannot be opened or asked at all. The QEMU
/// driver's watch calls it once a second.
pub fn ready(path: &str) -> Result<bool> {
    let (_, path) = split_speed(path);
    let h = Dev::open(path).map_err(Error::Io)?;
    match h.command(&[0u8; 6], &mut [], 10_000) {
        Ok(()) => Ok(true),
        Err(CmdError::Sense(_)) => Ok(false),
        Err(CmdError::Host(m)) => Err(Error::Io(format!("{path}: {m}"))),
    }
}

/// Open the tray of the drive at `path`.
pub fn eject(path: &str) -> Result<()> {
    let (_, path) = split_speed(path);
    Dev::open(path).map_err(Error::Io)?.eject().map_err(Error::Io)
}

/// The drive's current profile (GET CONFIGURATION): 0x08-0x0A a CD, 0x10 and up a DVD or above.
fn current_profile(h: &Dev) -> Option<u16> {
    let mut buf = [0u8; 8];
    let mut cdb = [0u8; 10];
    cdb[0] = 0x46;
    cdb[1] = 0x01;
    cdb[8] = 8;
    h.command(&cdb, &mut buf, 10_000).ok()?;
    Some(u16::from_be_bytes([buf[6], buf[7]]))
}

fn read_capacity(h: &Dev) -> Result<u32> {
    let mut buf = [0u8; 8];
    let mut cdb = [0u8; 10];
    cdb[0] = 0x25;
    h.command(&cdb, &mut buf, 10_000).map_err(|e| e.error("READ CAPACITY"))?;
    Ok(u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]).wrapping_add(1))
}

/// READ TOC format 2: the raw Q entries of every session, binary MSF.
fn full_toc(h: &Dev) -> std::result::Result<Vec<TocEntry>, CmdError> {
    let mut buf = vec![0u8; 4 + 11 * 300];
    let mut cdb = [0u8; 10];
    cdb[0] = 0x43;
    cdb[1] = 0x02; /* MSF */
    cdb[2] = 0x02; /* format: full TOC */
    cdb[6] = 1; /* from session 1 */
    cdb[7..9].copy_from_slice(&(buf.len() as u16).to_be_bytes());
    h.command(&cdb, &mut buf, 30_000)?;
    let len = (u16::from_be_bytes([buf[0], buf[1]]) as usize + 2).min(buf.len());
    Ok(buf[4..len]
        .chunks_exact(11)
        .map(|d| TocEntry {
            session: d[0],
            adr: d[1] >> 4,
            control: d[1] & 0xf,
            point: d[3],
            min: d[4],
            sec: d[5],
            frame: d[6],
            zero: d[7],
            pmin: d[8],
            psec: d[9],
            pframe: d[10],
        })
        .collect())
}

fn entry_lba(e: &TocEntry) -> i32 {
    msf::Msf { m: e.pmin, s: e.psec, f: e.pframe }.to_lba()
}

/// Open the disc in the drive at `path` (`hostcd:` already stripped; an
/// optional speed before the device, `split_speed`). The speed is set on
/// every open, so a disc swapped in keeps it and choosing the fastest
/// again undoes a slower one.
pub fn open(path: &str) -> Result<Disc> {
    let (speed, path) = split_speed(path);
    let handle = Dev::open(path).map_err(Error::Invalid)?;
    match handle.command(&[0u8; 6], &mut [], 30_000) {
        Ok(()) => {}
        Err(CmdError::Sense(s)) if s.key == 0x6 => {
            /* the change that made it ready: ask once more */
            handle.command(&[0u8; 6], &mut [], 30_000).map_err(|_| Error::Invalid(format!("{path}: no disc in the drive")))?;
        }
        Err(CmdError::Sense(_)) => return Err(Error::Invalid(format!("{path}: no disc in the drive"))),
        Err(CmdError::Host(m)) => return Err(Error::Invalid(format!("{path}: {m}"))),
    }
    set_speed(&handle, speed);
    let mut disc = Disc::new();
    if current_profile(&handle).is_some_and(|p| p >= 0x10) {
        /* A DVD or above: one data track of 2048-byte sectors. READ CD is a CD's command. */
        let count = read_capacity(&handle)?;
        if count == 0 || count as u64 > crate::isodir::MAX_SECTORS {
            return Err(Error::Invalid(format!("{path}: {count} sectors is not a disc libdisc models")));
        }
        let end = count as i32;
        disc.sessions.push(Session {
            number: 1,
            tracks: vec![Track {
                number: 1,
                mode: TrackMode::Mode1,
                control: 0x4,
                isrc: None,
                indices: vec![(1, 0)],
                start_lba: 0,
                end_lba: end,
                extents: vec![Extent { lba: 0, count, source: Source::Drive { raw: false }, sub: None }],
            }],
            leadout_lba: end,
        });
        disc.drive = Some(Drive::new(handle));
        return Ok(disc);
    }

    let entries = full_toc(&handle).map_err(|e| e.error(&format!("{path}: READ TOC")))?;
    let mut drive = Drive::new(handle);
    probe_raw_sub(&mut drive, &entries);
    let mut sessions: Vec<Session> = Vec::new();
    let mut session_numbers: Vec<u8> = entries.iter().map(|e| e.session).collect();
    session_numbers.sort_unstable();
    session_numbers.dedup();
    for &sn in &session_numbers {
        let in_session = |e: &&TocEntry| e.session == sn && e.adr == 1;
        let leadout = entries
            .iter()
            .filter(in_session)
            .find(|e| e.point == 0xA2)
            .map(entry_lba)
            .ok_or_else(|| Error::Invalid(format!("{path}: session {sn} has no lead-out in the TOC")))?;
        let mut points: Vec<&TocEntry> = entries.iter().filter(in_session).filter(|e| (1..=99).contains(&e.point)).collect();
        points.sort_by_key(|e| e.point);
        let mut tracks: Vec<Track> = Vec::new();
        for (i, e) in points.iter().enumerate() {
            let start = entry_lba(e);
            let end = points.get(i + 1).map(|n| entry_lba(n)).unwrap_or(leadout);
            let first = if sessions.is_empty() && i == 0 { 0 } else { start };
            if end <= start || first < sessions.last().map(|s| s.leadout_lba).unwrap_or(0) {
                return Err(Error::Invalid(format!("{path}: track {} spans {start} to {end}", e.point)));
            }
            let mut indices = vec![(1, start)];
            if first < start {
                indices.insert(0, (0, first));
            }
            let mut t = Track {
                number: e.point,
                mode: TrackMode::Audio,
                control: e.control,
                isrc: None,
                indices,
                start_lba: start,
                end_lba: end,
                extents: vec![Extent { lba: first, count: (end - first) as u32, source: Source::Drive { raw: true }, sub: None }],
            };
            if e.control & 0x4 != 0 {
                /* a data track's mode is in its sectors' headers, not the TOC */
                t.mode = TrackMode::Mode1;
                let mut raw = [0u8; 2352];
                match drive.read_raw(&t, start, &mut raw) {
                    Ok(()) if raw[15] == 2 => t.mode = TrackMode::Mode2,
                    Ok(()) => {}
                    Err(_) => {
                        /* A drive that refuses a raw read of a data sector it
                           reads cooked: the track is read cooked (READ(10)),
                           its raw bytes synthesized as for an .iso (PR #4's
                           probe). Mode 1, which every PC disc is. */
                        let mut cooked = [0u8; 2048];
                        if drive.read_cooked(&t, start, &mut cooked).is_ok() {
                            t.extents[0].source = Source::Drive { raw: false };
                        }
                    }
                }
            }
            tracks.push(t);
        }
        if tracks.is_empty() {
            return Err(Error::Invalid(format!("{path}: session {sn} has no tracks")));
        }
        /* The TOC has index 1 only. A pregap (index 0) is in the Q subchannel
           before the track: move it from the track before into this one. Only
           where data meets audio, where the Red Book requires one: every
           search seeks the drive (a second each on a portable one), and
           between audio tracks a gap only changes which track its sound is
           counted in. */
        for i in 1..tracks.len() {
            if (tracks[i - 1].control ^ tracks[i].control) & 0x4 == 0 {
                continue;
            }
            let found = find_pregap(&drive, &tracks[i - 1], tracks[i].number, tracks[i].start_lba);
            if let Some(p) = found {
                let (a, b) = tracks.split_at_mut(i);
                let (prev, t) = (&mut a[i - 1], &mut b[0]);
                prev.end_lba = p;
                prev.extents[0].count = (p - prev.extents[0].lba) as u32;
                t.indices.insert(0, (0, p));
                t.extents[0] = Extent { lba: p, count: (t.end_lba - p) as u32, ..t.extents[0] };
            }
        }
        sessions.push(Session { number: sn, tracks, leadout_lba: leadout });
    }
    if sessions.is_empty() {
        return Err(Error::Invalid(format!("{path}: the TOC lists no session")));
    }
    *drive.subs.get_mut().unwrap() = None;
    *lock(&drive.sectors) = Cache::default();
    disc.mcn = read_mcn(&drive.handle);
    disc.sessions = sessions;
    disc.raw_toc = Some(entries);
    disc.drive = Some(drive);
    Ok(disc)
}

/// The disc's catalogue number (MCN, READ SUB-CHANNEL format 2), when it
/// has one: instant on the first drive (PR #4 reads it, and each track's
/// ISRC too). ISRCs are not read: format 3 took that drive 0.65 s a track,
/// eight seconds added to every swap of a 12-track disc, for codes a game
/// CD seldom carries.
fn read_mcn(h: &Dev) -> Option<[u8; 13]> {
    let mut buf = [0u8; 24];
    h.command(&[0x42, 0, 0x40, 2, 0, 0, 0, 0, 24, 0], &mut buf, 10_000).ok()?;
    let mcn: [u8; 13] = buf[9..22].try_into().ok()?;
    (buf[8] & 0x80 != 0 && mcn.iter().all(u8::is_ascii_digit) && mcn != [b'0'; 13]).then_some(mcn)
}

/// Raw P-W if this drive returns it for track 1 with a good Q CRC, else formatted Q, else none.
fn probe_raw_sub(drive: &mut Drive, entries: &[TocEntry]) {
    let Some(e) = entries.iter().find(|e| e.adr == 1 && e.point == 1) else { return };
    let start = entry_lba(e);
    let t = Track {
        number: 1,
        mode: if e.control & 0x4 != 0 { TrackMode::Mode1 } else { TrackMode::Audio },
        control: e.control,
        isrc: None,
        indices: vec![(1, start)],
        start_lba: start,
        end_lba: start + 1,
        extents: Vec::new(),
    };
    for sub in [Sub::Raw, Sub::Q] {
        drive.sub = sub;
        let ok = q_at(drive, &t, start).is_some();
        *drive.subs.get_mut().unwrap() = None;
        if ok {
            return;
        }
    }
    drive.sub = Sub::None;
}

/// (track, index, absolute LBA) from the Q subchannel read at `lba` as part of
/// `t`; `None` for a frame whose CRC fails or that carries no position (ADR 1).
/// The address is the frame's own: a drive's Q is not always the frame of the
/// sector asked for (this project's first drive returns the next one's).
fn q_at(drive: &Drive, t: &Track, lba: i32) -> Option<(u8, u8, i32)> {
    /* One sector, past the read-ahead: a run that crosses from data into an
       audio pregap fails whole, after the drive has retried it for seconds. */
    let w = drive.read_window(lba, 1, t.mode == TrackMode::Audio, true, false).ok()?;
    let mut de = [0u8; 96];
    match drive.sub {
        Sub::None => return None,
        Sub::Raw => crate::subq::deinterleave(w.data[..96].try_into().unwrap(), &mut de),
        Sub::Q => de[12..24].copy_from_slice(&w.data[..12]),
    }
    let q = &de[12..24];
    if !crate::subq::q_crc_ok(q) || q[0] & 0xf != 1 {
        return None;
    }
    let b = crate::sector::from_bcd;
    let abs = msf::Msf { m: b(q[7]), s: b(q[8]), f: b(q[9]) }.to_lba();
    Some((b(q[1]), b(q[2]), abs))
}

/// The first sector of track `n`'s index 0, searched in the 300 sectors
/// (4 s) before its index 1, or `None` when it has no pregap there or the
/// drive gives no subchannel.
fn find_pregap(drive: &Drive, prev: &Track, n: u8, start: i32) -> Option<i32> {
    let in_gap = |q: Option<(u8, u8, i32)>| q.is_some_and(|(t, i, _)| t == n && i == 0);
    /* The first Q read after a spin-up can fail its CRC: a cold open of the
       first drive missed the pregap that the next open found. A few frames
       back, a few tries. */
    let at_end = [2, 3, 4, 5, 6, 8, 10]
        .into_iter()
        .flat_map(|back| [back, back])
        .find_map(|back| q_at(drive, prev, start - back));
    if drive.sub == Sub::None || !in_gap(at_end) {
        return None;
    }
    /* reads from `lo` are before the pregap, the one at `hi` in it: find the edge */
    let (mut lo, mut hi, mut first) = ((start - 300).max(prev.start_lba), start - 2, at_end?.2);
    let q = q_at(drive, prev, lo);
    if in_gap(q) {
        return Some(q?.2);
    }
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        let q = q_at(drive, prev, mid);
        if in_gap(q) {
            hi = mid;
            first = q?.2;
        } else {
            lo = mid;
        }
    }
    /* a frame read at `lo` that is already in the gap moves the edge back */
    match q_at(drive, prev, lo) {
        Some((t, 0, abs)) if t == n => first = first.min(abs),
        _ => {}
    }
    (first > prev.start_lba && first < start).then_some(first)
}
