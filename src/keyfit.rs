//! Fitting MMD keys to per-frame motion: used to bake modifiers into keys and to reduce dense
//! motions (captured dances, per-frame smoother output) back to a few clean, editable keys.
//!
//! Each segment between two keys gets MMD's own curves (4 per bone key: X, Y, Z move and
//! rotation; 6 per camera key: X, Y, Z, angle, distance, field of view). A segment is made as
//! long as it can be while every frame stays within the tolerance.

use crate::motion::{BoneKey, CameraKey, Curve, Motion};
use glam::{Quat, Vec3};
use rayon::prelude::*;
use std::collections::BTreeMap;

/// Largest allowed difference from the original motion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tolerance {
    /// Model units (bone moves, camera target and distance).
    pub pos: f32,
    /// Degrees (bone and camera angles, field of view).
    pub rot_deg: f32,
}

impl Default for Tolerance {
    fn default() -> Self {
        Self { pos: 0.05, rot_deg: 0.3 }
    }
}

// ───────────────────────── one curve for one segment

/// The samples of one or more channels that share a curve, over one segment.
struct Group {
    /// Change over the segment per channel.
    delta: Vec<f32>,
    /// Inner samples, normalised: 0 = value at the first key, 1 = at the second (per channel).
    y: Vec<Vec<f32>>,
    tol: f32,
}

fn exact_err(c: Curve, xs: &[f32], g: &Group) -> f32 {
    let mut worst = 0.0f32;
    for (i, &x) in xs.iter().enumerate() {
        let y = c.eval(x);
        for (ch, d) in g.delta.iter().enumerate() {
            worst = worst.max((y - g.y[ch][i]).abs() * d.abs());
        }
    }
    worst
}

/// The curve parameter t where the curve's x is `x` (Newton steps; x(t) only rises).
fn solve_t(x: f32, x1: f32, x2: f32) -> f32 {
    let mut t = x;
    for _ in 0..8 {
        let it = 1.0 - t;
        let xv = 3.0 * it * it * t * x1 + 3.0 * it * t * t * x2 + t * t * t;
        let dx = 3.0 * it * it * x1 + 6.0 * it * t * (x2 - x1) + 3.0 * t * t * (1.0 - x2);
        let e = xv - x;
        if e.abs() < 1e-6 || dx.abs() < 1e-6 {
            break;
        }
        t = (t - e / dx).clamp(0.0, 1.0);
    }
    t
}

/// For time handles x1, x2 (0..127) the curve is a straight-line function of the value
/// handles y1, y2, so they are solved directly (least squares), then rounded and nudged to
/// the smallest worst error. Returns the curve and its worst error.
fn best_for(x1: i32, x2: i32, xs: &[f32], g: &Group) -> ([i32; 4], f32) {
    let (fx1, fx2) = (x1 as f32 / 127.0, x2 as f32 / 127.0);
    let basis: Vec<(f32, f32, f32)> = xs
        .iter()
        .map(|&x| {
            let t = solve_t(x, fx1, fx2);
            let it = 1.0 - t;
            (3.0 * it * it * t, 3.0 * it * t * t, t * t * t)
        })
        .collect();
    let (mut c11, mut c12, mut c22, mut r1, mut r2) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for (ch, d) in g.delta.iter().enumerate() {
        let w = d * d;
        for (i, &(a1, a2, b)) in basis.iter().enumerate() {
            let r = g.y[ch][i] - b;
            c11 += w * a1 * a1;
            c12 += w * a1 * a2;
            c22 += w * a2 * a2;
            r1 += w * a1 * r;
            r2 += w * a2 * r;
        }
    }
    let det = c11 * c22 - c12 * c12;
    let (y1, y2) = if det.abs() > 1e-12 { ((r1 * c22 - r2 * c12) / det, (c11 * r2 - c12 * r1) / det) } else { (fx1, fx2) };
    let err = |y1: i32, y2: i32| {
        let (fy1, fy2) = (y1 as f32 / 127.0, y2 as f32 / 127.0);
        let mut worst = 0.0f32;
        for (i, &(a1, a2, b)) in basis.iter().enumerate() {
            let y = a1 * fy1 + a2 * fy2 + b;
            for (ch, d) in g.delta.iter().enumerate() {
                worst = worst.max((y - g.y[ch][i]).abs() * d.abs());
            }
        }
        worst
    };
    let (qy1, qy2) = ((y1.clamp(0.0, 1.0) * 127.0).round() as i32, (y2.clamp(0.0, 1.0) * 127.0).round() as i32);
    let mut best = ([x1, qy1, x2, qy2], err(qy1, qy2));
    for d1 in -2..=2 {
        for d2 in -2..=2 {
            let (a, b) = ((qy1 + d1).clamp(0, 127), (qy2 + d2).clamp(0, 127));
            let e = err(a, b);
            if e < best.1 {
                best = ([x1, a, x2, b], e);
            }
        }
    }
    best
}

