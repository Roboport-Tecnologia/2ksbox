//! The machine library grid's model: what is in the library, which of
//! them are running, and what "Play" does.
//!
//! The rows are `library::scan`'s entries and the running set is a
//! `bundle directory -> Child` map, where absence means "not running".
//! `reap` removes an entry the moment its child exits. A player process
//! cannot push that news, so the front end polls (`launcher-mitsuami`
//! from a task on the window, every half second). A player that ended
//! badly (it didn't start, it crashed) is kept for `take_stopped`, with
//! what to tell the user, since its window is gone and nothing else says
//! so (`Stopped`).
//!
//! `play` publishes the shared shelf to the machine's drive before
//! spawning, so a disc added since the last run is on it. It derives the
//! monitor socket from the bundle directory rather than storing it,
//! which is how every other window finds it again (doc 07, "How the
//! launcher reaches a running machine").

use crate::bundle::{self, D3d9, Machine, Music, Video};
use crate::wizard::{self, Section};
use crate::{control, disc_library, library, player, shader_library};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::time::SystemTime;

pub struct Machines {
    /// The machines folder, `None` until one is chosen (`library::dir`):
    /// then the library is empty and a new machine waits for a pick.
    pub library_dir: Option<PathBuf>,
    /// The shared disc shelf's file (`disc_library.rs`). The shelf
    /// window re-reads it whenever it opens, so nothing here caches the
    /// discs themselves.
    pub disc_library_path: PathBuf,
    pub profiles_dir: PathBuf,
    entries: Vec<library::LibraryEntry>,
    profiles: Vec<shader_library::ProfileEntry>,
    running: HashMap<PathBuf, Running>,
    stopped: Vec<Stopped>,
}

/// A player the launcher started: its process, its machine's name, and
/// where its run starts in the player log (`player::log_path`).
struct Running {
    child: Child,
    name: String,
    log_from: Option<u64>,
    /// When its bundle was last written, as far as `entries` knows
    /// (`reread_running`).
    bundle_time: Option<SystemTime>,
}

/// A machine whose player ended badly, and what the user is told: a
/// notification's title and text, since the player's window is gone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stopped {
    pub dir: PathBuf,
    pub title: String,
    pub body: String,
}

impl Default for Machines {
    fn default() -> Self {
        Machines {
            library_dir: library::dir(),
            disc_library_path: disc_library::default_path(),
            profiles_dir: shader_library::default_dir(),
            entries: Vec::new(),
            profiles: Vec::new(),
            running: HashMap::new(),
            stopped: Vec::new(),
        }
    }
}

impl Machines {
    /// A model on the default directories, already scanned, for a
    /// window: it also starts the host probe the wizard's Direct3D note
    /// needs (`host_gpu::warm`), so opening the wizard does not stall.
    pub fn load() -> Machines {
        crate::host_gpu::warm();
        Machines::scanned()
    }

    /// `load` without the host probe, for a verb that prints and exits.
    pub fn scanned() -> Machines {
        let mut machines = Machines::default();
        machines.refresh();
        machines
    }

    /// Rescan the library and the profile library from disk.
    pub fn refresh(&mut self) {
        self.entries = self.library_dir.as_deref().map(library::scan).unwrap_or_default();
        self.profiles = shader_library::scan(&self.profiles_dir);
        import_legacy_discs(&self.entries, &self.disc_library_path);
    }

    /// Rescan only the profile library, after the profile manager saved
    /// or deleted one. That changes the grid's "Shader" column but not
    /// its rows.
    pub fn refresh_profiles(&mut self) {
        self.profiles = shader_library::scan(&self.profiles_dir);
    }

    pub fn entries(&self) -> &[library::LibraryEntry] {
        &self.entries
    }

