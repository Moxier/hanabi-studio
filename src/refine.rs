//! Progressive view, like a 3D program's viewport samples: while the user works (or the
//! animation plays) the view draws one quick frame at a time; once nothing has changed for a
//! moment it keeps adding jittered samples of the same picture into a running average until the
//! quality's sample count is reached, then shows that picture without drawing again. Any change
//! starts over.

use glam::Mat4;
use std::time::{Duration, Instant};

/// How long the view must stay still before refining starts.
pub const SETTLE: Duration = Duration::from_millis(150);

/// How far (in pixels of the picture) a bone may move between updates and still count as
/// standing still: physics shaking that small can't be seen.
pub const REST_PX: f32 = 0.25;

/// What the view should draw this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// One plain frame (playing, or refinement off).
    Plain,
    /// Sample k of the picture (0: the plain frame, which starts the average).
    Sample(u32),
    /// Nothing new: show the last picture again.
    Keep,
}

/// What the picture depends on, compared frame to frame by value (app.rs `refine_sig`); `poked`
/// is left for the few changes made outside it.
#[derive(Clone, Debug, PartialEq)]
pub struct Sig {
    pub view: Mat4,
    pub fov: f32,
    pub frame: f32,
    pub size: (i32, i32),
    /// Levels, workspace, frame mode, effects on/off… packed together.
    pub flags: u64,
    /// Where the picture's points land: projection × view.
    pub view_proj: Mat4,
    /// Two points on each shown bone (its head and toward its tail), in world space, in order.
    pub points: Vec<glam::Vec3>,
}

impl Sig {
    /// The same picture: equal settings, and no bone moved more than `REST_PX` on screen
    /// (physics near rest; the app then pauses it while the view refines, see `still`).
    pub(crate) fn same(&self, o: &Sig) -> bool {
        self.view.abs_diff_eq(o.view, 1e-5) && self.fov == o.fov && self.frame == o.frame && self.size == o.size && self.flags == o.flags && self.moved(o).0 <= REST_PX
    }

    /// How far the bones moved since `o`: the most in pixels of this picture, and in scene units.
    /// A different set of bones counts as moved a lot.
    pub fn moved(&self, o: &Sig) -> (f32, f32) {
        if self.points.len() != o.points.len() {
            return (f32::INFINITY, f32::INFINITY);
        }
        let half = glam::Vec2::new(self.size.0 as f32, self.size.1 as f32) * 0.5;
        let screen = |p: glam::Vec3| {
            let c = self.view_proj * p.extend(1.0);
            (c.w > 1e-3).then(|| glam::Vec2::new(c.x, c.y) / c.w * half)
        };
        let (mut px, mut units) = (0.0f32, 0.0f32);
        for (a, b) in self.points.iter().zip(&o.points) {
            let d = a.distance(*b);
            units = units.max(d);
            px = px.max(match (screen(*a), screen(*b)) {
                (Some(x), Some(y)) => x.distance(y),
                // behind the camera: any real movement counts
                _ if d > 1e-4 => f32::INFINITY,
                _ => 0.0,
            });
        }
        (px, units)
    }
}

#[derive(Default)]
pub struct Refine {
    /// Samples in the average so far (0: none yet).
    pub done: u32,
    /// Samples the quality asks for.
    pub target: u32,
    changed_at: Option<Instant>,
    last: Option<Sig>,
    /// Full-quality playback: a new frame's samples go at once.
    full_now: bool,
    /// How far the bones have moved since the picture being refined started (same settings):
    /// pixels, scene units.
    pub moved: (f32, f32),
}

