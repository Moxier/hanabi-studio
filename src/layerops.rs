//! Moving work between motion layers: merge a layer into the one below, flatten every layer
//! into the Base, split bones out into a new layer, and move or copy keys to another layer.
//! The merged keys are fitted with the key-reduction fitter (keyfit.rs), so they stay a few
//! editable keys, not one per frame.

use crate::keyfit::Tolerance;
use crate::layers::{blend_bone, blend_morph, invert_blend, Blend, MotionLayer};
use crate::motion::{MorphKey, Motion, TrackId};
use crate::scene::ModelInstance;
use glam::{Quat, Vec3};

/// Merged keys stay this close to the layers they came from.
pub const MERGE_TOL: Tolerance = Tolerance { pos: 0.005, rot_deg: 0.05 };

/// What a merge did.
#[derive(Default, Debug)]
pub struct MergeStats {
    pub bones: usize,
    pub keys: usize,
    pub frames: usize,
}

impl ModelInstance {
    fn blend_of(&self, li: usize) -> (Blend, f32) {
        let l = &self.layers[li];
        (if li == 0 { Blend::Override } else { l.blend }, l.weight)
    }

    /// A layer's own pose for a bone (keys and modifiers; mute and solo don't matter here).
    fn layer_value(&self, li: usize, bi: usize, name: &str, frame: f32) -> Option<(Vec3, Quat)> {
        if self.layers[li].masks(name) {
            return None;
        }
        let (mut p, mut r) = self.layer_motion(li).eval_bone(name, frame)?;
        if let Some((dp, dq)) = self.layer_cache_any(li).and_then(|c| c.bone_delta(bi, frame)) {
            p += dp;
            r = (dq * r).normalize();
        }
        Some((p, r))
    }

    fn layer_cache_any(&self, li: usize) -> Option<&crate::modifiers::ModCache> {
        if li == self.active_layer { Some(&self.mod_cache) } else { self.layer_caches.get(li) }
    }