fn to_curve(c: [i32; 4]) -> Curve {
    let q = |v: i32| v.clamp(0, 127) as u8;
    Curve { x1: q(c[0]), y1: q(c[1]), x2: q(c[2]), y2: q(c[3]) }
}

/// The MMD curve that keeps a group within its tolerance over a segment, if there is one.
fn fit_group(xs: &[f32], g: &Group) -> Option<Curve> {
    if xs.is_empty() {
        return Some(Curve::LINEAR);
    }
    // a curve can't leave the range between its two keys
    for (ch, d) in g.delta.iter().enumerate() {
        let lim = if d.abs() > 1e-9 { g.tol / d.abs() } else { f32::INFINITY };
        if g.y[ch].iter().any(|&y| y < -lim || y > 1.0 + lim) {
            return None;
        }
    }
    if exact_err(Curve::LINEAR, xs, g) <= g.tol {
        return Some(Curve::LINEAR);
    }
    // coarse grid over the time handles, then closer looks around the best
    let grid = [0, 16, 32, 48, 64, 80, 96, 112, 127];
    let mut best = ([20, 20, 107, 107], f32::INFINITY);
    for &x1 in &grid {
        for &x2 in &grid {
            let c = best_for(x1, x2, xs, g);
            if c.1 < best.1 {
                best = c;
            }
        }
    }
    for step in [8, 4, 2, 1] {
        if best.1 <= g.tol * 0.5 {
            break;
        }
        loop {
            let mut improved = false;
            let (x1, x2) = (best.0[0], best.0[2]);
            for (d1, d2) in [(-1, -1), (-1, 0), (-1, 1), (0, -1), (0, 1), (1, -1), (1, 0), (1, 1)] {
                let (a, b) = ((x1 + d1 * step).clamp(0, 127), (x2 + d2 * step).clamp(0, 127));
                if (a, b) == (x1, x2) {
                    continue;
                }
                let c = best_for(a, b, xs, g);
                if c.1 < best.1 {
                    best = c;
                    improved = true;
                }
            }
            if !improved {
                break;
            }
        }
    }
    if best.1 > g.tol {
        return None;
    }
    let c = to_curve(best.0);
    (exact_err(c, xs, g) <= g.tol).then_some(c)
}

// ───────────────────────── splitting a track into segments

/// Split frames `s..=e` into the longest segments `fit` accepts. `breaks` are frames that must be
/// keys (camera cuts). Returns the key frames with the curves into each (the first has none).
fn segment<C: Copy + Send>(s: usize, e: usize, breaks: &[usize], linear: C, fit: impl Fn(usize, usize) -> Option<C>) -> Vec<(usize, C)> {
    let mut keys = vec![(s, linear)];
    let mut a = s;
    while a < e {
        let limit = breaks.iter().copied().filter(|&b| b > a).min().unwrap_or(e).min(e);
        // one frame on: always fine (the values at both frames are kept exactly)
        let mut best = (a + 1, fit(a, a + 1).unwrap_or(linear));
        let mut fail = None;
        let mut len = 2;
        while best.0 < limit {
            let b = (a + len).min(limit);
            match fit(a, b) {
                Some(c) => best = (b, c),
                None => {
                    fail = Some(b);
                    break;
                }
            }
            len *= 2;
        }
        if let Some(mut f) = fail {
            while f - best.0 > 1 {
                let mid = (best.0 + f) / 2;
                match fit(a, mid) {
                    Some(c) => best = (mid, c),
                    None => f = mid,
                }
            }
        }
        keys.push(best);
        a = best.0;
    }
    keys
}

// ───────────────────────── bones

