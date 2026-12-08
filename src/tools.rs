//! Easy animation helpers: mirroring, pose clipboard and procedural motion generators.

use crate::model::{mirror_name, ModelData};
use crate::motion::*;
use glam::{Quat, Vec3};

/// Find the first bone that exists among several common names.
pub fn find_bone(m: &ModelData, names: &[&str]) -> Option<String> {
    for n in names {
        if m.bone_index(n).is_some() {
            return Some(n.to_string());
        }
    }
    // case-insensitive fallback for English names
    for n in names {
        if let Some(b) = m.bones.iter().find(|b| b.name.eq_ignore_ascii_case(n) || b.name_en.eq_ignore_ascii_case(n)) {
            return Some(b.name.clone());
        }
    }
    None
}

pub const CENTER: &[&str] = &["センター", "center", "Center"];
pub const UPPER: &[&str] = &["上半身", "upper body", "UpperBody"];
pub const UPPER2: &[&str] = &["上半身2", "upper body 2", "UpperBody2"];
pub const NECK: &[&str] = &["首", "neck", "Neck"];
pub const HEAD: &[&str] = &["頭", "head", "Head"];
pub const ARM_R: &[&str] = &["右腕", "arm_R", "Arm_R", "RightArm"];
pub const ELBOW_R: &[&str] = &["右ひじ", "elbow_R", "Elbow_R", "RightElbow"];
pub const WRIST_R: &[&str] = &["右手首", "wrist_R", "Wrist_R", "RightWrist"];
pub const ARM_L: &[&str] = &["左腕", "arm_L", "Arm_L", "LeftArm"];
pub const ELBOW_L: &[&str] = &["左ひじ", "elbow_L", "Elbow_L", "LeftElbow"];

/// Mirror a rotation/translation across the model's left-right (X) plane.
pub fn mirror_rt(p: Vec3, r: Quat) -> (Vec3, Quat) {
    (Vec3::new(-p.x, p.y, p.z), Quat::from_xyzw(r.x, -r.y, -r.z, r.w))
}

#[derive(Clone, Debug, Default)]
pub struct PoseClip {
    pub bones: Vec<(String, Vec3, Quat)>,
}