    /// Bake layer `li` into the layer below it, for every frame or a range. Without a range the
    /// layer is removed afterwards; with one, its keys in the range are.
    pub fn merge_down(&mut self, li: usize, range: Option<(u32, u32)>) -> MergeStats {
        let mut st = MergeStats::default();
        if li == 0 || li >= self.layers.len() {
            return st;
        }
        let lo = li - 1;
        let (lb, lw) = self.blend_of(lo);
        let (tb, tw) = self.blend_of(li);
        let top = self.layer_motion(li).clone();
        let low = self.layer_motion(lo).clone();
        let in_range = |f: u32| range.map(|(a, b)| f >= a && f <= b).unwrap_or(true);
        let mut new_low = low.clone();
        // bones: sample the span both layers key, fit a few keys
        for name in top.bones.keys().filter(|n| !self.layers[li].masks(n)) {
            let Some(bi) = self.data.bone_index(name) else { continue };
            if top.bones[name].is_empty() {
                continue;
            }
            // the whole range (keys just outside it still shape the motion inside), or the span
            // either layer keys
            let (a, b) = match range {
                Some((ra, rb)) => (ra, rb.max(ra)),
                None => {
                    // an Override layer holds its value outside its keys, so it must cover every
                    // frame the layers below move this bone; an Additive one only its own span
                    let layers_in: Vec<usize> = if lb == Blend::Override { (0..=li).collect() } else { vec![lo, li] };
                    let frames: Vec<u32> = layers_in.iter().flat_map(|&k| self.layer_motion(k).bones.get(name).into_iter().flatten().map(|k| k.frame)).collect();
                    (frames.iter().copied().min().unwrap_or(0), frames.iter().copied().max().unwrap_or(0))
                }
            };
            let (mut pos, mut rot) = (Vec::new(), Vec::new());
            let mut prev = Quat::IDENTITY;
            for f in a..=b {
                let ff = f as f32;
                let before = self.eval_bone_below(bi, name, ff, lo);
                let after_low = match self.layer_value(lo, bi, name, ff) {
                    Some(v) => blend_bone(before, v, lb, lw),
                    None => before,
                };
                let after = match self.layer_value(li, bi, name, ff) {
                    Some(v) => blend_bone(after_low, v, tb, tw),
                    None => after_low,
                };
                let (mut p, mut r) = invert_blend(after, before, lb, lw);
                // the lower layer's own modifiers run on its keys again
                if let Some((dp, dq)) = self.layer_cache_any(lo).and_then(|c| c.bone_delta(bi, ff)) {
                    p -= dp;
                    r = (dq.inverse() * r).normalize();
                }
                if r.dot(prev) < 0.0 {
                    r = -r;
                }
                prev = r;
                pos.push(p);
                rot.push(r);
            }
            let fitted = crate::keyfit::fit_bone(a, &pos, &rot, MERGE_TOL);
            st.frames += (b - a + 1) as usize;
            st.keys += fitted.len();
            st.bones += 1;
            let track = new_low.bones.entry(name.clone()).or_default();
            track.retain(|k| k.frame < a || k.frame > b);
            track.extend(fitted);
            track.sort_by_key(|k| k.frame);
        }
        // expressions are straight lines between keys: the frames either layer keys are enough
        for (name, keys) in &top.morphs {
            let mut frames: Vec<u32> = keys.iter().map(|k| k.frame).chain(low.morphs.get(name).into_iter().flatten().map(|k| k.frame)).filter(|&f| in_range(f)).collect();
            frames.sort_unstable();
            frames.dedup();
            let mut out = Vec::new();
            for &f in &frames {
                let ff = f as f32;
                let mut before = 0.0;
                for k in 0..lo {
                    if let Some(v) = self.layer_motion(k).eval_morph(name, ff) {
                        let (b, w) = self.blend_of(k);
                        before = blend_morph(before, v, b, w);
                    }
                }
                let after_low = low.eval_morph(name, ff).map(|v| blend_morph(before, v, lb, lw)).unwrap_or(before);
                let after = top.eval_morph(name, ff).map(|v| blend_morph(after_low, v, tb, tw)).unwrap_or(after_low);
                let w = lw.max(0.01);
                let v = match lb {
                    Blend::Override => before + (after - before) / w,
                    Blend::Additive => (after - before) / w,
                };
                out.push(MorphKey { frame: f, weight: v.clamp(-1.0, 1.0) });
            }
            if let (Some(a), Some(b)) = (frames.first().copied(), frames.last().copied()) {
                let track = new_low.morphs.entry(name.clone()).or_default();
                track.retain(|k| k.frame < a || k.frame > b);
                track.extend(out);
                track.sort_by_key(|k| k.frame);
            }
        }
        // apply: the lower layer gets the merged keys; the top layer goes (or loses the range)
        let mut new_top = top;
        if let Some((a, b)) = range {
            for v in new_top.bones.values_mut() {
                v.retain(|k| k.frame < a || k.frame > b);
            }
            for v in new_top.morphs.values_mut() {
                v.retain(|k| k.frame < a || k.frame > b);
            }
            new_top.bones.retain(|_, v| !v.is_empty());
            new_top.morphs.retain(|_, v| !v.is_empty());
        }
        self.with_layers(|layers, active| {
            layers[lo].motion = new_low;
            if range.is_some() {
                layers[li].motion = new_top;
            } else {
                layers.remove(li);
                if *active >= li {
                    *active -= 1;
                }
            }
        });
        st
    }

    /// Merge every layer that isn't muted into the Base (muted layers stay as they are).
    pub fn flatten(&mut self) -> MergeStats {
        let mut st = MergeStats::default();
        // playing layers first (muted ones don't change the result, wherever they sit)
        self.with_layers(|layers, active| {
            let act_id = layers[*active].id;
            let base = layers.remove(0);
            let (mut on, off): (Vec<MotionLayer>, Vec<MotionLayer>) = layers.drain(..).partition(|l| !l.mute);
            for l in on.iter_mut() {
                l.solo = false;
            }
            layers.push(base);
            layers.extend(on);
            layers.extend(off);
            *active = layers.iter().position(|l| l.id == act_id).unwrap_or(0);
        });
        self.layers[0].solo = false;
        while self.layers.len() > 1 && !self.layers[1].mute {
            let s = self.merge_down(1, None);
            st.bones += s.bones;
            st.keys += s.keys;
            st.frames += s.frames;
        }
        st
    }

