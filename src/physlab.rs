//! Physics research for the AI (MCP): settle tests, traces and contacts. Tests run the model's
//! own physics privately, in fixed steps with no real-time clock, so the same input always gives
//! the same numbers; the live simulation is put back afterwards.

use crate::physics::{BodyMotion, PhysicsCfg};
use crate::scene::ModelInstance;
use glam::Vec3;

/// Run model `m`'s physics privately: rebuilt, put on the bones at `frame_at(0)` and settled as
/// after "reset physics", then `steps` fixed steps of 1/`hz` s, step k (0-based) posed at
/// `frame_at(k + 1)`: a constant frame holds the pose (as while paused), a growing one plays
/// the motion. `each(step, body states, simulation, skeleton)` sees every step; states are
/// indexed like the model's rigid bodies (None for parts that follow bones).
pub fn run_private(
    m: &mut ModelInstance,
    cfg: &PhysicsCfg,
    frame_at: impl Fn(usize) -> f32,
    hz: f32,
    steps: usize,
    mut each: impl FnMut(usize, &[Option<BodyMotion>], &crate::physics::Physics, &crate::skeleton::Skeleton),
) -> Result<(), String> {
    if m.physics.is_none() {
        return Err(format!("“{}” has no physics", m.name()));
    }
    if !m.shown() {
        return Err(format!("“{}” is hidden", m.name()));
    }
    let hz = hz.clamp(20.0, 960.0);
    let dt = 1.0 / hz;
    let mut c = cfg.clone();
    c.fixed_step = dt;
    let substeps = m.physics.as_ref().map(|p| p.substeps).unwrap_or(2);
    let saved = (m.physics.take(), m.physics_paused, m.physics_frozen, m.physics_enabled);
    m.physics = crate::physics::Physics::new_cfg(&m.data, &m.skel, &c.engine);
    if let Some(p) = m.physics.as_mut() {
        p.substeps = substeps;
    }
    m.physics_enabled = true;
    m.physics_frozen = false;
    m.physics_paused = false;
    // the first evaluation without a step puts the parts on their bones and settles them
    m.evaluate(frame_at(0), None, true, &c, 0.0);
    let n = m.data.rigid_bodies.len();
    let mut states: Vec<Option<BodyMotion>> = vec![None; n];
    let mut result = Ok(());
    for k in 0..steps {
        m.evaluate(frame_at(k + 1), Some(dt), true, &c, (k + 1) as f32 * dt);
        let Some(p) = m.physics.as_ref() else { break };
        if p.failed {
            result = Err("the physics engine failed on this model".into());
            break;
        }
        for (i, s) in states.iter_mut().enumerate() {
            *s = p.body_motion(i);
        }
        each(k, &states, p, &m.skel);
    }
    (m.physics, m.physics_paused, m.physics_frozen, m.physics_enabled) = saved;
    result
}

/// One part's movement over a stretch of steps.
#[derive(Clone, Debug, Default)]
pub struct Track {
    pub pos: Vec<Vec3>,
    pub vel: Vec<Vec3>,
    pub energy: Vec<f32>,
}

impl Track {
    pub fn push(&mut self, s: &BodyMotion) {
        self.pos.push(s.pos);
        self.vel.push(s.vel);
        self.energy.push(s.energy);
    }

    fn mean(&self) -> Vec3 {
        self.pos.iter().copied().sum::<Vec3>() / self.pos.len().max(1) as f32
    }

    /// Root-mean-square distance from its average position.
    pub fn rms(&self) -> f32 {
        let m = self.mean();
        (self.pos.iter().map(|p| (*p - m).length_squared()).sum::<f32>() / self.pos.len().max(1) as f32).sqrt()
    }

    pub fn max_speed(&self) -> f32 {
        self.vel.iter().map(|v| v.length()).fold(0.0, f32::max)
    }

    /// How far its average place moved from the first quarter to the last (a slow creep).
    pub fn drift(&self) -> f32 {
        let q = (self.pos.len() / 4).max(1);
        if self.pos.len() < 2 {
            return 0.0;
        }
        let avg = |s: &[Vec3]| s.iter().copied().sum::<Vec3>() / s.len() as f32;
        (avg(&self.pos[self.pos.len() - q..]) - avg(&self.pos[..q])).length()
    }

    /// Main swing frequency in Hz (sign changes of the offset from its average, along the axis
    /// it moves most on); 0 when it doesn't swing.
    pub fn frequency(&self, hz: f32) -> f32 {
        if self.pos.len() < 4 {
            return 0.0;
        }
        let m = self.mean();
        let var = self.pos.iter().fold(Vec3::ZERO, |a, p| a + (*p - m) * (*p - m));
        let axis = if var.x >= var.y && var.x >= var.z { 0 } else if var.y >= var.z { 1 } else { 2 };
        let amp = (var[axis] / self.pos.len() as f32).sqrt();
        if amp < 1e-5 {
            return 0.0;
        }
        // a small dead band so numeric noise around the average doesn't count as swings
        let band = amp * 0.1;
        let mut last = 0i8;
        let mut changes = 0;
        for p in &self.pos {
            let x = p[axis] - m[axis];
            let s = if x > band { 1 } else if x < -band { -1 } else { 0 };
            if s != 0 {
                if last != 0 && s != last {
                    changes += 1;
                }
                last = s;
            }
        }
        changes as f32 / 2.0 / (self.pos.len() as f32 / hz)
    }
}

/// Result of a settle test: kinetic energy, and each simulated part's movement over the last
/// 2 s (worst first).
pub struct SettleReport {
    pub energy_end: f32,
    pub energy_last: f32,
    /// (body index, RMS movement, max speed)
    pub bodies: Vec<(usize, f32, f32)>,
    pub window_steps: usize,
    /// Deepest overlap of any touching pair at any step of the last 2 s.
    pub penetration_max: f32,
    /// All touching pairs' overlaps added up, averaged over the steps of the last 2 s.
    pub penetration_total: f32,
    /// Time of one engine step (with the pose update) in milliseconds: average and worst.
    pub step_ms_avg: f32,
    pub step_ms_max: f32,
    /// Widest turn of any part from its rest direction during the run (degrees), and the
    /// number of flips counted (a part turned over or a skirt hem lifted, see physics.rs).
    pub max_flip_deg: f32,
    pub flip_events: u32,
}

