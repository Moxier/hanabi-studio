//! Hands and fingers: find a model's finger bones (MMD names, ASCII digits or English), work
//! out each finger's curl and spread axes from the hand's shape, and turn Curl / Spread /
//! Across-palm amounts into bone rotations (and back, approximately, to show the sliders).
//!
//! MMD bones have no rest orientation of their own: a bone's rotation is in the model's axes,
//! so turning every joint of a finger by an angle about the same axis bends it in one plane.

use crate::model::ModelData;
use glam::{Quat, Vec3};

pub const FINGERS: [&str; 5] = ["Thumb", "Index", "Middle", "Ring", "Little"];

/// One side's finger bones (joint indices, base first) and the axes worked out for them.
#[derive(Clone, Debug)]
pub struct HandRig {
    pub left: bool,
    pub wrist: Option<usize>,
    /// Per finger (thumb, index, middle, ring, little): joints from the base; empty = missing.
    pub fingers: [Vec<usize>; 5],
    /// Per finger: the axis that curls it toward the palm, and the axis it spreads about.
    pub curl_axis: [Vec3; 5],
    pub spread_axis: Vec3,
    /// Per finger: +1 when spreading moves it toward the thumb side.
    pub spread_sign: [f32; 5],
    /// The thumb's across-the-palm axis (turning about it by a positive angle moves the thumb
    /// over the palm).
    pub across_axis: Vec3,
}

/// Largest bend per joint at 100 % curl (degrees): fingers spread it over 3 joints
/// (about 35 / 40 / 25 %), the thumb over its 3.
const FINGER_MAX: [f32; 3] = [75.0, 90.0, 60.0];
const THUMB_MAX: [f32; 3] = [15.0, 35.0, 55.0];
const SPREAD_MAX: f32 = 18.0;
const ACROSS_MAX: f32 = 45.0;

/// Find a finger joint by its MMD name (full-width or ASCII digit) or a common English name.
fn find(data: &ModelData, left: bool, mmd: &str, digit: u32, english: &str) -> Option<usize> {
    let side = if left { "左" } else { "右" };
    let fw = char::from_u32('０' as u32 + digit).unwrap_or('０');
    for n in [format!("{side}{mmd}{fw}"), format!("{side}{mmd}{digit}")] {
        if let Some(i) = data.bone_index(&n) {
            return Some(i);
        }
    }
    // English: e.g. "IndexFinger1_L", "index_1.L", "Left Index 1", "thumb0_l"
    let matches = |raw: &str| {
        let n = raw.to_lowercase().replace([' ', '_', '.', '-'], "");
        let (s, word) = if left { ("l", "left") } else { ("r", "right") };
        n.contains(english) && n.contains(&digit.to_string()) && (n.starts_with(word) || n.ends_with(word) || n.ends_with(s))
    };
    data.bones.iter().position(|b| matches(&b.name) || matches(&b.name_en))
}