    pub fn profiles(&self) -> &[shader_library::ProfileEntry] {
        &self.profiles
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn machine(&self, row: usize) -> Option<&Machine> {
        Some(&self.entries.get(row)?.machine)
    }

    pub fn dir(&self, row: usize) -> Option<&Path> {
        Some(&self.entries.get(row)?.dir)
    }

    /// The `machine.toml` of a row: how every other window is addressed,
    /// since they re-read the bundle rather than being handed a copy.
    pub fn bundle_path(&self, row: usize) -> Option<PathBuf> {
        Some(self.entries.get(row)?.dir.join(library::BUNDLE_FILE))
    }

    /// The label the "Shader" column shows: the profile's name if the
    /// machine names one that still exists, else a raw `shader`
    /// override's path, else the app default (named after the library's
    /// default profile when one is marked, `shader_library::default_label`);
    /// Off for a machine with no shader at all.
    pub fn shader_label(&self, entry: &library::LibraryEntry) -> String {
        if entry.machine.shader_off {
            return shader_library::OFF_LABEL.to_string();
        }
        entry
            .machine
            .shader_profile
            .as_deref()
            .and_then(|id| self.profiles.iter().find(|e| shader_library::id_of(&e.path) == id))
            .map(|e| e.profile.name.clone())
            .or_else(|| entry.machine.shader.as_ref().map(|p| p.display().to_string()))
            .unwrap_or_else(|| shader_library::default_label_for(entry.machine.family, &self.profiles))
    }

    pub fn shader_label_at(&self, row: usize) -> String {
        self.entries.get(row).map(|e| self.shader_label(e)).unwrap_or_default()
    }

    /// The line under a machine's name in the list: its family, and
    /// whether it is running.
    pub fn subtitle(&self, row: usize) -> String {
        let Some(machine) = self.machine(row) else { return String::new() };
        let state = if self.is_running(row) { "Running" } else { "Stopped" };
        format!("{} · {state}", machine.family.label())
    }

    /// What the window shows of the selected machine, a group per page
    /// of the machine form: System, then Storage (what is in the drives
    /// is what is most often looked for, user), then the rest in the
    /// form's order. Only what the form would show for this family: no
    /// Direct3D row on a machine without our adapter.
    pub fn details(&self, row: usize) -> Vec<DetailGroup> {
        let Some(entry) = self.entries.get(row) else { return Vec::new() };
        details(&entry.machine, self.shader_label(entry))
    }

    pub fn is_running(&self, row: usize) -> bool {
        self.entries.get(row).map(|e| self.running.contains_key(&e.dir)).unwrap_or(false)
    }

    /// Whether the machine in a given bundle directory is up, for a
    /// per-machine window that knows its bundle, not its row.
    pub fn is_running_dir(&self, dir: &Path) -> bool {
        self.running.contains_key(dir)
    }

    pub fn running_dirs(&self) -> impl Iterator<Item = &PathBuf> {
        self.running.keys()
    }

    /// Start a machine's player. `Ok` carries the line to show, `Err`
    /// the reason it didn't start.
    /// The headline over `play`'s error, for a front end that shows it
    /// in an alert; the error is the line under it.
    pub fn start_failed(name: &str) -> String {
        format!("Couldn't start “{name}”")
    }

    pub fn play(&mut self, row: usize) -> Result<String, String> {
        let entry = self.entries.get_mut(row).ok_or("no such machine")?;
        let dir = entry.dir.clone();
        // A second player would take the first one's monitor socket (and
        // fail on the disk's lock anyway), whoever started the first.
        let alive = self.running.get_mut(&dir).map(|r| matches!(r.child.try_wait(), Ok(None))).unwrap_or(false);
        if alive || control::listening(&control::socket_path(&dir)) {
            return Err(format!("“{}” is already running", entry.machine.name));
        }
        // A bundle from before `disk_size` learns it here, while the
        // disk is still there to read it from
        if player::record_disk_size(&mut entry.machine) {
            let _ = entry.machine.save(&dir.join(library::BUNDLE_FILE));
        }
        let machine = entry.machine.clone();
        // The monitor socket is derived from the bundle directory, so
        // every window that wants live control finds it again without
        // the app storing it. The shelf is the file the guest's CDSHELF
        // program reads, refreshed here so a disc added since the last
        // run is on it.
        let socket = control::socket_path(&dir);
        let shelf = control::shelf_path(&dir);
        publish_shelf(&self.disc_library_path, &shelf);
        // This run's part of the shared log starts where the file ends now.
        let log_from = player::log_path().map(|p| std::fs::metadata(p).map_or(0, |m| m.len()));
        match player::spawn(&machine, &dir.join(library::BUNDLE_FILE), Some(&socket), Some(&shelf)) {
            Ok(child) => {
                let name = machine.name.clone();
                let bundle_time = written(&dir);
                self.running.insert(dir, Running { child, name, log_from, bundle_time });
                Ok(format!("started {}", machine.name))
            }
            Err(e) => Err(format!("{}: {e}", dir.display())),
        }
    }

    /// Read again the bundles of the running machines that were written
    /// since: the player's menus set a machine's disc, floppy and shader.
    /// Whether any changed; asked beside `reap`, and before it, so a change
    /// made just before the player closed is seen too.
    pub fn reread_running(&mut self) -> bool {
        let mut changed = false;
        for (dir, run) in &mut self.running {
            let time = written(dir);
            if time == run.bundle_time {
                continue;
            }
            let Some(entry) = self.entries.iter_mut().find(|e| &e.dir == dir) else { continue };
            // One caught half written is read on the next turn.
            if let Ok(machine) = Machine::load(&dir.join(library::BUNDLE_FILE)) {
                entry.machine = machine;
                run.bundle_time = time;
                changed = true;
            }
        }
        changed
    }

    /// Reap any player that has exited, returning the rows whose running
    /// state just changed (a front end with a row-based view has to say
    /// which ones moved; one that redraws everything can ignore it).
    pub fn reap(&mut self) -> Vec<usize> {
        let mut ended: Vec<PathBuf> = Vec::new();
        let stopped = &mut self.stopped;
        self.running.retain(|dir, run| match run.child.try_wait() {
            Ok(None) => true,
            Ok(Some(status)) => {
                eprintln!("[launcher] {} exited: {status}", dir.display());
                crate::fatal::entry(&format!("[player] {} exited: {status}", run.name));
                if let Some((title, body)) = stopped_notice(&run.name, status, run.log_from) {
                    stopped.push(Stopped { dir: dir.clone(), title, body });
                }
                ended.push(dir.clone());
                false
            }
            Err(e) => {
                eprintln!("[launcher] {}: {e}", dir.display());
                ended.push(dir.clone());
                false
            }
        });
        ended
            .iter()
            .filter_map(|dir| self.entries.iter().position(|e| &e.dir == dir))
            .collect()
    }

    /// The machines whose player ended badly since the last call, each
    /// with what to tell the user, oldest first.
    pub fn take_stopped(&mut self) -> Vec<Stopped> {
        std::mem::take(&mut self.stopped)
    }

    /// Republish the shared shelf to every running machine's drive, so a
    /// disc added or renamed while a machine is up shows in the guest's
    /// CDSHELF listing without a restart.
    pub fn republish_shelf(&self) {
        for dir in self.running.keys() {
            publish_shelf(&self.disc_library_path, &control::shelf_path(dir));
        }
    }
}

/// When the bundle in `dir` was last written.
fn written(dir: &Path) -> Option<SystemTime> {
    std::fs::metadata(dir.join(library::BUNDLE_FILE)).and_then(|m| m.modified()).ok()
}

/// One group of a machine's details: a page of the machine form, and its
/// settings as label and value.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DetailGroup {
    pub title: &'static str,
    pub rows: Vec<DetailRow>,
}