pub fn mirror_pose(clip: &PoseClip) -> PoseClip {
    PoseClip {
        bones: clip
            .bones
            .iter()
            .map(|(n, p, r)| {
                let (mp, mr) = mirror_rt(*p, *r);
                (mirror_name(n).unwrap_or_else(|| n.clone()), mp, mr)
            })
            .collect(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Generator {
    Idle,
    Wave,
    Nod,
    Bounce,
}

impl Generator {
    pub const ALL: [Generator; 4] = [Generator::Idle, Generator::Wave, Generator::Nod, Generator::Bounce];
    pub fn label(self) -> &'static str {
        match self {
            Generator::Idle => "Idle breathing",
            Generator::Wave => "Hand wave",
            Generator::Nod => "Head nod",
            Generator::Bounce => "Bounce to the beat",
        }
    }
    pub fn from_name(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "idle" => Some(Generator::Idle),
            "wave" => Some(Generator::Wave),
            "nod" => Some(Generator::Nod),
            "bounce" => Some(Generator::Bounce),
            _ => None,
        }
    }
}

/// Write procedural keys into `motion`. Returns how many keys were created.
pub fn generate(g: Generator, m: &ModelData, motion: &mut Motion, start: u32, length: u32, bpm: f32, fps: f32) -> usize {
    let deg = |x: f32, y: f32, z: f32| quat_from_euler_deg(Vec3::new(x, y, z));
    let mut n = 0;
    let mut put = |motion: &mut Motion, names: &[&str], f: u32, pos: Vec3, rot: Quat| {
        if let Some(b) = find_bone(m, names) {
            motion.set_bone_key(&b, BoneKey { frame: f, pos, rot, curves: [Curve::EASE_IN_OUT; 4] });
            n += 1;
        }
    };
    let len = length.max(10);
    match g {
        Generator::Idle => {
            let step = 15;
            let mut f = 0;
            while f <= len {
                let t = f as f32 / fps;
                let br = (t * std::f32::consts::TAU / 3.5).sin();
                let sw = (t * std::f32::consts::TAU / 7.0).sin();
                put(motion, UPPER, start + f, Vec3::ZERO, deg(br * 1.5, sw * 2.0, 0.0));
                put(motion, UPPER2, start + f, Vec3::ZERO, deg(br * 1.0, 0.0, 0.0));
                put(motion, HEAD, start + f, Vec3::ZERO, deg(-br * 1.0, sw * 3.0, sw * 1.5));
                put(motion, CENTER, start + f, Vec3::new(sw * 0.15, br * 0.05, 0.0), Quat::IDENTITY);
                f += step;
            }
        }
        Generator::Wave => {
            let mut f = 0;
            let mut i = 0;
            put(motion, ARM_R, start, Vec3::ZERO, Quat::IDENTITY);
            while f <= len {
                let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                if f > 0 {
                    put(motion, ARM_R, start + f, Vec3::ZERO, deg(0.0, -20.0, -70.0));
                    put(motion, ELBOW_R, start + f, Vec3::ZERO, deg(0.0, -35.0 + side * 25.0, 0.0));
                    put(motion, WRIST_R, start + f, Vec3::ZERO, deg(0.0, 0.0, side * 15.0));
                }
                f += 8;
                i += 1;
            }
        }
        Generator::Nod => {
            let mut f = 0;
            let mut i = 0;
            while f <= len {
                let a = if i % 2 == 0 { 0.0 } else { 14.0 };
                put(motion, HEAD, start + f, Vec3::ZERO, deg(a, 0.0, 0.0));
                put(motion, NECK, start + f, Vec3::ZERO, deg(a * 0.4, 0.0, 0.0));
                f += 10;
                i += 1;
            }
        }
        Generator::Bounce => {
            let beat = (60.0 / bpm.max(30.0) * fps).max(4.0);
            let mut k = 0.0f32;
            while (k * beat) as u32 <= len {
                let f = start + (k * beat) as u32;
                let half = start + ((k + 0.5) * beat) as u32;
                let sway = if (k as i32) % 2 == 0 { 1.0 } else { -1.0 };
                put(motion, CENTER, f, Vec3::new(0.0, -0.8, 0.0), deg(0.0, sway * 6.0, 0.0));
                put(motion, CENTER, half, Vec3::new(sway * 0.3, 0.0, 0.0), deg(0.0, sway * 3.0, 0.0));
                put(motion, UPPER, f, Vec3::ZERO, deg(6.0, -sway * 4.0, sway * 3.0));
                put(motion, UPPER, half, Vec3::ZERO, deg(-2.0, 0.0, -sway * 2.0));
                put(motion, HEAD, f, Vec3::ZERO, deg(-5.0, sway * 6.0, 0.0));
                put(motion, ARM_L, f, Vec3::ZERO, deg(0.0, 0.0, -40.0 + sway * 10.0));
                put(motion, ARM_R, f, Vec3::ZERO, deg(0.0, 0.0, 40.0 + sway * 10.0));
                put(motion, ELBOW_L, f, Vec3::ZERO, deg(0.0, -30.0, 0.0));
                put(motion, ELBOW_R, f, Vec3::ZERO, deg(0.0, 30.0, 0.0));
                k += 1.0;
            }
        }
    }
    n
}

/// Average each selected rotation key with its neighbours (reduces jitter from captured motion).
pub fn smooth_track(keys: &mut [BoneKey], strength: f32) {
    if keys.len() < 3 {
        return;
    }
    let orig: Vec<(Vec3, Quat)> = keys.iter().map(|k| (k.pos, k.rot)).collect();
    for i in 1..keys.len() - 1 {
        let (pp, pr) = orig[i - 1];
        let (np, nr) = orig[i + 1];
        let mid_p = (pp + np) * 0.5;
        let mid_r = pr.slerp(nr, 0.5);
        keys[i].pos = orig[i].0.lerp(mid_p, strength * 0.5);
        keys[i].rot = orig[i].1.slerp(mid_r, strength * 0.5);
    }
}

/// Drop the inner keys of a track that hold the same value as the keys on both sides of them
/// (nothing changes there, whatever the curves). `scope` says which keys may go (by frame).
/// Returns how many were removed.
fn drop_unchanged<T>(keys: &mut Vec<T>, frame: impl Fn(&T) -> u32, same: impl Fn(&T, &T) -> bool, scope: impl Fn(u32) -> bool) -> usize {
    if keys.len() < 3 {
        return 0;
    }
    let n = keys.len();
    let gone: Vec<bool> = (0..n).map(|i| i > 0 && i + 1 < n && scope(frame(&keys[i])) && same(&keys[i - 1], &keys[i]) && same(&keys[i], &keys[i + 1])).collect();
    let mut i = 0;
    keys.retain(|_| {
        i += 1;
        !gone[i - 1]
    });
    gone.iter().filter(|g| **g).count()
}

/// "Remove unchanged keys" (MMD's delete unused frames): drops every key whose value is the
/// same as its neighbours' on both sides, exactly (tolerance 0), so the motion plays the same.
/// `scope(track, frame)` says which keys may go (the selection, or everything). Bones, morphs,
/// camera and light. Returns how many keys were removed.
pub fn remove_unchanged_keys(m: &mut Motion, scope: impl Fn(&TrackId, u32) -> bool) -> usize {
    let mut n = 0;
    for (name, v) in m.bones.iter_mut() {
        let t = TrackId::Bone(name.clone());
        n += drop_unchanged(v, |k| k.frame, |a, b| a.pos == b.pos && a.rot == b.rot, |f| scope(&t, f));
    }
    for (name, v) in m.morphs.iter_mut() {
        let t = TrackId::Morph(name.clone());
        n += drop_unchanged(v, |k| k.frame, |a, b| a.weight == b.weight, |f| scope(&t, f));
    }
    n += drop_unchanged(&mut m.camera, |k| k.frame, |a, b| a.target == b.target && a.rot == b.rot && a.distance == b.distance && a.fov == b.fov && a.ortho == b.ortho, |f| scope(&TrackId::Camera, f));
    n += drop_unchanged(&mut m.light, |k| k.frame, |a, b| a.color == b.color && a.direction == b.direction, |f| scope(&TrackId::Light, f));
    n
}

#[cfg(test)]
mod unchanged_tests {
    use super::*;

    #[test]
    fn remove_unchanged_keys_keeps_the_motion_and_only_drops_held_keys() {
        // If this fails, "Remove unchanged keys" changes how the motion plays, removes a key
        // where something moves, or ignores the selection.
        let mut m = Motion::default();
        let key = |f, a: f32| BoneKey { frame: f, pos: Vec3::ZERO, rot: Quat::from_rotation_z(a), curves: [Curve::EASE_IN_OUT; 4] };
        // held from 0 to 30, then a move, then held again
        for (f, a) in [(0, 0.2), (10, 0.2), (20, 0.2), (30, 0.2), (40, 0.9), (50, 0.9), (60, 0.9)] {
            m.set_bone_key("arm", key(f, a));
        }
        for (f, w) in [(0, 0.0), (5, 0.0), (9, 0.5), (12, 0.5)] {
            m.set_morph_key("smile", MorphKey { frame: f, weight: w });
        }
        let before = m.clone();
        let mut sel = m.clone();
        let n = remove_unchanged_keys(&mut m, |_, _| true);
        // arm: 10, 20 and 50 go (30 is next to the move, 0 and 60 are the ends); smile: none
        assert_eq!(n, 3);
        assert_eq!(m.bones["arm"].iter().map(|k| k.frame).collect::<Vec<_>>(), vec![0, 30, 40, 60]);
        assert_eq!(m.morphs["smile"].len(), 4);
        for f in 0..=70 {
            let (a, b) = (before.eval_bone("arm", f as f32).unwrap(), m.eval_bone("arm", f as f32).unwrap());
            assert!((a.1.dot(b.1).abs() - 1.0).abs() < 1e-6 && a.0 == b.0, "frame {f} plays differently");
        }
        // only the selected keys
        let n = remove_unchanged_keys(&mut sel, |t, f| *t == TrackId::Bone("arm".into()) && f == 20);
        assert_eq!(n, 1);
        assert_eq!(sel.bones["arm"].len(), 6);
    }
}

/// Multiply & offset for the camera (MMD's multiply camera frame): position (the point it looks
/// at) ×/+, rotation ×/+ (degrees), distance ×, field of view ×.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CamXform {
    pub pos_mul: Vec3,
    pub pos_add: Vec3,
    pub rot_mul: f32,
    pub rot_add_deg: Vec3,
    pub dist_mul: f32,
    pub fov_mul: f32,
}