fn quat_split(qa: Quat, qb: Quat, q: Quat) -> (f32, f32) {
    // how far along the turn from qa to qb, and how far off that turn
    let r = qa.inverse() * qb;
    let r = if r.w < 0.0 { -r } else { r };
    let total = r.to_scaled_axis();
    let theta = total.length();
    let mut v = qa.inverse() * q;
    if v.w < 0.0 {
        v = -v;
    }
    let v = v.to_scaled_axis();
    if theta < 1e-7 {
        return (0.0, v.length());
    }
    let s = v.dot(total / theta) / theta;
    let off = qa.slerp(qb, s.clamp(0.0, 1.0)).angle_between(q);
    (s, off)
}

/// Fit keys to a bone's per-frame pose (`frames[0]` is frame `first`).
pub fn fit_bone(first: u32, pos: &[Vec3], rot: &[Quat], tol: Tolerance) -> Vec<BoneKey> {
    let n = pos.len();
    if n == 0 {
        return Vec::new();
    }
    let tr = tol.rot_deg.to_radians();
    let fit = |a: usize, b: usize| -> Option<[Curve; 4]> {
        let len = (b - a) as f32;
        let xs: Vec<f32> = (a + 1..b).map(|f| (f - a) as f32 / len).collect();
        let mut curves = [Curve::LINEAR; 4];
        for ax in 0..3 {
            let (pa, pb) = (pos[a][ax], pos[b][ax]);
            let d = pb - pa;
            let y: Vec<f32> = (a + 1..b).map(|f| if d.abs() > 1e-9 { (pos[f][ax] - pa) / d } else { 0.0 }).collect();
            if d.abs() <= 1e-9 {
                if (a + 1..b).any(|f| (pos[f][ax] - pa).abs() > tol.pos) {
                    return None;
                }
                continue;
            }
            curves[ax] = fit_group(&xs, &Group { delta: vec![d], y: vec![y], tol: tol.pos })?;
        }
        let (qa, qb) = (rot[a], rot[b]);
        let theta = qa.angle_between(qb);
        let mut ys = Vec::with_capacity(xs.len());
        for f in a + 1..b {
            let (s, off) = quat_split(qa, qb, rot[f]);
            if off > tr * 0.7 {
                return None;
            }
            ys.push(s);
        }
        if theta > 1e-7 {
            let c = fit_group(&xs, &Group { delta: vec![theta], y: vec![ys], tol: tr * 0.7 })?;
            // final check on the real rotation
            for (i, f) in (a + 1..b).enumerate() {
                if qa.slerp(qb, c.eval(xs[i])).angle_between(rot[f]) > tr {
                    return None;
                }
            }
            curves[3] = c;
        } else if (a + 1..b).any(|f| qa.angle_between(rot[f]) > tr) {
            return None;
        }
        Some(curves)
    };
    let segs = segment(0, n - 1, &[], [Curve::LINEAR; 4], fit);
    segs.into_iter().map(|(f, curves)| BoneKey { frame: first + f as u32, pos: pos[f], rot: rot[f].normalize(), curves }).collect()
}

/// Sample a bone track at every frame from its first to its last key.
pub fn sample_bone(keys: &[BoneKey]) -> (u32, Vec<Vec3>, Vec<Quat>) {
    let (Some(a), Some(b)) = (keys.first(), keys.last()) else { return (0, vec![], vec![]) };
    let m = Motion { bones: BTreeMap::from([(String::new(), keys.to_vec())]), ..Default::default() };
    let (mut pos, mut rot) = (Vec::new(), Vec::new());
    let mut prev = Quat::IDENTITY;
    for f in a.frame..=b.frame {
        let (p, mut r) = m.eval_bone("", f as f32).unwrap_or((Vec3::ZERO, Quat::IDENTITY));
        if r.dot(prev) < 0.0 {
            r = -r;
        }
        prev = r;
        pos.push(p);
        rot.push(r);
    }
    (a.frame, pos, rot)
}

/// Fewer keys for one bone track, within the tolerance. Keeps the track as it is when that
/// wouldn't save anything.
pub fn reduce_bone(keys: &[BoneKey], tol: Tolerance) -> Vec<BoneKey> {
    if keys.len() <= 2 {
        return keys.to_vec();
    }
    let (first, pos, rot) = sample_bone(keys);
    let out = fit_bone(first, &pos, &rot, tol);
    if out.len() < keys.len() { out } else { keys.to_vec() }
}