impl Refine {
    /// Decide this frame's drawing. `poked`: the user (or the AI connection) did something;
    /// `playing`: the animation plays (plain frames then, unless `full`: Full-quality playback,
    /// where each frame shown is refined at once and the app holds the playhead meanwhile).
    pub fn step(&mut self, now: Instant, sig: Sig, poked: bool, playing: bool, full: bool, target: u32) -> Step {
        self.target = target.max(1);
        let quick = playing && !full;
        self.full_now = playing && full;
        if let Some(l) = self.last.as_ref().filter(|l| l.flags == sig.flags && l.size == sig.size) {
            self.moved = sig.moved(l);
        }
        let changed = poked || quick || !self.last.as_ref().is_some_and(|l| l.same(&sig));
        if changed {
            // compared with the picture being refined, not the last update: many tiny moves
            // can't add up unseen
            self.last = Some(sig);
            self.changed_at = Some(now);
            // a plain frame while playing isn't part of an average: once stopped, sample 0
            // starts it afresh (else the picture from before playback shows through)
            self.done = if quick { 0 } else { 1 };
            return if quick || self.target <= 1 { Step::Plain } else { Step::Sample(0) };
        }
        let settled = playing || self.changed_at.is_none_or(|t| now.duration_since(t) >= SETTLE);
        if self.done < self.target && settled {
            self.done += 1;
            Step::Sample(self.done - 1)
        } else {
            Step::Keep
        }
    }

    /// One more sample of the same picture in this update (Same as Render draws several), if
    /// any are left. Not while the picture is still changing: one picture per update then, so a
    /// drag or orbit isn't slowed by samples the next update throws away.
    pub fn more(&mut self) -> Option<u32> {
        (self.done < self.target && (self.done > 1 || (self.done == 1 && self.full_now))).then(|| {
            self.done += 1;
            self.done - 1
        })
    }

    /// Refining now (for the "Refining 12 / 64" label): started, not finished.
    pub fn progress(&self) -> Option<(u32, u32)> {
        (self.target > 1 && self.done < self.target).then_some((self.done, self.target))
    }

