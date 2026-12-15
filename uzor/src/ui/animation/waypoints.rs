//! An on-demand playhead for discrete records with a pause at each stop.
//! All time is supplied by the host in milliseconds. There is no timer thread.

#[derive(Clone, Debug)]
pub struct Waypoints {
    count: usize,
    hold: u64,
    duration: u64,
    origin: u64,
    elapsed: u64,
    playing: bool,
}

impl Waypoints {
    /// At least one waypoint is required. The total duration must fit in u64.
    pub fn new(count: usize, hold_ms: u64, travel_ms: u64) -> Option<Self> {
        let duration = hold_ms.checked_add(travel_ms)?;
        if count == 0 || travel_ms == 0 { return None; }
        duration.checked_mul(count as u64)?;
        Some(Self { count, hold: hold_ms, duration, origin: 0, elapsed: 0, playing: false })
    }

    fn end(&self) -> u64 { (self.count - 1) as u64 * self.duration }

    pub fn playing(&self) -> bool { self.playing }

    /// The last waypoint reached, zero based. Never moves ahead of the visible object.
    pub fn index(&self) -> usize { (self.elapsed / self.duration) as usize }

    /// Interpolated index, suitable for projecting onto a line, path or time axis.
    pub fn position(&self) -> f64 {
        let local = (self.elapsed % self.duration).saturating_sub(self.hold);
        let t = local as f64 / (self.duration - self.hold) as f64;
        self.index() as f64 + t * t * (3.0 - 2.0 * t)
    }

    /// Direct selection always produces a still frame, even in the middle of playback.
    pub fn seek(&mut self, index: usize) -> bool {
        if index >= self.count { return false; }
        self.elapsed = index as u64 * self.duration;
        self.playing = false;
        true
    }

    pub fn play(&mut self, now: u64) {
        if self.playing || self.count < 2 { return; }
        if self.elapsed == self.end() { self.elapsed = 0; }
        self.origin = now;
        self.playing = true;
    }

    pub fn pause(&mut self, now: u64) {
        self.tick(now);
        self.playing = false;
    }

    /// Return true while another frame is needed. A skipped frame never changes the speed.
    pub fn tick(&mut self, now: u64) -> bool {
        if self.playing && now >= self.origin {
            self.elapsed = self.elapsed.saturating_add(now - self.origin).min(self.end());
            self.origin = now;
            self.playing = self.elapsed < self.end();
        }
        self.playing
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn static_play_pause_resume_seek_and_replay() {
        let mut p = Waypoints::new(4, 200, 400).unwrap();
        assert!(p.seek(1));
        assert!(!p.tick(5_000));
        assert_eq!(p.position(), 1.);
        p.play(5_000);
        assert!(p.tick(5_200));
        assert_eq!(p.position(), 1.);
        p.pause(5_400);
        assert_eq!(p.position(), 1.5);
        assert!(!p.tick(20_000));
        assert_eq!(p.position(), 1.5);
        p.play(20_000);
        p.tick(20_200);
        assert_eq!(p.index(), 2);
        assert!(!p.tick(22_500));
        assert_eq!(p.position(), 3.);
        p.play(22_501);
        assert_eq!(p.index(), 0);
        assert!(!p.seek(4));
        assert!(p.playing());
        assert!(p.seek(2));
        assert!(!p.playing());
    }

    #[test]
    fn invalid_timing_is_rejected_and_one_stop_never_spins() {
        assert!(Waypoints::new(0, 0, 1).is_none());
        assert!(Waypoints::new(2, 4, 0).is_none());
        assert!(Waypoints::new(6, u64::MAX, 1).is_none());
        let mut p = Waypoints::new(1, 0, 1).unwrap();
        p.play(42);
        assert!(!p.tick(50));
        assert_eq!(p.position(), 0.);
    }
}
