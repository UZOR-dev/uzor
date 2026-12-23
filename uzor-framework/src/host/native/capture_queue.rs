//! Native screenshot tickets wait for a new presentation, never a cached texture.
//! Timeouts use the event loop clock, independent of the application's frame cadence.
use crate::{Ticket, WindowId};
use std::collections::{BTreeSet, HashMap};
use winit::event::WindowEvent;
use std::sync::Arc;
use std::time::{Duration, Instant};

const DEADLINE: Duration = Duration::from_secs(3);
const RETRY_DELAY: Duration = Duration::from_millis(100);
const MAX_FAILURES: u8 = 4;
pub(super) type Readback = Result<Arc<[u8]>, &'static str>;

struct Request {
    win: WindowId,
    ticket: Ticket,
    after: u64,
    deadline: Instant,
    retry: Instant,
    failures: u8,
    awaiting: bool,
}

#[derive(Default)]
struct Frame {
    hidden: bool,
    occluded: bool,
    serial: Option<u64>,
    attempted: bool,
}

#[derive(Default)]
pub(super) struct Captures {
    frames: HashMap<WindowId, Frame>,
    pending: Vec<Request>,
    count: u64,
}

#[derive(Default)]
pub(super) struct Batch {
    pub answers: Vec<(WindowId, Ticket, Readback)>,
    pub redraw: BTreeSet<WindowId>,
    pub wake: Option<Instant>,
}

impl Batch {
    fn wake_at(&mut self, at: Instant) {
        self.wake = Some(self.wake.map_or(at, |old| old.min(at)));
    }
}

impl Captures {
    pub fn open(&mut self, win: WindowId) {
        self.frames.insert(win, Frame::default());
    }

    pub fn close(&mut self, win: WindowId) {
        self.frames.remove(&win);
    }

    pub fn request(&mut self, win: WindowId, ticket: Ticket, now: Instant) {
        self.pending.push(Request {
            win, ticket, after: self.count, deadline: now + DEADLINE, retry: now, failures: 0, awaiting: false,
        });
    }

    /// Application visibility is independent of OS occlusion. Resuming the
    /// process cannot unhide a window intentionally parked in the tray.
    pub fn set_visible(&mut self, win: WindowId, visible: bool) {
        if let Some(frame) = self.frames.get_mut(&win) {
            frame.hidden = !visible;
            frame.serial = None;
            frame.attempted = false;
        }
    }

    pub fn occluded(&mut self, win: WindowId, value: bool) {
        if let Some(frame) = self.frames.get_mut(&win) {
            frame.occluded = value;
            frame.serial = None;
            frame.attempted = false;
        }
    }

    /// Request a full repaint on visibility return, including recovery from
    /// skipped drawables with no explicit occlusion event.
    pub fn window_event(&mut self, win: WindowId, event: &WindowEvent) -> bool {
        match event {
            WindowEvent::Occluded(hidden) => {
                self.occluded(win, *hidden);
                return !hidden;
            }
            WindowEvent::Focused(true) | WindowEvent::RedrawRequested => {
                return self.needs_recovery(win);
            }
            WindowEvent::Destroyed => self.close(win),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => self.invalidate(win),
            _ => {}
        }
        false
    }

    fn invalidate(&mut self, win: WindowId) {
        if let Some(frame) = self.frames.get_mut(&win) {
            frame.serial = None;
        }
    }

    fn needs_recovery(&self, win: WindowId) -> bool {
        self.frames.get(&win).is_some_and(|f| !f.hidden && !f.occluded && f.serial.is_none())
    }

    #[cfg(any(test, feature = "automation"))]
    pub fn readable(&self, win: WindowId) -> bool {
        self.frames.get(&win).is_some_and(|f| !f.hidden && !f.occluded && f.serial.is_some())
    }

    /// RenderInfo is host-wide. Each accepted presentation consumes a serial.
    /// A subsequent failed attempt invalidates the old target for readback.
    pub fn presented(&mut self, win: WindowId, accepted: bool) -> u64 {
        if let Some(frame) = self.frames.get_mut(&win) {
            frame.attempted = true;
            frame.serial = None;
            if accepted && !frame.hidden && !frame.occluded {
                self.count = self.count.saturating_add(1);
                frame.serial = Some(self.count);
            }
        }
        self.count
    }

