//! The PC speaker: a cone on two bits, channel 2 of the 8254 timer and
//! the data bit of port 0x61 (doc 20 §5.4).
//!
//! The wave is the AND of the two, so there are three ways a program of
//! the era made sound with it, and this plays all three from one model:
//!
//! * **a tone**: channel 2 in mode 3, a square wave the program sets up
//!   and leaves running (every beep, and Wolfenstein 3D's effects);
//! * **speech and samples**: channel 2 in mode 0 (or 1), a one-shot whose
//!   length is written for each sample at 8-20 kHz, so the cone follows
//!   the pulse width (RealSound, Pinball Fantasies);
//! * **the data bit by hand**, with the timer's gate closed.
//!
//! The last two are nothing but *when* each write happened, so every
//! write carries the guest's clock and becomes an edge at that instant,
//! rather than a state the audio callback samples a hundred times a
//! second. An edge is drawn band-limited (a windowed sinc step), which is
//! what keeps a 16 kHz carrier from folding down into the speech.

/// The 8254's input clock, in Hz.
const PIT_HZ: f64 = 1_193_182.0;

/// An edge's length in samples, and how finely its position is resolved.
const TAPS: usize = 24;
const PHASES: usize = 256;

/// Samples drawn and not yet taken: ⅔ of a second at 48 kHz.
const RING: usize = 1 << 15;

/// The level of a cone driven high, before the filters. Half of full
/// scale from low to high, what QEMU's own model plays at: a square wave
/// is loud for its amplitude, and this one meets the sound card's in the
/// mixer.
const SWING: f64 = 0.5;

/// What a two-inch paper cone in a steel case passes. Below it is the
/// one-sided drive's own offset, above it the carrier of the sample
/// players, which nobody was meant to hear.
const LOW_CUT_HZ: f64 = 100.0;
const HIGH_CUT_HZ: f64 = 5_000.0;

/// How far behind the guest's clock the output starts out. Callbacks come
/// from the main loop's timer, late by however long it slept, and the
/// player's driver asks for more than has passed while it fills its own
/// buffer (embed/embedaudio.c). Where this is not enough the output falls
/// further behind, a step at a time, and stays there, up to the most.
const CUSHION_S: f64 = 0.030;
const CUSHION_STEP_S: f64 = 0.02;
const CUSHION_MAX_S: f64 = 0.06;

/// Further behind than the cushion by this much, the output jumps instead
/// of drifting back.
const RESYNC_S: f64 = 0.1;

/// A sample player's stream (`Stream`): its samples are this far apart at
/// most, and are played this much later than they were written. In a DOS
/// box Windows 98 takes the processor away for up to 10 ms at a time.
const STREAM_GAP_NS: f64 = 400_000.0;
const STREAM_DELAY_NS: f64 = 15_000_000.0;
/// The same for the data bit by hand (`Beat`).
const BEAT_DELAY_NS: f64 = 15_000_000.0;

/// The distance may be off by this much before anything is done about it,
/// and beyond it this share of the excess a second is taken back. Hosts
/// differ in how much they ask for at a time, and that must not be heard
/// as pitch.
const SLACK_S: f64 = 0.025;
const FOLLOW: f64 = 0.1;

/// The most the output rate is bent to follow the guest's clock: 0.3 %,
/// a twentieth of a semitone.
const MAX_BEND: f64 = 0.003;

/// Silence this long ends the sound, and the device stops its voice.
const QUIET_S: f64 = 0.25;

/// What channel 2's output does next.
#[derive(Clone, Copy, PartialEq)]
enum Next {
    /// Nothing until it is written to or its gate moves.
    Hold,
    /// It flips after this many clocks of the timer.
    Flip(f64),
}

/// Channel 2 of the 8254, as far as its output pin shows.
struct Channel {
    mode: u8,
    gate: bool,
    /// The count in force, and one written while a square wave runs,
    /// which the chip takes at the end of the half cycle it is in.
    count: u32,
    pending: Option<u32>,
    loaded: bool,
    out: bool,
    next: Next,
}

impl Channel {
    fn new() -> Channel {
        // What the PIT's reset leaves: a square wave of the longest
        // count, its gate closed.
        Channel { mode: 3, gate: false, count: 0x10000, pending: None, loaded: true, out: true, next: Next::Hold }
    }

    fn periodic(&self) -> bool {
        matches!(self.mode, 2 | 3)
    }

