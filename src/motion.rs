//! Keyframe animation data, curve interpolation and evaluation.

use glam::{EulerRot, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One cubic easing curve stored like MMD does: control points (x1,y1) (x2,y2) in 0..=127.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Curve {
    pub x1: u8,
    pub y1: u8,
    pub x2: u8,
    pub y2: u8,
}

impl Default for Curve {
    fn default() -> Self {
        Self::LINEAR
    }
}

impl Curve {
    pub const LINEAR: Curve = Curve { x1: 20, y1: 20, x2: 107, y2: 107 };
    pub const EASE_IN_OUT: Curve = Curve { x1: 64, y1: 0, x2: 64, y2: 127 };
    pub const EASE_IN: Curve = Curve { x1: 64, y1: 0, x2: 127, y2: 127 };
    pub const EASE_OUT: Curve = Curve { x1: 0, y1: 0, x2: 64, y2: 127 };
    pub const SHARP: Curve = Curve { x1: 100, y1: 0, x2: 27, y2: 127 };
    pub const STEP: Curve = Curve { x1: 127, y1: 0, x2: 127, y2: 0 };

    pub fn presets() -> [(&'static str, Curve); 6] {
        [
            ("Linear", Curve::LINEAR),
            ("Smooth", Curve::EASE_IN_OUT),
            ("Ease in", Curve::EASE_IN),
            ("Ease out", Curve::EASE_OUT),
            ("Snappy", Curve::SHARP),
            ("Hold", Curve::STEP),
        ]
    }

    pub fn is_linear(&self) -> bool {
        self.x1 == self.y1 && self.x2 == self.y2
    }

    /// The same easing played backwards (for a move reversed in time).
    pub fn reversed(self) -> Self {
        Curve { x1: 127 - self.x2, y1: 127 - self.y2, x2: 127 - self.x1, y2: 127 - self.y1 }
    }

    /// Evaluate the curve: given progress x in 0..1 return eased y in 0..1.
    pub fn eval(&self, x: f32) -> f32 {
        if self.is_linear() {
            return x;
        }
        if *self == Curve::STEP {
            return if x >= 1.0 { 1.0 } else { 0.0 };
        }
        let x1 = self.x1 as f32 / 127.0;
        let y1 = self.y1 as f32 / 127.0;
        let x2 = self.x2 as f32 / 127.0;
        let y2 = self.y2 as f32 / 127.0;
        let bez = |t: f32, a: f32, b: f32| {
            let it = 1.0 - t;
            3.0 * it * it * t * a + 3.0 * it * t * t * b + t * t * t
        };
        // Bisection on x(t) (monotonic for control points in 0..1).
        let (mut lo, mut hi) = (0.0f32, 1.0f32);
        let mut t = x;
        for _ in 0..24 {
            let v = bez(t, x1, x2);
            if (v - x).abs() < 1e-5 {
                break;
            }
            if v < x {
                lo = t;
            } else {
                hi = t;
            }
            t = 0.5 * (lo + hi);
        }
        bez(t, y1, y2)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoneKey {
    pub frame: u32,
    pub pos: Vec3,
    pub rot: Quat,
    /// X, Y, Z translation and rotation curves.
    pub curves: [Curve; 4],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MorphKey {
    pub frame: u32,
    pub weight: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraKey {
    pub frame: u32,
    pub target: Vec3,
    /// Euler angles in radians (x pitch, y yaw, z roll).
    pub rot: Vec3,
    /// Negative distance means the camera sits in front of the target (MMD convention).
    pub distance: f32,
    pub fov: f32,
    pub ortho: bool,
    /// X, Y, Z, rotation, distance, field-of-view curves.
    pub curves: [Curve; 6],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LightKey {
    pub frame: u32,
    pub color: Vec3,
    pub direction: Vec3,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShadowKey {
    pub frame: u32,
    pub mode: u8,
    pub distance: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShowIkKey {
    pub frame: u32,
    pub visible: bool,
    pub ik: Vec<(String, bool)>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Motion {
    pub model_name: String,
    pub bones: BTreeMap<String, Vec<BoneKey>>,
    pub morphs: BTreeMap<String, Vec<MorphKey>>,
    pub camera: Vec<CameraKey>,
    pub light: Vec<LightKey>,
    pub shadow: Vec<ShadowKey>,
    pub show_ik: Vec<ShowIkKey>,
    /// Live modifiers on this motion (Smooth, Noise…); the keys above stay as they are.
    #[serde(default)]
    pub modifiers: Vec<crate::modifiers::Modifier>,
}

/// A quick fingerprint of a motion's keys and modifiers (to notice any change).
pub fn fingerprint(m: &Motion) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut add = |v: u64| h = (h.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95);
    for (n, keys) in &m.bones {
        add(n.len() as u64);
        for b in n.bytes() {
            add(b as u64);
        }
        for k in keys {
            add(k.frame as u64);
            for v in [k.pos.x, k.pos.y, k.pos.z, k.rot.x, k.rot.y, k.rot.z, k.rot.w] {
                add(v.to_bits() as u64);
            }
            for c in &k.curves {
                add(u32::from_le_bytes([c.x1, c.y1, c.x2, c.y2]) as u64);
            }
        }
    }
    for (n, keys) in &m.morphs {
        add(n.len() as u64);
        for k in keys {
            add(k.frame as u64);
            add(k.weight.to_bits() as u64);
        }
    }
    add(m.modifiers.len() as u64);
    for md in &m.modifiers {
        for b in serde_json::to_string(md).unwrap_or_default().bytes() {
            add(b as u64);
        }
    }
    h
}

/// The last frame a key or the playhead can be on (the number boxes' limit).
pub const MAX_FRAME: u32 = 1_000_000;

fn find_span<T>(keys: &[T], frame: f32, f: impl Fn(&T) -> u32) -> (usize, usize, f32) {
    // a frame that isn't a number gives the first key (i - 1 below would run under 0)
    if keys.len() == 1 || frame.is_nan() || frame <= f(&keys[0]) as f32 {
        return (0, 0, 0.0);
    }
    let last = keys.len() - 1;
    if frame >= f(&keys[last]) as f32 {
        return (last, last, 0.0);
    }
    let i = keys.partition_point(|k| (f(k) as f32) <= frame);
    let a = i - 1;
    let fa = f(&keys[a]) as f32;
    let fb = f(&keys[i]) as f32;
    (a, i, ((frame - fa) / (fb - fa).max(1e-6)).clamp(0.0, 1.0))
}

pub fn sort_keys<T>(v: &mut Vec<T>, f: impl Fn(&T) -> u32) {
    v.sort_by_key(|k| f(k));
    v.dedup_by_key(|k| f(k));
}

impl Motion {
    /// Last keyed frame. Tracks are kept sorted, so only each track's last key is looked at
    /// (dense captured motions have thousands of keys per bone).
    pub fn max_frame(&self) -> u32 {
        let mut m = 0;
        for v in self.bones.values() {
            if let Some(k) = v.last() {
                m = m.max(k.frame);
            }
        }
        for v in self.morphs.values() {
            if let Some(k) = v.last() {
                m = m.max(k.frame);
            }
        }
        if let Some(k) = self.camera.last() {
            m = m.max(k.frame);
        }
        if let Some(k) = self.light.last() {
            m = m.max(k.frame);
        }
        if let Some(k) = self.shadow.last() {
            m = m.max(k.frame);
        }
        m
    }

    /// Is there a bone key exactly at `frame`? (binary search)
    pub fn bone_key_at(&self, name: &str, frame: u32) -> bool {
        self.bones.get(name).map(|v| v.binary_search_by_key(&frame, |k| k.frame).is_ok()).unwrap_or(false)
    }

    pub fn morph_key_at(&self, name: &str, frame: u32) -> bool {
        self.morphs.get(name).map(|v| v.binary_search_by_key(&frame, |k| k.frame).is_ok()).unwrap_or(false)
    }

    /// Key frames of one track inside [from, to] (binary search, no full scan).
    pub fn track_frames_in(&self, track: &TrackId, from: u32, to: u32) -> Vec<u32> {
        self.key_frames(track).within(from, to).iter().collect()
    }

    /// The key frames of one track, read from the keys themselves (nothing copied).
    pub fn key_frames(&self, track: &TrackId) -> KeyFrames<'_> {
        match track {
            TrackId::Bone(n) => self.bones.get(n).map(|v| KeyFrames::Bone(v)).unwrap_or(KeyFrames::Bone(&[])),
            TrackId::Morph(n) => self.morphs.get(n).map(|v| KeyFrames::Morph(v)).unwrap_or(KeyFrames::Morph(&[])),
            TrackId::Camera => KeyFrames::Camera(&self.camera),
            TrackId::Light => KeyFrames::Light(&self.light),
            TrackId::Shadow => KeyFrames::Shadow(&self.shadow),
            // object keys live on the object (see Scene::obj_track_frames)
            TrackId::Attach(..) | TrackId::Prop(_) | TrackId::FxParam(..) | TrackId::LightParam(..) => KeyFrames::Bone(&[]),
        }
    }

    pub fn key_count(&self) -> usize {
        self.bones.values().map(|v| v.len()).sum::<usize>()
            + self.morphs.values().map(|v| v.len()).sum::<usize>()
            + self.camera.len()
            + self.light.len()
            + self.shadow.len()
    }

    pub fn eval_bone(&self, name: &str, frame: f32) -> Option<(Vec3, Quat)> {
        let keys = self.bones.get(name)?;
        if keys.is_empty() {
            return None;
        }
        let (a, b, t) = find_span(keys, frame, |k| k.frame);
        let ka = &keys[a];
        if a == b {
            return Some((ka.pos, ka.rot));
        }
        let kb = &keys[b];
        let c = &kb.curves;
        let pos = Vec3::new(
            ka.pos.x + (kb.pos.x - ka.pos.x) * c[0].eval(t),
            ka.pos.y + (kb.pos.y - ka.pos.y) * c[1].eval(t),
            ka.pos.z + (kb.pos.z - ka.pos.z) * c[2].eval(t),
        );
        let rot = ka.rot.slerp(kb.rot, c[3].eval(t));
        Some((pos, rot))
    }

    /// An in-between of a bone at `frame`: `t` = 0 is the previous key's pose, 1 the next key's,
    /// and values outside overshoot or anticipate. None without a key on each side.
    pub fn tween_bone(&self, name: &str, frame: u32, t: f32) -> Option<(Vec3, Quat)> {
        let keys = self.bones.get(name)?;
        let prev = keys.iter().rev().find(|k| k.frame < frame)?;
        let next = keys.iter().find(|k| k.frame > frame)?;
        let pos = prev.pos + (next.pos - prev.pos) * t;
        let mut d = prev.rot.inverse() * next.rot;
        if d.w < 0.0 {
            d = -d;
        }
        let rot = (prev.rot * Quat::from_scaled_axis(d.to_scaled_axis() * t)).normalize();
        Some((pos, rot))
    }

    pub fn eval_morph(&self, name: &str, frame: f32) -> Option<f32> {
        let keys = self.morphs.get(name)?;
        if keys.is_empty() {
            return None;
        }
        let (a, b, t) = find_span(keys, frame, |k| k.frame);
        Some(keys[a].weight + (keys[b].weight - keys[a].weight) * t)
    }

    pub fn eval_camera(&self, frame: f32) -> Option<CameraKey> {
        if self.camera.is_empty() {
            return None;
        }
        let (a, b, t) = find_span(&self.camera, frame, |k| k.frame);
        let ka = &self.camera[a];
        if a == b {
            return Some(ka.clone());
        }
        let kb = &self.camera[b];
        // MMD treats consecutive camera keys as a cut: no blending.
        if kb.frame == ka.frame + 1 {
            return Some(ka.clone());
        }
        let c = &kb.curves;
        let l = |x: f32, y: f32, cv: &Curve| x + (y - x) * cv.eval(t);
        Some(CameraKey {
            frame: frame as u32,
            target: Vec3::new(
                l(ka.target.x, kb.target.x, &c[0]),
                l(ka.target.y, kb.target.y, &c[1]),
                l(ka.target.z, kb.target.z, &c[2]),
            ),
            rot: ka.rot + (kb.rot - ka.rot) * c[3].eval(t),
            distance: l(ka.distance, kb.distance, &c[4]),
            fov: l(ka.fov, kb.fov, &c[5]),
            ortho: ka.ortho,
            curves: kb.curves,
        })
    }

    pub fn eval_light(&self, frame: f32) -> Option<(Vec3, Vec3)> {
        if self.light.is_empty() {
            return None;
        }
        let (a, b, t) = find_span(&self.light, frame, |k| k.frame);
        let ka = &self.light[a];
        let kb = &self.light[b];
        Some((ka.color.lerp(kb.color, t), ka.direction.lerp(kb.direction, t)))
    }

    /// The self-shadow key in force at `frame` (they hold until the next one).
    pub fn eval_shadow(&self, frame: f32) -> Option<&ShadowKey> {
        let i = self.shadow.partition_point(|k| k.frame as f32 <= frame + 1e-4);
        self.shadow.get(i.checked_sub(1)?)
    }

    pub fn set_shadow_key(&mut self, key: ShadowKey) {
        match self.shadow.binary_search_by_key(&key.frame, |k| k.frame) {
            Ok(i) => self.shadow[i] = key,
            Err(i) => self.shadow.insert(i, key),
        }
    }

    pub fn eval_visible(&self, frame: f32) -> (bool, Vec<(String, bool)>) {
        if self.show_ik.is_empty() {
            return (true, vec![]);
        }
        let i = self.show_ik.partition_point(|k| k.frame as f32 <= frame);
        let k = &self.show_ik[i.saturating_sub(1)];
        (k.visible, k.ik.clone())
    }

    pub fn set_bone_key(&mut self, name: &str, key: BoneKey) {
        if !(key.pos.is_finite() && key.rot.is_finite()) {
            return;
        }
        let v = self.bones.entry(name.to_string()).or_default();
        match v.binary_search_by_key(&key.frame, |k| k.frame) {
            Ok(i) => v[i] = key,
            Err(i) => v.insert(i, key),
        }
    }

    pub fn set_morph_key(&mut self, name: &str, key: MorphKey) {
        let v = self.morphs.entry(name.to_string()).or_default();
        match v.binary_search_by_key(&key.frame, |k| k.frame) {
            Ok(i) => v[i] = key,
            Err(i) => v.insert(i, key),
        }
    }

    pub fn set_camera_key(&mut self, key: CameraKey) {
        match self.camera.binary_search_by_key(&key.frame, |k| k.frame) {
            Ok(i) => self.camera[i] = key,
            Err(i) => self.camera.insert(i, key),
        }
    }

    pub fn set_light_key(&mut self, key: LightKey) {
        match self.light.binary_search_by_key(&key.frame, |k| k.frame) {
            Ok(i) => self.light[i] = key,
            Err(i) => self.light.insert(i, key),
        }
    }

    /// Remove keys on one track at a frame. Returns true when something was removed.
    pub fn delete_key(&mut self, track: &TrackId, frame: u32) -> bool {
        match track {
            TrackId::Bone(n) => {
                if let Some(v) = self.bones.get_mut(n) {
                    let l = v.len();
                    v.retain(|k| k.frame != frame);
                    return v.len() != l;
                }
            }
            TrackId::Morph(n) => {
                if let Some(v) = self.morphs.get_mut(n) {
                    let l = v.len();
                    v.retain(|k| k.frame != frame);
                    return v.len() != l;
                }
            }
            TrackId::Camera => {
                let l = self.camera.len();
                self.camera.retain(|k| k.frame != frame);
                return l != self.camera.len();
            }
            TrackId::Light => {
                let l = self.light.len();
                self.light.retain(|k| k.frame != frame);
                return l != self.light.len();
            }
            TrackId::Shadow => {
                let l = self.shadow.len();
                self.shadow.retain(|k| k.frame != frame);
                return l != self.shadow.len();
            }
            TrackId::Attach(..) | TrackId::Prop(_) | TrackId::FxParam(..) | TrackId::LightParam(..) => {}
        }
        false
    }

    /// Copy a key to another frame on the same track (overwrites what is there). Returns true
    /// when there was a key to copy.
    pub fn copy_key(&mut self, track: &TrackId, from: u32, to: u32) -> bool {
        if from == to {
            return false;
        }
        match track {
            TrackId::Bone(n) => {
                let Some(mut k) = self.bones.get(n).and_then(|v| v.iter().find(|k| k.frame == from)).cloned() else { return false };
                k.frame = to;
                self.set_bone_key(n, k);
            }
            TrackId::Morph(n) => {
                let Some(mut k) = self.morphs.get(n).and_then(|v| v.iter().find(|k| k.frame == from)).cloned() else { return false };
                k.frame = to;
                self.set_morph_key(n, k);
            }
            TrackId::Camera => {
                let Some(mut k) = self.camera.iter().find(|k| k.frame == from).cloned() else { return false };
                k.frame = to;
                self.set_camera_key(k);
            }
            TrackId::Light => {
                let Some(mut k) = self.light.iter().find(|k| k.frame == from).cloned() else { return false };
                k.frame = to;
                self.set_light_key(k);
            }
            TrackId::Shadow => {
                let Some(mut k) = self.shadow.iter().find(|k| k.frame == from).cloned() else { return false };
                k.frame = to;
                self.set_shadow_key(k);
            }
            TrackId::Attach(..) | TrackId::Prop(_) | TrackId::FxParam(..) | TrackId::LightParam(..) => return false,
        }
        true
    }

    /// Move a key from one frame to another (overwrites what is there).
    pub fn move_key(&mut self, track: &TrackId, from: u32, to: u32) {
        if from == to {
            return;
        }
        match track {
            TrackId::Bone(n) => {
                if let Some(v) = self.bones.get_mut(n) {
                    if let Some(i) = v.iter().position(|k| k.frame == from) {
                        let mut k = v.remove(i);
                        k.frame = to;
                        v.retain(|k| k.frame != to);
                        let p = v.partition_point(|x| x.frame < to);
                        v.insert(p, k);
                    }
                }
            }
            TrackId::Morph(n) => {
                if let Some(v) = self.morphs.get_mut(n) {
                    if let Some(i) = v.iter().position(|k| k.frame == from) {
                        let mut k = v.remove(i);
                        k.frame = to;
                        v.retain(|k| k.frame != to);
                        let p = v.partition_point(|x| x.frame < to);
                        v.insert(p, k);
                    }
                }
            }
            TrackId::Camera => {
                if let Some(i) = self.camera.iter().position(|k| k.frame == from) {
                    let mut k = self.camera.remove(i);
                    k.frame = to;
                    self.camera.retain(|k| k.frame != to);
                    let p = self.camera.partition_point(|x| x.frame < to);
                    self.camera.insert(p, k);
                }
            }
            TrackId::Light => {
                if let Some(i) = self.light.iter().position(|k| k.frame == from) {
                    let mut k = self.light.remove(i);
                    k.frame = to;
                    self.light.retain(|k| k.frame != to);
                    let p = self.light.partition_point(|x| x.frame < to);
                    self.light.insert(p, k);
                }
            }
            TrackId::Shadow => {
                if let Some(i) = self.shadow.iter().position(|k| k.frame == from) {
                    let mut k = self.shadow.remove(i);
                    k.frame = to;
                    self.shadow.retain(|k| k.frame != to);
                    let p = self.shadow.partition_point(|x| x.frame < to);
                    self.shadow.insert(p, k);
                }
            }
            TrackId::Attach(..) | TrackId::Prop(_) | TrackId::FxParam(..) | TrackId::LightParam(..) => {}
        }
    }

    pub fn track_frames(&self, track: &TrackId) -> Vec<u32> {
        match track {
            TrackId::Bone(n) => self.bones.get(n).map(|v| v.iter().map(|k| k.frame).collect()).unwrap_or_default(),
            TrackId::Morph(n) => self.morphs.get(n).map(|v| v.iter().map(|k| k.frame).collect()).unwrap_or_default(),
            TrackId::Camera => self.camera.iter().map(|k| k.frame).collect(),
            TrackId::Light => self.light.iter().map(|k| k.frame).collect(),
            TrackId::Shadow => self.shadow.iter().map(|k| k.frame).collect(),
            TrackId::Attach(..) | TrackId::Prop(_) | TrackId::FxParam(..) | TrackId::LightParam(..) => Vec::new(),
        }
    }

    /// Merge another motion in, offset by `at` frames.
    pub fn merge(&mut self, other: &Motion, at: u32) {
        for (n, keys) in &other.bones {
            for k in keys {
                let mut k = k.clone();
                k.frame += at;
                self.set_bone_key(n, k);
            }
        }
        for (n, keys) in &other.morphs {
            for k in keys {
                let mut k = k.clone();
                k.frame += at;
                self.set_morph_key(n, k);
            }
        }
        for k in &other.camera {
            let mut k = k.clone();
            k.frame += at;
            self.set_camera_key(k);
        }
        for k in &other.light {
            let mut k = k.clone();
            k.frame += at;
            self.set_light_key(k);
        }
        for k in &other.shadow {
            let mut k = k.clone();
            k.frame += at;
            self.set_shadow_key(k);
        }
        self.show_ik.extend(other.show_ik.iter().cloned());
        sort_keys(&mut self.show_ik, |k| k.frame);
    }

    /// VMD files keep only the first 15 bytes of each bone and morph name, so long names arrive
    /// cut short. Give such tracks the model's full names. Returns how many were renamed.
    pub fn fit_to_model(&mut self, data: &crate::model::ModelData) -> usize {
        use crate::formats::reader::fit_name;
        let mut renamed = 0;
        let bone_map: std::collections::HashMap<String, String> = data
            .bones
            .iter()
            .filter_map(|b| {
                let f = fit_name(&b.name, 15);
                (f != b.name).then(|| (f, b.name.clone()))
            })
            .collect();
        let names: Vec<String> = self.bones.keys().filter(|n| data.bone_index(n).is_none() && bone_map.contains_key(*n)).cloned().collect();
        for n in names {
            if let Some(keys) = self.bones.remove(&n) {
                self.bones.entry(bone_map[&n].clone()).or_default().extend(keys);
                renamed += 1;
            }
        }
        let morph_map: std::collections::HashMap<String, String> = data
            .morphs
            .iter()
            .filter_map(|m| {
                let f = fit_name(&m.name, 15);
                (f != m.name).then(|| (f, m.name.clone()))
            })
            .collect();
        let names: Vec<String> = self.morphs.keys().filter(|n| data.morph_index(n).is_none() && morph_map.contains_key(*n)).cloned().collect();
        for n in names {
            if let Some(keys) = self.morphs.remove(&n) {
                self.morphs.entry(morph_map[&n].clone()).or_default().extend(keys);
                renamed += 1;
            }
        }
        if renamed > 0 {
            for v in self.bones.values_mut() {
                sort_keys(v, |k| k.frame);
            }
            for v in self.morphs.values_mut() {
                sort_keys(v, |k| k.frame);
            }
        }
        renamed
    }

    /// Merge into this motion. Tracks this motion doesn't have yet are moved in whole, which keeps
    /// loading big captured dances (hundreds of thousands of keys) fast.
    pub fn merge_owned(&mut self, mut other: Motion, at: u32) {
        let bones = std::mem::take(&mut other.bones);
        for (n, mut keys) in bones {
            if !self.bones.contains_key(&n) {
                for k in &mut keys {
                    k.frame += at;
                }
                self.bones.insert(n, keys);
            } else {
                for mut k in keys {
                    k.frame += at;
                    self.set_bone_key(&n, k);
                }
            }
        }
        let morphs = std::mem::take(&mut other.morphs);
        for (n, mut keys) in morphs {
            if !self.morphs.contains_key(&n) {
                for k in &mut keys {
                    k.frame += at;
                }
                self.morphs.insert(n, keys);
            } else {
                for mut k in keys {
                    k.frame += at;
                    self.set_morph_key(&n, k);
                }
            }
        }
        self.merge(&other, at);
    }

    pub fn is_camera_motion(&self) -> bool {
        self.bones.is_empty() && self.morphs.is_empty() && (!self.camera.is_empty() || !self.light.is_empty() || !self.shadow.is_empty())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TrackId {
    Bone(String),
    Morph(String),
    Camera,
    Light,
    /// An object's attach keys: (object id, its bone; None = the whole object).
    Attach(u64, Option<usize>),
    /// A prop's placement / opacity / visible keys (object id).
    Prop(u64),
    /// Self-shadow keys (on the camera motion): on/off and the shadow range.
    Shadow,
    /// Keys of an effect's setting: (effect node id, setting ID).
    FxParam(u32, String),
    /// Keys of an extra light's setting: (light id, setting ID).
    LightParam(u64, String),
}

/// One track's keys seen as their frames (sorted, as the keys are).
#[derive(Clone, Copy)]
pub enum KeyFrames<'a> {
    Bone(&'a [BoneKey]),
    Morph(&'a [MorphKey]),
    Camera(&'a [CameraKey]),
    Light(&'a [LightKey]),
    Shadow(&'a [ShadowKey]),
}

impl<'a> KeyFrames<'a> {
    pub fn len(&self) -> usize {
        match self {
            KeyFrames::Bone(v) => v.len(),
            KeyFrames::Morph(v) => v.len(),
            KeyFrames::Camera(v) => v.len(),
            KeyFrames::Light(v) => v.len(),
            KeyFrames::Shadow(v) => v.len(),
        }
    }

    pub fn get(&self, i: usize) -> u32 {
        match self {
            KeyFrames::Bone(v) => v[i].frame,
            KeyFrames::Morph(v) => v[i].frame,
            KeyFrames::Camera(v) => v[i].frame,
            KeyFrames::Light(v) => v[i].frame,
            KeyFrames::Shadow(v) => v[i].frame,
        }
    }

    /// Only the keys inside [from, to] (binary search).
    pub fn within(self, from: u32, to: u32) -> Self {
        fn cut<T>(v: &[T], f: impl Fn(&T) -> u32, a: u32, b: u32) -> &[T] {
            let s = v.partition_point(|k| f(k) < a);
            let e = v.partition_point(|k| f(k) <= b);
            &v[s..e.max(s)]
        }
        match self {
            KeyFrames::Bone(v) => KeyFrames::Bone(cut(v, |k| k.frame, from, to)),
            KeyFrames::Morph(v) => KeyFrames::Morph(cut(v, |k| k.frame, from, to)),
            KeyFrames::Camera(v) => KeyFrames::Camera(cut(v, |k| k.frame, from, to)),
            KeyFrames::Light(v) => KeyFrames::Light(cut(v, |k| k.frame, from, to)),
            KeyFrames::Shadow(v) => KeyFrames::Shadow(cut(v, |k| k.frame, from, to)),
        }
    }

    pub fn iter(self) -> impl Iterator<Item = u32> + Clone + 'a {
        (0..self.len()).map(move |i| self.get(i))
    }
}

/// VMD shadow keys store `distance`; MMD's own slider shows 10000 − distance × 100000 (so the
/// usual 0.0125 is 8750, and a bigger slider number means a shorter, sharper shadow). Our Stage
/// "Shadow range" is the size of the shadowed area in world units (10..300, 60 by default), so
/// the stored distance maps straight onto it: 0.0125 ↔ 60.
pub const SHADOW_RANGE_PER_DISTANCE: f32 = 4800.0;

/// Stage "Shadow range" for a VMD shadow distance.
pub fn shadow_range(distance: f32) -> f32 {
    if distance.is_finite() { (distance * SHADOW_RANGE_PER_DISTANCE).clamp(10.0, 300.0) } else { 60.0 }
}

/// VMD shadow distance for a Stage "Shadow range".
pub fn shadow_distance(range: f32) -> f32 {
    range / SHADOW_RANGE_PER_DISTANCE
}

pub fn euler_deg(q: Quat) -> Vec3 {
    let (y, x, z) = q.to_euler(EulerRot::YXZ);
    Vec3::new(x.to_degrees(), y.to_degrees(), z.to_degrees())
}

pub fn quat_from_euler_deg(e: Vec3) -> Quat {
    Quat::from_euler(EulerRot::YXZ, e.y.to_radians(), e.x.to_radians(), e.z.to_radians())
}

/// The newest .hmo version this app writes and reads.
pub const OWN_VERSION: u32 = 3;

/// The file format of this app's own motions (.hmo): readable JSON. Version 3 keeps every layer
/// and modifier, stored the way a project stores a model's (`ProjModel`); 1 and 2 hold one
/// motion's keys.
#[derive(Serialize, Deserialize)]
pub struct OwnMotionFile {
    pub format: String,
    pub version: u32,
    pub fps: f32,
    /// The Base layer's keys, stored compactly (binary in base64, 48 bytes a key); version 1
    /// files kept it as JSON and still open.
    #[serde(with = "crate::motionbin")]
    pub motion: Motion,
    /// The Base layer's modifiers (the field above holds keys only).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modifiers: Vec<crate::modifiers::Modifier>,
    /// Every layer (empty with only the Base), as in a project.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<crate::project::ProjLayer>,
    #[serde(default)]
    pub active_layer: usize,
}

/// A motion as .hmo: `base` (keys and modifiers) and the model's other layers (none for the
/// camera or a model with only the Base).
pub fn save_own_layers(base: &Motion, layers: Vec<crate::project::ProjLayer>, active_layer: usize, fps: f32) -> Result<String, String> {
    let motion = Motion { modifiers: Vec::new(), ..base.clone() };
    serde_json::to_string(&OwnMotionFile { format: "hanabi-motion".into(), version: OWN_VERSION, fps, motion, modifiers: base.modifiers.clone(), layers, active_layer })
        .map_err(|e| e.to_string())
}

pub fn save_own(m: &Motion, fps: f32) -> Result<String, String> {
    save_own_layers(m, Vec::new(), 0, fps)
}

/// Read a .hmo: the Base (keys and modifiers in `motion`) and its layers. A file from a newer
/// app says so instead of failing on some field.
pub fn load_own_file(s: &str) -> Result<OwnMotionFile, String> {
    #[derive(Deserialize)]
    struct Head {
        format: String,
        version: u32,
    }
    let h: Head = serde_json::from_str(s).map_err(|e| format!("not a Hanabi motion file ({e})"))?;
    if h.format != "hanabi-motion" {
        return Err("not a Hanabi motion file".into());
    }
    if h.version > OWN_VERSION {
        return Err(format!("This motion was saved by a newer Hanabi Studio (format {}); this version opens up to format {OWN_VERSION}. Update the app to open it.", h.version));
    }
    let mut f: OwnMotionFile = serde_json::from_str(s).map_err(|e| e.to_string())?;
    // version 1 kept modifiers inside the motion; 3 beside it
    if !f.modifiers.is_empty() {
        f.motion.modifiers = std::mem::take(&mut f.modifiers);
    }
    Ok(f)
}


#[cfg(test)]
mod camera_curve_tests {
    use super::*;

    fn key(frame: u32, x: f32, fov: f32, curves: [Curve; 6]) -> CameraKey {
        CameraKey { frame, target: Vec3::new(x, 10.0, 0.0), rot: Vec3::ZERO, distance: -40.0, fov, ortho: false, curves }
    }

    /// FOV on Linear moves at a steady speed while the target (Smooth) eases.
    #[test]
    fn fov_linear_target_smooth() {
        let mut m = Motion::default();
        let mut c = [Curve::EASE_IN_OUT; 6];
        c[5] = Curve::LINEAR;
        m.set_camera_key(key(0, 0.0, 30.0, [Curve::EASE_IN_OUT; 6]));
        m.set_camera_key(key(60, 20.0, 60.0, c));
        let at = |f: f32| m.eval_camera(f).unwrap();
        for (f, t) in [(15.0, 0.25), (30.0, 0.5), (45.0, 0.75)] {
            let k = at(f);
            assert!((k.fov - (30.0 + 30.0 * t)).abs() < 0.5, "FOV at {f} should be linear, got {}", k.fov);
        }
        // eased: slow at the start, fast in the middle
        assert!(at(15.0).target.x < 20.0 * 0.25 - 1.0, "target at 15 should lag: {}", at(15.0).target.x);
        assert!(at(45.0).target.x > 20.0 * 0.75 + 1.0, "target at 45 should lead: {}", at(45.0).target.x);
    }

    /// Two camera keys one frame apart are a hard cut: no blending in between.
    #[test]
    fn one_frame_gap_is_a_cut() {
        let mut m = Motion::default();
        m.set_camera_key(key(90, 0.0, 30.0, [Curve::EASE_IN_OUT; 6]));
        m.set_camera_key(key(91, 50.0, 60.0, [Curve::EASE_IN_OUT; 6]));
        let mid = m.eval_camera(90.5).unwrap();
        assert_eq!(mid.target.x, 0.0);
        assert_eq!(mid.fov, 30.0);
        assert_eq!(m.eval_camera(91.0).unwrap().target.x, 50.0);
    }
}

#[cfg(test)]
mod tween_tests {
    use super::*;

    #[test]
    fn tween_halfway_and_overshoot() {
        let mut m = Motion::default();
        let key = |frame: u32, x: f32, deg: f32| BoneKey { frame, pos: Vec3::new(x, 0.0, 0.0), rot: Quat::from_rotation_z(deg.to_radians()), curves: [Curve::EASE_IN_OUT; 4] };
        m.set_bone_key("右腕", key(0, 0.0, 0.0));
        m.set_bone_key("右腕", key(20, 2.0, 40.0));
        let (p, r) = m.tween_bone("右腕", 10, 0.5).unwrap();
        assert!((p.x - 1.0).abs() < 1e-5);
        assert!((r.angle_between(Quat::IDENTITY).to_degrees() - 20.0).abs() < 1e-3);
        let (p, r) = m.tween_bone("右腕", 10, 1.2).unwrap();
        assert!((p.x - 2.4).abs() < 1e-5);
        assert!((r.angle_between(Quat::IDENTITY).to_degrees() - 48.0).abs() < 1e-3, "past the next key");
        let (_, r) = m.tween_bone("右腕", 10, -0.25).unwrap();
        assert!((r.to_axis_angle().1.to_degrees() - 10.0).abs() < 1e-3 && r.z < 0.0, "anticipates the other way");
        assert!(m.tween_bone("右腕", 25, 0.5).is_none(), "no key after");
    }
}