impl HandRig {
    pub fn find(data: &ModelData, left: bool) -> Option<Self> {
        let side = if left { "左" } else { "右" };
        let wrist = data.bone_index(&format!("{side}手首")).or_else(|| find(data, left, "手首", 0, "wrist"));
        let joints = |mmd: &str, digits: [u32; 3], en: &str| -> Vec<usize> { digits.iter().filter_map(|&d| find(data, left, mmd, d, en)).collect() };
        // the thumb is 0/1/2 in MMD (some models have only 1/2)
        let mut thumb = joints("親指", [0, 1, 2], "thumb");
        if thumb.is_empty() {
            thumb = joints("親指", [1, 2, 3], "thumb");
        }
        let fingers = [thumb, joints("人指", [1, 2, 3], "index"), joints("中指", [1, 2, 3], "middle"), joints("薬指", [1, 2, 3], "ring"), {
            let l = joints("小指", [1, 2, 3], "little");
            if l.is_empty() { joints("小指", [1, 2, 3], "pinky") } else { l }
        }];
        if fingers[1..].iter().all(|f| f.is_empty()) {
            return None;
        }
        let pos = |i: usize| data.bones[i].position;
        let base = |f: usize| fingers[f].first().map(|&i| pos(i));
        // the hand: across it (index → little), along it (wrist → middle), and its normal
        let middle = base(2).or(base(1)).or(base(3))?;
        let wrist_p = wrist.map(pos).unwrap_or_else(|| middle - Vec3::new(if left { 1.0 } else { -1.0 }, 0.0, 0.0));
        let along = (middle - wrist_p).normalize_or_zero();
        let across = match (base(1), base(4).or(base(3))) {
            (Some(a), Some(b)) => (a - b).normalize_or_zero(),
            _ => Vec3::Z,
        };
        let mut n = across.cross(along).normalize_or_zero();
        // the normal points to the back of the hand: the thumb sits on the palm side
        if let Some(t) = base(0).or_else(|| fingers[0].get(1).map(|&i| pos(i))) {
            if (t - middle).dot(n) > 0.0 {
                n = -n;
            }
        } else if n.y < 0.0 {
            n = -n;
        }
        let mut curl_axis = [Vec3::ZERO; 5];
        let mut spread_sign = [1.0; 5];
        for f in 0..5 {
            let j = &fingers[f];
            let dir = match (j.first(), j.get(1)) {
                (Some(&a), Some(&b)) => (pos(b) - pos(a)).normalize_or_zero(),
                _ => along,
            };
            // turning `dir` about n × dir moves the tip toward −n (the palm)
            let mut axis = n.cross(dir).normalize_or_zero();
            if axis == Vec3::ZERO {
                axis = across;
            }
            // a bone's own axis (PMX local axes), when it lies close to the worked-out one
            if let Some(&a) = j.first() {
                if let Some((x, z)) = data.bones[a].local_axes {
                    let y = z.cross(x);
                    if let Some(best) = [x, y, z].iter().map(|v| v.normalize_or_zero()).max_by(|p, q| p.dot(axis).abs().total_cmp(&q.dot(axis).abs())) {
                        if best.dot(axis).abs() > 0.9 {
                            axis = best * best.dot(axis).signum();
                        }
                    }
                }
            }
            curl_axis[f] = axis;
            if let Some(b) = base(f) {
                spread_sign[f] = if (b - middle).dot(across) >= 0.0 { 1.0 } else { -1.0 };
            }
        }
        // spreading turns a finger about the hand's normal, away from the middle finger
        let spread_axis = n;
        // across the palm: about the hand's length, the way that brings the thumb's tip to the palm
        let mut across_axis = along;
        if let (Some(&t0), Some(&t_end)) = (fingers[0].first(), fingers[0].last()) {
            let tip = pos(t_end) - pos(t0);
            let turned = Quat::from_axis_angle(along, 0.3) * tip;
            if (turned - tip).dot(-n) < 0.0 {
                across_axis = -along;
            }
        }
        Some(Self { left, wrist, fingers, curl_axis, spread_axis, spread_sign, across_axis })
    }

    pub fn has(&self, f: usize) -> bool {
        !self.fingers[f].is_empty()
    }

    pub fn all_bones(&self) -> Vec<usize> {
        self.fingers.iter().flatten().copied().collect()
    }
}

/// Slider amounts for one hand: per finger curl (0..1) and spread (−1..1), the thumb across.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HandPose {
    pub curl: [f32; 5],
    pub spread: [f32; 5],
    pub across: f32,
}

impl HandPose {
    pub fn fist(amount: f32) -> Self {
        Self { curl: [amount * 0.8, amount, amount, amount, amount], spread: [0.0; 5], across: amount * 0.6 }
    }

    /// The Fist slider: the same curl on fingers 1–4; the thumb and every spread stay.
    pub fn with_fist(self, amount: f32) -> Self {
        let mut p = self;
        p.curl[1..].fill(amount);
        p
    }

    /// The local rotation of every finger joint for these amounts.
    pub fn rotations(&self, rig: &HandRig) -> Vec<(usize, Quat)> {
        (0..5).flat_map(|f| self.finger_rotations(rig, f)).collect()
    }