    /// The square wave's two halves: the chip gives an odd count's extra
    /// clock to the high one.
    fn half(&self, high: bool) -> f64 {
        if high { self.count.div_ceil(2) as f64 } else { (self.count / 2) as f64 }
    }

    fn start(&mut self) {
        self.out = true;
        self.next = match self.mode {
            3 if self.count >= 2 => Next::Flip(self.half(true)),
            2 if self.count >= 2 => Next::Flip((self.count - 1) as f64),
            _ => Next::Hold,
        };
    }

    fn control(&mut self, mode: u8) {
        // The mode field is three bits and 6 and 7 are 2 and 3 again.
        self.mode = if mode & 7 > 5 { mode & 3 } else { mode & 7 };
        self.loaded = false;
        self.pending = None;
        self.next = Next::Hold;
        // A one-shot waits low, everything else high.
        self.out = self.mode != 0;
    }

    fn load(&mut self, count: u32) {
        let count = if count == 0 { 0x10000 } else { count };
        if self.periodic() && self.loaded && self.next != Next::Hold {
            self.pending = Some(count);
            return;
        }
        self.count = count;
        self.loaded = true;
        match self.mode {
            0 => {
                self.out = false;
                self.next = Next::Flip(count as f64);
            }
            2 | 3 if self.gate => self.start(),
            4 => {
                self.out = true;
                self.next = Next::Flip(count as f64);
            }
            // 1 and 5 wait for the gate, 2 and 3 for it to open
            _ => {}
        }
    }

    fn set_gate(&mut self, gate: bool) {
        let rising = gate && !self.gate;
        self.gate = gate;
        if !self.loaded {
            return;
        }
        match self.mode {
            1 | 5 if rising => {
                self.out = self.mode == 5;
                self.next = Next::Flip(self.count as f64);
            }
            2 | 3 if rising => {
                self.count = self.pending.take().unwrap_or(self.count);
                self.start();
            }
            2 | 3 if !gate => {
                // A closed gate stops the wave with the pin high, which is
                // what leaves the data bit to drive the cone alone.
                self.out = true;
                self.next = Next::Hold;
            }
            _ => {}
        }
    }

    /// Whether time moves the counter now: a closed gate stops 0 and 4
    /// where they are.
    fn counting(&self) -> bool {
        self.gate || !matches!(self.mode, 0 | 4)
    }

    /// The output has reached its next edge.
    fn flip(&mut self) {
        self.out = !self.out;
        self.next = match self.mode {
            2 | 3 => {
                if let Some(count) = self.pending.take() {
                    self.count = count;
                }
                if self.count < 2 {
                    self.out = true;
                    Next::Hold
                } else if self.mode == 3 {
                    Next::Flip(self.half(self.out))
                } else {
                    // mode 2 is low for one clock of each period
                    Next::Flip(if self.out { (self.count - 1) as f64 } else { 1.0 })
                }
            }
            // the strobe: low for one clock, then done
            4 | 5 if !self.out => Next::Flip(1.0),
            _ => Next::Hold,
        };
    }
}

/// The one-shot counts of a sample player, put back on the even spacing
/// they were meant to have. The guest writes them on time by its own clock,
/// but its CPU is a thread that waits a fraction of a millisecond, some
/// tens of times a second, for whatever else QEMU is doing, and catches up
/// after. A pulse that comes late by ten of its fellows is a tick.
struct Stream {
    /// Samples since it began; 0 = none is running.
    n: u32,
    last: f64,
    first: f64,
    /// The spacing found, and where the last sample was put.
    period: f64,
    at: f64,
    /// Times the spacing had to be found again: a program whose writes are
    /// not a stream is played as it writes.
    lost: u32,
}

impl Stream {
    fn new() -> Stream {
        Stream { n: 0, last: 0.0, first: 0.0, period: 0.0, at: 0.0, lost: 0 }
    }

