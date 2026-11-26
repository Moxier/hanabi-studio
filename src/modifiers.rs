//! Motion modifiers: live, non-destructive changes stacked on top of the keys.
//!
//! The keys stay as they are. When the motion is evaluated the stack runs after the curves and
//! before IK and physics (keys → curves → modifiers → IK → physics), so a smoothed arm still
//! swings the hair. Each bone (and the camera) is worked out once for every whole frame and the
//! change is kept; in-between frames blend two kept frames. That makes the result a
//! deterministic simulation: scrubbing, jumping and playing all give the same pose.

use crate::model::ModelData;
use crate::motion::{CameraKey, Motion};
use glam::{Quat, Vec3};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

/// What a modifier works on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ModTarget {
    Bones(Vec<String>),
    /// A display frame of the model (腕, 足, 髪…), by name.
    BoneGroup(String),
    AllBones,
    Camera,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum SmoothMode {
    /// Eases into poses and overshoots a little at the ends of moves.
    Spring,
    /// Removes jitter, no overshoot.
    Gaussian,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SmoothParams {
    pub mode: SmoothMode,
    /// Spring: frames of lag (1–30).
    pub smoothness: f32,
    /// Spring: 0 = no overshoot, about 0.6 = clearly springy.
    pub bounce: f32,
    /// Spring: how quickly the wobble after a move dies down (0–1).
    pub settle: f32,
    /// Gaussian: frames on each side that are averaged.
    pub radius: f32,
    /// Camera only: smooth each shot on its own, so cuts (keys one frame apart) stay sharp.
    pub keep_cuts: bool,
}

impl Default for SmoothParams {
    fn default() -> Self {
        Self { mode: SmoothMode::Spring, smoothness: 4.0, bounce: 0.25, settle: 0.5, radius: 3.0, keep_cuts: true }
    }
}

/// Smooth random motion added on top (the same every playback and render: it comes from the
/// seed, never from chance).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NoiseParams {
    /// How far it moves (model units; the camera's target point).
    pub pos_amp: f32,
    /// How far it turns, in degrees.
    pub rot_amp: f32,
    /// Speed of the wobble, in times per second.
    pub freq: f32,
    /// 1 = smooth sway, 2–3 = adds finer, quicker detail.
    pub octaves: u32,
    pub seed: u32,
    /// Which axes (X, Y, Z) it moves and turns on.
    pub axes: [bool; 3],
    /// Camera only: start a fresh wobble (new seed) at every camera cut.
    pub restart_at_cuts: bool,
}

impl Default for NoiseParams {
    fn default() -> Self {
        Self { pos_amp: 0.0, rot_amp: 1.5, freq: 0.5, octaves: 2, seed: 1, axes: [true; 3], restart_at_cuts: false }
    }
}

