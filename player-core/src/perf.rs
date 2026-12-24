//! The performance overlay (doc 03, "The performance overlay"): how fast
//! the guest shows frames, a graph of their times, and whether the emulated
//! CPU or the player is what holds them up.
//!
//! Frames are timed where QEMU publishes them (`qemu_vm.rs`), never where
//! they are drawn: the render thread takes only the newest, so a time taken
//! there would hide every frame it skipped.

use crate::qmp::Qmp;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What made a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// The OpenGL pass-through's swap.
    OpenGl,
    /// A Direct3D frame in the scanout ring.
    Direct3d,
    /// A whole frame a device pushed itself (a flip read back, the Voodoo
    /// 2's end of frame, virtio-gpu's flush).
    Pushed,
    /// What a refresh tick found changed on the screen: not a frame of the
    /// guest's, which may have drawn several, or half of one.
    Screen,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::OpenGl => "OpenGL",
            Kind::Direct3d => "Direct3D",
            Kind::Pushed => "",
            Kind::Screen => "Screen",
        }
    }
}

/// How long after a real frame a refresh tick's changes are taken for
/// something drawn beside the frames, and not counted. A source silent for
/// longer has stopped, or its game has stalled with nothing else drawn.
const SOURCE_HOLD: Duration = Duration::from_secs(1);
/// The bars of the graph, one a frame.
const BARS: usize = 180;
/// The frames the 1% low is taken over: this long, this many at most.
const LOW_WINDOW: Duration = Duration::from_secs(10);
const LOW_FRAMES: usize = 4096;
/// The graph's top in budgets: spikes clip, ordinary frames stay readable.
const GRAPH_BUDGETS: f32 = 3.0;
/// Pacing jitters around the budget, which is no missed frame.
const ON_BUDGET: f32 = 1.1;
/// A guest whose blank does not follow the host's screen keeps 60 Hz.
const DEFAULT_BUDGET_MS: f32 = 1000.0 / 60.0;

struct Inner {
    kind: Kind,
    size: (usize, usize),
    last: Option<Instant>,
    /// when each frame came, and the milliseconds since the one before
    frames: VecDeque<(Instant, f32)>,
    /// frames published since the render thread last took one
    pending: u32,
    skipped: VecDeque<(Instant, u32)>,
    /// publish to present, in milliseconds
    shown: VecDeque<(Instant, f32)>,
    cpu: Option<f32>,
    budget_ms: f32,
}

/// The figures as they stand.
#[derive(Clone, Debug)]
pub struct Stats {
    pub kind: Kind,
    pub size: (usize, usize),
    /// frames in the last second
    pub fps: usize,
    /// the frame rate the slowest 1% of the last ten seconds' frames ran at
    pub low: Option<f32>,
    /// the last second's average frame time
    pub frame_ms: Option<f32>,
    /// the slowest frame of the graph
    pub worst_ms: Option<f32>,
    /// the busiest virtual CPU's thread, in percent of one host CPU
    pub cpu: Option<f32>,
    pub player_ms: Option<f32>,
    /// frames of the last second replaced before they were drawn
    pub skipped: u32,
}

/// The measuring, shared by the QEMU thread, the render thread and the
/// monitor's. Off, it costs a published frame one atomic load.
pub struct Meter {
    on: AtomicBool,
    inner: Mutex<Inner>,
    monitor: Mutex<Option<std::thread::Thread>>,
}

fn mean(values: impl Iterator<Item = f32>) -> Option<f32> {
    let (sum, n) = values.fold((0.0, 0u32), |(sum, n), v| (sum + v, n + 1));
    (n > 0).then(|| sum / n as f32)
}

impl Meter {
    pub(crate) fn new() -> Arc<Meter> {
        Arc::new(Meter {
            on: AtomicBool::new(at_start()),
            inner: Mutex::new(Inner {
                kind: Kind::Screen,
                size: (0, 0),
                last: None,
                frames: VecDeque::new(),
                pending: 0,
                skipped: VecDeque::new(),
                shown: VecDeque::new(),
                cpu: None,
                budget_ms: DEFAULT_BUDGET_MS,
            }),
            monitor: Mutex::new(None),
        })
    }