    /// When the count written at `t` is to be heard.
    fn place(&mut self, t: f64) -> f64 {
        let gap = t - self.last;
        self.last = t;
        if self.n == 0 || gap > STREAM_DELAY_NS * 2.0 {
            self.lost = 0;
        }
        if self.n == 0 || gap > STREAM_DELAY_NS {
            self.n = 1;
            self.first = t;
            self.at = t + STREAM_DELAY_NS;
            return self.at;
        }
        if self.lost > 4 {
            return t + STREAM_DELAY_NS;
        }
        self.n = self.n.saturating_add(1);
        if self.n <= 64 {
            // the mean so far
            self.period = (t - self.first) / (self.n - 1) as f64;
            self.at = self.at.max(self.first + STREAM_DELAY_NS + self.period * (self.n - 1) as f64);
        } else {
            // A loop that follows the guest's average. Its error is cut off
            // at a quarter sample, so a hiccup hardly moves it.
            self.at += self.period;
            let err = t + STREAM_DELAY_NS - self.at;
            if err.abs() > STREAM_DELAY_NS * 0.8 {
                self.n = 1;
                self.first = t;
                self.at = t + STREAM_DELAY_NS;
                self.lost += 1;
                return self.at;
            }
            let err = err.clamp(-self.period / 4.0, self.period / 4.0);
            self.at += err / 64.0;
            self.period += err / 16384.0;
        }
        if self.period > STREAM_GAP_NS {
            return t;
        }
        self.at
    }
}

/// The data bit turned over by hand, with the same hiccups taken out. There
/// is no stream to average here, only notes, so what a late turn was shows
/// only in what follows. A CPU that was held up catches up: the next turns
/// come at once, each less late than the last, however long it was. One a
/// little late may also stay late, from a program that counts from its last
/// turn. If it was the next note after all, the turn after it is later
/// still, and one half cycle has had the length of the last note's.
struct Beat {
    /// Where the last turn was put on the pace, and when it was made.
    last: f64,
    wrote: f64,
    period: f64,
    /// Turns on the pace so far, and ones put back on it in a row, the last
    /// of them this late.
    even: u32,
    moved: u32,
    late: f64,
}

impl Beat {
    const ON_TIME_NS: f64 = 10_000.0;
    /// The latest a turn may be and still have been held up: less than
    /// `BEAT_DELAY_NS`, or its place has been played already.
    const HELD_UP_NS: f64 = 13_000_000.0;
    /// The latest one that may stay so.
    const STAYS_NS: f64 = 1_000_000.0;

    fn new() -> Beat {
        Beat { last: 0.0, wrote: 0.0, period: 0.0, even: 0, moved: 0, late: 0.0 }
    }

    /// When the turn made at `t` is to be heard.
    fn place(&mut self, t: f64) -> f64 {
        let due = self.last + self.period;
        let late = t - due;
        let held_up = self.even >= 3
            && late > 0.0
            && late < Self::HELD_UP_NS
            && (self.moved == 0
                || late < self.late - Self::ON_TIME_NS
                || (self.moved < 8 && late < Self::STAYS_NS && late <= self.late + Self::ON_TIME_NS));
        if late.abs() <= Self::ON_TIME_NS {
            self.even += 1;
            self.moved = 0;
            self.period += late / 16.0;
            self.last = t;
        } else if held_up {
            self.moved += 1;
            self.late = late;
            self.last = due;
        } else {
            self.even = 0;
            self.moved = 0;
            self.period = t - self.wrote;
            self.last = t;
        }
        self.wrote = t;
        self.last + BEAT_DELAY_NS
    }
}

pub struct Speaker {
    /// `LIBSYNTH_SPK_LOG=<file>`: every write, `<guest ns> <what>`, what
    /// being `m<mode>`, `n<count>` or `p<gate><data>`. The guest's clock and
    /// not the host's, unlike the other captures, and written out only when
    /// a sound ends: at 16000 writes a second a slower log would be heard.
    log: Option<std::io::BufWriter<std::fs::File>>,
    rate: f64,
    ch: Channel,
    data: bool,

    /// Guest time everything up to here has been drawn for.
    now_ns: Option<i64>,
    stream: Stream,
    beat: Beat,
    /// How far behind the output runs, in samples: `CUSHION_S`, and what
    /// the host has turned out to need.
    cushion: f64,
    /// Samples per second of guest time, bent to hold the cushion.
    bend: f64,
    err: f64,

    /// The edges, as impulses: the output is their running sum. `read` and
    /// `pos` are absolute sample numbers.
    ring: Vec<f32>,
    kernel: Vec<f32>,
    read: u64,
    pos: u64,
    frac: f64,
    sum: f64,
    level: f64,

    /// The filters' memories.
    hp: (f64, f64),
    hp_a: f64,
    lp: [[f64; 3]; 2],
    lp_z: [(f64, f64); 2],