    /// The picture is still (refining or refined): idle animation (water, particles) and idle
    /// physics wait, so the samples add up one picture.
    pub fn still(&self) -> bool {
        self.target > 1 && self.changed_at.is_some_and(|t| t.elapsed() >= SETTLE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sig(x: f32) -> Sig {
        let view = Mat4::from_translation(glam::Vec3::X * x);
        Sig { view, fov: 30.0, frame: 0.0, size: (100, 100), flags: 0, view_proj: Mat4::perspective_rh_gl(0.5, 1.0, 0.1, 100.0) * view * Mat4::from_translation(-glam::Vec3::Z * 10.0), points: vec![glam::Vec3::ZERO] }
    }

    #[test]
    fn the_view_refines_only_after_it_has_been_still_and_starts_over_on_any_change() {
        // If this fails, the view refines while the user is still moving (slow, smeared), never
        // finishes, or keeps an old refined picture after something changed.
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut r = Refine::default();
        assert_eq!(r.step(at(0), sig(0.0), false, false, false, 4), Step::Sample(0), "a first picture");
        assert_eq!(r.step(at(50), sig(0.0), false, false, false, 4), Step::Keep, "waits to settle");
        assert_eq!(r.step(at(200), sig(0.0), false, false, false, 4), Step::Sample(1));
        assert_eq!(r.progress(), Some((2, 4)));
        assert_eq!(r.step(at(210), sig(0.0), false, false, false, 4), Step::Sample(2));
        assert_eq!(r.step(at(220), sig(0.0), false, false, false, 4), Step::Sample(3));
        assert_eq!(r.step(at(230), sig(0.0), false, false, false, 4), Step::Keep, "done: no more drawing");
        assert_eq!(r.progress(), None);
        // the camera moves: a plain frame again, then waits
        assert_eq!(r.step(at(240), sig(1.0), false, false, false, 4), Step::Sample(0));
        assert_eq!(r.step(at(250), sig(1.0), false, false, false, 4), Step::Keep);
        // a bone moved a hair (physics near rest, under a quarter pixel) is still the same
        // picture; a real move is not
        let mut s = sig(1.0);
        s.points[0] = glam::Vec3::Y * 1e-3;
        assert_eq!(r.step(at(400), s.clone(), false, false, false, 4), Step::Sample(1));
        assert!(r.moved.0 > 0.0 && r.moved.0 < REST_PX, "{:?}", r.moved);
        s.points[0] = glam::Vec3::Y * 0.1;
        assert_eq!(r.step(at(410), s.clone(), false, false, false, 4), Step::Sample(0));
        assert!(r.moved.0 > 1.0, "{:?}", r.moved);
        // tiny moves that add up count: each under a quarter pixel, together more
        let mut r = Refine::default();
        let mut s = sig(0.0);
        assert_eq!(r.step(at(0), s.clone(), false, false, false, 4), Step::Sample(0));
        let mut restarted = false;
        for k in 1..40 {
            s.points[0] = glam::Vec3::Y * 1e-3 * k as f32;
            restarted |= r.step(at(k * 10), s.clone(), false, false, false, 4) == Step::Sample(0);
        }
        assert!(restarted, "a slow creep never restarted the picture");
        // a click or key, or playing, starts over too; playing draws plain frames
        assert_eq!(r.step(at(600), s.clone(), true, false, false, 4), Step::Sample(0));
        assert_eq!(r.step(at(900), s.clone(), false, true, false, 4), Step::Plain);
        // Full-quality playback: each new frame refines at once, without waiting to settle
        let mut f = sig(0.0);
        assert_eq!(r.step(at(1000), f.clone(), false, true, true, 4), Step::Sample(0));
        assert_eq!(r.step(at(1001), f.clone(), false, true, true, 4), Step::Sample(1));
        f.frame = 1.0;
        assert_eq!(r.step(at(1002), f.clone(), false, true, true, 4), Step::Sample(0), "the next frame starts over");
        // Same as Render adds several samples in one update once settled, never past the count;
        // while things change (orbiting, dragging, playing) it draws one picture per update
        let mut r = Refine::default();
        assert_eq!(r.step(at(0), sig(0.0), false, false, false, 4), Step::Sample(0));
        assert_eq!(r.more(), None, "a changed picture: one per update");
        assert_eq!(r.step(at(10), sig(1.0), false, false, false, 4), Step::Sample(0));
        assert_eq!(r.more(), None, "still changing");
        assert_eq!(r.step(at(20), sig(1.0), true, false, false, 4), Step::Sample(0));
        assert_eq!(r.more(), None, "a poke");
        assert_eq!(r.step(at(30), sig(1.0), false, true, false, 4), Step::Plain);
        assert_eq!(r.more(), None, "playing");
        assert_eq!(r.step(at(300), sig(1.0), false, false, false, 4), Step::Sample(0), "stopped: the average starts afresh");
        assert_eq!(r.step(at(310), sig(1.0), false, false, false, 4), Step::Sample(1));
        assert_eq!((r.more(), r.more(), r.more()), (Some(2), Some(3), None));
        assert_eq!(r.step(at(700), sig(1.0), false, false, false, 4), Step::Keep, "all in");
        // Full-quality playback still refines each new frame at once
        let mut f = sig(0.0);
        assert_eq!(r.step(at(800), f.clone(), false, true, true, 4), Step::Sample(0));
        assert_eq!((r.more(), r.more(), r.more()), (Some(1), Some(2), Some(3)));
        f.frame = 1.0;
        assert_eq!(r.step(at(801), f.clone(), false, true, true, 4), Step::Sample(0));
        assert_eq!(r.more(), Some(1));
        // a level without refinement draws plain frames and then keeps them
        let mut r = Refine::default();
        assert_eq!(r.step(at(0), sig(0.0), false, false, false, 1), Step::Plain);
        assert_eq!(r.step(at(500), sig(0.0), false, false, false, 1), Step::Keep);
    }
}