/// Reduce many bone tracks at once (in parallel). Returns the new tracks and the key counts
/// before and after.
pub fn reduce_bones(tracks: &BTreeMap<String, Vec<BoneKey>>, tol: Tolerance) -> (BTreeMap<String, Vec<BoneKey>>, usize, usize) {
    let list: Vec<(&String, &Vec<BoneKey>)> = tracks.iter().collect();
    let out: Vec<(String, Vec<BoneKey>)> = list.par_iter().map(|(n, k)| ((*n).clone(), reduce_bone(k, tol))).collect();
    let before = tracks.values().map(|v| v.len()).sum();
    let after = out.iter().map(|(_, v)| v.len()).sum();
    (out.into_iter().collect(), before, after)
}

// ───────────────────────── camera

/// Camera channels per frame: target X/Y/Z, angle X/Y/Z (radians), distance, field of view.
pub type CamSample = [f32; 8];

/// Key frames that are camera cuts (two keys one frame apart), so curves never span them.
/// In a camera keyed on every frame (captured or baked) neighbouring keys are one frame apart
/// everywhere; there a pair only counts as a cut when it jumps much further than the frames
/// around it.
pub fn camera_cuts(keys: &[CameraKey]) -> Vec<u32> {
    let step = |a: &CameraKey, b: &CameraKey| (a.target - b.target).length() + (a.rot - b.rot).length().to_degrees() * 0.2 + (a.distance - b.distance).abs() + (a.fov - b.fov).abs() * 0.2;
    let mut v = Vec::new();
    let n = keys.len();
    for i in 0..n.saturating_sub(1) {
        let (a, b) = (&keys[i], &keys[i + 1]);
        if b.frame != a.frame + 1 {
            continue;
        }
        let before = (i > 0 && keys[i - 1].frame + 1 == a.frame).then(|| step(&keys[i - 1], a));
        let after = (i + 2 < n && keys[i + 2].frame == b.frame + 1).then(|| step(b, &keys[i + 2]));
        let cut = match (before, after) {
            (None, None) => true,
            (x, y) => {
                let around = x.unwrap_or(0.0).max(y.unwrap_or(0.0));
                let jump = step(a, b);
                jump > 0.5 && jump > around * 4.0
            }
        };
        if cut {
            v.push(a.frame);
            v.push(b.frame);
        }
    }
    v
}

/// Fit camera keys to per-frame values (`s[0]` is frame `first`); `cuts` must stay keys, so the
/// cut stays a cut. `ortho` gives the projection at a frame.
pub fn fit_camera(first: u32, s: &[CamSample], cuts: &[u32], ortho: impl Fn(u32) -> bool, tol: Tolerance) -> Vec<CameraKey> {
    let n = s.len();
    if n == 0 {
        return Vec::new();
    }
    let tr = tol.rot_deg.to_radians();
    // curve groups: X, Y, Z, angle (shared by the three angles), distance, field of view
    let groups: [(&[usize], f32); 6] = [(&[0], tol.pos), (&[1], tol.pos), (&[2], tol.pos), (&[3, 4, 5], tr), (&[6], tol.pos), (&[7], tol.rot_deg)];
    let fit = |a: usize, b: usize| -> Option<[Curve; 6]> {
        let len = (b - a) as f32;
        let xs: Vec<f32> = (a + 1..b).map(|f| (f - a) as f32 / len).collect();
        let mut curves = [Curve::LINEAR; 6];
        for (gi, (chs, t)) in groups.iter().enumerate() {
            let mut delta = Vec::new();
            let mut y = Vec::new();
            for &c in chs.iter() {
                let d = s[b][c] - s[a][c];
                if d.abs() <= 1e-9 {
                    if (a + 1..b).any(|f| (s[f][c] - s[a][c]).abs() > *t) {
                        return None;
                    }
                    continue;
                }
                delta.push(d);
                y.push((a + 1..b).map(|f| (s[f][c] - s[a][c]) / d).collect());
            }
            if !delta.is_empty() {
                curves[gi] = fit_group(&xs, &Group { delta, y, tol: *t })?;
            }
        }
        Some(curves)
    };
    let breaks: Vec<usize> = cuts.iter().filter(|&&c| c >= first).map(|&c| (c - first) as usize).filter(|&c| c < n).collect();
    let segs = segment(0, n - 1, &breaks, [Curve::LINEAR; 6], fit);
    segs.into_iter()
        .map(|(f, curves)| {
            let v = s[f];
            let frame = first + f as u32;
            CameraKey { frame, target: Vec3::new(v[0], v[1], v[2]), rot: Vec3::new(v[3], v[4], v[5]), distance: v[6], fov: v[7], ortho: ortho(frame), curves }
        })
        .collect()
}