    /// Silence still owed before the first sample of a new sound: the
    /// cushion, laid down once.
    lead: usize,
    primed: bool,
    playing: bool,
    last_edge: u64,
}

impl Speaker {
    pub fn new(rate: u32) -> Speaker {
        let rate = if rate == 0 { 48_000 } else { rate } as f64;
        // A four-pole Butterworth low-pass, as two sections (the bilinear
        // transform): an 8 kHz carrier comes out 16 dB down.
        let k = (std::f64::consts::PI * (HIGH_CUT_HZ / rate).min(0.45)).tan();
        let section = |q: f64| {
            let n = 1.0 / (1.0 + k / q + k * k);
            [k * k * n, 2.0 * (k * k - 1.0) * n, (1.0 - k / q + k * k) * n]
        };
        Speaker {
            log: std::env::var_os("LIBSYNTH_SPK_LOG")
                .and_then(|p| std::fs::File::create(p).ok())
                .map(|f| std::io::BufWriter::with_capacity(1 << 20, f)),
            rate,
            ch: Channel::new(),
            data: false,
            now_ns: None,
            stream: Stream::new(),
            beat: Beat::new(),
            cushion: CUSHION_S * rate,
            bend: 1.0,
            err: 0.0,
            ring: vec![0.0; RING],
            kernel: kernel(),
            read: 0,
            pos: 0,
            frac: 0.0,
            sum: 0.0,
            level: 0.0,
            hp: (0.0, 0.0),
            hp_a: (-2.0 * std::f64::consts::PI * LOW_CUT_HZ / rate).exp(),
            lp: [section(0.541_196_1), section(1.306_563)],
            lp_z: [(0.0, 0.0); 2],
            lead: 0,
            primed: false,
            playing: false,
            last_edge: 0,
        }
    }

    /// A control word for channel 2: its mode, 0-5.
    pub fn control(&mut self, now_ns: i64, mode: u8) {
        self.note(now_ns, format_args!("m{mode}"));
        self.event(now_ns, |s| s.ch.control(mode));
    }

    /// A complete count written to channel 2; 0 is 65536.
    pub fn count(&mut self, now_ns: i64, count: u32) {
        self.note(now_ns, format_args!("n{count}"));
        let at = if self.ch.mode == 0 { self.stream.place(now_ns as f64) as i64 } else { now_ns };
        self.event(at, |s| s.ch.load(count));
    }

    /// Port 0x61's two low bits.
    pub fn port(&mut self, now_ns: i64, gate: bool, data: bool) {
        self.note(now_ns, format_args!("p{}{}", gate as u8, data as u8));
        let by_hand = !gate && !self.ch.gate && data != self.data;
        let at = if by_hand { self.beat.place(now_ns as f64) as i64 } else { now_ns };
        self.event(at, |s| {
            if gate != s.ch.gate {
                s.ch.set_gate(gate);
            }
            s.data = data;
        });
    }

    fn note(&mut self, now_ns: i64, what: std::fmt::Arguments) {
        use std::io::Write;
        if let Some(log) = self.log.as_mut() {
            let _ = writeln!(log, "{now_ns} {what}");
        }
    }

    /// Whether there is anything to hear, now or on its way. The device
    /// runs its voice for exactly this long.
    pub fn playing(&self) -> bool {
        self.playing
    }

    /// Back to power-on, at once.
    pub fn reset(&mut self) {
        self.ch = Channel::new();
        self.data = false;
        self.now_ns = None;
        self.stream = Stream::new();
        self.playing = false;
        self.level = 0.0;
        self.rest();
    }