    /// The local rotation of finger `f`'s joints for these amounts.
    pub fn finger_rotations(&self, rig: &HandRig, f: usize) -> Vec<(usize, Quat)> {
        let max = if f == 0 { THUMB_MAX } else { FINGER_MAX };
        let mut out = Vec::new();
        for (j, &bi) in rig.fingers[f].iter().enumerate().take(3) {
            let mut q = Quat::from_axis_angle(rig.curl_axis[f], (self.curl[f].clamp(-0.2, 1.0) * max[j]).to_radians());
            if j == 0 {
                if f == 0 {
                    q = Quat::from_axis_angle(rig.across_axis, (self.across.clamp(0.0, 1.0) * ACROSS_MAX).to_radians()) * q;
                } else {
                    q = Quat::from_axis_angle(rig.spread_axis, (rig.spread_sign[f] * self.spread[f].clamp(-1.0, 1.0) * SPREAD_MAX).to_radians()) * q;
                }
            }
            out.push((bi, q.normalize()));
        }
        out
    }

    /// Roughly the amounts a hand's current rotations show (for the sliders when scrubbing).
    pub fn read(rig: &HandRig, rot: impl Fn(usize) -> Quat) -> Self {
        let about = |q: Quat, a: Vec3| -> f32 {
            let q = if q.w < 0.0 { -q } else { q };
            2.0 * Vec3::new(q.x, q.y, q.z).dot(a).atan2(q.w)
        };
        let mut p = HandPose::default();
        for f in 0..5 {
            let max = if f == 0 { THUMB_MAX } else { FINGER_MAX };
            if let Some(&bi) = rig.fingers[f].get(1) {
                p.curl[f] = (about(rot(bi), rig.curl_axis[f]).to_degrees() / max[1]).clamp(-0.2, 1.0);
            }
            if let Some(&bi) = rig.fingers[f].first() {
                if f == 0 {
                    // the base joint turns across, then curls: take the curl off first
                    let curl = Quat::from_axis_angle(rig.curl_axis[0], (p.curl[0] * THUMB_MAX[0]).to_radians());
                    p.across = (about(rot(bi) * curl.inverse(), rig.across_axis).to_degrees() / ACROSS_MAX).clamp(0.0, 1.0);
                } else {
                    // the base joint spreads, then curls: take the curl off first (or the
                    // finger reads as drifting sideways while it curls)
                    let curl = Quat::from_axis_angle(rig.curl_axis[f], (p.curl[f] * FINGER_MAX[0]).to_radians());
                    p.spread[f] = (rig.spread_sign[f] * about(rot(bi) * curl.inverse(), rig.spread_axis).to_degrees() / SPREAD_MAX).clamp(-1.0, 1.0);
                }
            }
        }
        // tiny values (rounding) read as 0, never as −0
        let tidy = |v: f32| if v.abs() < 0.005 { 0.0 } else { v };
        p.curl = p.curl.map(tidy);
        p.spread = p.spread.map(tidy);
        p.across = tidy(p.across);
        p
    }
}

/// What a Hands tab change touches: one finger's sliders, the Fist slider (fingers 1–4's curl),
/// or the whole hand (a preset, Mirror).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HandEdit {
    Finger(usize),
    Fist,
    Whole,
}

impl HandEdit {
    pub fn fingers(self) -> std::ops::Range<usize> {
        match self {
            HandEdit::Finger(f) => f..f + 1,
            HandEdit::Fist => 1..5,
            HandEdit::Whole => 0..5,
        }
    }

    /// `base` with the amounts this edit controls taken from `from` (for the other hand in Both).
    pub fn carry(self, base: HandPose, from: &HandPose) -> HandPose {
        let mut p = base;
        match self {
            HandEdit::Whole => p = *from,
            HandEdit::Fist => p.curl[1..].copy_from_slice(&from.curl[1..]),
            HandEdit::Finger(f) => {
                p.curl[f] = from.curl[f];
                p.spread[f] = from.spread[f];
                if f == 0 {
                    p.across = from.across;
                }
            }
        }
        p
    }

    /// The joints this edit writes, going from the amounts `old` (read from `current`) to `new`.
    /// Whole sets the tool's rotations. A slider swaps only the part the tool models and keeps
    /// what it doesn't (twist, odd bends from a loaded motion): tool(new) · tool(old)⁻¹ · current.
    pub fn rotations(self, rig: &HandRig, old: &HandPose, new: &HandPose, current: impl Fn(usize) -> Quat) -> Vec<(usize, Quat)> {
        let mut out = Vec::new();
        for f in self.fingers() {
            for ((bi, was), (_, now)) in old.finger_rotations(rig, f).into_iter().zip(new.finger_rotations(rig, f)) {
                out.push((bi, if self == HandEdit::Whole { now } else { (now * was.inverse() * current(bi)).normalize() }));
            }
        }
        out
    }
}