pub fn settle_test(m: &mut ModelInstance, cfg: &PhysicsCfg, frame: f32, seconds: f32, hz: f32) -> Result<SettleReport, String> {
    let hz = hz.clamp(20.0, 960.0);
    let steps = (seconds.clamp(0.1, 120.0) * hz).round() as usize;
    let window = ((2.0 * hz).round() as usize).min(steps);
    let n = m.data.rigid_bodies.len();
    let mut tracks: Vec<Track> = vec![Track::default(); n];
    let mut energy_sum = 0.0f64;
    let mut energy_end = 0.0f32;
    let (mut pen_max, mut pen_sum) = (0.0f32, 0.0f64);
    // the time between two calls is one step (pose update + engine step + reading the parts)
    let (mut t_last, mut ms_sum, mut ms_max) = (std::time::Instant::now(), 0.0f64, 0.0f32);
    let (mut flip_max, mut flips) = (0.0f32, 0u32);
    run_private(m, cfg, |_| frame, hz, steps, |k, st, ph, _| {
        let ms = t_last.elapsed().as_secs_f32() * 1000.0;
        if k > 0 {
            ms_sum += ms as f64;
            ms_max = ms_max.max(ms);
        }
        let e: f32 = st.iter().flatten().map(|s| s.energy).sum();
        energy_end = e;
        flip_max = flip_max.max(ph.max_flip_deg);
        flips = ph.flip_events;
        if k + window >= steps {
            energy_sum += e as f64;
            for c in ph.contacts() {
                pen_max = pen_max.max(c.depth);
                pen_sum += c.depth as f64;
            }
            for (t, s) in tracks.iter_mut().zip(st) {
                if let Some(s) = s {
                    t.push(s);
                }
            }
        }
        t_last = std::time::Instant::now();
    })?;
    let mut bodies: Vec<(usize, f32, f32)> = tracks.iter().enumerate().filter(|(_, t)| !t.pos.is_empty()).map(|(i, t)| (i, t.rms(), t.max_speed())).collect();
    bodies.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal).then(b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal)));
    Ok(SettleReport {
        energy_end,
        energy_last: (energy_sum / window.max(1) as f64) as f32,
        bodies,
        window_steps: window,
        penetration_max: pen_max,
        penetration_total: (pen_sum / window.max(1) as f64) as f32,
        step_ms_avg: (ms_sum / steps.saturating_sub(1).max(1) as f64) as f32,
        step_ms_max: ms_max,
        max_flip_deg: flip_max,
        flip_events: flips,
    })
}

/// Longest stretch one dance test may measure (60 s at 30 fps).
pub const DANCE_MAX_FRAMES: f32 = 1800.0;

/// What a dance test measures (see `dance_test`).
#[derive(Clone, Debug)]
pub struct DanceArgs {
    pub from: f32,
    pub to: f32,
    /// Animation frames played before `from` and not measured.
    pub preroll: f32,
    pub hz: f32,
    /// The scene's animation rate (frames per second).
    pub fps: f32,
    /// Only list parts whose name contains this.
    pub filter: Option<String>,
    pub limit: usize,
    pub per_frame: bool,
}

/// Half the centred moving-average window used for jitter: the window is 2·half+1 steps,
/// about 0.1 s (7 steps at 60 Hz, 13 at 120 Hz).
pub fn jitter_half_window(hz: f32) -> usize {
    (0.05 * hz).round().max(1.0) as usize
}

/// The nearest bone at or above `bone` that the motion moves (not physics); -1 when there is
/// none (the part is then measured in model space).
pub fn reference_bone(m: &ModelInstance, bone: i32) -> i32 {
    let mut b = bone;
    while b >= 0 && (b as usize) < m.data.bones.len() && m.physics_bones.get(b as usize).copied().unwrap_or(false) {
        b = m.data.bones[b as usize].parent;
    }
    if b >= 0 && (b as usize) < m.data.bones.len() { b } else { -1 }
}

/// One part's shaking: its place relative to its reference bone minus the centred moving
/// average of that place (`half` steps each side). Returns the residual size at every step
/// (None where the window doesn't fit or the step isn't measured), the RMS jitter, and how
/// often the residual changes sign per second (with a small dead band, as `Track::frequency`).
pub fn jitter_of(rel: &[Vec3], measured: &[bool], half: usize, hz: f32) -> (Vec<Option<f32>>, f32, f32) {
    let n = rel.len();
    let mut res: Vec<Option<Vec3>> = vec![None; n];
    if n > 2 * half {
        let w = (2 * half + 1) as f32;
        let mut sum: Vec3 = rel[..2 * half + 1].iter().copied().sum();
        for k in half..n - half {
            if k > half {
                sum += rel[k + half] - rel[k - half - 1];
            }
            if measured[k] {
                res[k] = Some(rel[k] - sum / w);
            }
        }
    }
    let got: Vec<Vec3> = res.iter().flatten().copied().collect();
    if got.is_empty() {
        return (vec![None; n], 0.0, 0.0);
    }
    let rms = (got.iter().map(|r| r.length_squared()).sum::<f32>() / got.len() as f32).sqrt();
    let var = got.iter().fold(Vec3::ZERO, |a, r| a + *r * *r);
    let axis = if var.x >= var.y && var.x >= var.z { 0 } else if var.y >= var.z { 1 } else { 2 };
    let amp = (var[axis] / got.len() as f32).sqrt();
    let mut hz_out = 0.0;
    if amp > 1e-6 {
        let band = amp * 0.1;
        let (mut last, mut changes) = (0i8, 0u32);
        for r in &got {
            let sgn = if r[axis] > band { 1 } else if r[axis] < -band { -1 } else { 0 };
            if sgn != 0 {
                if last != 0 && sgn != last {
                    changes += 1;
                }
                last = sgn;
            }
        }
        hz_out = changes as f32 / 2.0 / (got.len() as f32 / hz);
    }
    (res.iter().map(|r| r.map(|v| v.length())).collect(), rms, hz_out)
}

/// The most-stretched physics bone of a model right now, measured as the selftest does (its
/// length to the parent bone over the rest length; rest lengths under 0.05 left out): bone,
/// ratio, rest, extra length, place in the world and on a 16:9 picture of `cam`.
pub fn worst_stretch(m: &ModelInstance, cam: &crate::scene::CameraState) -> Option<serde_json::Value> {
    let d = &m.data;
    let mut st: Option<(f32, usize, f32, f32)> = None;
    for (bi, bn) in d.bones.iter().enumerate() {
        if !m.physics_bones.get(bi).copied().unwrap_or(false) || bn.parent < 0 {
            continue;
        }
        let rest = (bn.position - d.bones[bn.parent as usize].position).length();
        if rest < 0.05 {
            continue;
        }
        let now = (m.skel.global_pos(bi) - m.skel.global_pos(bn.parent as usize)).length();
        if st.is_none_or(|s| now / rest > s.0) {
            st = Some((now / rest, bi, rest, now - rest));
        }
    }
    st.map(|(r, bi, rest, extra)| {
        let w = m.world.transform_point3(m.skel.global_pos(bi));
        let c = cam.proj(16.0 / 9.0) * cam.view() * w.extend(1.0);
        let sc = (c.w > 0.0).then(|| [0.5 + 0.5 * c.x / c.w, 0.5 - 0.5 * c.y / c.w]);
        serde_json::json!({"bone": d.bones[bi].name, "ratio": r, "rest": rest, "extra": extra, "world": [w.x, w.y, w.z], "screen_16x9": sc})
    })
}

/// How far a part moves around its own average place (seen from its reference bone) over
/// the measured steps: the RMS distance from the mean. 0 for a part that stays put; large for
/// a part that swings widely, whether it moves smoothly or buzzes.
pub fn swing_of(rel: &[Vec3], measured: &[bool]) -> f32 {
    let pts: Vec<Vec3> = rel.iter().zip(measured).filter(|(_, m)| **m).map(|(p, _)| *p).collect();
    if pts.is_empty() {
        return 0.0;
    }
    let mean = pts.iter().copied().sum::<Vec3>() / pts.len() as f32;
    (pts.iter().map(|p| (*p - mean).length_squared()).sum::<f32>() / pts.len() as f32).sqrt()
}