/// One setting. A file's row shows the file's name and carries its whole
/// path, for a tooltip.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DetailRow {
    pub label: &'static str,
    pub value: String,
    pub path: Option<PathBuf>,
}

impl From<(&'static str, String)> for DetailRow {
    fn from((label, value): (&'static str, String)) -> DetailRow {
        DetailRow { label, value, path: None }
    }
}

/// A machine's details, with the shader column's label for it. The
/// labels are the machine form's, so a row reads as the field it came
/// from; a file shows its name, the hard disk its name and two folders
/// (`short_path`), each with its whole path kept for a tooltip.
pub fn details(machine: &Machine, shader: String) -> Vec<DetailGroup> {
    let on_off = |on: bool| if on { "On" } else { "Off" }.to_owned();
    let file = |label: &'static str, path: Option<&PathBuf>| DetailRow {
        label,
        value: match path {
            Some(p) => p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned()),
            None => "Empty".to_owned(),
        },
        path: path.cloned(),
    };
    let rows = |rows: Vec<(&'static str, String)>| rows.into_iter().map(DetailRow::from).collect::<Vec<_>>();
    let video = machine.effective_video();
    let mut display = Vec::new();
    if let Some(video) = video {
        display.push(("Display adapter", video.label().to_owned()));
    }
    if video == Some(Video::D3dpt) {
        display.push(("Direct3D", machine.d3d9.unwrap_or(D3d9::Auto).label().to_owned()));
    }
    if let Some(mb) = machine.effective_video_memory() {
        display.push((wizard::VIDEO_MEMORY_LABEL, format!("{mb} MB")));
    }
    let voodoo = match (machine.voodoo2, machine.voodoo2_undither) {
        (true, true) => "On, with the Voodoo3 undither filter".to_owned(),
        (on, _) => on_off(on),
    };
    display.push((wizard::VOODOO2_LABEL, voodoo));
    display.push(("Shader profile", shader));
    let music = machine.effective_music();
    let mut audio = rows(vec![
        ("Sound card", machine.effective_sound().label().to_owned()),
        ("Music (MIDI)", music.label().to_owned()),
    ]);
    if music == Music::Gm && machine.soundfont.is_some() {
        audio.push(file("SoundFont", machine.soundfont.as_ref()));
    }
    if bundle::pc_speaker_offered(machine.family) {
        audio.push((wizard::PC_SPEAKER_LABEL, on_off(machine.pc_speaker)).into());
    }
    let mut input = Vec::new();
    if bundle::pad_choices(machine.family).len() > 1 {
        input.push(("Gamepad", machine.effective_pad().label().to_owned()));
    }
    input.push(("Seamless mouse", on_off(machine.seamless_mouse)));
    // Windows 11's sharing (M23), on the form's Input and Network pages too
    if machine.family.is_modern() {
        input.push(("Clipboard", on_off(machine.clipboard)));
    }
    let mut network = rows(vec![("Networking", on_off(machine.network))]);
    if machine.family.is_modern() && machine.shared_folder.is_some() {
        network.push(file("Shared folder", machine.shared_folder.as_ref()));
    }
    let mut system = vec![
        ("Memory", format!("{} MB", machine.ram_mb)),
        ("Processor", machine.effective_cpu_speed().label().to_owned()),
    ];
    // The count only where the family can have more than one.
    if bundle::cpus_range(machine.family).is_some() {
        system.push(("Processors", machine.effective_cpus().to_string()));
    }
    system.push(("Acceleration", machine.effective_accel().label().to_owned()));
    vec![
        DetailGroup {
            title: Section::System.label(),
            rows: rows(system),
        },
        DetailGroup {
            title: Section::Storage.label(),
            rows: vec![
                DetailRow {
                    label: "Hard disk",
                    value: short_path(&machine.disk),
                    path: Some(machine.disk.clone()),
                },
                file("CD in drive", machine.boot_disc()),
                (
                    "Real CD/DVD drive",
                    match &machine.host_drive {
                        Some(dev) => crate::host_drive::list()
                            .into_iter()
                            .find(|d| &d.path == dev)
                            .map_or_else(|| format!("{} (not connected)", dev.display()), |d| d.name),
                        None => "None".to_string(),
                    },
                )
                    .into(),
            ]
            .into_iter()
            // the speed only where there is a real drive to read at it
            .chain(machine.host_drive.as_ref().map(|_| {
                ("Drive speed", crate::host_drive::speed_label(machine.host_drive_speed)).into()
            }))
            // which CD drive is first, where there is an order to show
            .chain(machine.host_drive.as_ref().filter(|_| !machine.family.is_modern()).map(|_| {
                ("First CD drive", if machine.host_drive_leads() { "Real drive" } else { "Disc shelf" }.to_owned()).into()
            }))
            .chain([
                file("Floppy", machine.floppy.as_ref()),
                ("Boot from", machine.effective_boot().label().to_owned()).into(),
            ])
            .collect(),
        },
        DetailGroup { title: Section::Display.label(), rows: rows(display) },
        DetailGroup { title: Section::Audio.label(), rows: audio },
        DetailGroup { title: Section::Input.label(), rows: rows(input) },
        DetailGroup { title: Section::Network.label(), rows: network },
    ]
}