    /// Render mono samples, up to `now_ns` on the guest's clock.
    pub fn render(&mut self, now_ns: i64, out: &mut [i16]) {
        if !self.playing {
            out.fill(0);
            return;
        }
        self.advance(now_ns);
        self.make_room();
        let have = self.drawn();
        if !self.primed {
            // The first block is as long as the host's buffer is deep, and
            // the sound is younger than that: silence first, then the sound
            // from its beginning. What is drawn past the guest's clock (a
            // write placed later than it was made) is no cushion: a held-up
            // CPU stops it first.
            self.primed = true;
            self.cushion = (self.cushion * 0.9).max(CUSHION_S * self.rate);
            let have = have - self.early(now_ns);
            self.lead = (out.len() as f64 + self.cushion - have).max(0.0) as usize;
        }
        let lead = self.lead.min(out.len());
        self.lead -= lead;
        out[..lead].fill(0);

        let want = out.len() - lead;
        let short = want as f64 - self.drawn();
        if short > 0.0 {
            // The host wants more than the guest has lived. Whatever is
            // sounding goes on (a tone keeps its pitch and its phase), and
            // the guest's next write lands that much later. The time is
            // not taken back from what follows: a host that asks early
            // once does it again, and a sample squeezed in every block is
            // noise. The output is further behind from here on, and by a
            // step more than was asked for: a driver that wants more now
            // goes on wanting it for a while, and that is one break
            // rather than one in every block.
            let room = (CUSHION_MAX_S * self.rate - self.cushion).max(0.0);
            let more = short + (CUSHION_STEP_S * self.rate).min((room - short).max(0.0));
            self.run(more);
            self.cushion += more.min(room);
            // `run` adds up fractions, and on a sample's boundary the last
            // bit of one decides whether that sample is reached.
            let need = self.read + want as u64;
            if self.pos < need {
                self.pos = need;
                self.frac = 0.0;
            }
        }
        for s in &mut out[lead..] {
            *s = self.take();
        }
        self.steer(now_ns);

        let quiet = self.pos.saturating_sub(self.last_edge) as f64 > QUIET_S * self.rate;
        if quiet && !self.pending_edge() && self.lead == 0 {
            self.playing = false;
            if let Some(log) = self.log.as_mut() {
                let _ = std::io::Write::flush(log);
            }
        }
    }

    /// Samples drawn and not yet taken.
    fn drawn(&self) -> f64 {
        self.pos.saturating_sub(self.read) as f64
    }

    /// Samples drawn past the guest's clock.
    fn early(&self, now_ns: i64) -> f64 {
        (self.now_ns.unwrap_or(now_ns) - now_ns) as f64 * 1e-9 * self.rate
    }

    /// Keep the output `cushion` samples behind the guest's clock. The two
    /// clocks are different crystals, so without this the distance grows
    /// or shrinks for as long as the sound lasts.
    fn steer(&mut self, now_ns: i64) {
        let cushion = self.cushion + self.early(now_ns);
        let err = self.drawn() + self.lead as f64 - cushion;
        self.err += (err - self.err) * 0.05;
        let slack = SLACK_S * self.rate;
        let excess = self.err - self.err.clamp(-slack, slack);
        self.bend = 1.0 - (excess / self.rate * FOLLOW).clamp(-MAX_BEND, MAX_BEND);
        let have = self.drawn();
        if have > RESYNC_S * self.rate + cushion {
            for _ in 0..((have - cushion) as u64).min(RING as u64) {
                self.drop_one();
            }
            self.err = 0.0;
        }
    }

    fn event(&mut self, now_ns: i64, change: impl FnOnce(&mut Speaker)) {
        self.advance(now_ns);
        if !self.playing {
            self.rest();
        }
        change(self);
        self.edge();
        if !self.playing && (self.pos <= self.last_edge || self.pending_edge()) {
            self.playing = true;
        }
    }

    /// Whether an edge the cone will follow is on its way by itself.
    fn pending_edge(&self) -> bool {
        self.data && self.ch.counting() && !self.ultrasonic() && self.ch.next != Next::Hold
    }

    /// An empty output, settled at the level the cone is at.
    fn rest(&mut self) {
        self.ring.fill(0.0);
        // one past `last_edge`, so that an edge drawn next is told from none
        self.last_edge = 0;
        self.pos = 1;
        self.read = 1;
        self.frac = 0.0;
        self.sum = self.level;
        self.hp = (self.level * SWING, 0.0);
        self.lp_z = [(0.0, 0.0); 2];
        self.bend = 1.0;
        self.err = 0.0;
        self.lead = 0;
        self.primed = false;
    }

    /// Bring the wave up to the guest's clock.
    fn advance(&mut self, now_ns: i64) {
        // The device may date a write later than the guest's clock (it
        // plays an interrupt-driven sample with a delay, to even out the
        // interrupts), so what is drawn can be ahead of `render`'s clock.
        // It never goes back.
        let last = self.now_ns.unwrap_or(now_ns);
        if now_ns < last {
            return;
        }
        self.now_ns = Some(now_ns);
        // Half a second is more than the ring holds; a guest that wrote
        // nothing for longer has nothing in between worth drawing.
        let dt = now_ns.saturating_sub(last).clamp(0, 500_000_000);
        let samples = dt as f64 * 1e-9 * self.rate * self.bend;
        if samples > 0.0 {
            self.run(samples);
        }
    }