/// Ready-made hand shapes: (name, what it is, amounts).
pub fn presets() -> Vec<(&'static str, &'static str, HandPose)> {
    let p = |curl: [f32; 5], spread: [f32; 5], across: f32| HandPose { curl, spread, across };
    vec![
        ("Relaxed", "Fingers softly bent", p([0.15, 0.2, 0.25, 0.3, 0.35], [0.0, 0.1, 0.0, -0.1, -0.2], 0.1)),
        ("Open", "Flat hand, fingers apart", p([0.0; 5], [0.0, 0.6, 0.1, -0.4, -0.8], 0.0)),
        ("Fist", "A closed fist", HandPose::fist(1.0)),
        ("Point", "Index finger out", p([0.7, 0.0, 1.0, 1.0, 1.0], [0.0; 5], 0.7)),
        ("Peace", "Index and middle out, apart", p([0.7, 0.0, 0.0, 1.0, 1.0], [0.0, 0.5, -0.5, 0.0, 0.0], 0.7)),
        ("Thumbs up", "Fist with the thumb out", p([0.0, 1.0, 1.0, 1.0, 1.0], [0.0; 5], 0.0)),
        ("OK", "Thumb and index make a ring", p([0.55, 0.6, 0.1, 0.15, 0.2], [0.0, 0.0, -0.2, -0.4, -0.6], 0.5)),
        ("Grip", "Holding a stick", p([0.5, 0.7, 0.7, 0.7, 0.7], [0.0; 5], 0.4)),
        ("Rock", "Index and little out", p([0.8, 0.0, 1.0, 1.0, 0.0], [0.0, 0.3, 0.0, 0.0, -0.4], 0.8)),
    ]
}

/// The same amounts on the other hand give the mirrored pose (the rigs mirror each other).
pub fn mirror_rotation(q: Quat) -> Quat {
    Quat::from_xyzw(q.x, -q.y, -q.z, q.w)
}