    /// Move the keys of these bones out of the active layer into a new layer just above it
    /// (same blend and weight), which becomes the active one. Playback stays the same.
    pub fn split_bones(&mut self, bones: &[String], name: &str) -> usize {
        let moved: Vec<(String, Vec<crate::motion::BoneKey>)> = bones.iter().filter_map(|b| self.motion.bones.get(b).map(|v| (b.clone(), v.clone()))).filter(|(_, v)| !v.is_empty()).collect();
        if moved.is_empty() {
            return 0;
        }
        let n = moved.len();
        let src = self.active_layer;
        let (blend, weight, mask) = {
            let l = &self.layers[src];
            (if src == 0 { Blend::Override } else { l.blend }, l.weight, l.mask.clone())
        };
        self.with_layers(|layers, active| {
            for (b, _) in &moved {
                layers[src].motion.bones.remove(b);
            }
            let mut l = MotionLayer::new(name, blend);
            l.weight = weight;
            l.mask = mask;
            l.motion = Motion { bones: moved.into_iter().collect(), ..Default::default() };
            layers.insert(src + 1, l);
            *active = src + 1;
        });
        n
    }

    /// Copy (or move) keys of the active layer to another layer, as they are.
    pub fn keys_to_layer(&mut self, keys: &[(TrackId, u32)], target: usize, keep: bool) -> usize {
        if target >= self.layers.len() || target == self.active_layer {
            return 0;
        }
        let src = self.active_layer;
        let mut n = 0;
        self.with_layers(|layers, _| {
            for (t, f) in keys {
                match t {
                    TrackId::Bone(name) => {
                        let k = layers[src].motion.bones.get(name).and_then(|v| v.iter().find(|k| k.frame == *f)).cloned();
                        if let Some(k) = k {
                            layers[target].motion.set_bone_key(name, k);
                            if !keep {
                                layers[src].motion.delete_key(t, *f);
                            }
                            n += 1;
                        }
                    }
                    TrackId::Morph(name) => {
                        let k = layers[src].motion.morphs.get(name).and_then(|v| v.iter().find(|k| k.frame == *f)).cloned();
                        if let Some(k) = k {
                            layers[target].motion.set_morph_key(name, k);
                            if !keep {
                                layers[src].motion.delete_key(t, *f);
                            }
                            n += 1;
                        }
                    }
                    _ => {}
                }
            }
        });
        n
    }
}

/// A motion file read whole: the Base (keys and modifiers) and, from a version 3 .hmo, the
/// other layers and which one was active.
pub struct MotionFile {
    pub base: Motion,
    pub layers: Vec<crate::project::ProjLayer>,
    pub active: usize,
    /// A .hmo of version 3 or later: its layers and modifiers are the whole motion.
    pub v3: bool,
}

impl MotionFile {
    /// Fit every layer's keys to a model's bone names (see Motion::fit_to_model).
    pub fn fit_to_model(&mut self, data: &crate::model::ModelData) {
        self.base.fit_to_model(data);
        for l in &mut self.layers {
            l.motion.fit_to_model(data);
        }
    }

    /// Camera, light and self-shadow keys (they belong to the camera), taken out of the Base.
    pub fn take_camera_keys(&mut self) -> Option<Motion> {
        let m = &mut self.base;
        (!m.camera.is_empty() || !m.light.is_empty() || !m.shadow.is_empty()).then(|| Motion { camera: std::mem::take(&mut m.camera), light: std::mem::take(&mut m.light), shadow: std::mem::take(&mut m.shadow), ..Default::default() })
    }

    pub fn key_count(&self) -> usize {
        self.base.key_count() + self.layers.iter().map(|l| l.motion.key_count()).sum::<usize>()
    }
}