    pub fn is_on(&self) -> bool {
        self.on.load(Ordering::Acquire)
    }

    /// Show the overlay and measure, or neither.
    pub fn set_on(&self, on: bool) {
        if self.on.swap(on, Ordering::AcqRel) != on && on {
            self.clear();
            if let Some(t) = self.monitor.lock().unwrap().as_ref() {
                t.unpark();
            }
        }
    }

    /// Forget the frames: what was measured last is not what runs now (the
    /// overlay just came on, the machine was paused).
    pub fn clear(&self) {
        self.inner.lock().unwrap().clear();
    }

    /// The frame time that keeps up with the guest's screen, from its
    /// refresh rate in mHz.
    pub(crate) fn set_budget(&self, mhz: u32) {
        self.inner.lock().unwrap().budget_ms = 1_000_000.0 / mhz.max(1000) as f32;
    }

    /// The guest published a frame.
    pub(crate) fn frame(&self, kind: Kind, size: (usize, usize)) {
        if !self.is_on() {
            return;
        }
        let now = Instant::now();
        let mut m = self.inner.lock().unwrap();
        let gap = m.last.map(|t| now - t);
        if kind != m.kind {
            if kind == Kind::Screen && gap.is_some_and(|g| g < SOURCE_HOLD) {
                return;
            }
            // one kind of frame after another is the same game's (a Direct3D
            // one read back while every ring slot was held)
            if kind == Kind::Screen || m.kind == Kind::Screen {
                m.clear();
            }
            m.kind = kind;
        } else if kind == Kind::Screen && gap.is_some_and(|g| g >= SOURCE_HOLD) {
            // a desktop nothing moved on, not a slow frame
            m.clear();
        }
        m.size = size;
        m.pending += 1;
        if let Some(last) = m.last {
            m.frames.push_back((now, (now - last).as_secs_f32() * 1000.0));
        }
        m.last = Some(now);
        while m.frames.len() > LOW_FRAMES
            || (m.frames.len() > BARS && m.frames.front().is_some_and(|(t, _)| now - *t > LOW_WINDOW))
        {
            m.frames.pop_front();
        }
    }

    /// The render thread took the newest frame.
    pub(crate) fn taken(&self) {
        if !self.is_on() {
            return;
        }
        let mut m = self.inner.lock().unwrap();
        let skipped = std::mem::take(&mut m.pending).saturating_sub(1);
        if skipped > 0 {
            let now = Instant::now();
            m.skipped.push_back((now, skipped));
            while m.skipped.front().is_some_and(|(t, _)| now - *t > Duration::from_secs(1)) {
                m.skipped.pop_front();
            }
        }
    }

    /// The frame published at `published` was just presented.
    pub(crate) fn presented(&self, published: Instant) {
        if !self.is_on() {
            return;
        }
        let now = Instant::now();
        let mut m = self.inner.lock().unwrap();
        m.shown.push_back((now, (now - published).as_secs_f32() * 1000.0));
        while m.shown.front().is_some_and(|(t, _)| now - *t > Duration::from_secs(1)) {
            m.shown.pop_front();
        }
    }

    pub fn stats(&self) -> Stats {
        let now = Instant::now();
        let recent = |t: &Instant| now - *t <= Duration::from_secs(1);
        let m = self.inner.lock().unwrap();
        let mut slowest: Vec<f32> =
            m.frames.iter().filter(|(t, _)| now - *t <= LOW_WINDOW).map(|(_, ms)| *ms).collect();
        slowest.sort_by(|a, b| b.total_cmp(a));
        slowest.truncate(slowest.len().div_ceil(100));
        Stats {
            kind: m.kind,
            size: m.size,
            fps: m.frames.iter().rev().take_while(|(t, _)| recent(t)).count(),
            low: mean(slowest.into_iter()).map(|ms| 1000.0 / ms.max(0.001)),
            frame_ms: mean(m.frames.iter().rev().take_while(|(t, _)| recent(t)).map(|(_, ms)| *ms)),
            worst_ms: m.frames.iter().rev().take(BARS).map(|(_, ms)| *ms).reduce(f32::max),
            cpu: m.cpu,
            player_ms: mean(m.shown.iter().filter(|(t, _)| recent(t)).map(|(_, ms)| *ms)),
            skipped: m.skipped.iter().filter(|(t, _)| recent(t)).map(|(_, n)| n).sum(),
        }
    }

