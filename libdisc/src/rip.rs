//! A disc in a host's drive, dumped to an image 2ksbox replays as the
//! drive would (track M5h, doc 17 §9): what `2ksbox-rip` does, the tool
//! for a host where 2ksbox itself may not reach the drive (a store build).
//!
//! A CD becomes a **CloneCD image**, the format `ccd.rs` reads with every
//! protection-relevant part kept: `<name>.img` holds every sector raw (2352
//! bytes, LBA 0 to the last lead-out, what lies between sessions zeroed),
//! `<name>.sub` its subchannel (96 bytes, deinterleaved P..W), and
//! `<name>.ccd` the drive's own full TOC with each track's mode and
//! indices (the pregaps the opener found). A sector the drive cannot read,
//! after `retries` more tries, is written as zeros: no sync pattern, so
//! libdisc fails it on replay (doc 17 §2.5), as the drive failed it, which
//! is what a protection that checks its bad sectors wants. A DVD becomes a
//! plain `.iso` (no raw sectors to keep), its unreadable sectors zeroed.
//!
//! The subchannel comes off the disc when the drive gives raw P-W
//! (`Drive::raw_subchannel`); otherwise it is synthesized from the TOC and
//! a protection that reads Q (early SecuROM) does not see its marks. The
//! report says which, and which sectors failed.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use crate::msf::Msf;
use crate::{Disc, Error, Result};

/// How far a rip has got, for a progress bar.
#[derive(Debug, Clone, Copy, Default)]
pub struct Progress {
    pub done: u32,
    pub total: u32,
    /// Sectors that failed every try so far.
    pub unreadable: u32,
}

/// What a finished rip wrote.
#[derive(Debug, Clone)]
pub struct Report {
    /// The image to put on 2ksbox's shelf: the `.ccd`, or a DVD's `.iso`.
    pub image: PathBuf,
    /// Every file written, the image first.
    pub files: Vec<PathBuf>,
    pub sectors: u32,
    /// The sectors the drive could not read, written to fail again.
    pub unreadable: Vec<i32>,
    /// The subchannel came off the disc (else synthesized from the TOC).
    pub subchannel_from_disc: bool,
    /// Data sectors came off raw (else read cooked, their raw bytes
    /// synthesized: a protection that reads its band raw does not see it).
    pub data_raw: bool,
    /// Data sectors that read but failed their EDC/ECC check in a run, and
    /// verified when read again on their own (patched into the image).
    pub reread_fixed: u32,
    /// Those that failed the check again: kept as the drive gave them.
    pub reread_kept: Vec<i32>,
}

/// Progress is reported every this many sectors (and at the end).
const REPORT_EVERY: u32 = 75;

/// A sector that fails within this many of another failure is in a band
/// (a copy protection's, SafeDisc 2 interleaving them with readable weak
/// sectors) and is not tried again: its failure is deliberate and repeats,
/// and on the first drive each costs 7 s, a figure no retry setting or C2
/// request changed. An isolated failure (dust, a scratch) gets its retries.
const BAND: i32 = 64;

/// Rip `disc` (a host drive's, though any disc works) next to `stem`:
/// `<stem>.ccd/.img/.sub`, or `<stem>.iso` for a DVD. `progress` is called
/// as it goes; returning `false` cancels, which removes what was written
/// and answers `Ok(None)`. A sector the drive cannot read is tried
/// `retries` more times.
pub fn rip(disc: &Disc, stem: &Path, retries: u32, progress: &mut dyn FnMut(&Progress) -> bool) -> Result<Option<Report>> {
    let with = |ext: &str| {
        let mut p = stem.as_os_str().to_owned();
        p.push(".");
        p.push(ext);
        PathBuf::from(p)
    };
    let dvd = disc.raw_toc.is_none();
    let files: Vec<PathBuf> = if dvd { vec![with("iso")] } else { vec![with("ccd"), with("img"), with("sub")] };
    let result = dump(disc, &files, retries, progress);
    if !matches!(result, Ok(Some(_))) {
        for f in &files {
            let _ = std::fs::remove_file(f);
        }
    }
    result
}