/// A path cut to its file and the two folders above it, after `...`:
/// `.../machines/winxp/disk.qcow2`. Enough to tell one machine's disk
/// from another's without the whole path; a shorter path is shown whole.
fn short_path(path: &Path) -> String {
    let parts: Vec<_> = path.components().collect();
    if parts.len() <= 3 {
        return path.display().to_string();
    }
    let tail: PathBuf = parts[parts.len() - 3..].iter().collect();
    Path::new("...").join(tail).display().to_string()
}

/// Write the shared shelf out in the flat form a machine's ATAPI drive
/// reads (`cdshelf/cdshelf_proto.h`), so the in-guest CDSHELF program
/// sees the same discs the launcher does. Failing to publish is not
/// fatal: the machine still runs and its drive reports an empty shelf.
pub fn publish_shelf(library_path: &Path, shelf_path: &Path) {
    match disc_library::DiscLibrary::load(library_path) {
        Ok(library) => {
            if let Err(e) = disc_library::write_shelf_file(&library, shelf_path) {
                eprintln!("[discs] {}: {e}", shelf_path.display());
            }
        }
        Err(e) => eprintln!("[discs] {}: {e}", library_path.display()),
    }
}

/// Bundles written before the disc shelf became shared carry their own
/// per-machine `discs` list. Fold those onto the shared shelf so nothing
/// the user added is lost. `DiscLibrary::add` deduplicates by path, so
/// this is idempotent and runs on every rescan. The bundles themselves
/// migrate the next time anything saves them (`Machine::save` writes
/// `disc` and drops `discs`).
pub fn import_legacy_discs(entries: &[library::LibraryEntry], library_path: &Path) {
    match disc_library::DiscLibrary::load(library_path) {
        Ok(mut discs) => {
            let added = discs.import_legacy(entries);
            if added > 0 {
                match discs.save(library_path) {
                    Ok(()) => eprintln!("[discs] moved {added} disc(s) from machine bundles onto the shared shelf"),
                    Err(e) => eprintln!("[discs] {}: {e}", library_path.display()),
                }
            }
        }
        Err(e) => eprintln!("[discs] {}: {e}", library_path.display()),
    }
}