    /// The graph's bars in budgets, oldest first. A frame that is late
    /// already has a bar of its own, so a stall shows while it lasts.
    fn bars(&self) -> Vec<f32> {
        let m = self.inner.lock().unwrap();
        let late = m
            .last
            .filter(|_| m.kind != Kind::Screen)
            .map(|t| t.elapsed().as_secs_f32() * 1000.0)
            .filter(|ms| *ms > m.budget_ms * GRAPH_BUDGETS);
        let room = BARS - late.is_some() as usize;
        let skip = m.frames.len().saturating_sub(room);
        m.frames.iter().skip(skip).map(|(_, ms)| *ms).chain(late).map(|ms| ms / m.budget_ms).collect()
    }

    /// The thread that keeps the overlay going without the guest: the
    /// virtual CPUs' load, a redraw four times a second (`wake`; a guest
    /// that draws nothing wakes nobody, and its stall must still show),
    /// and `PLAYER_PERF`'s log line. Parked while the overlay is off.
    pub(crate) fn start_monitor(self: &Arc<Self>, qmp: Option<Arc<Qmp>>, wake: Arc<dyn Fn() + Send + Sync>) {
        let meter = self.clone();
        let thread = std::thread::Builder::new()
            .name("perf".into())
            .spawn(move || meter.monitor(qmp, wake))
            .expect("spawn the perf thread");
        *self.monitor.lock().unwrap() = Some(thread.thread().clone());
        // turned on between its first look and this
        thread.thread().unpark();
    }

    fn monitor(&self, qmp: Option<Arc<Qmp>>, wake: Arc<dyn Fn() + Send + Sync>) {
        let log = at_start();
        let mut cpus: Option<Vec<i64>> = None;
        let mut before: Option<(Instant, Vec<Option<Duration>>)> = None;
        let mut ticks = 0u32;
        loop {
            if !self.is_on() {
                before = None;
                std::thread::park();
                continue;
            }
            let cpus = cpus.get_or_insert_with(|| qmp.as_ref().map(|q| vcpu_threads(q)).unwrap_or_default());
            std::thread::sleep(Duration::from_millis(250));
            ticks += 1;
            if ticks % 2 == 0 && !cpus.is_empty() {
                let now = (Instant::now(), cpus.iter().map(|t| thread_time(*t)).collect::<Vec<_>>());
                if let Some((t, times)) = &before {
                    let wall = (now.0 - *t).as_secs_f32();
                    let load = times
                        .iter()
                        .zip(&now.1)
                        .filter_map(|(a, b)| Some(b.as_ref()?.saturating_sub(*a.as_ref()?).as_secs_f32() / wall * 100.0))
                        .reduce(f32::max);
                    self.inner.lock().unwrap().cpu = load.map(|l| l.min(100.0));
                }
                before = Some(now);
            }
            if log && ticks % 4 == 0 {
                eprintln!("[perf] {}", self.stats().log_line());
            }
            wake();
        }
    }
}

impl Inner {
    fn clear(&mut self) {
        self.last = None;
        self.frames.clear();
        self.pending = 0;
        self.skipped.clear();
        self.shown.clear();
    }
}

/// `PLAYER_PERF=1`: the overlay on from the start, and its figures logged
/// once a second.
pub fn at_start() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("PLAYER_PERF").is_ok_and(|v| v != "0"))
}

