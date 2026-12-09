//! Sample-clock arpeggiator (Prompt 15). Fixed held-note pool (max 256) and
//! ordering indices, fractional sample accumulator anchored to host tempo
//! (fallback 120), sample-accurate generated note-on/off, bounded traversal.
//! No heap, no GUI timers, no unbounded sorting in the callback.

use crate::engine::Origin;

pub const ARP_MAX: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArpDir { Up, Down, UpDown, AsPlayed }

#[derive(Clone, Copy, Debug, Default)]
pub struct ArpHeld {
    pub active: bool,
    pub key: u8,
    pub channel: u8,
    pub velocity: f32,
    pub origin: Origin,
    pub id: Option<i32>,
    pub token: u64,
    pub seq: u32,
}

/// One generated arp event for the current sample (engine applies it).
#[derive(Clone, Copy, Debug, Default)]
pub struct ArpStep {
    pub on: Option<(u8, u8, f32, u64)>, // key, channel, velocity, generated token
    pub off: Option<u64>,               // generated token to release
}

pub struct Arp {
    pool: [ArpHeld; ARP_MAX],
    len: usize,
    sorted: [u16; ARP_MAX], // indices into pool, ascending key (tie: seq)
    seq_counter: u32,
    accum: f64,
    pos: usize,
    off_in: i64,
    gen_token: u64,
    gen_active: bool,
    last_key: u8,
    last_ch: u8,
    was_on: bool,
    /// P14: swing 0..0.5 (off-beat step lengthening) + latch (hold after release).
    swing: f32,
    latch: bool,
    parity: usize,
}

impl Arp {
    pub fn new() -> Self {
        Self {
            pool: [ArpHeld::default(); ARP_MAX],
            len: 0,
            sorted: [0; ARP_MAX],
            seq_counter: 0,
            accum: 0.0,
            pos: 0,
            off_in: 0,
            gen_token: 0,
            gen_active: false,
            last_key: 0,
            last_ch: 0,
            was_on: false,
            swing: 0.0,
            latch: false,
            parity: 0,
        }
    }
    /// P14: set swing (0..0.5) and latch (hold notes after key release).
    pub fn set_swing_latch(&mut self, swing: f32, latch: bool) {
        self.swing = swing.clamp(0.0, 0.5);
        self.latch = latch;
    }
    pub fn reset(&mut self) {
        self.len = 0;
        self.accum = 0.0;
        self.pos = 0;
        self.off_in = 0;
        self.gen_active = false;
        self.was_on = false;
        for p in self.pool.iter_mut() { p.active = false; }
    }
    pub fn held_count(&self) -> usize { self.len }

    fn rebuild_sorted(&mut self) {
        // bounded insertion sort over active pool (<=256), ascending key then seq
        let mut idx: [u16; ARP_MAX] = [0; ARP_MAX];
        let mut n = 0;
        for i in 0..ARP_MAX {
            if self.pool[i].active {
                let mut j = n;
                while j > 0 {
                    let prev = &self.pool[idx[j - 1] as usize];
                    let cur = &self.pool[i];
                    if (prev.key, prev.seq) > (cur.key, cur.seq) {
                        idx[j] = idx[j - 1];
                        j -= 1;
                    } else { break; }
                }
                idx[j] = i as u16;
                n += 1;
            }
        }
        self.sorted = idx;
        self.len = n;
    }

    /// Hold an incoming note (Host/Device/UI). Overflow policy: ignore newest
    /// beyond ARP_MAX (bounded, documented). Returns false if dropped.
    pub fn hold(&mut self, key: u8, channel: u8, velocity: f32, origin: Origin, id: Option<i32>, token: u64) -> bool {
        if key > 127 { return false; }
        if self.len >= ARP_MAX { return false; }
        // find free slot
        let slot = match self.pool.iter().position(|p| !p.active) {
            Some(s) => s,
            None => return false,
        };
        self.seq_counter = self.seq_counter.wrapping_add(1);
        self.pool[slot] = ArpHeld { active: true, key, channel, velocity, origin, id, token, seq: self.seq_counter };
        self.rebuild_sorted();
        true
    }