impl CamXform {
    pub fn apply(&self, target: &mut Vec3, rot: &mut Vec3, distance: &mut f32, fov: &mut f32) {
        *target = *target * self.pos_mul + self.pos_add;
        *rot = *rot * self.rot_mul + self.rot_add_deg * (std::f32::consts::PI / 180.0);
        *distance *= self.dist_mul;
        *fov = (*fov * self.fov_mul).clamp(1.0, 175.0);
    }
}

/// Apply `x` to the camera keys (those from `range.0` to `range.1`, or all). Returns how many.
pub fn multiply_camera_keys(keys: &mut [CameraKey], x: &CamXform, range: Option<(u32, u32)>) -> usize {
    let mut n = 0;
    for k in keys.iter_mut().filter(|k| range.is_none_or(|(a, b)| k.frame >= a && k.frame <= b)) {
        x.apply(&mut k.target, &mut k.rot, &mut k.distance, &mut k.fov);
        n += 1;
    }
    n
}

/// Multiply the weights of the named expressions' keys (in `range`, or all), kept within 0..1
/// (MMD's multiply of facial expression). Returns how many keys changed.
pub fn multiply_morph_keys(m: &mut Motion, names: &[String], mul: f32, range: Option<(u32, u32)>) -> usize {
    let mut n = 0;
    for name in names {
        if let Some(v) = m.morphs.get_mut(name) {
            for k in v.iter_mut().filter(|k| range.is_none_or(|(a, b)| k.frame >= a && k.frame <= b)) {
                k.weight = (k.weight * mul).clamp(0.0, 1.0);
                n += 1;
            }
        }
    }
    n
}