/// What to tell the user about a player that ended, or `None` when it
/// ended as it should (exit 0: the guest shut down, or the user closed
/// it). QEMU's own complaint, read from this run's part of the player
/// log, says why a machine didn't start (a disc image that isn't there,
/// a disk another program holds), and so does the player's own (no GPU
/// for its window); without one, a crash says so, and
/// anything else gives the exit code. A launcher run from a terminal
/// leaves the player's output there, not in the log, so it is the crash
/// or the code then (`console::inherits_output`).
fn stopped_notice(name: &str, status: std::process::ExitStatus, log_from: Option<u64>) -> Option<(String, String)> {
    if status.success() {
        return None;
    }
    let log = log_from.and_then(run_log);
    if let Some(reason) = log.as_deref().and_then(|l| qemu_error(l).or_else(|| player_error(l))) {
        return Some((Machines::start_failed(name), reason));
    }
    if let Some(crash) = crash(status) {
        return Some((format!("“{name}” crashed"), crash));
    }
    let code = status.code().map_or_else(|| status.to_string(), |c| format!("code {c}"));
    let body = match log.as_deref().and_then(panic_message) {
        Some(why) => format!("{why} (the player exited with {code})"),
        None => format!("The player exited with {code}."),
    };
    Some((format!("“{name}” stopped unexpectedly"), body))
}

/// The player log from `from` on: this run's part, and whatever other
/// players wrote meanwhile.
fn run_log(from: u64) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(player::log_path()?).ok()?;
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// QEMU's first error in a log, without its program name or the option
/// it echoes: "Could not open 'Z:\gta\FLT-VCB.CUE': The system cannot
/// find the path specified." Its `info:` and `warning:` lines aren't errors.
fn qemu_error(log: &str) -> Option<String> {
    log.lines().find_map(|line| {
        let rest = line.strip_prefix("qemu-system-")?;
        let (_, message) = rest.split_once(": ")?;
        if message.starts_with("info:") || message.contains("warning:") {
            return None;
        }
        // "-drive if=none,…,file=Z:\x.cue: Could not open …": the option
        // as given, then the message
        let message = match message.strip_prefix('-') {
            Some(option) => option.split_once(": ").map_or(message, |(_, m)| m),
            None => message,
        };
        let message = message.trim();
        (!message.is_empty()).then(|| message.to_string())
    })
}

/// The player's own reason it couldn't run (`player::ERROR_PREFIX`):
/// "Couldn't draw the window: no GPU surface on this display (…)."
fn player_error(log: &str) -> Option<String> {
    log.lines()
        .find_map(|line| line.strip_prefix(player::ERROR_PREFIX))
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty())
}

/// A Rust panic's message: the line after "panicked at <place>:".
fn panic_message(log: &str) -> Option<String> {
    let mut lines = log.lines();
    lines.find(|l| l.contains("panicked at"))?;
    lines.next().map(|l| l.trim().to_string()).filter(|l| !l.is_empty())
}

/// A status that says the player crashed: an exception on Windows (an
/// NTSTATUS error code, such as 0xC0000005, an access violation), a
/// signal on Unix.
fn crash(status: std::process::ExitStatus) -> Option<String> {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        status.signal().map(|s| format!("The player was stopped by signal {s}."))
    }
    #[cfg(windows)]
    {
        let code = status.code()? as u32;
        (code >= 0xC000_0000).then(|| format!("The player stopped with exception 0x{code:08X}."))
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = status;
        None
    }
}