    /// Draw `samples` more of whatever the channel is doing.
    fn run(&mut self, samples: f64) {
        let per_clock = self.rate / PIT_HZ;
        let mut clocks = samples / per_clock;
        if self.ch.counting() && !self.ultrasonic() {
            while let Next::Flip(left) = self.ch.next {
                if left > clocks {
                    self.ch.next = Next::Flip(left - clocks);
                    break;
                }
                self.step(left * per_clock);
                clocks -= left;
                self.ch.flip();
                self.edge();
                if self.ultrasonic() {
                    break;
                }
            }
        }
        self.step(clocks * per_clock);
    }

    fn step(&mut self, samples: f64) {
        let at = self.frac + samples;
        let whole = at.floor();
        self.pos += whole as u64;
        self.frac = at - whole;
    }

    /// A wave too fast to hear, which is how some programs switch the
    /// speaker off: its average, rather than a million edges a second.
    fn ultrasonic(&self) -> bool {
        self.ch.periodic()
            && self.ch.gate
            && self.ch.next != Next::Hold
            && (self.ch.count as f64) < 2.0 * PIT_HZ / self.rate
    }

    /// Where the cone is driven to, 0 to 1.
    fn target(&mut self) -> f64 {
        if !self.data {
            return 0.0;
        }
        if self.ultrasonic() {
            // Its edges are not followed, so a new count has no half cycle
            // to wait for.
            if let Some(count) = self.ch.pending.take() {
                self.ch.count = count;
                self.ch.start();
                return self.target();
            }
            let n = self.ch.count as f64;
            return if self.ch.mode == 3 { self.ch.half(true) / n } else { (n - 1.0) / n };
        }
        if self.ch.out { 1.0 } else { 0.0 }
    }

    /// If the cone's level has changed, draw the change here.
    fn edge(&mut self) {
        let target = self.target();
        let delta = target - self.level;
        if delta == 0.0 {
            return;
        }
        self.level = target;
        self.make_room();
        let phase = (self.frac * PHASES as f64) as usize;
        let taps = &self.kernel[phase * TAPS..(phase + 1) * TAPS];
        for (i, k) in taps.iter().enumerate() {
            self.ring[(self.pos as usize + i) % RING] += (delta * *k as f64) as f32;
        }
        self.last_edge = self.pos;
    }

    /// Nobody is taking the output (a host with no sound device): the
    /// oldest goes.
    fn make_room(&mut self) {
        while self.pos + TAPS as u64 > self.read + RING as u64 {
            self.drop_one();
        }
    }

    fn drop_one(&mut self) {
        let cell = &mut self.ring[self.read as usize % RING];
        self.sum += *cell as f64;
        *cell = 0.0;
        self.read += 1;
    }

    /// The next sample, through the cone's two filters.
    fn take(&mut self) -> i16 {
        self.drop_one();
        let x = self.sum * SWING;
        let y = self.hp_a * (self.hp.1 + x - self.hp.0);
        self.hp = (x, y);
        let mut v = y;
        for (&[b, a1, a2], z) in self.lp.iter().zip(&mut self.lp_z) {
            let w = b * v + z.0;
            *z = (2.0 * b * v - a1 * w + z.1, b * v - a2 * w);
            v = w;
        }
        crate::clip(v as f32)
    }
}

/// The band-limited step's derivative at each sub-sample position: a sinc
/// cut below half the sample rate, under a Blackman window, each phase
/// normalised so that an edge moves the output by exactly its height.
fn kernel() -> Vec<f32> {
    use std::f64::consts::PI;
    let mut all = Vec::with_capacity(PHASES * TAPS);
    let half = TAPS as f64 / 2.0;
    for phase in 0..PHASES {
        let at = (phase as f64 + 0.5) / PHASES as f64;
        let taps: Vec<f64> = (0..TAPS)
            .map(|i| {
                let x = i as f64 + 1.0 - at - half;
                let sinc = if x == 0.0 { 1.0 } else { (PI * 0.8 * x).sin() / (PI * 0.8 * x) };
                let w = PI * (x / half);
                sinc * (0.42 + 0.5 * w.cos() + 0.08 * (2.0 * w).cos())
            })
            .collect();
        let sum: f64 = taps.iter().sum();
        all.extend(taps.iter().map(|t| (t / sum) as f32));
    }
    all
}