/// A made-up straight left hand along +X, palm down, thumb in front and below (for tests).
#[cfg(test)]
pub fn test_hand_data() -> ModelData {
    let mut d = ModelData::default();
    let mut add = |name: &str, p: Vec3| {
        d.bones.push(crate::model::Bone::new(name, p, -1));
    };
    add("左手首", Vec3::new(0.0, 10.0, 0.0));
    for (k, (n, z)) in [("人指", -0.3f32), ("中指", 0.0), ("薬指", 0.3), ("小指", 0.6)].iter().enumerate() {
        let _ = k;
        for j in 1..=3u32 {
            let fw = char::from_u32('０' as u32 + j).unwrap();
            add(&format!("左{n}{fw}"), Vec3::new(1.0 + j as f32 * 0.3, 10.0, *z));
        }
    }
    for j in 0..=2u32 {
        let fw = char::from_u32('０' as u32 + j).unwrap();
        add(&format!("左親指{fw}"), Vec3::new(0.4 + j as f32 * 0.3, 9.8, -0.6));
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_rig() -> HandRig {
        HandRig::find(&test_hand_data(), true).unwrap()
    }

    /// A pose like one loaded from a motion: the tool's shape plus twists it doesn't model.
    fn loaded_pose(rig: &HandRig) -> std::collections::HashMap<usize, Quat> {
        let shape = HandPose { curl: [0.3, 0.4, 0.5, 0.6, 0.7], spread: [0.0, 0.3, 0.1, -0.2, -0.4], across: 0.3 };
        let twist = |k: usize| Quat::from_axis_angle(Vec3::new(1.0, 0.2 * k as f32, 0.1).normalize(), (3.0 + k as f32).to_radians());
        shape.rotations(rig).into_iter().enumerate().map(|(k, (b, q))| (b, (q * twist(k)).normalize())).collect()
    }

    fn bits(q: Quat) -> [u32; 4] {
        q.to_array().map(f32::to_bits)
    }

    #[test]
    fn touching_index_curl_writes_only_the_index_and_keeps_its_twist() {
        // If this fails, moving one finger's slider rewrites (and snaps) the other fingers again.
        let rig = test_rig();
        let mut now = loaded_pose(&rig);
        let before = now.clone();
        let cur = HandPose::read(&rig, |b| now[&b]);
        let mut new = cur;
        new.curl[1] += 0.2;
        let out = HandEdit::Finger(1).rotations(&rig, &cur, &new, |b| now[&b]);
        let written: Vec<usize> = out.iter().map(|w| w.0).collect();
        assert_eq!(written, rig.fingers[1], "only the index joints are written");
        for (b, q) in out {
            now.insert(b, q);
        }
        let others: Vec<usize> = rig.all_bones().into_iter().filter(|b| !rig.fingers[1].contains(b)).collect();
        assert_eq!(others.len(), 12);
        for b in others {
            assert_eq!(bits(now[&b]), bits(before[&b]), "bone {b} must stay bit-identical");
        }
        // only the modelled part changed: what the tool doesn't model is still there
        for ((b, was), (_, will)) in cur.finger_rotations(&rig, 1).into_iter().zip(new.finger_rotations(&rig, 1)) {
            let extra_before = was.inverse() * before[&b];
            let extra_after = will.inverse() * now[&b];
            assert!(extra_before.angle_between(extra_after) < 1e-3, "bone {b} lost its twist");
        }
        let back = HandPose::read(&rig, |b| now[&b]);
        assert!((back.curl[1] - new.curl[1]).abs() < 0.03, "index curl reads {} (wanted {})", back.curl[1], new.curl[1]);
    }

    #[test]
    fn fist_never_touches_the_thumb() {
        // If this fails, dragging Fist moves the thumb, or double-clicking it clears spread, again.
        let rig = test_rig();
        let now = loaded_pose(&rig);
        let cur = HandPose::read(&rig, |b| now[&b]);
        let new = cur.with_fist(0.9);
        assert_eq!((new.curl[0], new.across, new.spread), (cur.curl[0], cur.across, cur.spread), "Fist keeps the thumb and the spreads");
        assert_eq!(cur.with_fist(0.0).spread, cur.spread, "double-clicking Fist doesn't clear spread");
        let out = HandEdit::Fist.rotations(&rig, &cur, &new, |b| now[&b]);
        assert!(out.iter().all(|(b, _)| !rig.fingers[0].contains(b)), "a thumb joint was written");
        assert_eq!(out.len(), 12);
        let carried = HandEdit::Fist.carry(HandPose::default(), &new);
        assert_eq!((carried.curl[0], carried.across, carried.spread), (0.0, 0.0, [0.0; 5]), "Fist carries curl of fingers 1-4 only");
    }

    #[test]
    fn spread_reads_the_same_while_the_finger_curls() {
        // If this fails, a finger's Spread slider drifts while only its Curl moves.
        let mut rig = test_rig();
        // a model's own bone axes can tilt the curl axis off the hand's plane (up to ~25°)
        rig.curl_axis[1] = (rig.curl_axis[1] + 0.4 * rig.spread_axis).normalize();
        for step in 0..=10 {
            let mut p = HandPose::default();
            p.curl[1] = step as f32 / 10.0;
            p.spread[1] = 0.3;
            let rots: std::collections::HashMap<usize, Quat> = p.rotations(&rig).into_iter().collect();
            let back = HandPose::read(&rig, |b| rots.get(&b).copied().unwrap_or(Quat::IDENTITY));
            assert!((back.spread[1] - 0.3).abs() <= 0.01, "curl {} %: spread reads {} %", step * 10, back.spread[1] * 100.0);
        }
    }

    #[test]
    fn read_back_matches_the_amounts() {
        let rig = test_rig();
        for (_, _, p) in presets() {
            let rots: std::collections::HashMap<usize, Quat> = p.rotations(&rig).into_iter().collect();
            let back = HandPose::read(&rig, |b| rots.get(&b).copied().unwrap_or(Quat::IDENTITY));
            for f in 0..5 {
                assert!((back.curl[f] - p.curl[f].clamp(-0.2, 1.0)).abs() < 0.02, "curl {f}: {} vs {}", back.curl[f], p.curl[f]);
            }
            assert!((back.across - p.across).abs() < 0.05, "across {} vs {}", back.across, p.across);
            for f in 1..5 {
                assert!((back.spread[f] - p.spread[f]).abs() < 0.05, "spread {f}: {} vs {}", back.spread[f], p.spread[f]);
            }
        }
    }
}
