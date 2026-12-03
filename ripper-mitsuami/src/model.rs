//! The ripper's model, toolkit-free: the drives, the disc in the chosen
//! one, the rip of it into an image (`libdisc::rip`), and every sentence
//! the window shows. The window is a view over this (as the launcher's
//! windows are over launcher-core, ADR-014); a thread does the drive's
//! work and `poll` brings its results in.

use libdisc::drive::{self, HostDrive};
use libdisc::rip::{self, Progress, Report};
use libdisc::Disc;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};

/// The read speeds offered, in CD x; before them the drive's fastest.
pub const SPEEDS: [u16; 6] = [32, 24, 16, 8, 4, 2];

/// How many more times an unreadable sector is tried. A protection's band
/// fails every time; a speck of dust usually reads on the second.
const RETRIES: u32 = 2;

/// What is known about the disc in the chosen drive.
pub struct DiscInfo {
    disc: Arc<Disc>,
    pub label: Option<String>,
    pub sectors: u32,
    pub audio_tracks: usize,
    pub data_tracks: usize,
    pub dvd: bool,
}

pub enum DiscState {
    NoDrive,
    Reading,
    Ready(DiscInfo),
    /// No disc, or one the drive cannot read; the sentence says which.
    Unreadable(String),
}

struct Job {
    progress: Arc<Mutex<Progress>>,
    cancel: Arc<AtomicBool>,
    done: Receiver<Result<Option<Report>, String>>,
    started: std::time::Instant,
}

pub enum Outcome {
    Done(Report),
    Cancelled,
    Failed(String),
}

pub struct Ripper {
    pub drives: Vec<HostDrive>,
    pub drive: usize,
    pub disc: DiscState,
    pub name: String,
    pub folder: PathBuf,
    /// 0: the drive's fastest; `i`: `SPEEDS[i - 1]`.
    pub speed: usize,
    reading: Option<Receiver<Result<DiscInfo, String>>>,
    job: Option<Job>,
    pub outcome: Option<Outcome>,
}

/// Where rips go when nothing else was chosen: a folder of their own in
/// the user's home.
fn default_folder() -> PathBuf {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from);
    home.unwrap_or_else(|| PathBuf::from(".")).join("2ksbox rips")
}

/// A disc's label made into a file name: what a file system takes, spaces
/// for underscores, as a person would name it.
fn file_name(label: &str) -> String {
    let s: String = label
        .chars()
        .map(|c| if c == '_' { ' ' } else if c.is_alphanumeric() || " -.()".contains(c) { c } else { ' ' })
        .collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.is_empty() { "Disc".into() } else { s }
}

fn megabytes(sectors: u32, dvd: bool) -> u64 {
    sectors as u64 * if dvd { 2048 } else { 2352 } / 1_000_000
}

impl Default for Ripper {
    fn default() -> Ripper {
        let mut r = Ripper {
            drives: Vec::new(),
            drive: 0,
            disc: DiscState::NoDrive,
            name: String::new(),
            folder: default_folder(),
            speed: 0,
            reading: None,
            job: None,
            outcome: None,
        };
        r.refresh();
        r
    }
}

impl Ripper {
    /// The drives again, and the disc in the chosen one.
    pub fn refresh(&mut self) {
        let chosen = self.drives.get(self.drive).map(|d| d.path.clone());
        self.drives = drive::list();
        self.drive = chosen.and_then(|p| self.drives.iter().position(|d| d.path == p)).unwrap_or(0);
        self.read_disc();
    }

    pub fn choose_drive(&mut self, index: usize) {
        if index < self.drives.len() && index != self.drive {
            self.drive = index;
            self.read_disc();
        }
    }

    /// The medium name the chosen drive is opened by, at the chosen speed.
    fn medium(&self) -> Option<String> {
        let dev = &self.drives.get(self.drive)?.path;
        Some(match self.speed {
            0 => format!("{}{dev}", drive::PREFIX),
            i => format!("{}{}x:{dev}", drive::PREFIX, SPEEDS[i - 1]),
        })
    }