#[cfg(test)]
mod multiply_tests {
    use super::*;

    #[test]
    fn camera_times_1_2_scales_the_moves_and_expressions_times_0_8_lower_every_key() {
        // If this fails, Multiply & offset for the camera or for expressions changes the wrong
        // keys or by the wrong amount (or lets a weight go above 1).
        let mut keys: Vec<CameraKey> = [(0, 10.0, -40.0), (30, 12.0, -50.0), (60, 8.0, -30.0)]
            .iter()
            .map(|&(f, y, d)| CameraKey { frame: f, target: Vec3::new(1.0, y, 0.0), rot: Vec3::new(0.1, 0.2, 0.0), distance: d, fov: 30.0, ortho: false, curves: [Curve::LINEAR; 6] })
            .collect();
        let x = CamXform { pos_mul: Vec3::splat(1.2), pos_add: Vec3::ZERO, rot_mul: 1.0, rot_add_deg: Vec3::ZERO, dist_mul: 1.2, fov_mul: 1.0 };
        assert_eq!(multiply_camera_keys(&mut keys, &x, None), 3);
        assert!((keys[1].target.y - 14.4).abs() < 1e-5 && (keys[1].distance + 60.0).abs() < 1e-4);
        assert!((keys[2].target.x - 1.2).abs() < 1e-6 && keys[2].fov == 30.0 && keys[0].rot == Vec3::new(0.1, 0.2, 0.0));
        // only the range
        let x = CamXform { pos_add: Vec3::new(0.0, 1.0, 0.0), pos_mul: Vec3::ONE, dist_mul: 1.0, fov_mul: 2.0, rot_mul: 1.0, rot_add_deg: Vec3::new(0.0, 90.0, 0.0) };
        assert_eq!(multiply_camera_keys(&mut keys, &x, Some((20, 40))), 1);
        assert!((keys[1].target.y - 15.4).abs() < 1e-4 && keys[1].fov == 60.0 && (keys[1].rot.y - (0.2 + std::f32::consts::FRAC_PI_2)).abs() < 1e-5);
        assert!((keys[0].target.y - 12.0).abs() < 1e-5);

        let mut m = Motion::default();
        for (f, w) in [(0, 0.0), (10, 1.0), (20, 0.5)] {
            m.set_morph_key("mouth", MorphKey { frame: f, weight: w });
            m.set_morph_key("blink", MorphKey { frame: f, weight: w });
        }
        assert_eq!(multiply_morph_keys(&mut m, &["mouth".into()], 0.8, None), 3);
        let w: Vec<f32> = m.morphs["mouth"].iter().map(|k| k.weight).collect();
        assert!((w[1] - 0.8).abs() < 1e-6 && (w[2] - 0.4).abs() < 1e-6 && w[0] == 0.0);
        assert_eq!(m.morphs["blink"][1].weight, 1.0, "other expressions untouched");
        multiply_morph_keys(&mut m, &["blink".into()], 3.0, None);
        assert_eq!(m.morphs["blink"][2].weight, 1.0, "kept within 0..1");
    }
}
