//! Progressive view, like a 3D program's viewport samples: while the user works (or the
//! animation plays) the view draws one quick frame at a time; once nothing has changed for a
//! moment it keeps adding jittered samples of the same picture into a running average until the
//! quality's sample count is reached, then shows that picture without drawing again. Any change
//! starts over.

use glam::Mat4;
use std::time::{Duration, Instant};

/// How long the view must stay still before refining starts.
pub const SETTLE: Duration = Duration::from_millis(150);

/// Bone movement per frame (scene units, matrix entries) that still counts as standing still.
const REST: f32 = 5e-3;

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

/// What the picture depends on, compared frame to frame (things the user changes through the
/// interface or the AI connection are caught by `poked` instead).
#[derive(Clone, Debug, PartialEq)]
pub struct Sig {
    pub view: Mat4,
    pub fov: f32,
    pub frame: f32,
    pub size: (i32, i32),
    /// Levels, workspace, frame mode, effects on/off… packed together.
    pub flags: u64,
    /// The shown models' bone matrices, in order.
    pub skins: Vec<Mat4>,
}

impl Sig {
    /// The same picture: equal settings, and no bone moved more than a little (physics near
    /// rest; the app then pauses it while the view refines, see `still`).
    fn same(&self, o: &Sig) -> bool {
        self.view.abs_diff_eq(o.view, 1e-5)
            && self.fov == o.fov
            && self.frame == o.frame
            && self.size == o.size
            && self.flags == o.flags
            && self.skins.len() == o.skins.len()
            && self.skins.iter().zip(&o.skins).all(|(a, b)| a.abs_diff_eq(*b, REST))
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
}

impl Refine {
    /// Decide this frame's drawing. `poked`: the user (or the AI connection) did something;
    /// `playing`: the animation plays (plain frames then, unless `full`: Full-quality playback,
    /// where each frame shown is refined at once and the app holds the playhead meanwhile).
    pub fn step(&mut self, now: Instant, sig: Sig, poked: bool, playing: bool, full: bool, target: u32) -> Step {
        self.target = target.max(1);
        let quick = playing && !full;
        self.full_now = playing && full;
        let changed = poked || quick || !self.last.as_ref().is_some_and(|l| l.same(&sig));
        self.last = Some(sig);
        if changed {
            self.changed_at = Some(now);
            self.done = 1;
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
        Sig { view: Mat4::from_translation(glam::Vec3::X * x), fov: 30.0, frame: 0.0, size: (100, 100), flags: 0, skins: vec![Mat4::IDENTITY] }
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
        // a bone moved a hair (physics near rest) is still the same picture; a real move is not
        let mut s = sig(1.0);
        s.skins[0] = Mat4::from_translation(glam::Vec3::Y * 1e-3);
        assert_eq!(r.step(at(400), s.clone(), false, false, false, 4), Step::Sample(1));
        s.skins[0] = Mat4::from_translation(glam::Vec3::Y * 0.1);
        assert_eq!(r.step(at(410), s.clone(), false, false, false, 4), Step::Sample(0));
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
        assert_eq!(r.step(at(300), sig(1.0), false, false, false, 4), Step::Sample(1), "settled after stopping");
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