/// Ready-made Noise settings: (name, settings, what it's for).
pub fn noise_presets(camera: bool) -> Vec<(&'static str, NoiseParams, &'static str)> {
    let n = |pos_amp: f32, rot_amp: f32, freq: f32, octaves: u32, axes: [bool; 3]| NoiseParams { pos_amp, rot_amp, freq, octaves, seed: 1, axes, restart_at_cuts: false };
    if camera {
        vec![
            ("Handheld", n(0.06, 0.6, 0.6, 2, [true; 3]), "A slow, small wobble, like a camera held by hand"),
            ("Walking cam", n(0.18, 0.9, 1.8, 2, [true; 3]), "Steps: a bob about twice a second"),
            ("Earthquake", n(0.7, 2.5, 9.0, 3, [true; 3]), "Fast and big shaking"),
            ("Drone float", n(0.35, 0.4, 0.15, 1, [true; 3]), "A very slow drift, like a hovering drone"),
        ]
    } else {
        vec![
            ("Idle breathing", n(0.0, 1.2, 0.25, 1, [true, false, false]), "The upper body (上半身, 上半身2) bends gently forward and back, about every 4 seconds"),
            ("Nervous", n(0.0, 1.5, 3.0, 3, [true; 3]), "Small, quick, restless twitches on the chosen bones"),
            ("Wind sway", n(0.0, 4.0, 0.4, 2, [true, false, true]), "Hair or accessory bones sway in a breeze (bones moved by physics follow the physics instead)"),
        ]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ModKind {
    Smooth(SmoothParams),
    Noise(NoiseParams),
}

impl ModKind {
    pub fn name(&self) -> &'static str {
        match self {
            ModKind::Smooth(_) => "Smooth",
            ModKind::Noise(_) => "Noise",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Modifier {
    pub id: u64,
    pub kind: ModKind,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// 0..1: blends the original motion into the modified one.
    #[serde(default = "one")]
    pub strength: f32,
    pub target: ModTarget,
    /// None = the whole motion; otherwise these frames, fading in and out over 6 frames.
    #[serde(default)]
    pub range: Option<(u32, u32)>,
    /// Bones moved by physics (hair, skirt) are left alone unless this is ticked.
    #[serde(default)]
    pub include_physics: bool,
}

fn yes() -> bool {
    true
}
fn one() -> f32 {
    1.0
}

/// Frames a ranged modifier takes to fade in and out.
pub const FADE: f32 = 6.0;

impl Modifier {
    pub fn new(kind: ModKind, target: ModTarget) -> Self {
        Self { id: new_mod_id(), kind, enabled: true, strength: 1.0, target, range: None, include_physics: false }
    }

    /// How much of the modifier applies at a frame (strength × range fade).
    pub fn weight(&self, f: u32) -> f32 {
        let s = self.strength.clamp(0.0, 1.0);
        match self.range {
            None => s,
            Some((a, b)) => {
                if f < a || f > b {
                    return 0.0;
                }
                let ss = |x: f32| {
                    let x = x.clamp(0.0, 1.0);
                    x * x * (3.0 - 2.0 * x)
                };
                s * ss((f - a) as f32 / FADE) * ss((b - f) as f32 / FADE)
            }
        }
    }

    fn first_frame(&self) -> usize {
        self.range.map(|r| r.0 as usize).unwrap_or(0)
    }

    /// Short description of what it works on ("12 bones", "Camera").
    pub fn target_summary(&self) -> String {
        match &self.target {
            ModTarget::Bones(v) if v.len() == 1 => v[0].clone(),
            ModTarget::Bones(v) => format!("{} bones", v.len()),
            ModTarget::BoneGroup(g) => format!("Group {g}"),
            ModTarget::AllBones => "All bones".into(),
            ModTarget::Camera => "Camera".into(),
        }
    }
}

/// Ids stay unique across saves and runs (they name the modifier's card in the panel).
pub fn new_mod_id() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    t ^ NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed).wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

/// The modifiers that change anything (on, with some strength).
pub fn active<'a>(list: &'a [Modifier], camera: bool) -> Vec<&'a Modifier> {
    list.iter().filter(|m| m.enabled && m.strength > 0.0 && (m.target == ModTarget::Camera) == camera).collect()
}

// ───────────────────────── fast hashing (cache keys)

struct Fx(u64);
impl Fx {
    fn add(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    fn f(&mut self, v: f32) {
        self.add(v.to_bits() as u64);
    }
    fn v3(&mut self, v: Vec3) {
        self.add(((v.x.to_bits() as u64) << 32) | v.y.to_bits() as u64);
        self.f(v.z);
    }
    fn bytes(&mut self, b: &[u8]) {
        for c in b.chunks(8) {
            let mut a = [0u8; 8];
            a[..c.len()].copy_from_slice(c);
            self.add(u64::from_le_bytes(a));
        }
    }
}

fn mods_sig(mods: &[&Modifier], fps: f32, end: u32, extra: u64) -> u64 {
    let mut h = Fx(0xcbf2_9ce4_8422_2325);
    h.bytes(serde_json::to_string(mods).unwrap_or_default().as_bytes());
    h.f(fps);
    h.add(end as u64);
    h.add(extra);
    h.0
}

fn bone_keys_sig(motion: &Motion, name: &str) -> u64 {
    let mut h = Fx(7);
    if let Some(v) = motion.bones.get(name) {
        h.add(v.len() as u64);
        for k in v {
            h.add(k.frame as u64);
            h.v3(k.pos);
            h.add(((k.rot.x.to_bits() as u64) << 32) | k.rot.y.to_bits() as u64);
            h.add(((k.rot.z.to_bits() as u64) << 32) | k.rot.w.to_bits() as u64);
            for c in &k.curves {
                h.add(u32::from_le_bytes([c.x1, c.y1, c.x2, c.y2]) as u64);
            }
        }
    }
    h.0
}

fn camera_keys_sig(motion: &Motion) -> u64 {
    let mut h = Fx(11);
    h.add(motion.camera.len() as u64);
    for k in &motion.camera {
        h.add(k.frame as u64);
        h.v3(k.target);
        h.v3(k.rot);
        h.f(k.distance);
        h.f(k.fov);
        h.add(k.ortho as u64);
        for c in &k.curves {
            h.add(u32::from_le_bytes([c.x1, c.y1, c.x2, c.y2]) as u64);
        }
    }
    h.0
}

// ───────────────────────── smoothing

/// Damped spring settings worked out from the Smooth parameters (time in frames).
struct Spring {
    omega: f32,
    z_move: f32,
    z_hold: f32,
    settle_frames: f32,
}

/// Simulation steps per frame (keeps the spring stable at the shortest lag).
const SUB: usize = 4;

impl Spring {
    fn new(p: &SmoothParams) -> Self {
        let lag = p.smoothness.clamp(1.0, 30.0);
        let omega = 2.0 / lag;
        let z_move = (1.0 - p.bounce.clamp(0.0, 0.8) * 1.2).max(0.06);
        let z_hold = z_move + p.settle.clamp(0.0, 1.0) * (1.3 - z_move).max(0.0);
        // The first overshoot peaks about half a swing after the move stops; Settle damps
        // what comes after it, so the overshoot itself stays.
        let wd = omega * (1.0 - z_move * z_move).max(0.05).sqrt();
        Self { omega, z_move, z_hold, settle_frames: std::f32::consts::PI / wd }
    }
    fn zeta(&self, held: f32) -> f32 {
        // full bounce until the first overshoot has peaked, then the extra damping fades in
        let t = (held / self.settle_frames - 1.0).clamp(0.0, 1.0);
        self.z_move + (self.z_hold - self.z_move) * t * t * (3.0 - 2.0 * t)
    }
}

fn spring_scalar(x: &[f32], from: usize, sp: &Spring) -> Vec<f32> {
    let mut out = x.to_vec();
    if from >= x.len() {
        return out;
    }
    let (mut p, mut v, mut held) = (x[from], 0.0f32, 0.0f32);
    let h = 1.0 / SUB as f32;
    let w2 = sp.omega * sp.omega;
    for f in from + 1..x.len() {
        held = if (x[f] - x[f - 1]).abs() > 1e-5 { 0.0 } else { held + 1.0 };
        let z = sp.zeta(held);
        for s in 1..=SUB {
            let t = x[f - 1] + (x[f] - x[f - 1]) * (s as f32 * h);
            v += ((t - p) * w2 - v * (2.0 * z * sp.omega)) * h;
            p += v * h;
        }
        out[f] = p;
    }
    out
}

fn spring_pos(x: &[Vec3], from: usize, sp: &Spring) -> Vec<Vec3> {
    let mut out = x.to_vec();
    if from >= x.len() {
        return out;
    }
    let (mut p, mut v, mut held) = (x[from], Vec3::ZERO, 0.0f32);
    let h = 1.0 / SUB as f32;
    let w2 = sp.omega * sp.omega;
    for f in from + 1..x.len() {
        held = if (x[f] - x[f - 1]).length_squared() > 1e-8 { 0.0 } else { held + 1.0 };
        let z = sp.zeta(held);
        for s in 1..=SUB {
            let t = x[f - 1].lerp(x[f], s as f32 * h);
            v += ((t - p) * w2 - v * (2.0 * z * sp.omega)) * h;
            p += v * h;
        }
        out[f] = p;
    }
    out
}

/// A spring on rotations: an angular velocity is pushed toward the target and integrated
/// (never on Euler angles, so there are no gimbal flips).
fn spring_rot(q: &[Quat], from: usize, sp: &Spring) -> Vec<Quat> {
    let mut out = q.to_vec();
    if from >= q.len() {
        return out;
    }
    let (mut cur, mut w, mut held) = (q[from], Vec3::ZERO, 0.0f32);
    let h = 1.0 / SUB as f32;
    let w2 = sp.omega * sp.omega;
    for f in from + 1..q.len() {
        held = if q[f].dot(q[f - 1]).abs() < 1.0 - 1e-9 { 0.0 } else { held + 1.0 };
        let z = sp.zeta(held);
        for s in 1..=SUB {
            let t = q[f - 1].slerp(q[f], s as f32 * h);
            let mut e = t * cur.inverse();
            if e.w < 0.0 {
                e = -e;
            }
            w += (e.to_scaled_axis() * w2 - w * (2.0 * z * sp.omega)) * h;
            cur = (Quat::from_scaled_axis(w * h) * cur).normalize();
        }
        out[f] = if cur.dot(q[f]) < 0.0 { -cur } else { cur };
    }
    out
}

fn gauss_weights(radius: f32) -> Vec<f32> {
    let r = radius.clamp(1.0, 30.0);
    let n = r.ceil() as i32;
    let sigma = (r / 2.0).max(0.5);
    (-n..=n).map(|k| (-(k * k) as f32 / (2.0 * sigma * sigma)).exp()).collect()
}

fn gauss_generic<T: Copy>(x: &[T], from: usize, radius: f32, avg: impl Fn(&[(T, f32)], T) -> T) -> Vec<T> {
    let w = gauss_weights(radius);
    let n = (w.len() / 2) as i64;
    let mut out = x.to_vec();
    let last = x.len() as i64 - 1;
    let mut acc = Vec::with_capacity(w.len());
    for f in from..x.len() {
        acc.clear();
        for (j, &wt) in w.iter().enumerate() {
            let i = (f as i64 + j as i64 - n).clamp(from as i64, last) as usize;
            acc.push((x[i], wt));
        }
        out[f] = avg(&acc, x[f]);
    }
    out
}

fn gauss_scalar(x: &[f32], from: usize, radius: f32) -> Vec<f32> {
    gauss_generic(x, from, radius, |a, _| {
        let (s, ws) = a.iter().fold((0.0, 0.0), |(s, ws), (v, w)| (s + v * w, ws + w));
        s / ws
    })
}

/// Gaussian for one camera shot. At an edge that is a camera cut (`cut_lo`, `cut_hi`) the
/// window narrows evenly on both sides, down to the frame alone at the edge, so the frames next
/// to a cut keep their value and nothing from the other side of the window tips them. Edges that
/// are the ends of the whole track clamp as before.
fn gauss_shot(x: &[f32], from: usize, radius: f32, cut_lo: bool, cut_hi: bool) -> Vec<f32> {
    if !cut_lo && !cut_hi {
        return gauss_scalar(x, from, radius);
    }
    let w = gauss_weights(radius);
    let n = (w.len() / 2) as i64;
    let last = x.len() as i64 - 1;
    let mut out = x.to_vec();
    for f in from..x.len() {
        let fi = f as i64;
        let mut r = n;
        if cut_lo {
            r = r.min(fi - from as i64);
        }
        if cut_hi {
            r = r.min(last - fi);
        }
        let (mut sum, mut ws) = (0.0f32, 0.0f32);
        for k in -r..=r {
            let i = (fi + k).clamp(from as i64, last) as usize;
            let wt = w[(k + n) as usize];
            sum += x[i] * wt;
            ws += wt;
        }
        out[f] = sum / ws;
    }
    out
}

fn gauss_pos(x: &[Vec3], from: usize, radius: f32) -> Vec<Vec3> {
    gauss_generic(x, from, radius, |a, _| {
        let (s, ws) = a.iter().fold((Vec3::ZERO, 0.0), |(s, ws), (v, w)| (s + *v * *w, ws + w));
        s / ws
    })
}

fn gauss_rot(q: &[Quat], from: usize, radius: f32) -> Vec<Quat> {
    gauss_generic(q, from, radius, |a, centre| {
        let mut s = glam::Vec4::ZERO;
        for (v, w) in a {
            let v = if v.dot(centre) < 0.0 { -*v } else { *v };
            s += glam::Vec4::from(v) * *w;
        }
        Quat::from_vec4(s).normalize()
    })
}

// ───────────────────────── noise

fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

/// Gradient noise in 1D: smooth, about -1..1, the same for the same seed.
fn noise1(x: f32, seed: u32) -> f32 {
    let i = x.floor();
    let f = x - i;
    let i = i as i64 as u32;
    let g = |k: u32| (hash_u32(k ^ hash_u32(seed)) as f32 / u32::MAX as f32) * 2.0 - 1.0;
    let (a, b) = (g(i) * f, g(i.wrapping_add(1)) * (f - 1.0));
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    (a + (b - a) * u) * 2.0
}

/// Layers of noise (octaves), each twice as quick and half as big.
fn fbm(t: f32, octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut norm, mut fr) = (0.0, 1.0, 0.0, 1.0);
    for o in 0..octaves.clamp(1, 3) {
        sum += noise1(t * fr + o as f32 * 17.31, seed.wrapping_add(o * 7919)) * amp;
        norm += amp;
        amp *= 0.5;
        fr *= 2.0;
    }
    sum / norm
}

fn name_seed(name: &str) -> u32 {
    name.bytes().fold(2_166_136_261u32, |h, b| (h ^ b as u32).wrapping_mul(16_777_619))
}

/// Noise for 6 channels (move X/Y/Z, turn X/Y/Z) at a frame.
fn noise6(p: &NoiseParams, frame: usize, fps: f32, seed: u32) -> [f32; 6] {
    let t = frame as f32 / fps.max(1.0) * p.freq.max(0.0);
    let s = hash_u32(seed ^ p.seed.wrapping_mul(0x9E37_79B9));
    let mut o = [0.0; 6];
    for (c, v) in o.iter_mut().enumerate() {
        if p.axes[c % 3] {
            *v = fbm(t, p.octaves, s.wrapping_add(c as u32 * 1013));
        }
    }
    o
}

// ───────────────────────── one bone / the camera

/// Per-bone facts the stack needs.
#[derive(Clone, Copy)]
struct BoneInfo {
    movable: bool,
    rotatable: bool,
    seed: u32,
    fps: f32,
}

/// Run the stack on one bone's per-frame pose. Returns the change per frame (position added,
/// rotation multiplied in front), or None when nothing changes.
fn bone_track(base: &[(Vec3, Quat)], mods: &[&Modifier], info: BoneInfo) -> Option<Vec<(Vec3, Quat)>> {
    let n = base.len();
    let mut pos: Vec<Vec3> = base.iter().map(|b| b.0).collect();
    let mut rot: Vec<Quat> = base.iter().map(|b| b.1).collect();
    for i in 1..n {
        if rot[i].dot(rot[i - 1]) < 0.0 {
            rot[i] = -rot[i];
        }
    }
    for m in mods {
        let from = m.first_frame().min(n);
        let (p2, r2) = match &m.kind {
            ModKind::Smooth(p) => match p.mode {
                SmoothMode::Spring => {
                    let sp = Spring::new(p);
                    (spring_pos(&pos, from, &sp), spring_rot(&rot, from, &sp))
                }
                SmoothMode::Gaussian => (gauss_pos(&pos, from, p.radius), gauss_rot(&rot, from, p.radius)),
            },
            ModKind::Noise(p) => {
                let (mut p2, mut r2) = (pos.clone(), rot.clone());
                let ra = p.rot_amp.to_radians();
                for f in from..n {
                    let v = noise6(p, f, info.fps, info.seed);
                    if info.movable {
                        p2[f] += Vec3::new(v[0], v[1], v[2]) * p.pos_amp;
                    }
                    if info.rotatable {
                        r2[f] = (r2[f] * Quat::from_scaled_axis(Vec3::new(v[3], v[4], v[5]) * ra)).normalize();
                    }
                }
                (p2, r2)
            }
        };
        for f in 0..n {
            let w = m.weight(f as u32);
            if w <= 0.0 {
                continue;
            }
            pos[f] = pos[f].lerp(p2[f], w);
            let r = if r2[f].dot(rot[f]) < 0.0 { -r2[f] } else { r2[f] };
            rot[f] = rot[f].slerp(r, w).normalize();
        }
    }
    let mut any = false;
    let d: Vec<(Vec3, Quat)> = (0..n)
        .map(|f| {
            let dp = pos[f] - base[f].0;
            let mut dq = (rot[f] * base[f].1.inverse()).normalize();
            if dq.w < 0.0 {
                dq = -dq;
            }
            if dp.length_squared() > 1e-12 || dq.w < 1.0 - 1e-10 {
                any = true;
            }
            (dp, dq)
        })
        .collect();
    any.then_some(d)
}

/// Camera channels: target X/Y/Z, angle X/Y/Z (radians, as keyed), distance, field of view.
pub type CamChannels = [f32; 8];

fn cam_channels(k: &CameraKey) -> CamChannels {
    [k.target.x, k.target.y, k.target.z, k.rot.x, k.rot.y, k.rot.z, k.distance, k.fov]
}

/// The camera is keyed as Euler angles that may turn several times; they are smoothed per
/// channel the same way they are interpolated between keys.
/// The first frame of each shot after a cut: `camera_cuts` gives (last frame, first frame)
/// pairs, so every second entry starts a shot.
pub fn shot_starts(cuts: &[u32]) -> Vec<usize> {
    let mut v: Vec<usize> = cuts.chunks(2).filter(|p| p.len() == 2).map(|p| p[1] as usize).collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// Shots as (first, last) frames covering 0..n.
fn shots(n: usize, starts: &[usize]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut s = 0;
    for &c in starts.iter().filter(|&&c| c > 0 && c < n) {
        if c > s {
            out.push((s, c - 1));
            s = c;
        }
    }
    if n > 0 {
        out.push((s, n - 1));
    }
    out
}

/// Run `f` on each shot on its own (frames from `from` on), writing the results back. `f` also
/// gets whether the shot's first and last frames sit at a camera cut (not a track end).
fn per_shot(x: &[f32], from: usize, shots: &[(usize, usize)], f: impl Fn(&[f32], usize, bool, bool) -> Vec<f32>) -> Vec<f32> {
    let mut out = x.to_vec();
    let n = x.len();
    for &(s, e) in shots {
        if from > e {
            continue;
        }
        let local = f(&x[s..=e], from.saturating_sub(s), s > 0, e + 1 < n);
        out[s..=e].copy_from_slice(&local);
    }
    out
}

/// Does the stack treat camera cuts specially (then in-between frames never blend two shots)?
fn cut_aware(mods: &[&Modifier]) -> bool {
    mods.iter().any(|m| match &m.kind {
        ModKind::Smooth(p) => p.keep_cuts,
        ModKind::Noise(p) => p.restart_at_cuts,
    })
}

/// The camera is keyed as Euler angles that may turn several times; they are smoothed per
/// channel the same way they are interpolated between keys. `starts` are the first frames of
/// shots after camera cuts: with "Keep camera cuts" each shot is smoothed on its own.
fn camera_track(base: &[CamChannels], mods: &[&Modifier], fps: f32, starts: &[usize]) -> Option<Vec<CamChannels>> {
    let n = base.len();
    let all = [(0, n.saturating_sub(1))];
    let cut_shots = shots(n, starts);
    let mut ch: Vec<Vec<f32>> = (0..8).map(|c| base.iter().map(|b| b[c]).collect()).collect();
    for m in mods {
        let from = m.first_frame().min(n);
        let outs: Vec<Vec<f32>> = match &m.kind {
            ModKind::Smooth(p) => {
                let sh: &[(usize, usize)] = if p.keep_cuts { &cut_shots } else { &all };
                match p.mode {
                    SmoothMode::Spring => {
                        let sp = Spring::new(p);
                        ch.iter().map(|c| per_shot(c, from, sh, |x, f, _, _| spring_scalar(x, f, &sp))).collect()
                    }
                    SmoothMode::Gaussian => ch.iter().map(|c| per_shot(c, from, sh, |x, f, lo, hi| gauss_shot(x, f, p.radius, lo, hi))).collect(),
                }
            }
            ModKind::Noise(p) => {
                let mut o = ch.clone();
                let ra = p.rot_amp.to_radians();
                let sh: &[(usize, usize)] = if p.restart_at_cuts { &cut_shots } else { &all };
                for (k, &(s, e)) in sh.iter().enumerate() {
                    // a restarted shot gets its own seed and its own start time
                    let (t0, seed) = if p.restart_at_cuts { (s, 0xCA3E_7Au32 ^ hash_u32(k as u32 + 1)) } else { (0, 0xCA3E_7A) };
                    for f in from.max(s)..=e.min(n.saturating_sub(1)) {
                        let v = noise6(p, f - t0, fps, seed);
                        for c in 0..3 {
                            o[c][f] += v[c] * p.pos_amp;
                            o[3 + c][f] += v[3 + c] * ra;
                        }
                    }
                }
                o
            }
        };
        for f in 0..n {
            let w = m.weight(f as u32);
            if w <= 0.0 {
                continue;
            }
            for c in 0..8 {
                ch[c][f] += (outs[c][f] - ch[c][f]) * w;
            }
        }
    }
    let mut any = false;
    let d: Vec<CamChannels> = (0..n)
        .map(|f| {
            let mut o = [0.0; 8];
            for c in 0..8 {
                o[c] = ch[c][f] - base[f][c];
                any |= o[c].abs() > 1e-7;
            }
            o
        })
        .collect();
    any.then_some(d)
}

// ───────────────────────── caches

/// Which bones each modifier may change: its target, minus bones moved by physics (unless
/// ticked) and bones inside IK chains (the IK solver sets those). IK controllers themselves
/// (足ＩＫ etc.) may be changed. Expressions are never touched.
pub fn target_flags(m: &Modifier, data: &ModelData, physics_bones: &[bool]) -> Vec<bool> {
    let nb = data.bones.len();
    let mut on = vec![false; nb];
    match &m.target {
        ModTarget::Camera => return on,
        ModTarget::AllBones => on.iter_mut().for_each(|b| *b = true),
        ModTarget::Bones(names) => {
            for n in names {
                if let Some(i) = data.bone_index(n) {
                    on[i] = true;
                }
            }
        }
        ModTarget::BoneGroup(g) => {
            if let Some(fr) = data.frames.iter().find(|f| &f.name == g) {
                for &(is_morph, i) in &fr.items {
                    if !is_morph && i >= 0 && (i as usize) < nb {
                        on[i as usize] = true;
                    }
                }
            }
        }
    }
    for b in &data.bones {
        if let Some(ik) = &b.ik {
            for l in &ik.links {
                if l.bone >= 0 && (l.bone as usize) < nb {
                    on[l.bone as usize] = false;
                }
            }
        }
    }
    if !m.include_physics {
        for (i, &p) in physics_bones.iter().enumerate().take(nb) {
            if p {
                on[i] = false;
            }
        }
    }
    on
}

/// A model's modifier results, per bone, for every whole frame from 0 to `end`.
#[derive(Default)]
pub struct ModCache {
    sig: u64,
    tracks: Vec<Option<Vec<(Vec3, Quat)>>>,
    track_sigs: Vec<u64>,
    /// While set (the Compare button is held), the original motion shows.
    pub bypass: bool,
    /// How long the last rebuild took, in milliseconds.
    pub last_build_ms: f32,
}

impl ModCache {
    /// Bring the cache up to date. With `check` the keys are looked at too (they may have been
    /// edited); otherwise only the modifiers, frame rate and length are compared.
    pub fn refresh(&mut self, motion: &Motion, data: &ModelData, physics_bones: &[bool], fps: f32, end: u32, check: bool) {
        let mods = active(&motion.modifiers, false);
        if mods.is_empty() {
            if !self.tracks.is_empty() {
                self.tracks.clear();
                self.track_sigs.clear();
            }
            self.sig = 0;
            return;
        }
        let nb = data.bones.len();
        let sig = mods_sig(&mods, fps, end, nb as u64);
        if sig == self.sig && !check && self.tracks.len() == nb {
            return;
        }
        let flags: Vec<Vec<bool>> = mods.iter().map(|m| target_flags(m, data, physics_bones)).collect();
        let lists: Vec<Vec<usize>> = (0..nb).map(|b| (0..mods.len()).filter(|&k| flags[k][b]).collect()).collect();
        let sigs: Vec<u64> = (0..nb)
            .into_par_iter()
            .map(|b| {
                if lists[b].is_empty() {
                    return 0;
                }
                let mut h = Fx(sig);
                h.add(bone_keys_sig(motion, &data.bones[b].name));
                for &k in &lists[b] {
                    h.add(k as u64 + 1);
                }
                h.0
            })
            .collect();
        self.tracks.resize(nb, None);
        self.track_sigs.resize(nb, 0);
        let todo: Vec<usize> = (0..nb).filter(|&b| sigs[b] != self.track_sigs[b]).collect();
        if !todo.is_empty() {
            let t0 = std::time::Instant::now();
            let frames = end as usize + 1;
            let built: Vec<(usize, Option<Vec<(Vec3, Quat)>>)> = todo
                .par_iter()
                .map(|&b| {
                    if lists[b].is_empty() {
                        return (b, None);
                    }
                    let name = &data.bones[b].name;
                    let base: Vec<(Vec3, Quat)> = (0..frames).map(|f| motion.eval_bone(name, f as f32).unwrap_or((Vec3::ZERO, Quat::IDENTITY))).collect();
                    let ms: Vec<&Modifier> = lists[b].iter().map(|&k| mods[k]).collect();
                    let bone = &data.bones[b];
                    (b, bone_track(&base, &ms, BoneInfo { movable: bone.movable, rotatable: bone.rotatable, seed: name_seed(&bone.name), fps }))
                })
                .collect();
            for (b, t) in built {
                self.tracks[b] = t;
            }
            self.last_build_ms = t0.elapsed().as_secs_f32() * 1000.0;
        }
        self.track_sigs = sigs;
        self.sig = sig;
    }

    /// Bones the modifiers change.
    pub fn changed_bones(&self) -> usize {
        self.tracks.iter().filter(|t| t.is_some()).count()
    }

    pub fn is_active(&self) -> bool {
        !self.bypass && self.tracks.iter().any(|t| t.is_some())
    }

    /// The change for bone `i` at a (possibly in-between) frame.
    pub fn bone_delta(&self, i: usize, frame: f32) -> Option<(Vec3, Quat)> {
        if self.bypass {
            return None;
        }
        let d = self.tracks.get(i)?.as_ref()?;
        let f = frame.max(0.0);
        let a = (f.floor() as usize).min(d.len() - 1);
        let b = (a + 1).min(d.len() - 1);
        let t = f - f.floor();
        if a == b || t < 1e-6 {
            return Some(d[a]);
        }
        Some((d[a].0.lerp(d[b].0, t), d[a].1.slerp(d[b].1, t)))
    }
}

/// The camera's modifier results (same rules as `ModCache`).
#[derive(Default)]
pub struct CamModCache {
    sig: u64,
    keys_sig: u64,
    deltas: Option<Vec<CamChannels>>,
    /// First frames of shots after camera cuts, when the stack keeps cuts: in-between frames
    /// right before one never blend the two shots.
    no_blend: Vec<usize>,
    pub bypass: bool,
    pub last_build_ms: f32,
}

impl CamModCache {
    pub fn refresh(&mut self, motion: &Motion, fps: f32, end: u32, check: bool) {
        let mods = active(&motion.modifiers, true);
        if mods.is_empty() || motion.camera.is_empty() {
            self.deltas = None;
            self.sig = 0;
            self.keys_sig = 0;
            return;
        }
        let cheap = mods_sig(&mods, fps, end, 1);
        if cheap == self.sig && !check {
            return;
        }
        let mut h = Fx(cheap);
        h.add(camera_keys_sig(motion));
        if cheap == self.sig && h.0 == self.keys_sig {
            return;
        }
        let t0 = std::time::Instant::now();
        let base: Vec<CamChannels> = (0..=end as usize).map(|f| motion.eval_camera(f as f32).map(|k| cam_channels(&k)).unwrap_or_default()).collect();
        // the same cuts Bake uses, so the live preview and the baked keys agree
        let starts = shot_starts(&crate::keyfit::camera_cuts(&motion.camera));
        self.deltas = camera_track(&base, &mods, fps, &starts);
        self.no_blend = if cut_aware(&mods) { starts } else { Vec::new() };
        self.last_build_ms = t0.elapsed().as_secs_f32() * 1000.0;
        self.sig = cheap;
        self.keys_sig = h.0;
    }

    pub fn delta(&self, frame: f32) -> Option<CamChannels> {
        if self.bypass {
            return None;
        }
        let d = self.deltas.as_ref()?;
        let f = frame.max(0.0);
        let a = (f.floor() as usize).min(d.len() - 1);
        let b = (a + 1).min(d.len() - 1);
        let t = f - f.floor();
        let mut o = d[a];
        if a != b && t > 1e-6 && self.no_blend.binary_search(&b).is_err() {
            for c in 0..8 {
                o[c] += (d[b][c] - d[a][c]) * t;
            }
        }
        Some(o)
    }
}

// ───────────────────────── baking into keys

/// What a bake did.
#[derive(Clone, Debug, Default)]
pub struct BakeStats {
    /// Tracks baked (bones, or 1 for the camera).
    pub tracks: usize,
    /// Frames per track.
    pub frames: usize,
    /// Keys written in the baked frames.
    pub keys: usize,
}

impl BakeStats {
    /// The keys written as a share of a key on every frame.
    pub fn percent(&self) -> f32 {
        100.0 * self.keys as f32 / (self.tracks * self.frames).max(1) as f32
    }
}

/// Bake a model's bone modifiers into keys for frames `from..=to`: sample every frame with the
/// modifiers, then fit as few MMD keys as the tolerance allows. Returns the new bone tracks
/// (keys outside the frames are kept) — the modifiers themselves are left to the caller.
pub fn bake_bones(motion: &Motion, data: &ModelData, physics_bones: &[bool], fps: f32, from: u32, to: u32, tol: crate::keyfit::Tolerance) -> (std::collections::BTreeMap<String, Vec<crate::motion::BoneKey>>, BakeStats) {
    let mut cache = ModCache::default();
    cache.refresh(motion, data, physics_bones, fps, to.max(from), true);
    let todo: Vec<usize> = (0..data.bones.len()).filter(|&b| cache.tracks.get(b).map(|t| t.is_some()).unwrap_or(false)).collect();
    let out: Vec<(String, Vec<crate::motion::BoneKey>)> = todo
        .par_iter()
        .map(|&b| {
            let name = &data.bones[b].name;
            let d = cache.tracks[b].as_ref().unwrap();
            let (mut pos, mut rot) = (Vec::new(), Vec::new());
            let mut prev = Quat::IDENTITY;
            for f in from..=to {
                let (p, r) = motion.eval_bone(name, f as f32).unwrap_or((Vec3::ZERO, Quat::IDENTITY));
                let (dp, dq) = d[(f as usize).min(d.len() - 1)];
                let mut q = (dq * r).normalize();
                if q.dot(prev) < 0.0 {
                    q = -q;
                }
                prev = q;
                pos.push(p + dp);
                rot.push(q);
            }
            let fitted = crate::keyfit::fit_bone(from, &pos, &rot, tol);
            let old = motion.bones.get(name).map(|v| v.as_slice()).unwrap_or(&[]);
            let mut track: Vec<crate::motion::BoneKey> = old.iter().filter(|k| k.frame < from).cloned().collect();
            track.extend(fitted);
            track.extend(old.iter().filter(|k| k.frame > to).cloned());
            (name.clone(), track)
        })
        .collect();
    let frames = (to.saturating_sub(from) + 1) as usize;
    let keys = out.iter().map(|(_, t)| t.iter().filter(|k| k.frame >= from && k.frame <= to).count()).sum();
    let stats = BakeStats { tracks: out.len(), frames, keys };
    (out.into_iter().collect(), stats)
}

/// Bake the camera's modifiers into keys for frames `from..=to` (cuts stay cuts). Returns the
/// whole new camera track.
pub fn bake_camera(motion: &Motion, fps: f32, from: u32, to: u32, tol: crate::keyfit::Tolerance) -> Option<(Vec<CameraKey>, BakeStats)> {
    let mut cache = CamModCache::default();
    cache.refresh(motion, fps, to.max(from), true);
    let d = cache.deltas.as_ref()?;
    let s: Vec<crate::keyfit::CamSample> = (from..=to)
        .map(|f| {
            let mut k = motion.eval_camera(f as f32).unwrap_or_else(|| motion.camera[0].clone());
            apply_camera(&mut k, &d[(f as usize).min(d.len() - 1)]);
            cam_channels(&k)
        })
        .collect();
    let ortho = |f: u32| motion.eval_camera(f as f32).map(|k| k.ortho).unwrap_or(false);
    let fitted = crate::keyfit::fit_camera(from, &s, &crate::keyfit::camera_cuts(&motion.camera), ortho, tol);
    let mut track: Vec<CameraKey> = motion.camera.iter().filter(|k| k.frame < from).cloned().collect();
    let n = fitted.len();
    track.extend(fitted);
    track.extend(motion.camera.iter().filter(|k| k.frame > to).cloned());
    Some((track, BakeStats { tracks: 1, frames: (to.saturating_sub(from) + 1) as usize, keys: n }))
}

/// A copy of a motion with its modifiers baked in (frames 0..=`to`) and none left, for writing
/// a file other programs read.
pub fn baked_copy(motion: &Motion, data: Option<(&ModelData, &[bool])>, fps: f32, to: u32, tol: crate::keyfit::Tolerance) -> Motion {
    let mut m = motion.clone();
    if let Some((data, phys)) = data {
        if !active(&motion.modifiers, false).is_empty() {
            let (tracks, _) = bake_bones(motion, data, phys, fps, 0, to, tol);
            m.bones.extend(tracks);
        }
    }
    if !active(&motion.modifiers, true).is_empty() && !motion.camera.is_empty() {
        if let Some((cam, _)) = bake_camera(motion, fps, 0, to, tol) {
            m.camera = cam;
        }
    }
    m.modifiers.clear();
    m
}

/// Add a camera change to an evaluated camera key.
pub fn apply_camera(k: &mut CameraKey, d: &CamChannels) {
    k.target += Vec3::new(d[0], d[1], d[2]);
    k.rot += Vec3::new(d[3], d[4], d[5]);
    k.distance += d[6];
    k.fov = (k.fov + d[7]).clamp(1.0, 175.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(n: usize, at: usize) -> Vec<f32> {
        (0..n).map(|f| if f < at { 0.0 } else { 1.0 }).collect()
    }

    #[test]
    fn spring_eases_in_and_overshoots() {
        let x = step(120, 10);
        let p = SmoothParams::default();
        let y = spring_scalar(&x, 0, &Spring::new(&p));
        assert!(y[11] < 0.5, "lags behind the jump: {}", y[11]);
        let peak = y.iter().cloned().fold(0.0, f32::max);
        assert!(peak > 1.01 && peak < 1.3, "slight overshoot: {peak}");
        assert!((y[119] - 1.0).abs() < 0.005, "settles: {}", y[119]);
        let calm = spring_scalar(&x, 0, &Spring::new(&SmoothParams { bounce: 0.0, ..p.clone() }));
        assert!(calm.iter().all(|v| *v <= 1.0 + 1e-3), "no bounce: no overshoot");
        let springy = spring_scalar(&x, 0, &Spring::new(&SmoothParams { bounce: 0.6, ..p }));
        assert!(springy.iter().cloned().fold(0.0, f32::max) > peak + 0.1, "more bounce, more overshoot");
    }

    #[test]
    fn rotation_spring_overshoots_like_positions() {
        let a = Quat::IDENTITY;
        let b = Quat::from_rotation_y(1.2);
        let q: Vec<Quat> = (0..120).map(|f| if f < 10 { a } else { b }).collect();
        let y = spring_rot(&q, 0, &Spring::new(&SmoothParams::default()));
        let ang = |q: Quat| q.to_axis_angle().1 * q.to_axis_angle().0.y.signum();
        let peak = y.iter().map(|q| ang(*q)).fold(0.0, f32::max);
        assert!(peak > 1.21 && peak < 1.2 * 1.3, "peak {peak}");
        assert!(y[119].angle_between(b) < 0.01);
        assert!(y.iter().all(|q| q.is_finite()));
    }

    #[test]
    fn gaussian_has_no_overshoot_and_removes_jitter() {
        let x: Vec<f32> = (0..60).map(|f| if f % 2 == 0 { 0.1 } else { -0.1 }).collect();
        let y = gauss_scalar(&x, 0, 3.0);
        assert!(y[10..50].iter().all(|v| v.abs() < 0.02), "jitter removed");
        let s = gauss_scalar(&step(40, 20), 0, 3.0);
        assert!(s.iter().all(|v| *v >= 0.0 && *v <= 1.0));
    }

    #[test]
    fn off_means_the_original() {
        let data = crate::demo::mannequin();
        let motion = crate::demo::dance();
        let phys = vec![false; data.bones.len()];
        let mut mo = motion.clone();
        mo.modifiers.push(Modifier::new(ModKind::Smooth(SmoothParams::default()), ModTarget::AllBones));
        let mut c = ModCache::default();
        c.refresh(&mo, &data, &phys, 30.0, mo.max_frame() + 30, true);
        assert!(c.changed_bones() > 0);
        mo.modifiers[0].enabled = false;
        c.refresh(&mo, &data, &phys, 30.0, mo.max_frame() + 30, true);
        assert_eq!(c.changed_bones(), 0);
        assert!(c.bone_delta(0, 10.0).is_none());
    }

    #[test]
    fn noise_is_smooth_seeded_and_bounded() {
        let p = NoiseParams { pos_amp: 1.0, rot_amp: 10.0, freq: 1.0, octaves: 3, seed: 5, axes: [true, false, true], restart_at_cuts: false };
        let a: Vec<[f32; 6]> = (0..300).map(|f| noise6(&p, f, 30.0, 9)).collect();
        let b: Vec<[f32; 6]> = (0..300).map(|f| noise6(&p, f, 30.0, 9)).collect();
        assert_eq!(a, b, "same every run");
        assert!(a.iter().all(|v| v[1] == 0.0 && v[4] == 0.0), "masked axis stays still");
        assert!(a.iter().all(|v| v.iter().all(|x| x.abs() <= 1.0)));
        assert!(a.windows(2).all(|w| (w[1][0] - w[0][0]).abs() < 0.35), "smooth from frame to frame");
        let spread = a.iter().map(|v| v[0]).fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(spread > 0.2, "it moves: {spread}");
        let other: Vec<f32> = (0..300).map(|f| noise6(&NoiseParams { seed: 6, ..p.clone() }, f, 30.0, 9)[0]).collect();
        assert!(other.iter().zip(&a).any(|(x, y)| (x - y[0]).abs() > 0.05), "another seed, another wobble");
    }

    #[test]
    fn keep_cuts_off_is_the_old_whole_track_smoothing() {
        let base: Vec<CamChannels> = (0..200).map(|f| {
            let x = if f <= 100 { f as f32 * 0.1 } else { -30.0 + f as f32 * 0.05 };
            [x, 1.0, 0.0, 0.0, x * 0.01, 0.0, -45.0, 30.0]
        }).collect();
        for mode in [SmoothMode::Spring, SmoothMode::Gaussian] {
            let p = SmoothParams { mode, bounce: 0.6, radius: 10.0, keep_cuts: false, ..Default::default() };
            let m = Modifier::new(ModKind::Smooth(p.clone()), ModTarget::Camera);
            assert_eq!(camera_track(&base, &[&m], 30.0, &[101]), camera_track(&base, &[&m], 30.0, &[]));
            // and with keep_cuts the first frame of the new shot is untouched
            let k = Modifier::new(ModKind::Smooth(SmoothParams { keep_cuts: true, ..p }), ModTarget::Camera);
            let d = camera_track(&base, &[&k], 30.0, &[101]).unwrap();
            assert!(d[101].iter().all(|v| *v == 0.0));
        }
    }

    #[test]
    fn range_fades_in_and_out() {
        let mut m = Modifier::new(ModKind::Smooth(SmoothParams::default()), ModTarget::AllBones);
        m.range = Some((100, 200));
        assert_eq!(m.weight(99), 0.0);
        assert_eq!(m.weight(100), 0.0);
        assert!(m.weight(103) > 0.0 && m.weight(103) < 1.0);
        assert_eq!(m.weight(150), 1.0);
        assert_eq!(m.weight(201), 0.0);
    }
}