/// Read a motion file's bytes (.vmd, or Hanabi's own .hmo of any version this app knows).
pub fn parse_motion_file(path: &std::path::Path, data: &[u8]) -> Result<MotionFile, String> {
    if crate::formats::kind_of(path) == crate::formats::FileKind::Motion {
        return Ok(MotionFile { base: crate::formats::vmd::read(data)?, layers: Vec::new(), active: 0, v3: false });
    }
    let f = crate::motion::load_own_file(&String::from_utf8_lossy(data))?;
    Ok(MotionFile { base: f.motion, layers: f.layers, active: f.active_layer, v3: f.version >= 3 })
}

pub fn read_motion_full(path: &std::path::Path) -> Result<MotionFile, String> {
    parse_motion_file(path, &std::fs::read(path).map_err(|e| e.to_string())?)
}

/// Read a motion file (.vmd, or Hanabi's own .hmo): the Base layer's keys and modifiers.
pub fn read_motion_file(path: &std::path::Path) -> Result<Motion, String> {
    read_motion_full(path).map(|f| f.base)
}

impl ModelInstance {
    /// Do the other layers (or modifiers) add anything beyond the Base's own keys?
    pub fn needs_layer_bake(&self) -> bool {
        (1..self.layers.len()).any(|i| self.layer_motion(i).key_count() > 0 || !crate::modifiers::active(&self.layer_motion(i).modifiers, false).is_empty())
    }

    /// Every layer (and their modifiers) as one motion, for a file other programs read: each
    /// bone any layer moves is sampled on every frame up to `to` and fitted to a few keys;
    /// expressions are exact at the frames any layer keys them. The Base's other tracks
    /// (visibility / IK switches) are kept.
    pub fn baked_layers(&self, to: u32, tol: Tolerance) -> Motion {
        use rayon::prelude::*;
        let base = self.layer_motion(0);
        let mut out = Motion { model_name: base.model_name.clone(), show_ik: base.show_ik.clone(), ..Default::default() };
        // bones: those any layer keys, or a modifier moves
        let mut names: Vec<(usize, String)> = Vec::new();
        for (bi, b) in self.data.bones.iter().enumerate() {
            let keyed = (0..self.layers.len()).any(|li| self.layer_motion(li).bones.get(&b.name).is_some_and(|v| !v.is_empty()));
            let moved = (0..self.layers.len()).any(|li| self.layer_cache_any(li).and_then(|c| c.bone_delta(bi, 0.0)).is_some());
            if keyed || moved {
                names.push((bi, b.name.clone()));
            }
        }
        let samples: Vec<(String, Vec<Vec3>, Vec<Quat>)> = names
            .iter()
            .map(|(bi, n)| {
                let (mut pos, mut rot) = (Vec::with_capacity(to as usize + 1), Vec::with_capacity(to as usize + 1));
                let mut prev = Quat::IDENTITY;
                for f in 0..=to {
                    let (p, mut r) = self.eval_bone_layers(*bi, n, f as f32, true).unwrap_or((Vec3::ZERO, Quat::IDENTITY));
                    if r.dot(prev) < 0.0 {
                        r = -r;
                    }
                    prev = r;
                    pos.push(p);
                    rot.push(r);
                }
                (n.clone(), pos, rot)
            })
            .collect();
        let fitted: Vec<(String, Vec<crate::motion::BoneKey>)> = samples.into_par_iter().map(|(n, pos, rot)| (n, crate::keyfit::fit_bone(0, &pos, &rot, tol))).collect();
        out.bones = fitted.into_iter().collect();
        let mut morphs: std::collections::BTreeMap<String, Vec<u32>> = Default::default();
        for li in 0..self.layers.len() {
            for (n, keys) in &self.layer_motion(li).morphs {
                morphs.entry(n.clone()).or_default().extend(keys.iter().map(|k| k.frame));
            }
        }
        for (n, mut frames) in morphs {
            frames.sort_unstable();
            frames.dedup();
            let keys = frames.into_iter().map(|f| MorphKey { frame: f, weight: self.eval_morph_layers(&n, f as f32).unwrap_or(0.0) }).collect();
            out.morphs.insert(n, keys);
        }
        out
    }
}