fn create(path: &Path) -> Result<BufWriter<File>> {
    File::create(path)
        .map(|f| BufWriter::with_capacity(1 << 20, f))
        .map_err(|e| Error::Io(format!("{}: {e}", path.display())))
}

fn put(w: &mut BufWriter<File>, path: &Path, bytes: &[u8]) -> Result<()> {
    w.write_all(bytes).map_err(|e| Error::Io(format!("{}: {e}", path.display())))
}

/// A sector, tried `1 + retries` times. `Ok(false)`: unreadable each time.
fn read_tried<T>(retries: u32, mut read: impl FnMut() -> Result<T>) -> Result<Option<T>> {
    for _ in 0..=retries {
        match read() {
            Ok(v) => return Ok(Some(v)),
            Err(Error::Medium) | Err(Error::Mode) => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(None)
}

fn dump(disc: &Disc, files: &[PathBuf], retries: u32, progress: &mut dyn FnMut(&Progress) -> bool) -> Result<Option<Report>> {
    let total = disc.sector_count();
    let mut p = Progress { done: 0, total, unreadable: 0 };
    let mut unreadable = Vec::new();
    let drive = disc.host_drive();
    let data_raw = disc
        .tracks()
        .filter(|(_, t)| t.mode.is_data())
        .all(|(_, t)| t.extents.iter().all(|e| e.source != crate::Source::Drive { raw: false }));

    if disc.raw_toc.is_none() {
        /* a DVD: the cooked sectors, as an .iso */
        let mut iso = create(&files[0])?;
        for lba in 0..total as i32 {
            let mut data = [0u8; 2048];
            if read_tried(retries, || disc.read_cooked(lba, &mut data))?.is_none() {
                data.fill(0);
                unreadable.push(lba);
                p.unreadable += 1;
            }
            put(&mut iso, &files[0], &data)?;
            p.done += 1;
            if p.done % REPORT_EVERY == 0 && !progress(&p) {
                return Ok(None);
            }
        }
        iso.flush().map_err(|e| Error::Io(e.to_string()))?;
        progress(&p);
        return Ok(Some(Report {
            image: files[0].clone(),
            files: files.to_vec(),
            sectors: total,
            unreadable,
            subchannel_from_disc: false,
            data_raw: false,
            reread_fixed: 0,
            reread_kept: Vec::new(),
        }));
    }

    let (img_path, sub_path) = (&files[1], &files[2]);
    let mut img = create(img_path)?;
    let mut sub = create(sub_path)?;
    let mut suspect = Vec::new();
    let mut last_fail = i32::MIN / 2;
    for lba in 0..total as i32 {
        let mut raw = [0u8; 2352];
        let tries = if lba - last_fail <= BAND { 0 } else { retries };
        if read_tried(tries, || disc.read_raw(lba, &mut raw))?.is_none() {
            last_fail = lba;
            /* no sync pattern: libdisc fails it on replay, as the drive did */
            raw.fill(0);
            unreadable.push(lba);
            p.unreadable += 1;
        } else if crate::sector::detect_kind(&raw).is_some_and(|k| !crate::sector::verify(&raw, k).is_ok()) {
            suspect.push(lba);
        }
        put(&mut img, img_path, &raw)?;
        let mut q = [0u8; 96];
        if read_tried(retries, || disc.read_sub(lba, &mut q))?.is_none() {
            crate::subq::synthesize(disc, lba, &mut q);
        }
        put(&mut sub, sub_path, &q)?;
        p.done += 1;
        if p.done % REPORT_EVERY == 0 && !progress(&p) {
            return Ok(None);
        }
    }
    img.flush().map_err(|e| Error::Io(e.to_string()))?;
    sub.flush().map_err(|e| Error::Io(e.to_string()))?;
    drop(img);
    let (reread_fixed, reread_kept) = reread(disc, img_path, &suspect, retries)?;
    std::fs::write(&files[0], ccd_text(disc)).map_err(|e| Error::Io(format!("{}: {e}", files[0].display())))?;
    progress(&p);
    Ok(Some(Report {
        image: files[0].clone(),
        files: files.to_vec(),
        sectors: total,
        unreadable,
        subchannel_from_disc: drive.is_some_and(|d| d.raw_subchannel()),
        data_raw,
        reread_fixed,
        reread_kept,
    }))
}

/// The second pass: each data sector that read in a run but failed its
/// EDC/ECC check, read again on its own (`Disc::reread_raw`) up to
/// `1 + retries` times (twice at least), and written over its place in the
/// image when a read verifies. One that never does is kept as the drive
/// gave it: a protection's deliberately damaged sector stays damaged.
fn reread(disc: &Disc, img_path: &Path, suspect: &[i32], retries: u32) -> Result<(u32, Vec<i32>)> {
    use std::io::{Seek, SeekFrom};
    if suspect.is_empty() {
        return Ok((0, Vec::new()));
    }
    let io = |e: std::io::Error| Error::Io(format!("{}: {e}", img_path.display()));
    let mut img = std::fs::OpenOptions::new().write(true).open(img_path).map_err(io)?;
    let (mut fixed, mut kept) = (0, Vec::new());
    for &lba in suspect {
        let mut good = None;
        for _ in 0..=retries.max(1) {
            let mut raw = [0u8; 2352];
            if disc.reread_raw(lba, &mut raw).is_ok() && crate::sector::detect_kind(&raw).is_some_and(|k| crate::sector::verify(&raw, k).is_ok()) {
                good = Some(raw);
                break;
            }
        }
        match good {
            Some(raw) => {
                img.seek(SeekFrom::Start(lba as u64 * 2352)).map_err(io)?;
                img.write_all(&raw).map_err(io)?;
                fixed += 1;
            }
            None => kept.push(lba),
        }
    }
    Ok((fixed, kept))
}

/// The `.ccd`: the drive's full TOC entry by entry (`raw_toc`, binary MSF),
/// then each track's mode and indices as the model has them.
fn ccd_text(disc: &Disc) -> String {
    let entries = disc.raw_toc.as_deref().unwrap_or(&[]);
    let mut s = String::from("[CloneCD]\nVersion=3\n[Disc]\n");
    s.push_str(&format!(
        "TocEntries={}\nSessions={}\nDataTracksScrambled=0\nCDTextLength=0\n",
        entries.len(),
        disc.sessions.len()
    ));
    if let Some(mcn) = disc.mcn {
        s.push_str(&format!("CATALOG={}\n", String::from_utf8_lossy(&mcn)));
    }
    for session in &disc.sessions {
        let first = &session.tracks[0];
        let mode = if first.mode.is_data() { first.mode.header_mode() } else { 0 };
        s.push_str(&format!("[Session {}]\nPreGapMode={mode}\nPreGapSubC=0\n", session.number));
    }
    for (i, e) in entries.iter().enumerate() {
        let alba = Msf { m: e.min, s: e.sec, f: e.frame }.to_lba();
        let plba = Msf { m: e.pmin, s: e.psec, f: e.pframe }.to_lba();
        s.push_str(&format!(
            "[Entry {i}]\nSession={}\nPoint=0x{:02x}\nADR=0x{:02x}\nControl=0x{:02x}\nTrackNo=0\nAMin={}\nASec={}\nAFrame={}\nALBA={alba}\nZero={}\nPMin={}\nPSec={}\nPFrame={}\nPLBA={plba}\n",
            e.session, e.point, e.adr, e.control, e.min, e.sec, e.frame, e.zero, e.pmin, e.psec, e.pframe
        ));
    }
    for (_, t) in disc.tracks() {
        let mode = if t.mode.is_data() { t.mode.header_mode() } else { 0 };
        s.push_str(&format!("[TRACK {}]\nMODE={mode}\n", t.number));
        for &(i, lba) in &t.indices {
            s.push_str(&format!("INDEX {i}={lba}\n"));
        }
        if let Some(isrc) = t.isrc {
            s.push_str(&format!("ISRC={}\n", String::from_utf8_lossy(&isrc)));
        }
    }
    s
}