    /// Remove a held note by identity. Returns true if the pool became empty.
    /// P14: when latch is on, notes are held after key release (until arp off).
    pub fn release(&mut self, key: Option<u8>, channel: Option<u8>, id: Option<i32>, origin: Option<Origin>) -> bool {
        if self.latch {
            return self.len == 0;
        }
        for p in self.pool.iter_mut() {
            if p.active
                && key.is_none_or(|k| k == p.key)
                && channel.is_none_or(|c| c == p.channel)
                && id.is_none_or(|i| Some(i) == p.id)
                && origin.is_none_or(|o| o == p.origin)
            {
                p.active = false;
            }
        }
        self.rebuild_sorted();
        self.len == 0
    }

    pub fn clear(&mut self) {
        for p in self.pool.iter_mut() { p.active = false; }
        self.len = 0;
        self.pos = 0;
    }

    /// Sequence length = held notes × octaves.
    fn seq_len(&self, oct: usize) -> usize { self.len * oct.max(1) }

    /// Key at a sequence position for the given direction (bounded walk).
    fn key_at(&self, pos: usize, dir: ArpDir, oct: usize) -> Option<(u8, u8, f32)> {
        if self.len == 0 { return None; }
        let oct = oct.max(1);
        let n = self.len;
        let (octave, pool_idx) = match dir {
            ArpDir::Up => (pos / n, self.sorted[pos % n] as usize),
            ArpDir::Down => (pos / n, self.sorted[n - 1 - (pos % n)] as usize),
            ArpDir::AsPlayed => {
                let mut order: [u16; ARP_MAX] = [0; ARP_MAX];
                let mut m = 0;
                for i in 0..ARP_MAX { if self.pool[i].active { order[m] = i as u16; m += 1; } }
                for a in 1..m {
                    let mut b = a;
                    while b > 0 && self.pool[order[b - 1] as usize].seq > self.pool[order[b] as usize].seq {
                        order.swap(b - 1, b); b -= 1;
                    }
                }
                (pos / n, order[pos % n] as usize)
            }
            ArpDir::UpDown => {
                if n == 1 { (pos / 1, self.sorted[0] as usize) }
                else {
                    let period = 2 * n - 2;
                    let octave = pos / period;
                    let p = pos % period;
                    let ii = if p < n { p } else { period - p };
                    (octave, self.sorted[ii] as usize)
                }
            }
        };
        if octave >= oct { return None; }
        let h = &self.pool[pool_idx];
        let key = h.key as i32 + 12 * octave as i32;
        if key > 127 { return None; }
        Some((key as u8, h.channel, h.velocity))
    }