fn or_dash(v: Option<f32>, digits: usize) -> String {
    v.map_or("-".into(), |v| format!("{v:.digits$}"))
}

impl Stats {
    fn log_line(&self) -> String {
        format!(
            "source={:?} size={}x{} fps={} low={} frame={} worst={} cpu={} player={} skipped={}",
            self.kind,
            self.size.0,
            self.size.1,
            self.fps,
            or_dash(self.low, 0),
            or_dash(self.frame_ms, 1),
            or_dash(self.worst_ms, 1),
            or_dash(self.cpu, 0),
            or_dash(self.player_ms, 1),
            self.skipped
        )
    }

    /// The overlay's lines, each a left and a right part.
    fn lines(&self) -> [(String, String); 3] {
        let ms = |v| format!("{} ms", or_dash(v, 1));
        let rate = if self.kind == Kind::Screen {
            // no frame rate of the guest's: what the screen shows changing
            format!("{} updates/s", self.fps)
        } else {
            format!("{} FPS  1% low {}", self.fps, or_dash(self.low, 0))
        };
        let source = format!("{} {}x{}", self.kind.name(), self.size.0, self.size.1);
        let cpu = self.cpu.map_or(String::new(), |c| format!("CPU {c:.0}%"));
        [
            (rate, source),
            (ms(self.frame_ms), format!("worst {}", ms(self.worst_ms))),
            (cpu, format!("player {}  skipped {}", ms(self.player_ms), self.skipped)),
        ]
    }
}

/// The virtual CPUs' host threads. None under WHPX, where the guest runs in
/// the hypervisor and its time is no thread's.
fn vcpu_threads(qmp: &Qmp) -> Vec<i64> {
    let ask = |cmd| qmp.execute(cmd, serde_json::Value::Null);
    if !matches!(ask("query-accelerators"), Ok(v) if v["enabled"] != "whpx") {
        return Vec::new();
    }
    let cpus = ask("query-cpus-fast").unwrap_or_default();
    cpus.as_array().into_iter().flatten().filter_map(|c| c["thread-id"].as_i64()).collect()
}

/// The CPU time the thread has used.
#[cfg(windows)]
fn thread_time(id: i64) -> Option<Duration> {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
    use windows_sys::Win32::System::Threading::{GetThreadTimes, OpenThread, THREAD_QUERY_LIMITED_INFORMATION};
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: a query on a handle opened and closed here
    let ok = unsafe {
        let h = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, id as u32);
        if h == 0 {
            return None;
        }
        let ok = GetThreadTimes(h, &mut created, &mut exited, &mut kernel, &mut user);
        CloseHandle(h);
        ok
    };
    let ticks = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    (ok != 0).then(|| Duration::from_nanos((ticks(kernel) + ticks(user)) * 100))
}

#[cfg(target_os = "linux")]
fn thread_time(id: i64) -> Option<Duration> {
    let stat = std::fs::read_to_string(format!("/proc/self/task/{id}/stat")).ok()?;
    // utime and stime, fields 14 and 15; the name, field 2, may hold spaces
    let mut fields = stat.rsplit_once(')')?.1.split_whitespace().skip(11);
    let ticks = fields.next()?.parse::<u64>().ok()? + fields.next()?.parse::<u64>().ok()?;
    // SAFETY: no preconditions
    let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    Some(Duration::from_secs_f64(ticks as f64 / hz.max(1) as f64))
}

/// macOS: QEMU reports its process for a virtual CPU's thread there
/// (`qemu_get_thread_id`), so there is nothing to look up.
#[cfg(not(any(windows, target_os = "linux")))]
fn thread_time(_id: i64) -> Option<Duration> {
    None
}

// ---- the picture ----