/// One touching pair over the measured range.
#[derive(Clone, Copy, Default)]
struct PairStat {
    impulse: f32,
    impulse_frame: u32,
    depth: f32,
    depth_frame: u32,
    frames: u32,
    last_frame: Option<u32>,
}

/// Play the dance privately and measure the physics while it moves: the model is rebuilt and
/// reset at `from - preroll`, then steps of 1/`hz` s advance the animation frame with time
/// (frame = start + k·dt·fps, as in live playback) up to the end of frame `to`. The live
/// simulation, pose, playhead and undo history are untouched; the same input always gives the
/// same numbers apart from the timings.
pub fn dance_test(m: &mut ModelInstance, cfg: &PhysicsCfg, a: &DanceArgs) -> Result<serde_json::Value, String> {
    use serde_json::json;
    if !(a.from.is_finite() && a.to.is_finite()) {
        return Err("from and to must be numbers".into());
    }
    let from = a.from.max(0.0).floor();
    let to = a.to.floor();
    if to < from {
        return Err(format!("to ({to}) is before from ({from})"));
    }
    if to - from > DANCE_MAX_FRAMES {
        return Err(format!("the range is {} frames; one call measures at most {} frames (60 s at 30 fps) — split it into several calls", to - from, DANCE_MAX_FRAMES));
    }
    let t0 = std::time::Instant::now();
    let hz = a.hz.clamp(20.0, 960.0);
    let dt = 1.0 / hz;
    let fps = a.fps.max(1.0);
    let start = (from - a.preroll.max(0.0)).max(0.0);
    let end = to + 1.0;
    let steps = (((end - start) / fps) * hz - 1e-3).ceil().max(1.0) as usize;
    let frame_at = move |k: usize| start + k as f32 * dt * fps;
    let names: Vec<String> = m.data.rigid_bodies.iter().map(|b| b.name.clone()).collect();
    let n = names.len();
    let refs: Vec<i32> = m.data.rigid_bodies.iter().map(|b| reference_bone(m, b.bone)).collect();
    let note = (!m.attach_tracks.is_empty()).then(|| "this model follows another object; that object is held still in this test".to_string());

    // per step
    let mut rel: Vec<Vec<Vec3>> = vec![Vec::with_capacity(steps); n];
    let mut simulated = vec![false; n];
    let mut measured: Vec<bool> = Vec::with_capacity(steps);
    let mut step_frame: Vec<u32> = Vec::with_capacity(steps);
    let mut step_pen_max: Vec<f32> = Vec::with_capacity(steps);
    let mut step_pen_total: Vec<f32> = Vec::with_capacity(steps);
    let mut step_ke: Vec<f32> = Vec::with_capacity(steps);
    let mut step_pair: Vec<Option<(usize, usize, f32)>> = Vec::with_capacity(steps);
    let mut max_speed = vec![0.0f32; n];
    let mut pairs: std::collections::BTreeMap<(usize, usize), PairStat> = Default::default();
    let mut flip_max = 0.0f32;
    // engine counters (flips, blow-ups, snaps, joint holds per part) as they stood just before
    // the measured range and at its end; a fresh simulation starts them all at zero
    let mut cnt_before: (u32, u32, u32, Vec<u32>) = (0, 0, 0, vec![0; n]);
    let mut cnt_end = cnt_before.clone();
    let (mut t_last, mut ms_sum, mut ms_max, mut ms_n) = (std::time::Instant::now(), 0.0f64, 0.0f32, 0usize);

    let mut build = serde_json::Value::Null;
    let pose = m.pose_snapshot();
    let ran = run_private(m, cfg, frame_at, hz, steps, |k, st, ph, skel| {
        if k + 1 == steps {
            build = ph.build_info();
        }
        let ms = t_last.elapsed().as_secs_f32() * 1000.0;
        let f = frame_at(k + 1);
        let meas = f >= from && f < end;
        if meas && k > 0 {
            ms_sum += ms as f64;
            ms_max = ms_max.max(ms);
            ms_n += 1;
        }
        let fi = f.floor() as u32;
        measured.push(meas);
        step_frame.push(fi);
        let mut ke = 0.0f32;
        for i in 0..n {
            let p = match &st[i] {
                Some(s) => {
                    simulated[i] = true;
                    ke += s.energy;
                    if meas {
                        max_speed[i] = max_speed[i].max(s.vel.length());
                    }
                    let r = refs[i];
                    if r >= 0 { skel.states[r as usize].global.inverse().transform_point3(s.pos) } else { s.pos }
                }
                None => Vec3::ZERO,
            };
            rel[i].push(p);
        }
        let (mut pmax, mut ptot, mut strongest) = (0.0f32, 0.0f32, None::<(usize, usize, f32)>);
        if meas {
            for c in ph.contacts() {
                pmax = pmax.max(c.depth);
                ptot += c.depth;
                let key = (c.a.min(c.b), c.a.max(c.b));
                if strongest.is_none_or(|s| c.impulse > s.2) {
                    strongest = Some((key.0, key.1, c.impulse));
                }
                let e = pairs.entry(key).or_default();
                let first = e.last_frame.is_none();
                if first || c.impulse > e.impulse {
                    (e.impulse, e.impulse_frame) = (c.impulse, fi);
                }
                if first || c.depth > e.depth {
                    (e.depth, e.depth_frame) = (c.depth, fi);
                }
                if e.last_frame != Some(fi) {
                    e.frames += 1;
                    e.last_frame = Some(fi);
                }
            }
            flip_max = flip_max.max(ph.max_flip_deg);
        }
        let now = (ph.flip_events, ph.blowups, ph.snaps, ph.hold_counts.clone());
        if meas {
            cnt_end = now;
        } else if k == 0 || f < from {
            cnt_before = now.clone();
            cnt_end = now;
        }
        step_pen_max.push(pmax);
        step_pen_total.push(ptot);
        step_ke.push(ke);
        step_pair.push(strongest);
        t_last = std::time::Instant::now();
    });
    m.restore_pose(pose);
    ran?;

    // summary over the measured steps
    let idx: Vec<usize> = (0..measured.len()).filter(|&k| measured[k]).collect();
    let cnt = idx.len().max(1) as f32;
    let (mut pen_max, mut pen_max_frame, mut ke_max, mut ke_max_frame) = (0.0f32, from as u32, 0.0f32, from as u32);
    let (mut pen_sum, mut ke_sum) = (0.0f64, 0.0f64);
    for &k in &idx {
        if step_pen_max[k] > pen_max {
            pen_max = step_pen_max[k];
            pen_max_frame = step_frame[k];
        }
        if step_ke[k] > ke_max {
            ke_max = step_ke[k];
            ke_max_frame = step_frame[k];
        }
        pen_sum += step_pen_total[k] as f64;
        ke_sum += step_ke[k] as f64;
    }
    let flip_events = cnt_end.0.saturating_sub(cnt_before.0);
    let blowups = cnt_end.1.saturating_sub(cnt_before.1);
    let snaps = cnt_end.2.saturating_sub(cnt_before.2);
    let holds: Vec<u32> = (0..n).map(|i| cnt_end.3.get(i).copied().unwrap_or(0).saturating_sub(cnt_before.3.get(i).copied().unwrap_or(0))).collect();
    let hold_total: u32 = holds.iter().sum();

    // jitter per part
    let half = jitter_half_window(hz);
    let wanted = |i: usize| a.filter.as_ref().is_none_or(|f| names[i].contains(f.as_str()));
    let mut residuals: Vec<Option<Vec<Option<f32>>>> = vec![None; n];
    let mut rows: Vec<(usize, f32, f32, u32)> = Vec::new();
    let mut swing = vec![0.0f32; n];
    for i in (0..n).filter(|&i| simulated[i]) {
        swing[i] = swing_of(&rel[i], &measured);
        let (res, rms, jhz) = jitter_of(&rel[i], &measured, half, hz);
        let peak = res.iter().enumerate().filter_map(|(k, r)| r.map(|r| (k, r))).fold(None::<(usize, f32)>, |b, (k, r)| if b.is_none_or(|b| r > b.1) { Some((k, r)) } else { b });
        if wanted(i) {
            rows.push((i, rms, jhz, peak.map_or(from as u32, |p| step_frame[p.0])));
        }
        residuals[i] = Some(res);
    }
    rows.sort_by(|x, y| y.1.total_cmp(&x.1).then(x.0.cmp(&y.0)));
    let bone_name = |b: i32| if b >= 0 { m.data.bones[b as usize].name.clone() } else { "(model)".into() };
    let parts: Vec<serde_json::Value> = rows
        .iter()
        .take(a.limit)
        .map(|&(i, rms, jhz, pf)| json!({"name": names[i], "index": i, "reference_bone": bone_name(refs[i]), "jitter": rms, "jitter_hz": jhz, "swing": swing[i], "max_speed": max_speed[i], "peak_frame": pf, "hold_corrections": holds[i]}))
        .collect();

    // parts the joint-hold pass had to pull back, most first
    let mut held: Vec<usize> = (0..n).filter(|&i| holds[i] > 0 && wanted(i)).collect();
    held.sort_by(|x, y| holds[*y].cmp(&holds[*x]).then(x.cmp(y)));
    let held_rows: Vec<serde_json::Value> = held.iter().take(a.limit).map(|&i| json!({"name": names[i], "index": i, "hold_corrections": holds[i]})).collect();

    // pairs
    let mut pv: Vec<((usize, usize), PairStat)> = pairs.into_iter().collect();
    pv.sort_by(|x, y| y.1.impulse.total_cmp(&x.1.impulse).then(y.1.depth.total_cmp(&x.1.depth)).then(x.0.cmp(&y.0)));
    let pair_rows: Vec<serde_json::Value> = pv
        .iter()
        .take(a.limit)
        .map(|((pa, pb), s)| json!({"a": names[*pa], "b": names[*pb], "a_index": pa, "b_index": pb, "impulse_max": s.impulse, "impulse_frame": s.impulse_frame, "penetration_max": s.depth, "penetration_frame": s.depth_frame, "frames_touching": s.frames}))
        .collect();

    let mut out = json!({
        "model": m.name(), "from": from, "to": to, "preroll": from - start, "step_hz": hz, "fps": fps,
        "frames_measured": (to - from) as u32 + 1, "steps_measured": idx.len(),
        "jitter_window_steps": 2 * half + 1,
        "summary": {
            "penetration_max": pen_max, "penetration_max_frame": pen_max_frame,
            "penetration_total_avg": pen_sum / cnt as f64,
            "kinetic_energy_avg": ke_sum / cnt as f64, "kinetic_energy_max": ke_max, "kinetic_energy_max_frame": ke_max_frame,
            "max_flip_degrees": flip_max, "flip_events": flip_events,
            "blowups": blowups, "snaps": snaps, "hold_corrections": hold_total,
            "step_ms_avg": if ms_n > 0 { ms_sum / ms_n as f64 } else { 0.0 }, "step_ms_max": ms_max,
            "run_seconds": t0.elapsed().as_secs_f64(),
        },
        "engine_build": build,
        "parts_worst_jitter": parts,
        "parts_held": held_rows,
        "pairs_worst": pair_rows,
    });
    if let Some(nt) = note {
        out["note"] = json!(nt);
    }
    if a.per_frame {
        let r5 = |x: f32| (x as f64 * 1e5).round() / 1e5;
        let mut frames_out = Vec::new();
        let mut k0 = 0;
        for f in from as u32..=to as u32 {
            let ks: Vec<usize> = idx[k0..].iter().copied().take_while(|&k| step_frame[k] == f).collect();
            k0 += ks.len();
            if ks.is_empty() {
                continue;
            }
            let c = ks.len() as f32;
            let pmax = ks.iter().map(|&k| step_pen_max[k]).fold(0.0, f32::max);
            let ptot = ks.iter().map(|&k| step_pen_total[k]).sum::<f32>() / c;
            let ke = ks.iter().map(|&k| step_ke[k]).sum::<f32>() / c;
            let mut worst: Option<(usize, f32)> = None;
            for i in (0..n).filter(|&i| wanted(i)) {
                if let Some(res) = &residuals[i] {
                    for &k in &ks {
                        if let Some(r) = res[k] {
                            if worst.is_none_or(|w| r > w.1) {
                                worst = Some((i, r));
                            }
                        }
                    }
                }
            }
            let strong = ks.iter().filter_map(|&k| step_pair[k]).fold(None::<(usize, usize, f32)>, |b, p| if b.is_none_or(|b| p.2 > b.2) { Some(p) } else { b });
            frames_out.push(json!([
                f, r5(pmax), r5(ptot), r5(ke),
                worst.map(|w| w.0 as i64).unwrap_or(-1), r5(worst.map_or(0.0, |w| w.1)),
                strong.map_or(String::new(), |p| format!("{}|{}", names[p.0], names[p.1])), r5(strong.map_or(0.0, |p| p.2)),
            ]));
        }
        out["per_frame"] = json!({
            "columns": ["frame", "penetration_max", "penetration_total", "kinetic_energy", "worst_jitter_part_index", "its_residual", "strongest_pair", "its_impulse"],
            "rows": frames_out,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{jitter_half_window, jitter_of, run_private, swing_of, worst_stretch};
    use crate::model::{Bone, ModelData, RigidBody, RigidMode, Shape};
    use glam::Vec3;
    use serde_json::{json, Value};

    /// An app with the demo mannequin (hair on physics) selected.
    fn app_with_mannequin() -> crate::app::App {
        let mut app = crate::selftest_tlperf::headless_app(&egui::Context::default());
        let mi = app.scene.add_model(crate::demo::mannequin());
        app.scene.models[mi].motion = crate::demo::dance();
        app.scene.selected = Some(mi);
        app.scene.stage.physics = true;
        app
    }

    /// A settle test's numbers without its timings (which differ from run to run).
    fn untimed(mut v: Value) -> Value {
        if let Some(o) = v.as_object_mut() {
            o.remove("step_ms_avg");
            o.remove("step_ms_max");
        }
        v
    }

    fn call(app: &mut crate::app::App, name: &str, a: Value) -> Value {
        app.tool_more(name, &a).expect("the tool exists").unwrap_or_else(|e| panic!("{name} failed: {e}"))
    }

    #[test]
    fn the_settle_test_gives_the_same_numbers_every_time_and_lists_the_worst_part_first() {
        // If this fails, physics_settle_test depends on the clock or on the live simulation (so
        // an AI comparing settings can't trust a difference), or its list isn't worst first.
        let mut app = app_with_mannequin();
        let args = json!({"frame": 30, "seconds": 3});
        let a = call(&mut app, "physics_settle_test", args.clone());
        // the live simulation moving on in between must not change the result
        for _ in 0..20 {
            app.scene.evaluate();
        }
        let b = call(&mut app, "physics_settle_test", args);
        assert_eq!(untimed(a.clone()), untimed(b), "same input, same numbers");
        let parts = a["parts"].as_array().unwrap();
        assert!(!parts.is_empty(), "the hair parts are listed");
        assert!(parts[0]["name"].as_str().is_some_and(|n| n.starts_with("rb ")));
        let rms: Vec<f64> = parts.iter().map(|p| p["rms_movement"].as_f64().unwrap()).collect();
        assert!(rms.windows(2).all(|w| w[0] >= w[1]), "worst first: {rms:?}");
        assert!(a["kinetic_energy_end"].as_f64().unwrap().is_finite());
        assert!(a["kinetic_energy_last_2s_avg"].as_f64().unwrap() >= 0.0);
    }

    #[test]
    fn engine_settings_change_live_show_in_get_physics_and_undo() {
        // If this fails, set_physics_engine doesn't reach get_physics, isn't undoable, or a
        // changed engine setting has no effect on the simulation.
        let mut app = app_with_mannequin();
        let base = call(&mut app, "physics_settle_test", json!({"frame": 30, "seconds": 2}));
        let r = call(&mut app, "set_physics_engine", json!({"settings": {"num_solver_iterations": 12, "contact_softness": {"natural_frequency": 50, "damping_ratio": 2}, "joint_softness": {"natural_frequency": 500}, "contact_skin": 0.02, "min_box_thickness": 0.05, "length_unit": 10, "ccd": true}}));
        assert_eq!(r["default"], json!(false));
        let g = call(&mut app, "get_physics", json!({}));
        let e = &g["settings"]["engine"];
        assert_eq!(e["num_solver_iterations"], json!(12));
        assert_eq!(e["contact_natural_frequency"].as_f64(), Some(50.0));
        assert_eq!(e["joint_natural_frequency"].as_f64(), Some(500.0));
        assert_eq!(e["ccd"], json!(true));
        let changed = call(&mut app, "physics_settle_test", json!({"frame": 30, "seconds": 2}));
        assert_ne!(base["parts"], changed["parts"], "the engine settings change the simulation");
        call(&mut app, "physics_undo", json!({}));
        assert_eq!(app.scene.physics_cfg.engine, crate::physics::EngineCfg::default(), "undo puts the engine back");
        let back = call(&mut app, "physics_settle_test", json!({"frame": 30, "seconds": 2}));
        assert_eq!(untimed(base), untimed(back), "and the simulation is as before");
    }

    /// A dance test's numbers without its timings.
    fn untimed_dance(mut v: Value) -> Value {
        if let Some(o) = v["summary"].as_object_mut() {
            o.remove("step_ms_avg");
            o.remove("step_ms_max");
            o.remove("run_seconds");
        }
        v
    }

    fn hair_row(r: &Value, name: &str) -> Value {
        r["parts_worst_jitter"].as_array().unwrap().iter().find(|p| p["name"] == name).cloned().unwrap_or_else(|| panic!("{name} missing: {r}"))
    }

    #[test]
    fn the_dance_test_gives_the_same_numbers_every_time() {
        // If this fails, physics_dance_test depends on the clock or on the live simulation, so
        // a difference between two engine settings can't be trusted.
        let mut app = app_with_mannequin();
        let args = json!({"from": 40, "to": 100, "preroll": 30});
        let a = call(&mut app, "physics_dance_test", args.clone());
        let b = call(&mut app, "physics_dance_test", args);
        assert_eq!(untimed_dance(a.clone()), untimed_dance(b), "same input, same numbers");
        assert_eq!(a["frames_measured"], json!(61));
        assert_eq!(a["jitter_window_steps"], json!(7), "about 0.1 s at 60 Hz");
        assert_eq!(a["per_frame"]["rows"].as_array().unwrap().len(), 61, "one row per frame");
        assert!(a["summary"]["run_seconds"].as_f64().is_some());
        assert_eq!(hair_row(&a, "rb 1")["reference_bone"], json!("head"), "hair is measured against the head");
    }

    #[test]
    fn the_dance_test_really_plays_the_motion() {
        // If this fails, the private run holds one frame instead of advancing with time (the
        // frame silently stays fixed), so dance tests would measure a still pose.
        let mut app = app_with_mannequin();
        let mi = app.scene.selected.unwrap();
        let cfg = app.scene.physics_cfg.clone();
        let center = app.scene.models[mi].data.bone_index("center").unwrap();
        let m = &mut app.scene.models[mi];
        run_private(m, &cfg, |_| 30.0, 60.0, 120, |_, _, _, _| {}).unwrap();
        let held = m.skel.global_pos(center);
        run_private(m, &cfg, |k| 30.0 + k as f32 * 0.5, 60.0, 90, |_, _, _, _| {}).unwrap();
        let played = m.skel.global_pos(center);
        assert!((played - held).length() > 0.1, "the motion moved the body: {held:?} → {played:?}");
        let dance = call(&mut app, "physics_dance_test", json!({"from": 30, "to": 150}));
        let settle = call(&mut app, "physics_settle_test", json!({"frame": 30, "seconds": 4}));
        let still = settle["parts"].as_array().unwrap().iter().find(|p| p["name"] == "rb 3").unwrap()["max_speed"].as_f64().unwrap();
        let moving = hair_row(&dance, "rb 3")["max_speed"].as_f64().unwrap();
        assert!(moving > still * 2.0 + 0.5, "dancing hair moves faster ({moving}) than hair held still ({still})");
    }

    #[test]
    fn the_dance_test_leaves_the_live_scene_untouched() {
        // If this fails, a dance test moved the playhead, changed the live simulation or pose,
        // or added undo steps — measuring must never change the user's scene.
        let mut app = app_with_mannequin();
        let mi = app.scene.selected.unwrap();
        app.scene.frame = 12.0;
        for _ in 0..5 {
            app.scene.evaluate();
        }
        let m = &app.scene.models[mi];
        let parts = |m: &crate::scene::ModelInstance| (0..m.data.rigid_bodies.len()).map(|i| m.physics.as_ref().unwrap().body_motion(i).map(|s| s.pos)).collect::<Vec<_>>();
        let before = (app.scene.frame, parts(m), m.skel.global_pos(5), m.skin.clone(), app.undo.len(), app.redo.len());
        call(&mut app, "physics_dance_test", json!({"from": 60, "to": 120}));
        let m = &app.scene.models[mi];
        let after = (app.scene.frame, parts(m), m.skel.global_pos(5), m.skin.clone(), app.undo.len(), app.redo.len());
        assert!(before == after, "playhead, live parts, pose and undo stacks are as before");
    }

    #[test]
    fn jitter_tells_calm_swinging_from_buzzing() {
        // If this fails, the jitter number no longer separates smooth swinging (which the dance
        // causes) from fast shaking (10–30 Hz buzz), so it can't be used to tune the engine.
        let hz = 60.0;
        let n = 240;
        let measured = vec![true; n];
        let calm: Vec<Vec3> = (0..n).map(|k| Vec3::new((k as f32 / hz * std::f32::consts::TAU * 0.7).sin() * 0.8, -2.0, 0.0)).collect();
        let buzz: Vec<Vec3> = calm.iter().enumerate().map(|(k, p)| *p + Vec3::new(0.0, 0.0, if k % 4 < 2 { 0.05 } else { -0.05 })).collect();
        let half = jitter_half_window(hz);
        let (_, j_calm, _) = jitter_of(&calm, &measured, half, hz);
        let (res, j_buzz, f_buzz) = jitter_of(&buzz, &measured, half, hz);
        assert!(j_calm < 0.01, "a 0.7 Hz swing of 0.8 units is calm: {j_calm}");
        assert!(j_buzz > 5.0 * j_calm && j_buzz > 0.03, "a 15 Hz buzz scores clearly higher: {j_buzz} vs {j_calm}");
        assert!((f_buzz - 15.0).abs() < 2.0, "and is reported near 15 Hz: {f_buzz}");
        assert!(res[..half].iter().all(|r| r.is_none()) && res[n - half..].iter().all(|r| r.is_none()), "the ends without a full window are left out");
        assert_eq!(jitter_half_window(120.0) * 2 + 1, 13);
    }

    #[test]
    fn a_calm_part_stays_low_when_the_body_makes_a_sharp_fast_move() {
        // If this fails, jitter is measured in the world again (or against the wrong bone): a
        // fast move of the whole body would then count as shaking.
        let mut app = app_with_mannequin();
        // the first hair link is held firmly to the head: it moves exactly with the body
        let mut d = crate::demo::mannequin();
        d.joints[0].ang_min = Vec3::ZERO;
        d.joints[0].ang_max = Vec3::ZERO;
        d.name = "Stiff".into();
        let mi = app.scene.add_model(d);
        app.scene.selected = Some(mi);
        // one sharp sideways jump of the whole body: 2 units out and back in 4 frames
        let mut mo = crate::motion::Motion::default();
        for (f, x) in [(0u32, 0.0f32), (80, 0.0), (82, 2.0), (84, 0.0), (240, 0.0)] {
            mo.set_bone_key("center", crate::motion::BoneKey { frame: f, pos: Vec3::new(x, 0.0, 0.0), rot: glam::Quat::IDENTITY, curves: [crate::motion::Curve::LINEAR; 4] });
        }
        app.scene.models[mi].motion = mo;
        let r = call(&mut app, "physics_dance_test", json!({"model": mi, "from": 60, "to": 110, "per_frame": false}));
        let row = hair_row(&r, "rb 1");
        let rel = row["jitter"].as_f64().unwrap() as f32;
        // the same run measured in the world
        let cfg = app.scene.physics_cfg.clone();
        let mut world: Vec<Vec3> = Vec::new();
        run_private(&mut app.scene.models[mi], &cfg, |k| k as f32 * 0.5, 60.0, 240, |_, st, _, _| world.push(st[1].unwrap().pos)).unwrap();
        let measured: Vec<bool> = (0..world.len()).map(|k| k >= 120).collect();
        let (_, w, _) = jitter_of(&world, &measured, 3, 60.0);
        assert!(w > 0.08, "in the world the jump looks like a shake: {w}");
        assert!(rel < 0.02 && rel < 0.1 * w, "relative to the head the part is calm: {rel} (world {w})");
        assert!(row["max_speed"].as_f64().unwrap() > 10.0, "it did move fast: {row}");
    }

    #[test]
    fn the_dance_test_explains_bad_requests() {
        // If this fails, a wrong call gives a vague or no error instead of saying what to fix.
        let mut app = app_with_mannequin();
        let err = |app: &mut crate::app::App, a: Value| app.tool_more("physics_dance_test", &a).unwrap().unwrap_err();
        assert!(err(&mut app, json!({"from": 100, "to": 50})).contains("before"));
        assert!(err(&mut app, json!({"from": 0, "to": 2000})).contains("at most 1800"));
        assert!(err(&mut app, json!({"to": 20})).contains("from is required"));
        let mi = app.scene.selected.unwrap();
        app.scene.models[mi].visible = false;
        assert!(err(&mut app, json!({"from": 0, "to": 20})).contains("hidden"));
        app.scene.models[mi].visible = true;
        let mut plain = crate::demo::mannequin();
        plain.rigid_bodies.clear();
        plain.joints.clear();
        plain.name = "Plain".into();
        let pi = app.scene.add_model(plain);
        assert!(err(&mut app, json!({"model": pi, "from": 0, "to": 20})).contains("no physics"));
    }

    #[test]
    fn the_bullet_experiments_switch_live_over_mcp_as_preferences_not_project_settings() {
        // If this fails, the bullet_* switches of set_physics_engine don't reach the engine or
        // Preferences, get saved in the project, or `defaults` doesn't turn them off again.
        let mut app = app_with_mannequin();
        let r = call(&mut app, "set_physics_engine", json!({"settings": {"bullet_additional_damping": true, "bullet_friction_combine": true, "bullet_springs": true}}));
        let on = crate::physics::BulletToggles { additional_damping: true, friction_combine: true, springs: true, ..Default::default() };
        assert_eq!(r["bullet_experiments"]["springs"], json!(true));
        assert_eq!(app.prefs.physics_bullet, on, "kept in Preferences");
        assert_eq!(app.scene.physics_cfg.engine.bullet, on, "and live in the engine");
        assert_eq!(call(&mut app, "get_physics", json!({}))["bullet_experiments"]["friction_combine"], json!(true));
        let saved = serde_json::to_string(&app.scene.physics_cfg).unwrap();
        assert!(!saved.contains("bullet") && !saved.contains("springs\":true"), "not in the project: {saved}");
        call(&mut app, "physics_undo", json!({}));
        assert_eq!(app.scene.physics_cfg.engine.bullet, on, "undo leaves preferences alone");
        call(&mut app, "set_physics_engine", json!({"settings": {"defaults": true}}));
        assert_eq!(app.prefs.physics_bullet, Default::default(), "defaults turns them all off");
        assert_eq!(app.scene.physics_cfg.engine, crate::physics::EngineCfg::default());
    }

    /// A floor that follows its bone and a ball on it (its centre at `y`; 1.0 = just touching).
    fn ball_at(y: f32) -> ModelData {
        let mut d = ModelData { name: "Ball".into(), ..Default::default() };
        d.bones.push(Bone::new("root", glam::Vec3::ZERO, -1));
        d.bones.push(Bone::new("ball", glam::Vec3::new(0.0, y, 0.0), 0));
        let body = |name: &str, bone, shape, size, position, mode| RigidBody {
            name: name.into(),
            bone,
            group: 0,
            mask: 0xFFFF,
            shape,
            size,
            position,
            rotation: glam::Vec3::ZERO,
            mass: 1.0,
            linear_damping: 0.5,
            angular_damping: 0.5,
            restitution: 0.0,
            friction: 0.5,
            mode,
        };
        d.rigid_bodies.push(body("floor", 0, Shape::Box, glam::Vec3::new(10.0, 0.5, 10.0), glam::Vec3::new(0.0, -0.5, 0.0), RigidMode::FollowBone));
        d.rigid_bodies.push(body("ball", 1, Shape::Sphere, glam::Vec3::new(1.0, 0.0, 0.0), glam::Vec3::new(0.0, y, 0.0), RigidMode::Physics));
        d
    }

    fn ball_on_floor() -> ModelData {
        ball_at(1.0)
    }

    #[test]
    fn the_settle_test_scores_clipping_and_the_corrective_speed_setting_changes_it() {
        // If this fails, physics_settle_test doesn't report how deep parts overlap, or
        // set_physics_engine's normalized_max_corrective_velocity / warmstart_coefficient
        // don't reach the engine (or get_physics).
        // the ball starts half sunk into the floor (0.5 deep)
        let mut app = crate::selftest_tlperf::headless_app(&egui::Context::default());
        let mi = app.scene.add_model(ball_at(0.5));
        app.scene.selected = Some(mi);
        app.scene.stage.physics = true;
        app.scene.physics_cfg.settle_steps = 0;
        let normal = call(&mut app, "physics_settle_test", json!({"frame": 0, "seconds": 3}));
        let max = normal["penetration_max_last_2s"].as_f64().unwrap();
        let total = normal["penetration_total_last_2s_avg"].as_f64().unwrap();
        assert!((0.0..0.25).contains(&max) && total >= 0.0, "pushed back out: {max} {total}");
        // without any push back out, it stays sunk in
        call(&mut app, "set_physics_engine", json!({"settings": {"normalized_max_corrective_velocity": 0.0, "warmstart_coefficient": 0.25}}));
        let e = &call(&mut app, "get_physics", json!({}))["settings"]["engine"];
        assert_eq!(e["normalized_max_corrective_velocity"].as_f64(), Some(0.0));
        assert_eq!(e["warmstart_coefficient"].as_f64(), Some(0.25));
        let sunk = call(&mut app, "physics_settle_test", json!({"frame": 0, "seconds": 3}));
        assert!(sunk["penetration_max_last_2s"].as_f64().unwrap() > 0.3, "stays in without the push-out: {sunk}");
        call(&mut app, "physics_undo", json!({}));
        assert_eq!(app.scene.physics_cfg.engine, crate::physics::EngineCfg::default());
    }

    #[test]
    fn physics_contacts_lists_the_ball_pressing_on_the_floor() {
        // If this fails, physics_contacts doesn't see touching parts, names them wrongly or
        // loses the push between them.
        let mut app = crate::selftest_tlperf::headless_app(&egui::Context::default());
        let mi = app.scene.add_model(ball_on_floor());
        app.scene.selected = Some(mi);
        app.scene.stage.physics = true;
        for _ in 0..90 {
            app.scene.evaluate();
        }
        let r = call(&mut app, "physics_contacts", json!({}));
        let pairs = r["pairs"].as_array().unwrap();
        assert_eq!(pairs.len(), 1, "one touching pair: {r}");
        let names = [pairs[0]["a"].as_str().unwrap(), pairs[0]["b"].as_str().unwrap()];
        assert!(names.contains(&"floor") && names.contains(&"ball"));
        assert!(pairs[0]["normal_impulse"].as_f64().unwrap() > 0.0, "the ball's weight pushes on the floor");
        assert!(pairs[0]["penetration"].as_f64().unwrap() >= 0.0);
        let none = call(&mut app, "physics_contacts", json!({"filter": "nothing like this"}));
        assert_eq!(none["count"], json!(0), "the filter works");
    }

    #[test]
    fn physics_trace_records_every_step_and_finds_a_swing() {
        // If this fails, physics_trace misses steps, mixes up bodies, or can't tell a swinging
        // part (its frequency) from one at rest.
        let mut app = app_with_mannequin();
        let r = call(&mut app, "physics_trace", json!({"bodies": ["rb 3", 0], "steps": 90, "frame": 30}));
        let b = r["bodies"].as_array().unwrap();
        assert_eq!(b[0]["name"], json!("rb 3"));
        assert_eq!(b[0]["samples"].as_array().unwrap().len(), 90, "one sample per step");
        assert_eq!(b[0]["samples"][0].as_array().unwrap().len(), 7, "time, position, velocity");
        assert_eq!(b[1]["follows_bone"], json!(true), "the head follows its bone: no samples");
        let again = call(&mut app, "physics_trace", json!({"bodies": ["rb 3", 0], "steps": 90, "frame": 30}));
        assert_eq!(r, again, "a run from a reset repeats exactly");
        // the live simulation keeps going from where it is
        let live = call(&mut app, "physics_trace", json!({"bodies": [3], "steps": 30}));
        assert_eq!(live["live"], json!(true));
        assert_eq!(live["bodies"][0]["samples"].as_array().unwrap().len(), 30);
        // a test signal: a sine of 2 Hz sampled at 60 Hz for 2 s is found as 2 Hz
        let mut t = super::Track::default();
        for k in 0..120 {
            let x = (k as f32 / 60.0 * 2.0 * std::f32::consts::TAU).sin();
            t.push(&crate::physics::BodyMotion { pos: glam::Vec3::new(x, 0.0, 0.0), vel: glam::Vec3::ZERO, angvel: glam::Vec3::ZERO, energy: 0.0 });
        }
        assert!((t.frequency(60.0) - 2.0).abs() < 0.3, "found {} Hz", t.frequency(60.0));
        assert!(t.drift() < 0.1);
    }

    #[test]
    fn the_calmer_engine_settings_are_the_default_and_old_projects_get_them_too() {
        // If this fails, the defaults chosen in research round 4 (half warm start, 2
        // stabilization passes) were lost, or a project saved without engine settings
        // doesn't pick them up.
        let e = crate::physics::EngineCfg::default();
        assert_eq!(e.warmstart_coefficient, 0.5);
        assert_eq!(e.num_internal_stabilization_iterations, 2);
        let old: crate::physics::EngineCfg = serde_json::from_str("{}").unwrap();
        assert_eq!(old, e);
        let app = crate::selftest_tlperf::headless_app(&egui::Context::default());
        assert_eq!(app.scene.physics_cfg.engine, e);
    }

    #[test]
    fn swing_tells_a_still_part_from_a_swinging_one() {
        // If this fails, `swing` no longer measures how widely a part moves around its average
        // place, so a tail that hangs dead still can't be told from one that swings.
        let n = 120;
        let still = vec![Vec3::new(0.0, -2.0, 0.0); n];
        let measured = vec![true; n];
        assert!(swing_of(&still, &measured) < 1e-6);
        // a full circle of radius 0.8 around (0, -2, 0): every point is 0.8 from the middle
        let circle: Vec<Vec3> = (0..n).map(|k| {
            let a = k as f32 / n as f32 * std::f32::consts::TAU;
            Vec3::new(a.cos() * 0.8, -2.0, a.sin() * 0.8)
        }).collect();
        assert!((swing_of(&circle, &measured) - 0.8).abs() < 1e-3);
        // steps outside the measured range don't count
        let mut part = still.clone();
        part[0] = Vec3::splat(50.0);
        let mut m = measured.clone();
        m[0] = false;
        assert!(swing_of(&part, &m) < 1e-6);
    }

    #[test]
    fn the_dance_test_reports_swing_and_engine_counts() {
        // If this fails, the dance test lost its swing column or its run counts (blow-ups,
        // snaps, flips, joint holds), which the engine screening uses to drop bad settings.
        let mut app = app_with_mannequin();
        let mut d = crate::demo::mannequin();
        d.joints[0].ang_min = Vec3::ZERO;
        d.joints[0].ang_max = Vec3::ZERO;
        d.name = "Stiff".into();
        let mi = app.scene.add_model(d);
        app.scene.selected = Some(mi);
        let r = call(&mut app, "physics_dance_test", json!({"model": mi, "from": 30, "to": 150, "per_frame": false}));
        let stiff = hair_row(&r, "rb 1")["swing"].as_f64().unwrap();
        let free = hair_row(&r, "rb 3")["swing"].as_f64().unwrap();
        assert!(stiff < 1e-3, "the part locked to the head doesn't swing: {stiff}");
        assert!(free > 0.01 && free > 20.0 * stiff, "the loose hair end does: {free}");
        let s = &r["summary"];
        for k in ["blowups", "snaps", "flip_events", "hold_corrections"] {
            assert!(s[k].as_u64().is_some(), "{k} is reported: {s}");
        }
        let per_part: u64 = r["parts_worst_jitter"].as_array().unwrap().iter().map(|p| p["hold_corrections"].as_u64().unwrap()).sum();
        let listed: u64 = r["parts_held"].as_array().unwrap().iter().map(|p| p["hold_corrections"].as_u64().unwrap()).sum();
        assert!(per_part <= s["hold_corrections"].as_u64().unwrap() && listed == s["hold_corrections"].as_u64().unwrap(), "the total adds up: {r}");
    }

    #[test]
    fn switching_the_weld_setting_live_rebuilds_the_simulation_safely() {
        // If this fails, changing weld_locked_joints over MCP leaves the old build in place,
        // panics, or starts the parts away from their bones; or the setting isn't undoable.
        let mut app = app_with_mannequin();
        let mut d = crate::demo::mannequin();
        for j in d.joints.iter_mut().skip(1) {
            (j.ang_min, j.ang_max, j.lin_min, j.lin_max) = (Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO);
        }
        d.name = "Locked".into();
        let mi = app.scene.add_model(d);
        app.scene.selected = Some(mi);
        let build = |app: &mut crate::app::App| {
            app.scene.evaluate();
            app.scene.models[mi].physics.as_ref().unwrap().build_info()
        };
        // start from "Rigid (classic)": every locked link welded
        let mut rigid = app.scene.physics_cfg.engine.clone();
        crate::physics::LockedJoints::Rigid.apply(&mut rigid);
        app.scene.physics_cfg.engine = rigid.clone();
        let all = build(&mut app);
        assert!(all["welded_joints"].as_u64().unwrap() > 0, "the locked hair links are welded: {all}");
        for w in ["none", "no_body_contact", "all", "none"] {
            call(&mut app, "set_physics_engine", json!({"settings": {"weld_locked_joints": w}}));
            for k in 0..30 {
                app.scene.frame = k as f32;
                app.scene.evaluate();
            }
            let b = build(&mut app);
            assert_eq!(b["weld_locked_joints"], json!(w), "rebuilt for {w}");
            let ph = app.scene.models[mi].physics.as_ref().unwrap();
            assert!((0..app.scene.models[mi].data.rigid_bodies.len()).all(|i| ph.body_motion(i).is_none_or(|s| s.pos.is_finite())));
        }
        let none = build(&mut app);
        assert_eq!(none["welded_joints"], json!(0));
        assert_eq!(none["engine_joints"].as_u64().unwrap(), all["engine_joints"].as_u64().unwrap() + all["welded_joints"].as_u64().unwrap(), "every joint is an engine joint");
        let g = call(&mut app, "get_physics", json!({}));
        assert_eq!(g["settings"]["engine"]["weld_locked_joints"], json!("none"));
        let err = app.tool_more("set_physics_engine", &json!({"settings": {"weld_locked_joints": "some"}})).unwrap().unwrap_err();
        assert!(err.contains("no_body_contact"), "{err}");
        let r = call(&mut app, "set_physics_engine", json!({"settings": {"locked_joint_softness": {"natural_frequency": 133.5, "damping_ratio": 10}, "locked_extra_iterations": 4, "hold_joint_distance": 0.6}}));
        assert_eq!(r["engine"]["locked_joint_natural_frequency"].as_f64(), Some(133.5));
        assert_eq!(r["engine"]["locked_extra_iterations"], json!(4));
        call(&mut app, "set_physics_engine", json!({"settings": {"locked_joint_softness": "none"}}));
        assert_eq!(app.scene.physics_cfg.engine.locked_joint_natural_frequency, 0.0);
        for _ in 0..4 {
            call(&mut app, "physics_undo", json!({}));
        }
        // back to the weld test's first setting (Rigid)
        while app.scene.physics_cfg.engine != rigid {
            let before = app.scene.physics_cfg.engine.clone();
            call(&mut app, "physics_undo", json!({}));
            assert_ne!(before, app.scene.physics_cfg.engine, "undo must make progress");
        }
        assert_eq!(build(&mut app)["weld_locked_joints"], json!("all"), "undo rebuilds with welding");
    }

    #[test]
    fn worst_stretch_names_the_bone_pulled_furthest_from_its_parent() {
        // If this fails, the stretch that render_video's stretch_log and get_physics report is
        // measured differently from the selftest (wrong bone, ratio or extra length), so a
        // picture can't be matched to a selftest line.
        let mut app = app_with_mannequin();
        let mi = app.scene.selected.unwrap();
        app.scene.evaluate();
        let m = &mut app.scene.models[mi];
        let b = (0..m.data.bones.len()).rev().find(|&b| m.physics_bones[b] && m.data.bones[b].parent >= 0).unwrap();
        let p = m.data.bones[b].parent as usize;
        let rest = (m.data.bones[b].position - m.data.bones[p].position).length();
        assert!(rest >= 0.05);
        let dir = (m.skel.global_pos(b) - m.skel.global_pos(p)).normalize();
        let pulled = m.skel.global_pos(p) + dir * rest * 5.0;
        m.skel.states[b].global.w_axis = pulled.extend(1.0);
        let w = worst_stretch(m, &app.scene.camera).unwrap();
        assert_eq!(w["bone"], json!(m.data.bones[b].name));
        assert!((w["ratio"].as_f64().unwrap() - 5.0).abs() < 1e-3, "{w}");
        assert!((w["extra"].as_f64().unwrap() - 4.0 * rest as f64).abs() < 1e-3, "{w}");
        let sc = w["screen_16x9"].as_array().unwrap();
        assert!(sc.iter().all(|v| (0.0..=1.0).contains(&v.as_f64().unwrap())), "the default camera sees it: {w}");
    }
}