    /// Advance one sample. Returns generated on/off events for this sample.
    pub fn advance(&mut self, on: bool, dir: ArpDir, div: u32, oct: usize, gate: f32, tempo: f32, rate: f32, mode: u8, pattern: &[u32; 16]) -> ArpStep {
        let mut step = ArpStep::default();
        if !on {
            if self.was_on {
                // transition off: release generated voice, clear pool
                if self.gen_active { step.off = Some(self.gen_token); self.gen_active = false; }
                self.clear();
                self.was_on = false;
            }
            return step;
        }
        if !self.was_on {
            // transition on: reset clock
            self.accum = 0.0; self.pos = 0; self.off_in = 0; self.was_on = true;
        }
        if mode == 0 && self.len == 0 {
            if self.gen_active { step.off = Some(self.gen_token); self.gen_active = false; }
            return step;
        }
        let beats = 4.0 / div.max(1) as f64;
        let base = (60.0 / tempo.max(1.0) as f64) * beats * rate as f64;
        // P14: swing lengthens even steps, shortens odd (off-beat shuffle).
        let swing_factor = if self.parity % 2 == 0 { 1.0 + self.swing as f64 } else { 1.0 - self.swing as f64 };
        let interval = base * swing_factor;
        if interval <= 0.0 { return step; }
        // gate-off countdown
        if self.off_in > 0 {
            self.off_in -= 1;
            if self.off_in == 0 && self.gen_active {
                step.off = Some(self.gen_token);
                self.gen_active = false;
            }
        }
        self.accum += 1.0;
        if self.accum >= interval {
            self.accum -= interval;
            self.parity = self.parity.wrapping_add(1);
            if mode == 1 {
                // 16-step pattern piano-roll mode
                let p = pattern[self.pos % 16];
                if p & 1 != 0 {
                    let note = ((p >> 1) & 0x7f) as u8;
                    let mut vel = ((p >> 8) & 0xff) as f32 / 255.0;
                    if vel <= 0.0 { vel = 1.0; }
                    if self.gen_active { step.off = Some(self.gen_token); }
                    self.gen_token = self.gen_token.wrapping_add(1);
                    self.gen_active = true;
                    self.last_key = note; self.last_ch = 0;
                    step.on = Some((note, 0, vel, self.gen_token));
                    self.off_in = ((gate.clamp(0.05, 0.95) as f64) * interval) as i64;
                    if self.off_in < 1 { self.off_in = 1; }
                }
                self.pos = (self.pos + 1) % 16;
                return step;
            }
            let seq_len = self.seq_len(oct);
            let dir_len = if dir == ArpDir::UpDown && self.len > 1 { (2 * self.len - 2) * oct.max(1) } else { seq_len };
            let dir_len = dir_len.max(1);
            if let Some((key, ch, vel)) = self.key_at(self.pos, dir, oct) {
                // release previous generated note immediately (mono arp)
                if self.gen_active { step.off = Some(self.gen_token); }
                self.gen_token = self.gen_token.wrapping_add(1);
                self.gen_active = true;
                self.last_key = key; self.last_ch = ch;
                step.on = Some((key, ch, vel, self.gen_token));
                self.off_in = ((gate.clamp(0.05, 0.95) as f64) * interval) as i64;
                if self.off_in < 1 { self.off_in = 1; }
            }
            self.pos = (self.pos + 1) % dir_len;
        }
        step
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn hold(a: &mut Arp, keys: &[u8]) {
        for (i, &k) in keys.iter().enumerate() {
            a.hold(k, 0, 1.0, Origin::Host, None, i as u64);
        }
    }
    // collect generated note-on keys over n samples
    fn run(a: &mut Arp, dir: ArpDir, div: u32, oct: usize, gate: f32, n: usize) -> Vec<u8> {
        let mut out = Vec::new();
        for _ in 0..n {
            let s = a.advance(true, dir, div, oct, gate, 120.0, 48000.0, 0, &[0u32;16]);
            if let Some((k, _, _, _)) = s.on { out.push(k); }
        }
        out
    }

    #[test]
    fn up_down_updown_asplayed_order() {
        let mut a = Arp::new(); hold(&mut a, &[60, 64, 67]);
        // 1/8 at 120 = 12000 samples/step; run 4 steps
        let up = run(&mut a, ArpDir::Up, 8, 1, 0.5, 48000);
        assert_eq!(&up[..4], &[60, 64, 67, 60]);
        let mut b = Arp::new(); hold(&mut b, &[60, 64, 67]);
        let down = run(&mut b, ArpDir::Down, 8, 1, 0.5, 48000);
        assert_eq!(&down[..4], &[67, 64, 60, 67]);
        let mut c = Arp::new(); hold(&mut c, &[60, 64, 67]);
        let ud = run(&mut c, ArpDir::UpDown, 8, 1, 0.5, 60000);
        assert_eq!(&ud[..5], &[60, 64, 67, 64, 60]); // no double endpoints
        let mut d = Arp::new(); hold(&mut d, &[67, 60, 64]); // insertion order
        let ap = run(&mut d, ArpDir::AsPlayed, 8, 1, 0.5, 48000);
        assert_eq!(&ap[..4], &[67, 60, 64, 67]);
    }

    #[test]
    fn octaves_traverse() {
        let mut a = Arp::new(); hold(&mut a, &[60, 64]);
        let up = run(&mut a, ArpDir::Up, 8, 2, 0.5, 60000);
        assert_eq!(&up[..5], &[60, 64, 72, 76, 60]);
    }

    #[test]
    fn high_keys_ignored_and_overflow_bounded() {
        let mut a = Arp::new();
        assert!(!a.hold(128, 0, 1.0, Origin::Host, None, 0));
        for i in 0..ARP_MAX { assert!(a.hold(60, 0, 1.0, Origin::Host, None, i as u64)); }
        assert!(!a.hold(60, 0, 1.0, Origin::Host, None, 999)); // overflow ignored
        assert_eq!(a.held_count(), ARP_MAX);
    }

    #[test]
    fn gate_timing_at_120() {
        let mut a = Arp::new(); hold(&mut a, &[60]);
        // 1/8 @120 -> interval 12000 samples; gate .5 -> off after 6000
        let mut on_at = None; let mut off_at = None;
        for i in 0..24000 {
            let s = a.advance(true, ArpDir::Up, 8, 1, 0.5, 120.0, 48000.0, 0, &[0u32;16]);
            if s.on.is_some() && on_at.is_none() { on_at = Some(i); }
            if s.off.is_some() && off_at.is_none() { off_at = Some(i); }
        }
        let on = on_at.unwrap(); let off = off_at.unwrap();
        assert!((off as i64 - on as i64 - 6000).abs() <= 2, "gate off {} - on {} != 6000", off, on);
    }

    #[test]
    fn empty_set_releases_generated() {
        let mut a = Arp::new(); hold(&mut a, &[60]);
        let mut saw_on = false; let mut saw_off = false;
        for _ in 0..12000 { let s = a.advance(true, ArpDir::Up, 8, 1, 0.5, 120.0, 48000.0, 0, &[0u32;16]); if s.on.is_some() { saw_on = true; } }
        a.release(Some(60), None, None, None);
        for _ in 0..100 { let s = a.advance(true, ArpDir::Up, 8, 1, 0.5, 120.0, 48000.0, 0, &[0u32;16]); if s.off.is_some() { saw_off = true; } }
        assert!(saw_on && saw_off);
        assert_eq!(a.held_count(), 0);
    }

    #[test]
    fn off_transition_clears_and_releases() {
        let mut a = Arp::new(); hold(&mut a, &[60]);
        for _ in 0..12000 { a.advance(true, ArpDir::Up, 8, 1, 0.5, 120.0, 48000.0, 0, &[0u32;16]); }
        let s = a.advance(false, ArpDir::Up, 8, 1, 0.5, 120.0, 48000.0, 0, &[0u32;16]);
        assert!(s.off.is_some());
        assert_eq!(a.held_count(), 0);
    }

    #[test]
    fn fractional_interval_no_drift() {
        // 1/16 @ 120 = 6000 samples; tempo 137 -> fractional interval
        let mut a = Arp::new(); hold(&mut a, &[60]);
        let mut count = 0;
        let n = 480000; // 10 s
        for _ in 0..n { let s = a.advance(true, ArpDir::Up, 16, 1, 0.5, 137.0, 48000.0, 0, &[0u32;16]); if s.on.is_some() { count += 1; } }
        let interval = (60.0 / 137.0) * 0.25 * 48000.0;
        let expected = (n as f64 / interval) as usize;
        assert!((count as i64 - expected as i64).abs() <= 2, "drift: {} vs {}", count, expected);
    }

    #[test]
    fn single_note_updown_no_repeat_endpoint() {
        let mut a = Arp::new(); hold(&mut a, &[60]);
        let ud = run(&mut a, ArpDir::UpDown, 8, 1, 0.5, 48000);
        assert_eq!(&ud[..4], &[60, 60, 60, 60]);
    }

    #[test]
    fn swing_alternates_step_timing() {
        let mut a = Arp::new(); hold(&mut a, &[60, 64]);
        a.set_swing_latch(0.3, false);
        let mut gaps = Vec::new();
        let mut t = 0u32;
        for _ in 0..200000 {
            let s = a.advance(true, ArpDir::Up, 8, 1, 0.5, 120.0, 48000.0, 0, &[0u32; 16]);
            t += 1;
            if s.on.is_some() { gaps.push(t); t = 0; }
        }
        assert!(gaps.len() >= 4, "need several steps");
        // gaps[1] is an odd (short) interval, gaps[2] even (long).
        assert!(gaps[2] > gaps[1], "swing must lengthen even steps: {} vs {}", gaps[2], gaps[1]);
    }

    #[test]
    fn zero_swing_uniform() {
        let mut a = Arp::new(); hold(&mut a, &[60, 64]);
        a.set_swing_latch(0.0, false);
        let mut gaps = Vec::new();
        let mut t = 0u32;
        for _ in 0..200000 {
            let s = a.advance(true, ArpDir::Up, 8, 1, 0.5, 120.0, 48000.0, 0, &[0u32; 16]);
            t += 1;
            if s.on.is_some() { gaps.push(t); t = 0; }
        }
        assert!(gaps.len() >= 4);
        assert!((gaps[1] as i64 - gaps[2] as i64).abs() <= 1, "zero swing uniform: {} {}", gaps[1], gaps[2]);
    }

    #[test]
    fn latch_holds_after_release() {
        let mut a = Arp::new(); hold(&mut a, &[60, 64, 67]);
        a.set_swing_latch(0.0, true);
        let empty = a.release(Some(60), None, None, None);
        assert!(!empty, "latch must keep notes");
        assert_eq!(a.held_count(), 3);
        a.set_swing_latch(0.0, false);
        a.release(Some(60), None, None, None);
        assert_eq!(a.held_count(), 2, "latch off releases");
    }
}