/// QEMU's own VGA font (`ui/vgafont.c`, GPL-2.0-or-later), its glyphs 0x20
/// to 0x7E, 16 rows of 8 pixels each.
const FONT: &[u8; 95 * 16] = include_bytes!("vgafont.bin");
const PAD: usize = 8;
const LINE: usize = 18;
const BAR_W: usize = 2;
const GRAPH_H: usize = 60;
/// The overlay's size, before the screen's scale.
pub const WIDTH: usize = BARS * BAR_W + 2 * PAD;
pub const HEIGHT: usize = 3 * LINE + GRAPH_H + 3 * PAD;

// blended in linear light, where a little of a white desktop goes a long way
const BACK: [u8; 4] = [0, 0, 0, 236];
const GRAPH_BACK: [u8; 4] = [0, 0, 0, 250];
const TEXT: [u8; 4] = [255, 255, 255, 255];
const BUDGET: [u8; 4] = [200, 200, 200, 255];
const GOOD: [u8; 4] = [76, 230, 76, 255];
const LATE: [u8; 4] = [255, 204, 51, 255];
const BAD: [u8; 4] = [255, 64, 51, 255];

struct Canvas(Vec<u8>);

impl Canvas {
    fn fill(&mut self, x: usize, y: usize, w: usize, h: usize, c: [u8; 4]) {
        for row in y..(y + h).min(HEIGHT) {
            for col in x..(x + w).min(WIDTH) {
                let at = (row * WIDTH + col) * 4;
                self.0[at..at + 4].copy_from_slice(&c);
            }
        }
    }

    fn text(&mut self, x: usize, y: usize, s: &str) {
        for (i, ch) in s.bytes().enumerate() {
            let glyph = (ch.clamp(0x20, 0x7e) - 0x20) as usize * 16;
            for (row, bits) in FONT[glyph..glyph + 16].iter().enumerate() {
                for col in (0..8).filter(|col| bits & (0x80 >> col) != 0) {
                    self.fill(x + i * 8 + col, y + row, 1, 1, TEXT);
                }
            }
        }
    }
}

/// The overlay's painter, on the render thread: the graph at 30 Hz at most,
/// the figures four times a second, so they can be read.
#[derive(Default)]
pub(crate) struct Painter {
    painted: Option<Instant>,
    read: Option<Instant>,
    lines: [(String, String); 3],
}

impl Painter {
    /// The overlay's pixels (straight RGBA, `WIDTH` by `HEIGHT`), when it is
    /// time for new ones.
    pub(crate) fn paint(&mut self, meter: &Meter) -> Option<Vec<u8>> {
        let due = |t: Option<Instant>, ms| t.is_none_or(|t| t.elapsed() >= Duration::from_millis(ms));
        if !due(self.painted, 33) {
            return None;
        }
        self.painted = Some(Instant::now());
        if due(self.read, 240) {
            self.read = self.painted;
            self.lines = meter.stats().lines();
        }
        let mut c = Canvas(BACK.repeat(WIDTH * HEIGHT));
        for (i, (left, right)) in self.lines.iter().enumerate() {
            // the last line under the graph
            let y = PAD + i * LINE + if i == 2 { GRAPH_H + PAD } else { 0 };
            c.text(PAD, y, left);
            c.text(WIDTH.saturating_sub(PAD + right.len() * 8), y, right);
        }
        let top = PAD + 2 * LINE;
        c.fill(PAD, top, BARS * BAR_W, GRAPH_H, GRAPH_BACK);
        let bars = meter.bars();
        let first = BARS - bars.len();
        for (i, v) in bars.iter().enumerate() {
            let h = ((v / GRAPH_BUDGETS).min(1.0) * GRAPH_H as f32).round().max(1.0) as usize;
            let colour = match *v {
                v if v <= ON_BUDGET => GOOD,
                v if v <= 2.0 => LATE,
                _ => BAD,
            };
            c.fill(PAD + (first + i) * BAR_W, top + GRAPH_H - h, BAR_W, h, colour);
        }
        c.fill(PAD, top + GRAPH_H - (GRAPH_H as f32 / GRAPH_BUDGETS) as usize, BARS * BAR_W, 1, BUDGET);
        Some(c.0)
    }
}
