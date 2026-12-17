//! GPU time per part of a frame (the whole frame, shadows, the mirror reflection, each effect),
//! measured with timestamp queries and read back a few frames later, so measuring never waits
//! for the GPU. Only the view's frames are measured (renders run as fast as they can anyway).

use glow::HasContext;
use std::collections::{HashMap, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    /// The whole frame, start to finish.
    Frame,
    /// The main light's and the extra lights' shadow maps.
    Shadows,
    /// The models drawn again upside down for a mirror floor or water.
    Reflection,
    /// One effect node (a picture effect's pass, or particles / beams in the scene).
    Node(u32),
}

/// Frames waiting for their results at most; past this the newest frames go unmeasured.
const MAX_PENDING: usize = 6;
/// A part not measured for this many read frames is forgotten (a removed or switched-off effect).
const FORGET_AFTER: u32 = 90;

type Span = (Part, glow::Query, glow::Query);

pub struct GpuTimer {
    /// Timestamp queries work here (false: nothing is measured).
    supported: bool,
    /// Measuring this frame.
    active: bool,
    free: Vec<glow::Query>,
    open: Vec<(Part, glow::Query)>,
    cur: Vec<Span>,
    pending: VecDeque<Vec<Span>>,
    /// Smoothed milliseconds, and read frames since each part was last seen.
    ms: HashMap<Part, (f32, u32)>,
}

impl GpuTimer {
    pub fn new() -> Self {
        Self { supported: true, active: false, free: Vec::new(), open: Vec::new(), cur: Vec::new(), pending: VecDeque::new(), ms: HashMap::new() }
    }

    /// Start a frame: read the frames the GPU has finished, and measure this one if `measure`.
    pub fn begin_frame(&mut self, gl: &glow::Context, measure: bool) {
        self.collect(gl);
        // a frame that never ended (an early return): its queries are reused
        let left: Vec<glow::Query> = self.open.drain(..).map(|o| o.1).chain(self.cur.drain(..).flat_map(|s| [s.1, s.2])).collect();
        self.free.extend(left);
        self.active = measure && self.supported && self.pending.len() < MAX_PENDING;
        if self.active {
            self.start(gl, Part::Frame);
        }
    }

    pub fn end_frame(&mut self, gl: &glow::Context) {
        if !self.active {
            return;
        }
        self.stop(gl, Part::Frame);
        // a part left open (an early return) is dropped, its query put back
        for (_, q) in self.open.drain(..) {
            self.free.push(q);
        }
        self.pending.push_back(std::mem::take(&mut self.cur));
        self.active = false;
    }

    fn stamp(&mut self, gl: &glow::Context) -> Option<glow::Query> {
        let q = match self.free.pop() {
            Some(q) => q,
            None => match unsafe { gl.create_query() } {
                Ok(q) => q,
                Err(_) => {
                    self.supported = false;
                    self.active = false;
                    return None;
                }
            },
        };
        unsafe { gl.query_counter(q, glow::TIMESTAMP) };
        Some(q)
    }

    pub fn start(&mut self, gl: &glow::Context, part: Part) {
        if self.active {
            if let Some(q) = self.stamp(gl) {
                self.open.push((part, q));
            }
        }
    }

    pub fn stop(&mut self, gl: &glow::Context, part: Part) {
        if !self.active {
            return;
        }
        let Some(i) = self.open.iter().rposition(|o| o.0 == part) else { return };
        let (_, a) = self.open.remove(i);
        match self.stamp(gl) {
            Some(b) => self.cur.push((part, a, b)),
            None => self.free.push(a),
        }
    }

    fn collect(&mut self, gl: &glow::Context) {
        while let Some(last) = self.pending.front().and_then(|f| f.last()).map(|s| s.2) {
            if unsafe { gl.get_query_parameter_u32(last, glow::QUERY_RESULT_AVAILABLE) } == 0 {
                break;
            }
            let frame = self.pending.pop_front().unwrap_or_default();
            let mut got: HashMap<Part, f32> = HashMap::new();
            for (part, a, b) in frame {
                let (ta, tb) = unsafe { (gl.get_query_parameter_u64(a, glow::QUERY_RESULT), gl.get_query_parameter_u64(b, glow::QUERY_RESULT)) };
                *got.entry(part).or_default() += tb.saturating_sub(ta) as f32 / 1.0e6;
                self.free.push(a);
                self.free.push(b);
            }
            for v in self.ms.values_mut() {
                v.1 += 1;
            }
            for (part, t) in got {
                let e = self.ms.entry(part).or_insert((t, 0));
                e.0 = smooth(e.0, t);
                e.1 = 0;
            }
            self.ms.retain(|_, v| v.1 < FORGET_AFTER);
        }
        // a frame with nothing measured (timing switched off mid-frame) is just dropped
        while self.pending.front().is_some_and(|f| f.is_empty()) {
            self.pending.pop_front();
        }
    }

    /// The part's GPU time in milliseconds (smoothed), if it was measured lately.
    pub fn ms(&self, part: Part) -> Option<f32> {
        self.ms.get(&part).map(|v| v.0)
    }
}

/// Ease toward a new reading (steady numbers to read, still following a change within a second).
fn smooth(old: f32, new: f32) -> f32 {
    old + (new - old) * 0.15
}

/// How heavy an effect is, as a word: from its measured time, or (not measured) an estimate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Cost {
    Light,
    Medium,
    Heavy,
}

impl Cost {
    pub fn label(self) -> &'static str {
        match self {
            Cost::Light => "light",
            Cost::Medium => "medium",
            Cost::Heavy => "heavy",
        }
    }

    /// From a measured time: under half a millisecond is light, over two is heavy (at 60 fps a
    /// frame has 16.7 ms for everything).
    pub fn of_ms(ms: f32) -> Cost {
        if ms < 0.5 {
            Cost::Light
        } else if ms < 2.0 {
            Cost::Medium
        } else {
            Cost::Heavy
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measured_times_read_as_light_medium_or_heavy_and_settle_smoothly() {
        // If this fails, an effect row's heaviness label says the wrong word for its time, or
        // the number jumps around every frame instead of settling.
        assert_eq!(Cost::of_ms(0.2), Cost::Light);
        assert_eq!(Cost::of_ms(1.0), Cost::Medium);
        assert_eq!(Cost::of_ms(5.0), Cost::Heavy);
        let mut v = 1.0;
        for _ in 0..30 {
            v = smooth(v, 3.0);
        }
        assert!((v - 3.0).abs() < 0.03, "settles on a steady new time within half a second");
        assert!((smooth(1.0, 3.0) - 1.0) < 0.5, "one odd frame moves it only a little");
    }
}