    pub fn abort(&mut self) -> impl Iterator<Item=(WindowId, Ticket)> + '_ {
        self.pending.drain(..).map(|r|(r.win,r.ticket))
    }

    /// Read at most once per window in this turn. All tickets keep their own
    /// deadlines and receive one answer, including failures.
    pub fn finish(&mut self, now: Instant, suspended: bool,
                  mut read: impl FnMut(WindowId, Instant) -> Readback) -> Batch {
        let mut batch = Batch::default();
        let mut copies = HashMap::new();
        self.pending.retain_mut(|r| {
            let frame = self.frames.get(&r.win);
            let fail = if suspended {
                Some("application suspended")
            } else if frame.is_none() {
                Some("window unavailable")
            } else if frame.is_some_and(|f| f.hidden) {
                Some("window hidden")
            } else if now >= r.deadline {
                Some(if frame.is_some_and(|f|f.occluded) { "window occluded" } else { "presentation timeout" })
            } else { None };
            if let Some(reason) = fail {
                batch.answers.push((r.win, r.ticket, Err(reason)));
                return false;
            }
            let frame = frame.unwrap();
            if frame.occluded {
                batch.wake_at(r.deadline);
                return true;
            }
            if frame.serial.is_some_and(|s| s > r.after) {
                let result = copies.entry(r.win).or_insert_with(|| read(r.win, r.deadline));
                let reply = match &*result {
                    Ok(bytes) if bytes.is_empty() => Err("empty PNG"),
                    other => other.clone(),
                };
                batch.answers.push((r.win, r.ticket, reply));
                return false;
            }
            if frame.attempted && (r.awaiting || now >= r.retry) {
                r.awaiting = false;
                r.failures += 1;
                if r.failures >= MAX_FAILURES {
                    batch.answers.push((r.win, r.ticket, Err("presentation failed")));
                    return false;
                }
            }
            if now >= r.retry {
                r.awaiting = true;
                batch.redraw.insert(r.win);
                r.retry = now + RETRY_DELAY;
            }
            batch.wake_at(r.retry.min(r.deadline));
            true
        });
        for frame in self.frames.values_mut() { frame.attempted = false; }
        batch
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const W: WindowId = WindowId::FIRST;
    const SECOND: WindowId = WindowId(2);

    fn no_copy(_: WindowId, _: Instant) -> Readback { panic!("stale or unavailable target read") }

    #[test]
    fn occlusion_restores_the_same_window_before_and_after_deadline() {
        let start = Instant::now();
        let mut q = Captures::default();
        q.open(W);
        assert!(!q.window_event(W, &WindowEvent::Occluded(true)));
        q.request(W, Ticket(9001), start);
        assert_eq!(q.presented(W, false), 0);
        let hidden = q.finish(start, false, no_copy);
        assert!(hidden.answers.is_empty() && hidden.redraw.is_empty());
        assert_eq!(hidden.wake, Some(start + DEADLINE));
        q.request(W, Ticket(9002), start + RETRY_DELAY);
        let due = q.finish(start + DEADLINE, false, no_copy);
        assert_eq!(due.answers, vec![(W, Ticket(9001), Err("window occluded"))]);
        assert!(q.window_event(W, &WindowEvent::Occluded(false)));
        assert!(q.needs_recovery(W));
        assert_eq!(q.presented(W, true), 1);
        assert!(q.readable(W));
        assert!(!q.window_event(W, &WindowEvent::RedrawRequested));
        let fresh = q.finish(start + DEADLINE, false, |_,_| Ok(Arc::from([1])));
        assert_eq!(fresh.answers, vec![(W, Ticket(9002), Ok(Arc::from([1])))]);
        assert!(q.finish(start + DEADLINE, false, no_copy).answers.is_empty());
        assert!(!q.window_event(W, &WindowEvent::Occluded(true)));
        assert!(!q.readable(W));
        assert!(!q.window_event(W, &WindowEvent::RedrawRequested));
        assert!(q.window_event(W, &WindowEvent::Occluded(false)));
        assert!(q.needs_recovery(W));
        q.request(W, Ticket(9003), start + DEADLINE);
        assert!(!q.finish(start + DEADLINE, false, no_copy).redraw.is_empty());
        assert_eq!(q.presented(W, true), 2);
        let again = q.finish(start + DEADLINE, false, |_,_| Ok(Arc::from([2])));
        assert_eq!(again.answers, vec![(W, Ticket(9003), Ok(Arc::from([2])))]);
    }

    #[test]
    fn skipped_presentations_and_missing_paint_complete_once() {
        let mut q = Captures::default();
        let t = Instant::now();
        q.open(W);
        q.request(W, Ticket(9001), t);
        q.request(W, Ticket(9002), t);
        for i in 0..MAX_FAILURES {
            assert_eq!(q.presented(W, false), 0);
            let b=q.finish(t + RETRY_DELAY*u32::from(i), false, no_copy);
            if i+1 == MAX_FAILURES {
                assert_eq!(b.answers, vec![(W,Ticket(9001),Err("presentation failed")),
                    (W,Ticket(9002),Err("presentation failed"))]);
                assert!(b.wake.is_none() && b.redraw.is_empty());
            } else {
                assert!(b.answers.is_empty() && b.redraw.contains(&W));
            }
        }
        let next = t + DEADLINE;
        q.request(W, Ticket(9003), next);
        for i in 0..8 {
            let b=q.finish(next + RETRY_DELAY*i, false, no_copy);
            assert!(b.answers.is_empty() && b.wake.is_some());
        }
        assert_eq!(q.finish(next + DEADLINE, false, no_copy).answers,
            vec![(W,Ticket(9003),Err("presentation timeout"))]);
        assert_eq!(q.presented(W,true),1);
        assert!(q.finish(next+DEADLINE,false,no_copy).answers.is_empty());
    }

    #[test]
    fn no_stale_read_across_requests_windows_or_resize() {
        let mut q = Captures::default();
        let now=Instant::now();
        q.open(W);
        q.open(SECOND);
        assert_eq!(q.presented(W,true),1);
        q.request(W,Ticket(1),now);
        assert_eq!(q.presented(SECOND,true),2);
        assert!(q.finish(now,false,no_copy).answers.is_empty());
        q.request(W,Ticket(2),now);
        assert_eq!(q.presented(W,true),3);
        q.invalidate(W);
        assert!(!q.readable(W));
        assert!(q.finish(now,false,no_copy).answers.is_empty());
        assert_eq!(q.presented(W,true),4);
        let mut copies=0;
        let done=q.finish(now,false,|_,_|{copies+=1;Ok(Arc::from([4]))});
        assert_eq!(copies,1);
        assert_eq!(done.answers,vec![(W,Ticket(1),Ok(Arc::from([4]))),(W,Ticket(2),Ok(Arc::from([4])))]);
        assert!(!q.needs_recovery(W));
        q.request(W,Ticket(3),now);
        assert_eq!(q.presented(W,false),4);
        assert!(q.window_event(W, &WindowEvent::Focused(true)));
        assert!(q.window_event(W, &WindowEvent::RedrawRequested));
        assert!(q.finish(now,false,no_copy).answers.is_empty());
        assert_eq!(q.presented(W,true),5);
        assert_eq!(q.finish(now,false,|_,_|Ok(Arc::from([5]))).answers[0].1,Ticket(3));
    }

    #[test]
    fn tray_hide_survives_resume_and_requires_a_new_frame_on_show() {
        let mut q = Captures::default();
        q.open(W);
        let now = Instant::now();
        q.presented(W, true);
        q.set_visible(W, false);
        q.occluded(W, true);
        q.occluded(W, false);
        q.request(W, Ticket(1), now);
        assert_eq!(q.presented(W, true), 1);
        assert!(!q.readable(W));
        assert_eq!(q.finish(now, false, no_copy).answers[0].2, Err("window hidden"));
        q.set_visible(W, true);
        assert!(!q.readable(W));
        assert_eq!(q.presented(W, true), 2);
        assert!(q.readable(W));
    }

    #[test]
    fn shutdown_suspension_close_and_copy_errors_are_terminal() {
        let mut q = Captures::default();
        let now = Instant::now();
        q.request(W,Ticket(1),now);
        assert_eq!(q.finish(now,false,no_copy).answers[0].2,Err("window unavailable"));
        q.open(W);
        q.request(W,Ticket(2),now);
        assert_eq!(q.finish(now,true,no_copy).answers[0].2,Err("application suspended"));
        for (i,result) in [Err("copy failed"),Ok(Arc::default())].into_iter().enumerate() {
            q.request(W,Ticket(i as u64+3),now);
            q.presented(W,true);
            let batch=q.finish(now,false,|_,_|result.clone());
            assert!(batch.answers[0].2.is_err());
            assert!(q.finish(now,false,no_copy).answers.is_empty());
        }
        q.request(W,Ticket(5),now);
        q.close(W);
        assert!(q.finish(now,false,no_copy).answers[0].2.is_err());
        q.request(W,Ticket(6),now);
        assert_eq!(q.abort().collect::<Vec<_>>(),vec![(W,Ticket(6))]);
        assert!(q.abort().next().is_none());
    }
}