pub fn cam_sample(k: &CameraKey) -> CamSample {
    [k.target.x, k.target.y, k.target.z, k.rot.x, k.rot.y, k.rot.z, k.distance, k.fov]
}

/// Fewer camera keys, within the tolerance; cuts stay cuts.
pub fn reduce_camera(keys: &[CameraKey], tol: Tolerance) -> Vec<CameraKey> {
    if keys.len() <= 2 {
        return keys.to_vec();
    }
    let m = Motion { camera: keys.to_vec(), ..Default::default() };
    let (a, b) = (keys[0].frame, keys[keys.len() - 1].frame);
    let s: Vec<CamSample> = (a..=b).map(|f| m.eval_camera(f as f32).map(|k| cam_sample(&k)).unwrap_or_default()).collect();
    let ortho = |f: u32| m.eval_camera(f as f32).map(|k| k.ortho).unwrap_or(false);
    let out = fit_camera(a, &s, &camera_cuts(keys), ortho, tol);
    if out.len() < keys.len() { out } else { keys.to_vec() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eased_motion_needs_two_keys() {
        // one eased move sampled per frame comes back as its two keys
        let k0 = BoneKey { frame: 0, pos: Vec3::ZERO, rot: Quat::IDENTITY, curves: [Curve::LINEAR; 4] };
        let k1 = BoneKey { frame: 40, pos: Vec3::new(3.0, 1.0, 0.0), rot: Quat::from_rotation_z(1.0), curves: [Curve::EASE_IN_OUT; 4] };
        let dense: Vec<BoneKey> = {
            let (first, pos, rot) = sample_bone(&[k0.clone(), k1.clone()]);
            pos.iter().zip(&rot).enumerate().map(|(i, (p, r))| BoneKey { frame: first + i as u32, pos: *p, rot: *r, curves: [Curve::LINEAR; 4] }).collect()
        };
        assert_eq!(dense.len(), 41);
        let out = reduce_bone(&dense, Tolerance::default());
        assert_eq!(out.len(), 2, "{:?}", out.iter().map(|k| k.frame).collect::<Vec<_>>());
    }

    #[test]
    fn reduced_track_stays_within_tolerance() {
        let tol = Tolerance::default();
        let keys: Vec<BoneKey> = (0..300)
            .map(|f| {
                let t = f as f32 / 30.0;
                BoneKey { frame: f, pos: Vec3::new((t * 2.0).sin() * 2.0, (t * 3.1).cos(), 0.0), rot: Quat::from_rotation_y((t * 1.7).sin()), curves: [Curve::LINEAR; 4] }
            })
            .collect();
        let out = reduce_bone(&keys, tol);
        assert!(out.len() < keys.len() / 4, "{} keys", out.len());
        let (_, p0, r0) = sample_bone(&keys);
        let (_, p1, r1) = sample_bone(&out);
        for f in 0..p0.len() {
            assert!((p0[f] - p1[f]).abs().max_element() <= tol.pos + 1e-4, "pos at {f}");
            assert!(r0[f].angle_between(r1[f]).to_degrees() <= tol.rot_deg + 1e-3, "rot at {f}");
        }
    }

    #[test]
    fn camera_cuts_stay_cuts() {
        let key = |frame: u32, x: f32| CameraKey { frame, target: Vec3::new(x, 0.0, 0.0), rot: Vec3::ZERO, distance: -40.0, fov: 30.0, ortho: false, curves: [Curve::LINEAR; 6] };
        let mut keys: Vec<CameraKey> = (0..=60).map(|f| key(f, f as f32 * 0.1)).collect();
        keys.extend((61..=120).map(|f| key(f, 50.0 + f as f32 * 0.1)));
        let out = reduce_camera(&keys, Tolerance::default());
        let frames: Vec<u32> = out.iter().map(|k| k.frame).collect();
        assert!(frames.contains(&60) && frames.contains(&61), "{frames:?}");
        assert!(out.len() <= 5, "{frames:?}");
        let m = Motion { camera: out, ..Default::default() };
        assert!((m.eval_camera(60.5).unwrap().target.x - 6.0).abs() < 1e-4, "no blend across the cut");
    }
}