    /// Open the disc in the chosen drive on a thread (seconds: the drive
    /// spins up and its table of contents is read).
    pub fn read_disc(&mut self) {
        if self.busy() {
            return;
        }
        let Some(medium) = self.medium() else {
            self.disc = DiscState::NoDrive;
            return;
        };
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let r = Disc::open(Path::new(&medium)).map_err(|e| e.to_string()).map(|d| {
                let label = d.volume_label();
                let sectors = d.sector_count();
                let audio_tracks = d.tracks().filter(|(_, t)| !t.mode.is_data()).count();
                let data_tracks = d.tracks().filter(|(_, t)| t.mode.is_data()).count();
                let dvd = d.raw_toc.is_none();
                DiscInfo { disc: Arc::new(d), label, sectors, audio_tracks, data_tracks, dvd }
            });
            let _ = tx.send(r);
        });
        self.disc = DiscState::Reading;
        self.reading = Some(rx);
        self.outcome = None;
    }

    pub fn choose_speed(&mut self, index: usize) {
        if index <= SPEEDS.len() {
            self.speed = index;
        }
    }

    pub fn speed_labels() -> Vec<String> {
        std::iter::once("Fastest".to_string()).chain(SPEEDS.iter().map(|x| format!("{x}x"))).collect()
    }

    pub fn ripping(&self) -> bool {
        self.job.is_some()
    }

    /// The drive is in use: the disc being read or ripped.
    pub fn busy(&self) -> bool {
        self.reading.is_some() || self.job.is_some()
    }

    pub fn can_rip(&self) -> bool {
        !self.busy() && matches!(self.disc, DiscState::Ready(_)) && !self.name.trim().is_empty()
    }

    /// Where the image goes: `<folder>/<name>.ccd` (or `.iso`).
    fn stem(&self) -> PathBuf {
        self.folder.join(self.name.trim())
    }

    pub fn start(&mut self) {
        if !self.can_rip() {
            return;
        }
        let DiscState::Ready(info) = &self.disc else { return };
        if let Err(e) = std::fs::create_dir_all(&self.folder) {
            self.outcome = Some(Outcome::Failed(format!("Can't create {}: {e}", self.folder.display())));
            return;
        }
        let (disc, stem) = (info.disc.clone(), self.stem());
        let progress = Arc::new(Mutex::new(Progress { done: 0, total: info.sectors, unreadable: 0 }));
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let (p, c) = (progress.clone(), cancel.clone());
        std::thread::spawn(move || {
            let mut report = |now: &Progress| {
                *p.lock().unwrap_or_else(|e| e.into_inner()) = *now;
                !c.load(Ordering::Relaxed)
            };
            let _ = tx.send(rip::rip(&disc, &stem, RETRIES, &mut report).map_err(|e| e.to_string()));
        });
        self.outcome = None;
        self.job = Some(Job { progress, cancel, done: rx, started: std::time::Instant::now() });
    }

    pub fn cancel(&mut self) {
        if let Some(job) = &self.job {
            job.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Bring in what the threads finished. `true` while one still runs.
    pub fn poll(&mut self) -> bool {
        if let Some(rx) = &self.reading {
            match rx.try_recv() {
                Ok(r) => {
                    self.reading = None;
                    self.disc = match r {
                        Ok(info) => {
                            self.name = file_name(info.label.as_deref().unwrap_or("Disc"));
                            DiscState::Ready(info)
                        }
                        Err(e) => DiscState::Unreadable(if e.contains("no disc") { "No disc in the drive.".into() } else { e }),
                    };
                }
                Err(TryRecvError::Disconnected) => self.reading = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        if let Some(job) = &self.job {
            match job.done.try_recv() {
                Ok(r) => {
                    self.outcome = Some(match r {
                        Ok(Some(report)) => Outcome::Done(report),
                        Ok(None) => Outcome::Cancelled,
                        Err(e) => Outcome::Failed(e),
                    });
                    self.job = None;
                }
                Err(TryRecvError::Disconnected) => {
                    self.outcome = Some(Outcome::Failed("The rip stopped unexpectedly.".into()));
                    self.job = None;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        self.busy()
    }

    // --- what the window says --------------------------------------------

    pub fn drive_labels(&self) -> Vec<String> {
        if self.drives.is_empty() {
            return vec!["No CD or DVD drive found".into()];
        }
        self.drives.iter().map(|d| d.name.clone()).collect()
    }

    /// The line about the disc in the drive.
    pub fn disc_line(&self) -> String {
        match &self.disc {
            DiscState::NoDrive => "Connect a CD or DVD drive, then click Refresh.".into(),
            DiscState::Reading => "Reading the disc…".into(),
            DiscState::Unreadable(why) => why.clone(),
            DiscState::Ready(i) => {
                let what = if i.dvd {
                    "DVD".to_string()
                } else {
                    let mut parts = Vec::new();
                    if i.data_tracks > 0 {
                        parts.push(format!("{} data track{}", i.data_tracks, if i.data_tracks == 1 { "" } else { "s" }));
                    }
                    if i.audio_tracks > 0 {
                        parts.push(format!("{} audio track{}", i.audio_tracks, if i.audio_tracks == 1 { "" } else { "s" }));
                    }
                    format!("CD, {}", parts.join(", "))
                };
                let label = i.label.as_deref().map(|l| format!("“{l}”, ")).unwrap_or_default();
                format!("{label}{what}, {} MB", megabytes(i.sectors, i.dvd))
            }
        }
    }

    /// 0..1 for the progress bar.
    pub fn fraction(&self) -> f64 {
        self.job.as_ref().map_or(0.0, |j| {
            let p = *j.progress.lock().unwrap_or_else(|e| e.into_inner());
            if p.total == 0 { 0.0 } else { p.done as f64 / p.total as f64 }
        })
    }

    /// The line under the progress bar: how far, what failed, how long left.
    pub fn progress_line(&self) -> String {
        let Some(j) = &self.job else { return String::new() };
        let p = *j.progress.lock().unwrap_or_else(|e| e.into_inner());
        let dvd = matches!(&self.disc, DiscState::Ready(i) if i.dvd);
        let mut s = format!("{} of {} MB", megabytes(p.done, dvd), megabytes(p.total, dvd));
        if p.unreadable > 0 {
            s.push_str(&format!(", {} unreadable sector{}", p.unreadable, if p.unreadable == 1 { "" } else { "s" }));
        }
        let elapsed = j.started.elapsed().as_secs_f64();
        if p.done > 1000 && elapsed > 5.0 {
            let left = elapsed / p.done as f64 * (p.total - p.done) as f64;
            s.push_str(&format!(", about {} left", if left < 90.0 { format!("{} s", left.ceil() as u64) } else { format!("{} min", (left / 60.0).ceil() as u64) }));
        }
        if j.cancel.load(Ordering::Relaxed) {
            s = "Stopping…".into();
        }
        s
    }

    /// What the finished rip did, a sentence each.
    pub fn outcome_lines(&self) -> Vec<String> {
        match &self.outcome {
            None => Vec::new(),
            Some(Outcome::Cancelled) => vec!["Stopped. Nothing was kept.".into()],
            Some(Outcome::Failed(e)) => vec![format!("The rip failed: {e}")],
            Some(Outcome::Done(r)) => {
                let mut v = vec![format!("Saved {}. Add it to 2ksbox's disc shelf.", r.image.display())];
                if r.unreadable.is_empty() {
                    v.push("Every sector read.".into());
                } else {
                    v.push(format!(
                        "{} sectors could not be read. A copy-protected disc has these on purpose; they fail again in 2ksbox, as on the drive.",
                        r.unreadable.len()
                    ));
                }
                if !r.subchannel_from_disc && !r.image.extension().is_some_and(|e| e == "iso") {
                    v.push("This drive doesn't read the subchannel, so a protection that checks it (early SecuROM) won't see its marks.".into());
                }
                if !r.data_raw {
                    v.push("This drive doesn't read data sectors raw, so a protection that reads them raw won't see its band.".into());
                }
                v
            }
        }
    }

    /// The folder of the finished image, for Show in Folder.
    pub fn result_folder(&self) -> Option<PathBuf> {
        match &self.outcome {
            Some(Outcome::Done(r)) => r.image.parent().map(Path::to_path_buf),
            _ => None,
        }
    }
}
