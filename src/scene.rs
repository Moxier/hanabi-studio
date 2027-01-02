//! The stage: models, accessories, camera, light, audio and the current frame.

use crate::formats::{self, FileKind};
use crate::model::*;
use crate::motion::*;
use crate::physics::Physics;
use crate::skeleton::Skeleton;
use glam::{EulerRot, Mat4, Quat, Vec3, Vec4};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A model's pose, morphs and skin at one moment (see `ModelInstance::pose_snapshot`).
pub struct PoseSnapshot {
    skel: Skeleton,
    morph_weights: Vec<f32>,
    last_weights: Vec<f32>,
    morph_offsets: Vec<Vec3>,
    uv_offsets: Vec<glam::Vec2>,
    morph_dirty: bool,
    materials: Vec<MaterialState>,
    skin: Vec<Mat4>,
    visible: bool,
    mod_frame: f32,
}

#[derive(Clone, Debug)]
pub struct MaterialState {
    pub diffuse: Vec4,
    pub specular: Vec3,
    pub specular_power: f32,
    pub ambient: Vec3,
    pub edge_color: Vec4,
    pub edge_size: f32,
    pub texture_tint: Vec4,
}

#[derive(Clone, Debug)]
pub struct ObjGroup {
    pub id: u64,
    pub name: String,
    pub parent: Option<u64>,
    pub visible: bool,
    pub open: bool,
}

/// A part's (material's) own shadow setting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum PartShadow {
    /// As the model file says (its cast-shadow flag).
    #[default]
    File,
    On,
    Off,
}

/// What the scene changes about one part of a model, per model (not shared by name): hidden
/// everywhere (view and renders), and its shadow setting. The model file is never written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct PartFlags {
    pub hidden: bool,
    pub shadow: PartShadow,
}

pub struct ModelInstance {
    pub id: u64,
    pub data: Arc<ModelData>,
    pub skel: Skeleton,
    pub physics: Option<Physics>,
    pub motion: Motion,
    pub visible: bool,
    pub physics_enabled: bool,
    pub edge_width: f32,
    /// Throws shadows (sun, ground and extra lights). Off: still lit, shaded and shadowed, just
    /// casts none (a sky dome, a stage roof). On by default.
    pub casts_shadow: bool,
    /// Per part (material index): hidden everywhere (view and renders) and its own shadow
    /// setting. Shorter than the material list = the rest as the model file has them.
    pub parts: Vec<PartFlags>,
    /// Unregistered pose edits (discarded on frame change, like the classic workflow).
    pub pose_edit: HashMap<usize, (Vec3, Quat)>,
    pub morph_edit: HashMap<usize, f32>,
    pub morph_weights: Vec<f32>,
    pub morph_offsets: Vec<Vec3>,
    pub uv_offsets: Vec<glam::Vec2>,
    pub morph_dirty: bool,
    pub materials: Vec<MaterialState>,
    pub skin: Vec<Mat4>,
    /// What bounds the mesh in any pose (for fitting the camera's near and far planes).
    pub depth_bounds: Arc<crate::depthfit::DepthBounds>,
    /// What the whole object follows at the current frame: parent model id + bone (worked out
    /// from `attach_tracks` each frame; set it with `set_attach`).
    pub attach: Option<(u64, usize)>,
    /// Attach keys: the whole object and/or (models) single bones following other models' bones.
    pub attach_tracks: Vec<crate::attach::AttachTrack>,
    /// Prop keys (placement, opacity, visible), for .x props.
    pub prop_keys: Vec<crate::attach::PropKey>,
    /// The prop's placement was changed by hand and isn't keyed yet (kept until the playhead moves).
    pub prop_edited: bool,
    pub acc_pos: Vec3,
    pub acc_rot: Vec3,
    pub acc_scale: f32,
    pub acc_opacity: f32,
    pub world: Mat4,
    last_weights: Vec<f32>,
    /// Bones moved by physics (hidden from bone overlays unless asked for).
    pub physics_bones: Vec<bool>,
    /// How much of the mesh each bone moves (bone, share), for following "the model" in the
    /// view; physics bones and bones that move nothing are left out. See viewpreset::body_weights.
    pub body_weights: Vec<(usize, f32)>,
    /// Physics is paused while the model is hidden and settles again when it reappears.
    pub(crate) physics_paused: bool,
    /// The model's own rigid bodies and joints (from its file), before any tweaks.
    pub phys_base: Arc<(Vec<RigidBody>, Vec<Joint>)>,
    /// Tweaks made in the physics panel, kept in a preset file per model (see phystune.rs).
    pub phys_tweaks: crate::phystune::PhysicsTweaks,
    /// Fingerprint of the model file, used to name its preset file.
    pub file_key: Option<String>,
    /// Physics is held (bones at the animation pose) while a part value is being dragged.
    pub physics_frozen: bool,
    /// Physics "While playing", paused: hair and cloth keep their last simulated shape and
    /// follow their parents rigidly (set by `Scene::evaluate` for its next `evaluate` only).
    pub physics_hold: bool,
    /// That shape: each simulated bone with its transform relative to its parent, parents first.
    phys_held: Vec<(usize, Mat4)>,
    /// The last evaluation held the shape (the next real step starts from it).
    phys_holding: bool,
    /// The name in the model file (the scene name can be changed; credits use this one).
    pub orig_name: String,
    /// Motion and pose files loaded onto this model (shown on its card).
    pub motion_files: Vec<PathBuf>,
    /// Stability score of the model's own physics (see physics::stability_test), for comparison.
    pub phys_base_score: Option<f32>,
    /// Object group this model or prop belongs to (see `Scene::groups`).
    pub group: Option<u64>,
    /// Set when a group it is in is hidden.
    pub group_hidden: bool,
    /// Results of the motion's modifiers (see modifiers.rs).
    pub mod_cache: crate::modifiers::ModCache,
    /// The frame the modifiers were last applied at.
    pub mod_frame: f32,
    /// Motion layers, bottom (Base) to top. The active layer's keys are in `motion`; its slot
    /// here holds an empty placeholder (see layers.rs).
    pub layers: Vec<crate::layers::MotionLayer>,
    pub active_layer: usize,
    /// Why the last key wasn't written (shown once, by `lock_guard_tick`).
    pub key_refused: Option<String>,
    /// Modifier results of the layers that aren't active (the active one uses `mod_cache`).
    pub layer_caches: Vec<crate::modifiers::ModCache>,
}

impl ModelInstance {
    /// Goes into the shadow maps: shown, and its Casts shadows switch on (each material's own
    /// cast-shadow flag still applies inside).
    pub fn in_shadow_maps(&self) -> bool {
        self.shown() && self.casts_shadow
    }

    /// Part mi's own settings (the defaults if it has none).
    pub fn part(&self, mi: usize) -> PartFlags {
        self.parts.get(mi).copied().unwrap_or_default()
    }

    /// Set part mi's settings (the list grows as needed, and loses trailing defaults).
    pub fn set_part(&mut self, mi: usize, f: PartFlags) {
        if self.parts.len() <= mi {
            self.parts.resize(mi + 1, PartFlags::default());
        }
        self.parts[mi] = f;
        while self.parts.last().is_some_and(|p| *p == PartFlags::default()) {
            self.parts.pop();
        }
    }

    /// Part mi throws shadows: its object casts, and the part's setting (or, as the model file
    /// says, `file_casts`) lets it; a part hidden everywhere throws none.
    pub fn part_casts(&self, mi: usize, file_casts: bool) -> bool {
        let p = self.part(mi);
        self.casts_shadow
            && !p.hidden
            && match p.shadow {
                PartShadow::File => file_casts,
                PartShadow::On => true,
                PartShadow::Off => false,
            }
    }
}

impl ModelInstance {
    pub fn new(id: u64, data: ModelData) -> Self {
        let skel = Skeleton::new(&data);
        let nv = data.vertices.len();
        let nm = data.morphs.len();
        let materials = data
            .materials
            .iter()
            .map(|m| MaterialState {
                diffuse: m.diffuse,
                specular: m.specular,
                specular_power: m.specular_power,
                ambient: m.ambient,
                edge_color: m.edge_color,
                edge_size: m.edge_size,
                texture_tint: Vec4::ONE,
            })
            .collect();
        let physics = Physics::new(&data, &skel);
        let is_acc = data.is_accessory;
        Self {
            id,
            skel,
            physics,
            motion: Motion { model_name: data.name.clone(), ..Default::default() },
            visible: true,
            physics_enabled: true,
            edge_width: 1.0,
            casts_shadow: true,
            parts: Vec::new(),
            pose_edit: HashMap::new(),
            morph_edit: HashMap::new(),
            morph_weights: vec![0.0; nm],
            morph_offsets: vec![Vec3::ZERO; nv],
            uv_offsets: vec![glam::Vec2::ZERO; nv],
            morph_dirty: true,
            materials,
            skin: Vec::new(),
            depth_bounds: Arc::new(crate::depthfit::DepthBounds::build(&data)),
            attach: None,
            attach_tracks: Vec::new(),
            prop_keys: Vec::new(),
            prop_edited: false,
            acc_pos: Vec3::ZERO,
            acc_rot: Vec3::ZERO,
            acc_scale: if is_acc { 10.0 } else { 1.0 },
            acc_opacity: 1.0,
            world: Mat4::IDENTITY,
            last_weights: vec![-1.0; nm],
            physics_bones: physics_bone_flags(&data),
            body_weights: crate::viewpreset::body_weights(&data, &physics_bone_flags(&data)),
            phys_base: Arc::new((data.rigid_bodies.clone(), data.joints.clone())),
            phys_tweaks: Default::default(),
            file_key: None,
            physics_frozen: false,
            physics_hold: false,
            phys_held: Vec::new(),
            phys_holding: false,
            orig_name: data.name.clone(),
            motion_files: Vec::new(),
            phys_base_score: None,
            data: Arc::new(data),
            physics_paused: false,
            group: None,
            group_hidden: false,
            mod_cache: Default::default(),
            mod_frame: 0.0,
            layers: vec![crate::layers::MotionLayer::base()],
            active_layer: 0,
            key_refused: None,
            layer_caches: vec![Default::default()],
        }
    }

    pub fn name(&self) -> &str {
        &self.data.name
    }

    /// Put the model's own bodies and joints plus the current tweaks into the model and rebuild
    /// its simulation (needed after changing shapes, sizes, masses, modes or collisions).
    /// The pose is re-settled on the next evaluation.
    pub fn rebuild_physics(&mut self) {
        self.apply_tweaks_to_data();
        let substeps = self.physics.as_ref().map(|p| p.substeps).unwrap_or(2);
        self.physics = Physics::new(&self.data, &self.skel);
        if let Some(p) = self.physics.as_mut() {
            p.substeps = substeps;
            p.reset(&self.skel);
        }
        self.physics_bones = physics_bone_flags(&self.data);
        self.body_weights = crate::viewpreset::body_weights(&self.data, &self.physics_bones);
        self.physics_paused = true;
    }

    /// Put the tweaked values into the model data (cheap; the simulation isn't rebuilt).
    pub fn apply_tweaks_to_data(&mut self) {
        let (b, j) = self.phys_tweaks.apply(&self.phys_base.0, &self.phys_base.1);
        let data = Arc::make_mut(&mut self.data);
        data.rigid_bodies = b;
        data.joints = j;
    }

    /// Load this model's saved physics preset, if it has one.
    pub fn load_physics_preset(&mut self) -> bool {
        let Some(key) = &self.file_key else { return false };
        match crate::phystune::load(key) {
            Some(t) if !t.is_empty() => {
                self.phys_tweaks = t;
                self.rebuild_physics();
                true
            }
            _ => false,
        }
    }

    /// Drawn in the view: visible itself and not inside a hidden group.
    pub fn shown(&self) -> bool {
        self.visible && !self.group_hidden
    }

    pub fn is_accessory(&self) -> bool {
        self.data.is_accessory
    }

    fn apply_morphs(&mut self) {
        let d = self.data.clone();
        // Expand group/flip morphs into the flat weight list.
        let mut w = self.morph_weights.clone();
        for (i, m) in d.morphs.iter().enumerate() {
            let base = self.morph_weights[i];
            if base == 0.0 {
                continue;
            }
            match &m.kind {
                MorphKind::Group(list) => {
                    for &(mi, r) in list {
                        if mi >= 0 && (mi as usize) < w.len() && mi as usize != i {
                            w[mi as usize] += base * r;
                        }
                    }
                }
                MorphKind::Flip(list) => {
                    if let Some(&(mi, r)) = list.get(((base * list.len() as f32) as usize).min(list.len().saturating_sub(1))) {
                        if mi >= 0 && (mi as usize) < w.len() {
                            w[mi as usize] += r;
                        }
                    }
                }
                _ => {}
            }
        }
        // Bone morphs every frame
        for (i, m) in d.morphs.iter().enumerate() {
            if w[i] == 0.0 {
                continue;
            }
            if let MorphKind::Bone(list) = &m.kind {
                for &(bi, t, r) in list {
                    if bi >= 0 && (bi as usize) < self.skel.states.len() {
                        let s = &mut self.skel.states[bi as usize];
                        s.morph_pos += t * w[i];
                        s.morph_rot = Quat::IDENTITY.slerp(r, w[i]) * s.morph_rot;
                    }
                }
            }
        }
        // Vertex/uv/material morphs only when weights changed
        if w != self.last_weights || self.morph_dirty {
            for o in &mut self.morph_offsets {
                *o = Vec3::ZERO;
            }
            for o in &mut self.uv_offsets {
                *o = glam::Vec2::ZERO;
            }
            for (ms, m) in self.materials.iter_mut().zip(d.materials.iter()) {
                *ms = MaterialState {
                    diffuse: m.diffuse,
                    specular: m.specular,
                    specular_power: m.specular_power,
                    ambient: m.ambient,
                    edge_color: m.edge_color,
                    edge_size: m.edge_size,
                    texture_tint: Vec4::ONE,
                };
            }
            for (i, m) in d.morphs.iter().enumerate() {
                let wi = w[i];
                if wi == 0.0 {
                    continue;
                }
                match &m.kind {
                    MorphKind::Vertex(list) => {
                        for &(vi, off) in list {
                            if let Some(o) = self.morph_offsets.get_mut(vi as usize) {
                                *o += off * wi;
                            }
                        }
                    }
                    MorphKind::Uv(list) => {
                        for &(vi, off) in list {
                            if let Some(o) = self.uv_offsets.get_mut(vi as usize) {
                                *o += glam::Vec2::new(off.x, off.y) * wi;
                            }
                        }
                    }
                    MorphKind::Material(list) => {
                        for mo in list {
                            let targets: Vec<usize> = if mo.material < 0 {
                                (0..self.materials.len()).collect()
                            } else {
                                vec![mo.material as usize]
                            };
                            for t in targets {
                                let Some(ms) = self.materials.get_mut(t) else { continue };
                                if mo.additive {
                                    ms.diffuse += mo.diffuse * wi;
                                    ms.specular += mo.specular * wi;
                                    ms.specular_power += mo.specular_power * wi;
                                    ms.ambient += mo.ambient * wi;
                                    ms.edge_color += mo.edge_color * wi;
                                    ms.edge_size += mo.edge_size * wi;
                                    ms.texture_tint += mo.texture_tint * wi;
                                } else {
                                    let l4 = |a: Vec4, b: Vec4| a * (Vec4::ONE + (b - Vec4::ONE) * wi);
                                    let l3 = |a: Vec3, b: Vec3| a * (Vec3::ONE + (b - Vec3::ONE) * wi);
                                    ms.diffuse = l4(ms.diffuse, mo.diffuse);
                                    ms.specular = l3(ms.specular, mo.specular);
                                    ms.ambient = l3(ms.ambient, mo.ambient);
                                    ms.edge_color = l4(ms.edge_color, mo.edge_color);
                                    ms.edge_size *= 1.0 + (mo.edge_size - 1.0) * wi;
                                    ms.texture_tint = l4(ms.texture_tint, mo.texture_tint);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            self.last_weights = w;
            self.morph_dirty = true;
        }
    }

    /// Evaluate motion + edits at `frame`. `physics`: Some(dt) steps simulation, None resets it.
    pub fn evaluate(&mut self, frame: f32, physics_step: Option<f32>, physics_on: bool, cfg: &crate::physics::PhysicsCfg, time: f32) {
        let d = self.data.clone();
        self.skel.reset_anim();
        let mods = self.mod_cache.is_active();
        self.mod_frame = frame;
        let layered = self.layered();
        for (i, b) in d.bones.iter().enumerate() {
            if layered {
                if let Some((p, r)) = self.eval_bone_layers(i, &b.name, frame, true) {
                    self.skel.states[i].anim_pos = p;
                    self.skel.states[i].anim_rot = r;
                }
            } else if let Some((p, r)) = self.motion.eval_bone(&b.name, frame) {
                self.skel.states[i].anim_pos = p;
                self.skel.states[i].anim_rot = r;
            }
            // modifiers run on the keyed pose, before IK and physics
            if mods && !layered {
                if let Some((dp, dq)) = self.mod_cache.bone_delta(i, frame) {
                    let s = &mut self.skel.states[i];
                    s.anim_pos += dp;
                    s.anim_rot = (dq * s.anim_rot).normalize();
                }
            }
            if let Some(&(p, r)) = self.pose_edit.get(&i) {
                self.skel.states[i].anim_pos = p;
                self.skel.states[i].anim_rot = r;
            }
        }
        for (i, m) in d.morphs.iter().enumerate() {
            self.morph_weights[i] = if layered { self.eval_morph_layers(&m.name, frame).unwrap_or(0.0) } else { self.motion.eval_morph(&m.name, frame).unwrap_or(0.0) };
            if let Some(&w) = self.morph_edit.get(&i) {
                self.morph_weights[i] = w;
            }
        }
        let (vis, iks) = self.layer_motion(0).eval_visible(frame);
        if !self.layer_motion(0).show_ik.is_empty() {
            self.visible = vis;
        }
        for (n, on) in iks {
            if let Some(i) = d.bone_index(&n) {
                self.skel.ik_enabled[i] = on;
            }
        }
        self.apply_morphs();
        self.skel.update(&d, false);
        let use_phys = physics_on && self.physics_enabled && self.shown() && !self.physics_frozen;
        let mut physics_step = if self.physics_paused && use_phys { None } else { physics_step };
        self.physics_paused = !self.shown();
        // Which locked joints are welded shapes the simulation itself: a change rebuilds it
        // and starts it again from the pose.
        if let Some(ph) = self.physics.as_ref() {
            if ph.weld_mode() != cfg.engine.weld_locked_joints {
                let substeps = ph.substeps;
                self.physics = Physics::new_cfg(&self.data, &self.skel, &cfg.engine);
                if let Some(p) = self.physics.as_mut() {
                    p.substeps = substeps;
                }
                physics_step = None;
            }
        }
        // for this evaluation only: research runs and other callers always simulate
        let hold = std::mem::take(&mut self.physics_hold);
        if !use_phys {
            self.phys_held.clear();
            self.phys_holding = false;
        }
        if let Some(ph) = self.physics.as_mut() {
            if use_phys && hold && !self.phys_held.is_empty() {
                // paused in "While playing": no simulation, the last shape rides on the body
                self.skel.hold_bones(&d.bones, &self.phys_held);
                self.phys_holding = true;
                self.skel.refresh_after_physics(&d);
            } else if use_phys {
                if std::mem::take(&mut self.phys_holding) && physics_step.is_some() {
                    // playing again: the simulation goes on from the shape that was held
                    self.skel.hold_bones(&d.bones, &self.phys_held);
                    ph.reset(&self.skel);
                    for s in self.skel.states.iter_mut() {
                        s.physics_driven = false;
                    }
                }
                match physics_step {
                    Some(dt) => ph.step(&mut self.skel, dt, cfg, time),
                    None => {
                        ph.reset(&self.skel);
                        // settle for a few steps so hair hangs naturally
                        for k in 0..cfg.settle_steps {
                            ph.step(&mut self.skel, 1.0 / 60.0, cfg, time - (cfg.settle_steps - k) as f32 / 60.0);
                        }
                    }
                }
                let held = self.skel.driven_locals(&d.bones);
                if !held.is_empty() {
                    self.phys_held = held;
                }
                self.skel.refresh_after_physics(&d);
            }
        }
        self.skel.update(&d, true);
        self.skel.skin_matrices(&d, &mut self.skin);
    }

    /// Everything `evaluate` changes on this model apart from the physics: the pose, the morphs
    /// and the skin. Private research runs take it before and put it back after.
    pub fn pose_snapshot(&self) -> PoseSnapshot {
        PoseSnapshot {
            skel: self.skel.clone(),
            morph_weights: self.morph_weights.clone(),
            last_weights: self.last_weights.clone(),
            morph_offsets: self.morph_offsets.clone(),
            uv_offsets: self.uv_offsets.clone(),
            morph_dirty: self.morph_dirty,
            materials: self.materials.clone(),
            skin: self.skin.clone(),
            visible: self.visible,
            mod_frame: self.mod_frame,
        }
    }

    /// Put back a pose taken with `pose_snapshot`.
    pub fn restore_pose(&mut self, p: PoseSnapshot) {
        self.skel = p.skel;
        self.morph_weights = p.morph_weights;
        self.last_weights = p.last_weights;
        self.morph_offsets = p.morph_offsets;
        self.uv_offsets = p.uv_offsets;
        self.morph_dirty = p.morph_dirty;
        self.materials = p.materials;
        self.skin = p.skin;
        self.visible = p.visible;
        self.mod_frame = p.mod_frame;
    }

    /// Pose `skel` (a copy of this model's skeleton) by the keys at `frame` alone: no physics, no
    /// unregistered edits, hair and skirts follow their bones stiffly. For onion skins and
    /// motion paths; the live skeleton is not touched.
    pub fn skeleton_at(&self, frame: f32, skel: &mut Skeleton) {
        self.posed_at(frame, skel, false);
    }

    /// Like `skeleton_at`; with `mods` the motion's modifiers are applied too.
    pub fn posed_at(&self, frame: f32, skel: &mut Skeleton, mods: bool) {
        let d = &self.data;
        skel.reset_anim();
        let layered = self.layered();
        for (i, b) in d.bones.iter().enumerate() {
            if layered {
                if let Some((p, r)) = self.eval_bone_layers(i, &b.name, frame, mods) {
                    skel.states[i].anim_pos = p;
                    skel.states[i].anim_rot = r;
                }
                continue;
            }
            if let Some((p, r)) = self.motion.eval_bone(&b.name, frame) {
                skel.states[i].anim_pos = p;
                skel.states[i].anim_rot = r;
            }
            if mods {
                if let Some((dp, dq)) = self.mod_cache.bone_delta(i, frame) {
                    skel.states[i].anim_pos += dp;
                    skel.states[i].anim_rot = (dq * skel.states[i].anim_rot).normalize();
                }
            }
        }
        let (_, iks) = self.layer_motion(0).eval_visible(frame);
        for (n, on) in iks {
            if let Some(i) = d.bone_index(&n) {
                skel.ik_enabled[i] = on;
            }
        }
        skel.update(d, false);
        skel.update(d, true);
    }

    // ───────────────────────── motion layers

    /// More than the Base layer?
    pub fn layered(&self) -> bool {
        self.layers.len() > 1
    }

    /// The keys of layer `i` (the active layer's are in `motion`).
    /// Follow `to` for the whole song (one attach key at frame 0, right on the bone), or
    /// nothing. Keys of single bones are kept.
    pub fn set_attach(&mut self, to: Option<(u64, usize)>) {
        self.attach_tracks.retain(|t| t.bone.is_some());
        if let Some(to) = to {
            self.attach_tracks.insert(0, crate::attach::AttachTrack { bone: None, keys: vec![crate::attach::AttachKey::new(0, Some(to), Mat4::IDENTITY)] });
        }
        self.attach = to;
    }

    pub fn layer_motion(&self, i: usize) -> &Motion {
        if i == self.active_layer || i >= self.layers.len() { &self.motion } else { &self.layers[i].motion }
    }

    pub fn layer_motion_mut(&mut self, i: usize) -> &mut Motion {
        if i == self.active_layer || i >= self.layers.len() { &mut self.motion } else { &mut self.layers[i].motion }
    }

    fn layer_cache(&self, i: usize) -> Option<&crate::modifiers::ModCache> {
        if i == self.active_layer { Some(&self.mod_cache) } else { self.layer_caches.get(i) }
    }

    /// Make layer `i` the one edits go to.
    pub fn set_active_layer(&mut self, i: usize) {
        if i >= self.layers.len() || i == self.active_layer {
            return;
        }
        self.layer_caches.resize_with(self.layers.len(), Default::default);
        let a = self.active_layer;
        std::mem::swap(&mut self.motion, &mut self.layers[a].motion);
        std::mem::swap(&mut self.motion, &mut self.layers[i].motion);
        std::mem::swap(&mut self.mod_cache, &mut self.layer_caches[a]);
        std::mem::swap(&mut self.mod_cache, &mut self.layer_caches[i]);
        self.active_layer = i;
    }

    /// Does layer `i` play (mute and solo)? With any layer soloed, only soloed layers and the
    /// Base play.
    pub fn layer_plays(&self, i: usize) -> bool {
        let l = &self.layers[i];
        if l.mute {
            return false;
        }
        let any_solo = self.layers.iter().any(|l| l.solo);
        !any_solo || l.solo || i == 0
    }

    /// A bone's pose from every playing layer, blended bottom to top (None: no layer moves it).
    pub fn eval_bone_layers(&self, bi: usize, name: &str, frame: f32, mods: bool) -> Option<(Vec3, Quat)> {
        let mut pose = (Vec3::ZERO, Quat::IDENTITY);
        let mut any = false;
        for li in 0..self.layers.len() {
            if !self.layer_plays(li) {
                continue;
            }
            let l = &self.layers[li];
            if l.masks(name) {
                continue;
            }
            let delta = if mods { self.layer_cache(li).and_then(|c| c.bone_delta(bi, frame)) } else { None };
            match self.layer_motion(li).eval_bone(name, frame) {
                Some((mut p, mut r)) => {
                    if let Some((dp, dq)) = delta {
                        p += dp;
                        r = (dq * r).normalize();
                    }
                    // the Base is the pose itself; layers above blend onto what's below
                    pose = if li == 0 { crate::layers::blend_bone(pose, (p, r), crate::layers::Blend::Override, l.weight) } else { crate::layers::blend_bone(pose, (p, r), l.blend, l.weight) };
                    any = true;
                }
                // a modifier on a bone without keys in this layer (noise) moves it all the same
                None => {
                    if let Some((dp, dq)) = delta {
                        pose = (pose.0 + dp, (dq * pose.1).normalize());
                        any = true;
                    }
                }
            }
        }
        any.then_some(pose)
    }

    /// The pose of the layers below layer `top` (for edits on that layer).
    pub fn eval_bone_below(&self, bi: usize, name: &str, frame: f32, top: usize) -> (Vec3, Quat) {
        let mut pose = (Vec3::ZERO, Quat::IDENTITY);
        for li in 0..top.min(self.layers.len()) {
            if !self.layer_plays(li) || self.layers[li].masks(name) {
                continue;
            }
            let l = &self.layers[li];
            let delta = self.layer_cache(li).and_then(|c| c.bone_delta(bi, frame));
            match self.layer_motion(li).eval_bone(name, frame) {
                Some((mut p, mut r)) => {
                    if let Some((dp, dq)) = delta {
                        p += dp;
                        r = (dq * r).normalize();
                    }
                    pose = crate::layers::blend_bone(pose, (p, r), if li == 0 { crate::layers::Blend::Override } else { l.blend }, l.weight);
                }
                None => {
                    if let Some((dp, dq)) = delta {
                        pose = (pose.0 + dp, (dq * pose.1).normalize());
                    }
                }
            }
        }
        pose
    }

    /// The pose layer `li` contributes to a bone at a frame (its keys plus its modifiers), and
    /// whether it has keys there. None when the layer doesn't touch the bone.
    fn layer_bone(&self, li: usize, bi: usize, name: &str, frame: f32) -> Option<(Option<(Vec3, Quat)>, Option<(Vec3, Quat)>)> {
        if !self.layer_plays(li) || self.layers[li].masks(name) {
            return None;
        }
        let delta = self.layer_cache(li).and_then(|c| c.bone_delta(bi, frame));
        let keys = self.layer_motion(li).eval_bone(name, frame).map(|(mut p, mut r)| {
            if let Some((dp, dq)) = delta {
                p += dp;
                r = (dq * r).normalize();
            }
            (p, r)
        });
        if keys.is_none() && delta.is_none() {
            return None;
        }
        Some((keys, delta))
    }

    fn layer_blend(&self, li: usize) -> (crate::layers::Blend, f32) {
        let l = &self.layers[li];
        (if li == 0 { crate::layers::Blend::Override } else { l.blend }, l.weight)
    }

    /// Can a key on the active layer be seen? Not while it is muted (or another one is solo), and
    /// below 10 % a key would have to hold more than ten times the move.
    pub fn layer_takes_keys(&self) -> Result<(), String> {
        let l = &self.layers[self.active_layer.min(self.layers.len() - 1)];
        if !self.layered() {
            Ok(())
        } else if !self.layer_plays(self.active_layer) {
            Err(format!("Not keyed: layer “{}” is {}", l.name, if l.mute { "muted" } else { "off while another layer is solo" }))
        } else if l.weight < 0.0999 {
            Err(format!("Not keyed: layer “{}” is at {:.0} % · keys need 10 % or more", l.name, l.weight * 100.0))
        } else {
            Ok(())
        }
    }

    /// Can a key on the active layer give bone `bi` the final pose `fin`? A layer at 40 % turns
    /// a bone by 72° at most (40 % of half a turn).
    pub fn layer_takes_pose(&self, bi: usize, frame: f32, fin: (Vec3, Quat)) -> Result<(), String> {
        self.layer_takes_keys()?;
        if !self.layered() {
            return Ok(());
        }
        let l = &self.layers[self.active_layer];
        let (pose, below) = self.layer_goal(bi, frame, fin);
        let most = 180.0 * l.weight;
        if below.1.angle_between(pose.1).to_degrees() > most + 0.5 {
            return Err(format!("Not keyed: at {:.0} % layer “{}” turns {} by {most:.0}° at most", l.weight * 100.0, l.name, self.data.bones[bi].name));
        }
        Ok(())
    }

    /// `layer_takes_pose` for the current pose of these bones.
    pub fn layer_takes_poses(&self, bones: &[usize], frame: f32) -> Result<(), String> {
        self.layer_takes_keys()?;
        bones.iter().try_for_each(|&b| self.layer_takes_pose(b, frame, self.bone_pose(b)))
    }

    /// The key the active layer needs at `frame` so that the final pose (all layers) of bone
    /// `bi` becomes `fin`: the layers above are taken off, then the active layer's blend is
    /// undone against the layers below, and its modifiers are taken off.
    pub fn layer_key_for(&self, bi: usize, frame: f32, fin: (Vec3, Quat)) -> (Vec3, Quat) {
        let (pose, below) = self.layer_goal(bi, frame, fin);
        let (b, w) = self.layer_blend(self.active_layer);
        let (mut p, mut r) = crate::layers::invert_blend(pose, below, b, w);
        if let Some((dp, dq)) = self.mod_cache.bone_delta(bi, frame) {
            p -= dp;
            r = (dq.inverse() * r).normalize();
        }
        (p, r)
    }

    /// For a key on the active layer: the pose right after that layer (the layers above taken
    /// off `fin`), and the pose below it.
    fn layer_goal(&self, bi: usize, frame: f32, fin: (Vec3, Quat)) -> ((Vec3, Quat), (Vec3, Quat)) {
        let name = self.data.bones[bi].name.clone();
        let a = self.active_layer;
        let mut pose = fin;
        for li in (a + 1..self.layers.len()).rev() {
            match self.layer_bone(li, bi, &name, frame) {
                Some((Some(lp), _)) => {
                    let (b, w) = self.layer_blend(li);
                    pose = crate::layers::unblend(pose, lp, b, w);
                }
                Some((None, Some((dp, dq)))) => pose = (pose.0 - dp, (dq.inverse() * pose.1).normalize()),
                _ => {}
            }
        }
        (pose, self.eval_bone_below(bi, &name, frame, a))
    }

    /// The expression key the active layer needs so the final weight becomes `fin`.
    pub fn layer_morph_key_for(&self, name: &str, frame: f32, fin: f32) -> f32 {
        let a = self.active_layer;
        let mut w = fin;
        for li in (a + 1..self.layers.len()).rev() {
            if !self.layer_plays(li) {
                continue;
            }
            if let Some(v) = self.layer_motion(li).eval_morph(name, frame) {
                let (b, lw) = self.layer_blend(li);
                w = match b {
                    crate::layers::Blend::Additive => w - v * lw,
                    crate::layers::Blend::Override if lw < 0.999 => (w - v * lw) / (1.0 - lw),
                    crate::layers::Blend::Override => w,
                };
            }
        }
        let mut below = 0.0;
        for li in 0..a {
            if self.layer_plays(li) {
                if let Some(v) = self.layer_motion(li).eval_morph(name, frame) {
                    let (b, lw) = self.layer_blend(li);
                    below = crate::layers::blend_morph(below, v, b, lw);
                }
            }
        }
        let (b, lw) = self.layer_blend(a);
        let lw = lw.max(0.01);
        match b {
            crate::layers::Blend::Override => (below + (w - below) / lw).clamp(0.0, 1.0),
            crate::layers::Blend::Additive => ((w - below) / lw).clamp(-1.0, 1.0),
        }
    }

    /// Put every layer's keys in `layers` (the active one too) for list operations, run `f`, then
    /// take the active layer's keys back out. `f` may reorder, add or remove layers and change the
    /// active index.
    pub fn with_layers<R>(&mut self, f: impl FnOnce(&mut Vec<crate::layers::MotionLayer>, &mut usize) -> R) -> R {
        self.layer_caches.resize_with(self.layers.len(), Default::default);
        let a = self.active_layer.min(self.layers.len() - 1);
        std::mem::swap(&mut self.motion, &mut self.layers[a].motion);
        let mut active = a;
        let r = f(&mut self.layers, &mut active);
        if self.layers.is_empty() {
            self.layers.push(crate::layers::MotionLayer::base());
        }
        let active = active.min(self.layers.len() - 1);
        std::mem::swap(&mut self.motion, &mut self.layers[active].motion);
        self.active_layer = active;
        // modifier results are worked out again for the new order
        self.mod_cache = Default::default();
        self.layer_caches = (0..self.layers.len()).map(|_| Default::default()).collect();
        r
    }

    /// "Editing layer: Hands · Additive" while a layer other than the Base is active (with only
    /// the Base, or the Base active, there's nothing to say).
    pub fn editing_layer_label(&self) -> Option<String> {
        if self.active_layer == 0 || self.active_layer >= self.layers.len() {
            return None;
        }
        let l = &self.layers[self.active_layer];
        Some(format!("Editing layer: {} · {}{}", l.name, l.blend.name(), if l.lock { " · locked" } else { "" }))
    }

    /// Does any layer key this bone?
    pub fn bone_keyed_any(&self, name: &str) -> bool {
        (0..self.layers.len()).any(|i| self.layer_motion(i).bones.get(name).is_some_and(|v| !v.is_empty()))
    }

    /// An expression's weight from every playing layer.
    pub fn eval_morph_layers(&self, name: &str, frame: f32) -> Option<f32> {
        let mut w = 0.0;
        let mut any = false;
        for li in 0..self.layers.len() {
            if !self.layer_plays(li) {
                continue;
            }
            let l = &self.layers[li];
            if let Some(v) = self.layer_motion(li).eval_morph(name, frame) {
                w = crate::layers::blend_morph(w, v, if li == 0 { crate::layers::Blend::Override } else { l.blend }, l.weight);
                any = true;
            }
        }
        any.then_some(w)
    }

    /// Last keyed frame over every layer.
    pub fn max_frame(&self) -> u32 {
        (0..self.layers.len()).map(|i| self.layer_motion(i).max_frame()).max().unwrap_or(0)
    }

    /// Keys over every layer.
    pub fn key_count_all(&self) -> usize {
        (0..self.layers.len()).map(|i| self.layer_motion(i).key_count()).sum()
    }

    /// Skinning matrices for the keyed pose at `frame` (see `skeleton_at`).
    pub fn skin_at(&self, frame: f32) -> Vec<Mat4> {
        let mut skel = self.skel.clone();
        self.skeleton_at(frame, &mut skel);
        let mut out = Vec::new();
        skel.skin_matrices(&self.data, &mut out);
        out
    }

    pub fn bone_world(&self, i: usize) -> Mat4 {
        self.world * self.skel.states[i].global
    }

    /// Current local pose of a bone (keyframe or unregistered edit), without the modifiers'
    /// change: this is what the value boxes show and what a new key stores, so keying never
    /// bakes a modifier in by accident.
    pub fn bone_pose(&self, i: usize) -> (Vec3, Quat) {
        // a hand edit is the pose, even before the next evaluation puts it on the skeleton
        if let Some(&e) = self.pose_edit.get(&i) {
            return e;
        }
        let s = &self.skel.states[i];
        // with layers the values show the final pose of all layers; a key on the active layer
        // is worked out from it (layer_key_for)
        if !self.mod_cache.is_active() || self.layered() {
            return (s.anim_pos, s.anim_rot);
        }
        match self.mod_cache.bone_delta(i, self.mod_frame) {
            Some((dp, dq)) => (s.anim_pos - dp, (dq.inverse() * s.anim_rot).normalize()),
            None => (s.anim_pos, s.anim_rot),
        }
    }

    /// Key bone `i` at `frame` with its current pose. Re-keying a frame keeps that key's
    /// curves (hand-made interpolation); a new key gets `curves`.
    pub fn register_bone_key(&mut self, i: usize, frame: u32, curves: [Curve; 4]) {
        let (mut p, mut r) = self.bone_pose(i);
        if let Err(e) = self.layer_takes_pose(i, frame as f32, (p, r)) {
            self.key_refused = Some(e);
            return;
        }
        if self.layered() {
            (p, r) = self.layer_key_for(i, frame as f32, (p, r));
        }
        let name = self.data.bones[i].name.clone();
        let curves = self.motion.bones.get(&name).and_then(|v| v.binary_search_by_key(&frame, |k| k.frame).ok().map(|j| v[j].curves)).unwrap_or(curves);
        self.motion.set_bone_key(&name, BoneKey { frame, pos: p, rot: r, curves });
        self.pose_edit.remove(&i);
    }

    pub fn register_morph_key(&mut self, i: usize, frame: u32) {
        if let Err(e) = self.layer_takes_keys() {
            self.key_refused = Some(e);
            return;
        }
        let name = self.data.morphs[i].name.clone();
        // the value just set by hand wins over the last evaluated one
        let now = self.morph_edit.get(&i).copied().unwrap_or(self.morph_weights[i]);
        let w = if self.layered() { self.layer_morph_key_for(&name, frame as f32, now) } else { now };
        self.motion.set_morph_key(&name, MorphKey { frame, weight: w });
        self.morph_edit.remove(&i);
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CameraState {
    pub target: Vec3,
    pub rot: Vec3,
    pub distance: f32,
    pub fov: f32,
    pub ortho: bool,
}

impl Default for CameraState {
    fn default() -> Self {
        Self { target: Vec3::new(0.0, 10.0, 0.0), rot: Vec3::ZERO, distance: -42.0, fov: 30.0, ortho: false }
    }
}

impl CameraState {
    pub fn rotation(&self) -> Quat {
        Quat::from_euler(EulerRot::YXZ, -self.rot.y, -self.rot.x, -self.rot.z)
    }
    pub fn eye(&self) -> Vec3 {
        self.target + self.rotation() * Vec3::new(0.0, 0.0, self.distance)
    }
    /// View matrix in the scene's left-handed space, mapped to OpenGL clip space.
    pub fn view(&self) -> Mat4 {
        let eye = self.eye();
        // look where the rotation points, never at the target: MMD cameras pass through it
        // (distance 0 and above), and the look must not turn round there
        let ahead = eye + self.rotation() * Vec3::Z;
        let up = self.rotation() * Vec3::Y;
        // Flip Z so the left-handed scene renders correctly with GL's right-handed conventions.
        Mat4::look_at_rh(eye * Vec3::new(1.0, 1.0, -1.0), ahead * Vec3::new(1.0, 1.0, -1.0), up * Vec3::new(1.0, 1.0, -1.0))
            * Mat4::from_scale(Vec3::new(1.0, 1.0, -1.0))
    }
    /// The projection with the fallback planes (0.5 / 4000): for framing only (where things
    /// land across the picture), never for depth. The frame's own planes: `proj_range`.
    pub fn proj(&self, aspect: f32) -> Mat4 {
        self.proj_range(aspect, crate::depthfit::DepthRange::default())
    }
    /// The projection with this frame's near and far planes (see `depthfit`).
    pub fn proj_range(&self, aspect: f32, r: crate::depthfit::DepthRange) -> Mat4 {
        if self.ortho {
            let h = self.distance.abs() * (self.fov.to_radians() * 0.5).tan();
            Mat4::orthographic_rh_gl(-h * aspect, h * aspect, -h, h, r.near, r.far)
        } else {
            Mat4::perspective_rh_gl(self.fov.to_radians().clamp(0.02, 3.0), aspect, r.near, r.far)
        }
    }
    pub fn to_key(&self, frame: u32, curves: [Curve; 6]) -> CameraKey {
        CameraKey { frame, target: self.target, rot: self.rot, distance: self.distance, fov: self.fov, ortho: self.ortho, curves }
    }
    pub fn from_key(k: &CameraKey) -> Self {
        Self { target: k.target, rot: k.rot, distance: k.distance, fov: k.fov, ortho: k.ortho }
    }
}

/// Unregistered edits taken out of the scene (see `Scene::take_unkeyed`).
#[derive(Clone, Debug)]
pub struct Unkeyed {
    pub frame: f32,
    pub models: Vec<(u64, HashMap<usize, (Vec3, Quat)>, HashMap<usize, f32>)>,
    pub camera: Option<CameraState>,
    pub light: Option<LightState>,
    /// Props moved by hand on a keyed frame (their placement, as a key with frame 0).
    pub props: Vec<(u64, crate::attach::PropKey)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LightState {
    pub color: Vec3,
    pub direction: Vec3,
}

impl Default for LightState {
    fn default() -> Self {
        Self { color: Vec3::splat(0.6), direction: Vec3::new(-0.5, -1.0, 0.5) }
    }
}

#[derive(Clone, Debug)]
pub struct StageSettings {
    pub background: [f32; 3],
    /// A picture or video behind the stage (Stage → Background).
    pub backdrop: crate::backdrop::Backdrop,
    pub show_floor: bool,
    pub show_grid: bool,
    pub ground_shadow: bool,
    pub self_shadow: bool,
    pub shadow_distance: f32,
    /// Stage → Shadow quality (follows the overall level unless set).
    pub shadow_quality: crate::quality::ShadowQuality,
    pub show_bones: bool,
    pub show_rigid: bool,
    /// Draw physics joints in the view.
    pub show_joints: bool,
    /// Show bones that physics moves (hair, skirt…). Off by default to keep posing tidy.
    pub show_physics_bones: bool,
    /// Show bones that are in none of the model's display groups (the timeline's "Other bones").
    pub show_other_bones: bool,
    pub physics: bool,
    /// With `physics` on: simulate only while playing or moving the playhead (see `PhysicsMode`).
    pub physics_while_playing: bool,
    pub physics_substeps: u32,
    pub edges: bool,
    pub msaa: bool,
}

/// When hair, skirts and other parts are simulated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhysicsMode {
    /// Always, also while paused (they settle and react to posing).
    Always,
    /// While playing and when the playhead moves; paused, they keep their shape and follow the
    /// body rigidly.
    WhilePlaying,
    Off,
}

impl PhysicsMode {
    pub const ALL: [PhysicsMode; 3] = [PhysicsMode::Always, PhysicsMode::WhilePlaying, PhysicsMode::Off];

    pub fn label(self) -> &'static str {
        match self {
            PhysicsMode::Always => "Always",
            PhysicsMode::WhilePlaying => "While playing",
            PhysicsMode::Off => "Off",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            PhysicsMode::Always => "Hair, skirts and other parts move by themselves, also while paused",
            PhysicsMode::WhilePlaying => "They move while playing or moving the playhead; paused, they keep their shape and follow the body (lighter while you work)",
            PhysicsMode::Off => "No physics: parts stay on their bones",
        }
    }

    /// The name the AI connection uses.
    pub fn key(self) -> &'static str {
        match self {
            PhysicsMode::Always => "always",
            PhysicsMode::WhilePlaying => "while_playing",
            PhysicsMode::Off => "off",
        }
    }

    pub fn from_key(k: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.key() == k)
    }
}

impl StageSettings {
    pub fn physics_mode(&self) -> PhysicsMode {
        match (self.physics, self.physics_while_playing) {
            (false, _) => PhysicsMode::Off,
            (true, true) => PhysicsMode::WhilePlaying,
            (true, false) => PhysicsMode::Always,
        }
    }

    pub fn set_physics_mode(&mut self, m: PhysicsMode) {
        self.physics = m != PhysicsMode::Off;
        self.physics_while_playing = m == PhysicsMode::WhilePlaying;
    }
}

impl Default for StageSettings {
    fn default() -> Self {
        Self {
            background: [0.075, 0.08, 0.1],
            backdrop: Default::default(),
            show_floor: true,
            show_grid: true,
            ground_shadow: true,
            self_shadow: true,
            shadow_distance: 60.0,
            shadow_quality: Default::default(),
            show_bones: true,
            show_rigid: false,
            show_joints: false,
            show_physics_bones: false,
            show_other_bones: true,
            physics: true,
            physics_while_playing: false,
            physics_substeps: 2,
            edges: true,
            msaa: true,
        }
    }
}

/// A named spot on the timeline (saved in the project).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Marker {
    pub frame: u32,
    pub name: String,
}

pub struct AudioTrack {
    pub path: PathBuf,
    pub info: formats::wav::Audio,
    /// The song starts at this frame (negative: the song's beginning is skipped).
    pub offset_frames: i32,
    /// 1.0 = as recorded, up to 2.0.
    pub volume: f32,
    pub muted: bool,
}

impl AudioTrack {
    /// The level the song plays and exports at.
    pub fn gain(&self) -> f32 {
        if self.muted { 0.0 } else { self.volume.clamp(0.0, 2.0) }
    }
}

pub struct Scene {
    pub models: Vec<ModelInstance>,
    /// Extra lights (the main light is `light`), listed in the Scene list with the objects.
    pub lights: Vec<crate::lightobj::LightObj>,
    pub selected: Option<usize>,
    pub camera: CameraState,
    /// Camera/light motion (scene-level keys).
    pub camera_motion: Motion,
    pub light: LightState,
    pub stage: StageSettings,
    pub frame: f32,
    pub fps: f32,
    pub playing: bool,
    pub loop_play: bool,
    pub play_start: u32,
    pub play_end: u32,
    pub audio: Option<AudioTrack>,
    pub camera_follows_motion: bool,
    /// The view is free for now (a model selected with track off): the camera motion doesn't
    /// move it. Set by the app every frame, never saved; renders turn it off.
    pub view_free: bool,
    pub camera_edited: bool,
    pub light_edited: bool,
    /// Object groups, like collections: models and props can be put in groups, groups can sit
    /// inside other groups, and hiding a group hides everything in it.
    pub groups: Vec<ObjGroup>,
    /// Counts jumps of the playhead (clicks, frame keys, loop restarts) so the song can follow.
    pub seek_rev: u64,
    /// "Play WAV with frame": while stopped, moving to a frame plays that frame's slice of the song.
    pub audio_scrub: bool,
    /// The user moved the playhead (timeline ruler, frame keys and buttons, the frame box, the
    /// curve editor): with "Play WAV with frame" on, that frame's slice of the song plays.
    /// Opening a project, undo, the song's start frame, loading and AI commands never set it,
    /// so they stay silent. Taken (reset) every frame by the app.
    pub scrub_pending: bool,
    last_eval_frame: f32,
    pub log: Vec<String>,
    /// Motion, pose and song files used in this scene (for the credits list).
    pub sources: Vec<PathBuf>,
    /// Models and props the project uses whose files weren't found when it opened: their saved
    /// entries are kept exactly as read, and saving writes them back unchanged.
    pub missing_models: Vec<crate::project::MissingModel>,
    /// The song, when its file wasn't found: kept as saved.
    pub missing_audio: Option<crate::project::MissingAudio>,
    /// Loaded models attached to a missing model: (model id, missing model id, bone name).
    pub pending_attach: Vec<(u64, u64, String)>,
    pub physics_cfg: crate::physics::PhysicsCfg,
    /// Timeline markers, sorted by frame.
    pub markers: Vec<Marker>,
    /// Who made the project, where it's from and its terms of use (saved in the project).
    pub credit: crate::effects::Credit,
    /// Beat grid: beats per minute (0 = off) and the frame of the first beat.
    pub bpm: f32,
    pub beat_offset: f32,
    /// Preview playback speed (1 = real time). Rendering ignores it.
    pub speed: f32,
    /// Results of the camera's modifiers.
    pub cam_mod_cache: crate::modifiers::CamModCache,
    /// Set when keys may have changed (an edit, undo, a drag): the modifier caches look at the
    /// keys again. They also do once a second on their own.
    pub mods_check: bool,
    mods_clock: f32,
    /// Physics step while the playhead stands still (follows real time, so hair settles and a
    /// shake test plays at the same speed on any screen).
    pub still_step: f32,
    /// For the next `evaluate` only: paused on a frame, physics doesn't step (the parts follow
    /// the body), as in "While playing". The app sets it while the view refines a still picture.
    pub hold_physics: bool,
    /// The playhead is being scrubbed (see `set_scrubbing`), and a jump since skipped the settle.
    pub scrubbing: bool,
    scrub_unsettled: bool,
    /// Compare is on: this owner's modifiers are skipped and its original motion shows.
    pub mods_bypass: Option<Bypass>,
    /// The order models and props are drawn in (ids), which decides how see-through materials
    /// of one model show over another. Empty: the Scene list's order. Ids no longer in the
    /// scene are skipped; models not in it come after, in list order.
    pub draw_order: Vec<u64>,
}

/// Ids for models and groups, unique for the whole run of the program, never only within one
/// scene. The renderer keeps each model's GPU data by id; when a new project started counting
/// from 1 again, a reopened model got the id of a model from the previous scene (for example the
/// demo mannequin) and was drawn with that model's vertices, which tore its mesh apart.
pub fn new_object_id() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl Scene {
    pub fn new() -> Self {
        Self {
            models: Vec::new(),
            selected: None,
            camera: CameraState::default(),
            camera_motion: Motion::default(),
            light: LightState::default(),
            stage: StageSettings::default(),
            frame: 0.0,
            fps: 30.0,
            playing: false,
            loop_play: true,
            play_start: 0,
            play_end: 240,
            audio: None,
            camera_follows_motion: true,
            view_free: false,
            camera_edited: false,
            light_edited: false,
            groups: Vec::new(),
            seek_rev: 0,
            audio_scrub: false,
            scrub_pending: false,
            last_eval_frame: -1.0,
            log: Vec::new(),
            sources: Vec::new(),
            missing_models: Vec::new(),
            missing_audio: None,
            pending_attach: Vec::new(),
            physics_cfg: Default::default(),
            markers: Vec::new(),
            credit: Default::default(),
            bpm: 0.0,
            beat_offset: 0.0,
            speed: 1.0,
            cam_mod_cache: Default::default(),
            mods_check: true,
            mods_clock: 0.0,
            still_step: 1.0 / 60.0,
            hold_physics: false,
            scrubbing: false,
            scrub_unsettled: false,
            mods_bypass: None,
            draw_order: Vec::new(),
            lights: Vec::new(),
        }
    }

    /// The world frame of what an attach key follows, now (the world itself for None).
    pub fn attach_target_now(&self, to: Option<(u64, usize)>) -> Mat4 {
        to.and_then(|(pid, bi)| self.models.iter().find(|m| m.id == pid).and_then(|p| p.skel.states.get(bi).map(|s| p.world * s.global))).unwrap_or(Mat4::IDENTITY)
    }

    /// Where object `mi` (or its bone `which`) hangs from now, in world space: what an attach
    /// key's target × offset gives.
    pub fn attach_frame_now(&self, mi: usize, which: Option<usize>) -> Mat4 {
        let m = &self.models[mi];
        match which {
            Some(b) => m.world * m.skel.parent_frame(&m.data.bones, b),
            None if m.is_accessory() => m.world * crate::attach::prop_local(m.acc_pos, m.acc_rot, m.acc_scale).inverse(),
            None => m.world,
        }
    }

    /// Can object `mi` follow `to`? Not itself, and not something that already follows it
    /// (A→B→A), at any frame.
    pub fn attach_check(&self, mi: usize, to: Option<(u64, usize)>) -> Result<(), String> {
        let Some((tid, tb)) = to else { return Ok(()) };
        if self.model_by_id(tid).is_none_or(|i| tb >= self.models[i].data.bones.len()) {
            return Err("That bone isn't there any more".into());
        }
        let me = self.models[mi].id;
        let objs: Vec<(u64, &[crate::attach::AttachTrack])> = self.models.iter().map(|m| (m.id, m.attach_tracks.as_slice())).collect();
        if crate::attach::makes_cycle(&crate::attach::edges(&objs), me, tid) {
            let a = self.models[mi].name().to_string();
            let b = self.model_by_id(tid).map(|i| self.models[i].name().to_string()).unwrap_or_default();
            return Err(if tid == me { format!("{a} can't follow its own bones") } else { format!("Can't attach {a} to {b}: {b} already follows {a} (they'd follow each other in a loop)") });
        }
        Ok(())
    }

    /// Take the attachments off objects that follow each other in a loop (a project written by
    /// hand or by an older AI tool). Returns their names.
    pub fn drop_attach_loops(&mut self) -> Vec<String> {
        let mut names = Vec::new();
        for i in 0..self.models.len() {
            // only a loop: an attachment to a bone the model file no longer has stays as saved
            let looped = {
                let objs: Vec<(u64, &[crate::attach::AttachTrack])> = self.models.iter().map(|m| (m.id, m.attach_tracks.as_slice())).collect();
                let edges = crate::attach::edges(&objs);
                let me = self.models[i].id;
                self.models[i].attach_tracks.iter().flat_map(|t| t.keys.iter().filter_map(|k| k.to)).any(|(to, _)| crate::attach::makes_cycle(&edges, me, to))
            };
            if looped {
                self.models[i].attach = None;
                self.models[i].attach_tracks.clear();
                names.push(self.models[i].name().to_string());
            }
        }
        names
    }

    /// Make object `mi` (`which` None) or its bone follow `to` (None: the world). With no keys
    /// yet: one key at frame 0 for the whole song, right on the bone for a whole object. After
    /// that: a key at the playhead that keeps it where it is now (no jump), or that stays on
    /// the bone when the key it replaces was. Returns the key's frame.
    pub fn key_attach(&mut self, mi: usize, which: Option<usize>, to: Option<(u64, usize)>) -> Result<u32, String> {
        self.attach_check(mi, to)?;
        if which.is_some_and(|b| b >= self.models[mi].data.bones.len()) {
            return Err("That bone isn't there any more".into());
        }
        let frame = self.frame.round().max(0.0) as u32;
        let now = self.attach_frame_now(mi, which);
        let target = self.attach_target_now(to);
        let m = &mut self.models[mi];
        let ti = m.attach_tracks.iter().position(|t| t.bone == which);
        let keys = ti.map_or(0, |t| m.attach_tracks[t].keys.len());
        let (key_frame, offset) = if keys == 0 {
            (0, if which.is_none() && to.is_some() { Mat4::IDENTITY } else { crate::attach::keep_world(target, now) })
        } else {
            let t = &m.attach_tracks[ti.unwrap_or(0)];
            let snapped = which.is_none() && to.is_some() && t.keys.iter().find(|k| k.frame == frame).is_some_and(|k| k.offset == Mat4::IDENTITY && k.to.is_some());
            (frame, if snapped { Mat4::IDENTITY } else { crate::attach::keep_world(target, now) })
        };
        let key = crate::attach::AttachKey::new(key_frame, to, offset);
        match ti {
            Some(t) => m.attach_tracks[t].set(key),
            None => m.attach_tracks.push(crate::attach::AttachTrack { bone: which, keys: vec![key] }),
        }
        Ok(key_frame)
    }

    /// Key frames of an object track (attach or prop keys).
    pub fn obj_track_frames(&self, t: &TrackId) -> Vec<u32> {
        match t {
            TrackId::Attach(id, b) => self.model_by_id(*id).and_then(|i| self.models[i].attach_tracks.iter().find(|x| x.bone == *b)).map(|x| x.frames()).unwrap_or_default(),
            TrackId::Prop(id) => self.model_by_id(*id).map(|i| self.models[i].prop_keys.iter().map(|k| k.frame).collect()).unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    /// Delete / move / copy a key of an object track. Returns true when a key was there.
    pub fn obj_key_op(&mut self, t: &TrackId, from: u32, to: Option<u32>, keep: bool) -> bool {
        fn op<K: Clone>(v: &mut Vec<K>, frame: impl Fn(&K) -> u32, set: impl Fn(&mut K, u32), from: u32, to: Option<u32>, keep: bool) -> bool {
            let Some(i) = v.iter().position(|k| frame(k) == from) else { return false };
            let Some(to) = to else {
                v.remove(i);
                return true;
            };
            if to == from {
                return true;
            }
            let mut k = if keep { v[i].clone() } else { v.remove(i) };
            set(&mut k, to);
            v.retain(|x| frame(x) != to);
            let p = v.partition_point(|x| frame(x) < to);
            v.insert(p, k);
            true
        }
        match t {
            TrackId::Attach(id, b) => {
                let Some(i) = self.model_by_id(*id) else { return false };
                let m = &mut self.models[i];
                let Some(tr) = m.attach_tracks.iter_mut().find(|x| x.bone == *b) else { return false };
                let r = op(&mut tr.keys, |k| k.frame, |k, f| k.frame = f, from, to, keep);
                m.attach_tracks.retain(|x| !x.keys.is_empty());
                r
            }
            TrackId::Prop(id) => {
                let Some(i) = self.model_by_id(*id) else { return false };
                op(&mut self.models[i].prop_keys, |k| k.frame, |k, f| k.frame = f, from, to, keep)
            }
            _ => false,
        }
    }

    /// Model indices in the order they're drawn (see `draw_order`).
    pub fn draw_sequence(&self) -> Vec<usize> {
        let mut seq: Vec<usize> = Vec::with_capacity(self.models.len());
        for id in &self.draw_order {
            if let Some(i) = self.model_by_id(*id) {
                if !seq.contains(&i) {
                    seq.push(i);
                }
            }
        }
        for i in 0..self.models.len() {
            if !seq.contains(&i) {
                seq.push(i);
            }
        }
        seq
    }

    /// Set the draw order (model ids, first drawn first). The Scene list's own order clears it,
    /// so the drawing keeps following the list as before.
    pub fn set_draw_order(&mut self, ids: Vec<u64>) {
        let list: Vec<u64> = self.models.iter().map(|m| m.id).collect();
        // missing models keep their place in the saved order
        let kept: Vec<u64> = self.draw_order.iter().copied().filter(|id| self.missing_models.iter().any(|m| m.id == *id)).collect();
        if ids == list {
            self.draw_order.clear();
        } else {
            self.draw_order = ids;
            self.draw_order.extend(kept);
        }
    }

    pub fn add_model(&mut self, data: ModelData) -> usize {
        let id = new_object_id();
        let mut inst = ModelInstance::new(id, data);
        let cfg = self.physics_cfg.clone();
        inst.evaluate(self.frame, None, self.stage.physics, &cfg, self.frame / self.fps);
        self.models.push(inst);
        self.selected = Some(self.models.len() - 1);
        self.last_eval_frame = -1.0;
        self.models.len() - 1
    }

    pub fn remove_model(&mut self, i: usize) {
        if i < self.models.len() {
            let id = self.models[i].id;
            // what followed it stays where it is now, on the ground
            let gone = self.models[i].world;
            let bones: Vec<Mat4> = self.models[i].skel.states.iter().map(|s| gone * s.global).collect();
            // lights following one of its bones stay where they are now
            let lights: Vec<(usize, Vec3, Vec3)> = self.lights.iter().enumerate().filter(|(_, l)| matches!(l.attach, Some((m, _)) if m == id)).map(|(k, l)| (k, l.world(self).0, l.world(self).1)).collect();
            for (k, p, d) in lights {
                self.lights[k].attach = None;
                self.lights[k].light.position = p.to_array();
                crate::lightobj::set_direction(&mut self.lights[k].light, d);
            }
            self.models.remove(i);
            for m in &mut self.models {
                for t in &mut m.attach_tracks {
                    for k in &mut t.keys {
                        if let Some((pid, bi)) = k.to.filter(|t| t.0 == id) {
                            let _ = pid;
                            k.offset = bones.get(bi).copied().unwrap_or(Mat4::IDENTITY) * k.offset;
                            k.to = None;
                        }
                    }
                }
                if matches!(m.attach, Some((pid, _)) if pid == id) {
                    m.attach = None;
                }
            }
            self.draw_order.retain(|d| *d != id);
            self.selected = if self.models.is_empty() { None } else { Some(i.min(self.models.len() - 1)) };
        }
    }

    pub fn new_group(&mut self, name: &str, parent: Option<u64>) -> u64 {
        let id = new_object_id();
        let parent = parent.filter(|p| self.group_index(*p).is_some());
        self.groups.push(ObjGroup { id, name: name.to_string(), parent, visible: true, open: true });
        id
    }

    pub fn group_index(&self, id: u64) -> Option<usize> {
        self.groups.iter().position(|g| g.id == id)
    }

    /// Whether `inner` is `outer` or sits somewhere inside it.
    pub fn group_within(&self, inner: u64, outer: u64) -> bool {
        let mut cur = Some(inner);
        let mut guard = 0;
        while let Some(c) = cur {
            if c == outer {
                return true;
            }
            cur = self.group_index(c).and_then(|i| self.groups[i].parent);
            guard += 1;
            if guard > 256 {
                break;
            }
        }
        false
    }

    /// A group is shown when it and every group around it are shown.
    pub fn group_shown(&self, id: u64) -> bool {
        let mut cur = Some(id);
        let mut guard = 0;
        while let Some(c) = cur {
            let Some(i) = self.group_index(c) else { return true };
            if !self.groups[i].visible {
                return false;
            }
            cur = self.groups[i].parent;
            guard += 1;
            if guard > 256 {
                break;
            }
        }
        true
    }

    /// Bring group membership and hidden groups up to date after a change.
    pub fn sync_groups(&mut self) {
        let ids: Vec<u64> = self.groups.iter().map(|g| g.id).collect();
        for g in 0..self.groups.len() {
            let own = self.groups[g].id;
            if matches!(self.groups[g].parent, Some(p) if !ids.contains(&p) || p == own) {
                self.groups[g].parent = None;
            }
        }
        for i in 0..self.models.len() {
            if matches!(self.models[i].group, Some(g) if !ids.contains(&g)) {
                self.models[i].group = None;
            }
            let hidden = self.models[i].group.map(|g| !self.group_shown(g)).unwrap_or(false);
            self.models[i].group_hidden = hidden;
        }
        for i in 0..self.lights.len() {
            if matches!(self.lights[i].group, Some(g) if !ids.contains(&g)) {
                self.lights[i].group = None;
            }
            let hidden = self.lights[i].group.map(|g| !self.group_shown(g)).unwrap_or(false);
            self.lights[i].group_hidden = hidden;
        }
    }

    /// Move a group into another group (or to the top with `None`); refuses loops.
    pub fn move_group(&mut self, id: u64, into: Option<u64>) -> bool {
        if let Some(t) = into {
            if self.group_within(t, id) {
                return false;
            }
        }
        if let Some(i) = self.group_index(id) {
            self.groups[i].parent = into;
        }
        self.sync_groups();
        true
    }

    /// Remove a group. With `keep_contents` its objects and groups move up one level;
    /// otherwise everything inside is removed from the scene too.
    pub fn delete_group(&mut self, id: u64, keep_contents: bool) {
        let Some(gi) = self.group_index(id) else { return };
        let parent = self.groups[gi].parent;
        if keep_contents {
            for g in &mut self.groups {
                if g.parent == Some(id) {
                    g.parent = parent;
                }
            }
            for m in &mut self.models {
                if m.group == Some(id) {
                    m.group = parent;
                }
            }
            for l in &mut self.lights {
                if l.group == Some(id) {
                    l.group = parent;
                }
            }
            self.groups.remove(gi);
        } else {
            let inside: Vec<u64> = self.groups.iter().map(|g| g.id).filter(|&g| self.group_within(g, id)).collect();
            let mut i = self.models.len();
            while i > 0 {
                i -= 1;
                if matches!(self.models[i].group, Some(g) if inside.contains(&g)) {
                    self.remove_model(i);
                }
            }
            self.lights.retain(|l| !matches!(l.group, Some(g) if inside.contains(&g)));
            self.groups.retain(|g| !inside.contains(&g.id));
        }
        self.sync_groups();
    }

    /// Objects inside a group, including its sub-groups.
    pub fn group_object_count(&self, id: u64) -> usize {
        let inside = |g: Option<u64>| matches!(g, Some(g) if self.group_within(g, id));
        self.models.iter().filter(|m| inside(m.group)).count() + self.lights.iter().filter(|l| inside(l.group)).count()
    }

    pub fn light_by_id(&self, id: u64) -> Option<usize> {
        self.lights.iter().position(|l| l.id == id)
    }

    pub fn model_by_id(&self, id: u64) -> Option<usize> {
        self.models.iter().position(|m| m.id == id)
    }

    pub fn end_frame(&self) -> u32 {
        let mut e = self.camera_motion.max_frame();
        for m in &self.models {
            e = e.max(m.max_frame());
        }
        if let Some(a) = &self.audio {
            e = e.max((a.info.duration * self.fps) as u32);
        }
        e
    }

    /// `set_frame` for a playhead move the user made (see `scrub_pending`).
    pub fn user_set_frame(&mut self, f: f32) {
        let before = self.seek_rev;
        self.set_frame(f);
        if self.seek_rev != before {
            self.scrub_pending = true;
        }
    }

    pub fn set_frame(&mut self, f: f32) {
        if (f - self.frame).abs() > 0.0001 {
            // Changing frame discards unregistered edits (classic workflow).
            self.discard_unkeyed();
            self.seek_rev += 1;
        }
        self.frame = f.max(0.0);
    }

    /// Edits not registered as keys (bones, expressions, camera, light)? They override the
    /// keys until discarded.
    pub fn has_unkeyed(&self) -> bool {
        self.camera_edited || self.light_edited || self.models.iter().any(|m| !m.pose_edit.is_empty() || !m.morph_edit.is_empty())
    }

    /// Drop the unregistered edits so the keys drive everything again; true when there were some.
    pub fn discard_unkeyed(&mut self) -> bool {
        let had = self.has_unkeyed();
        for m in &mut self.models {
            m.pose_edit.clear();
            m.morph_edit.clear();
        }
        self.camera_edited = false;
        self.light_edited = false;
        had
    }

    /// Take the unregistered edits out (for undo), leaving the keys in charge.
    pub fn take_unkeyed(&mut self) -> Unkeyed {
        let u = self.unkeyed();
        self.discard_unkeyed();
        u
    }

    /// A copy of the unregistered edits (for an undo step), leaving them in place.
    pub fn unkeyed(&self) -> Unkeyed {
        Unkeyed {
            frame: self.frame,
            models: self.models.iter().map(|m| (m.id, m.pose_edit.clone(), m.morph_edit.clone())).collect(),
            camera: self.camera_edited.then(|| self.camera.clone()),
            light: self.light_edited.then(|| self.light.clone()),
            props: self
                .models
                .iter()
                .filter(|m| m.prop_edited)
                .map(|m| (m.id, crate::attach::PropKey { frame: 0, pos: m.acc_pos, rot: m.acc_rot, scale: m.acc_scale, opacity: m.acc_opacity, visible: m.visible }))
                .collect(),
        }
    }

    /// Make the unregistered edits these (undo / redo), if they belong to the frame shown: on
    /// another frame they were dropped when the playhead moved, and stay dropped.
    pub fn restore_unkeyed(&mut self, u: &Unkeyed) {
        if (u.frame - self.frame).abs() > 0.0001 {
            return;
        }
        self.discard_unkeyed();
        for m in &mut self.models {
            m.prop_edited = false;
        }
        for (id, pose, morphs) in &u.models {
            if let Some(m) = self.models.iter_mut().find(|m| m.id == *id) {
                m.pose_edit = pose.clone();
                m.morph_edit = morphs.clone();
            }
        }
        if let Some(c) = &u.camera {
            self.camera = c.clone();
            self.camera_edited = true;
        }
        if let Some(l) = &u.light {
            self.light = l.clone();
            self.light_edited = true;
        }
        for (id, k) in &u.props {
            if let Some(m) = self.models.iter_mut().find(|m| m.id == *id) {
                (m.acc_pos, m.acc_rot, m.acc_scale, m.acc_opacity, m.visible) = (k.pos, k.rot, k.scale, k.opacity, k.visible);
                m.prop_edited = true;
            }
        }
        // no re-evaluation from scratch: the next update applies these as it does every frame
        // (a forced one would reset the physics and drop the props' edits)
    }

    /// The camera keys (and the camera's modifiers) at `frame`, None without camera keys.
    pub fn keyed_camera_at(&self, frame: f32) -> Option<CameraState> {
        let mut k = self.camera_motion.eval_camera(frame)?;
        if let Some(d) = self.cam_mod_cache.delta(frame) {
            crate::modifiers::apply_camera(&mut k, &d);
        }
        Some(CameraState::from_key(&k))
    }

    /// Put edits taken by `take_unkeyed` back, on the frame they were made on.
    pub fn put_unkeyed(&mut self, u: Unkeyed) {
        if (u.frame - self.frame).abs() > 0.0001 {
            self.seek_rev += 1;
        }
        self.frame = u.frame;
        self.restore_unkeyed(&u);
        self.last_eval_frame = -1.0;
    }

    /// Start playing (from the start when at the end). Unregistered edits would freeze what
    /// they touch for the whole playback, so they're dropped: true when there were some.
    pub fn start_playback(&mut self) -> bool {
        if self.frame >= self.play_end as f32 {
            self.set_frame(self.play_start as f32);
        }
        self.playing = true;
        self.discard_unkeyed()
    }

    /// Advance and evaluate everything. `dt` is wall-clock time since last update.
    pub fn update(&mut self, dt: f32) {
        self.mods_clock += dt;
        self.still_step = dt.clamp(1.0 / 240.0, 1.0 / 20.0);
        if self.playing {
            let mut f = self.frame + dt * self.fps * self.speed.clamp(0.05, 4.0);
            if f > self.play_end as f32 {
                if self.loop_play {
                    f = self.play_start as f32;
                    self.last_eval_frame = -1.0;
                    self.seek_rev += 1;
                    // edits made while playing don't survive the loop either
                    self.discard_unkeyed();
                } else {
                    f = self.play_end as f32;
                    self.playing = false;
                }
            }
            self.frame = f;
        }
        self.evaluate();
    }

    /// The user is scrubbing the playhead (ruler drag, frame box drag, arrow keys held). Meanwhile
    /// a jump puts the physics at the pose without the settle steps (hair follows the bones), so
    /// scrubbing stays quick; when it ends, the final frame settles once.
    pub fn set_scrubbing(&mut self, on: bool) {
        if self.scrubbing && !on && self.scrub_unsettled {
            self.last_eval_frame = -1.0;
            self.scrub_unsettled = false;
        }
        self.scrubbing = on;
    }

    /// The pose, camera and light shown are the playhead's (evaluated since it last moved).
    pub fn evaluated_now(&self) -> bool {
        self.last_eval_frame == self.frame
    }

    pub fn evaluate(&mut self) {
        let frame = self.frame;
        let jumped = !self.playing && (frame - self.last_eval_frame).abs() > 1.5 || self.last_eval_frame < 0.0;
        let step = if jumped { None } else { Some(((frame - self.last_eval_frame).abs() / self.fps).clamp(1.0 / 240.0, 1.0 / 20.0)) };
        let physics = self.stage.physics;
        let while_playing = self.stage.physics_while_playing || std::mem::take(&mut self.hold_physics);
        let substeps = self.stage.physics_substeps;
        let mut cfg = self.physics_cfg.clone();
        if jumped && self.scrubbing {
            cfg.settle_steps = 0;
            self.scrub_unsettled = true;
        }
        let fps = self.fps.max(1.0);
        self.refresh_modifiers();
        let still = (frame - self.last_eval_frame).abs() < 1e-4 && !self.playing;
        if !still {
            // the playhead moved: the self-shadow keys (if any) switch the self shadow and its
            // range; a change made by hand holds until then
            if let Some(k) = self.camera_motion.eval_shadow(frame) {
                self.stage.self_shadow = k.mode != 0;
                if k.mode != 0 {
                    self.stage.shadow_distance = crate::motion::shadow_range(k.distance);
                }
            }
            // the playhead moved: hand edits of keyed props give way to their keys
            for m in &mut self.models {
                m.prop_edited = false;
            }
        }
        // Each object after what it follows now (models before the props on them, a model
        // before one holding its hand); props after models as before.
        let ids: Vec<u64> = self.models.iter().map(|m| m.id).collect();
        let deps: Vec<Vec<usize>> = self
            .models
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let mut d: Vec<usize> = m.attach_tracks.iter().filter_map(|t| t.at(frame)?.to).filter_map(|(pid, _)| ids.iter().position(|x| *x == pid)).filter(|&j| j != i).collect();
                if m.is_accessory() {
                    d.extend((0..ids.len()).filter(|&j| j != i && !self.models[j].is_accessory()));
                }
                d
            })
            .collect();
        for i in crate::attach::eval_order(&deps) {
            // the world frame of what a key follows (the world itself when nothing)
            let target = |to: Option<(u64, usize)>| -> Mat4 {
                to.and_then(|(pid, bi)| self.models.iter().find(|x| x.id == pid).and_then(|p| p.skel.states.get(bi).map(|s| p.world * s.global))).unwrap_or(Mat4::IDENTITY)
            };
            let m = &self.models[i];
            let whole = crate::attach::whole(&m.attach_tracks).and_then(|t| t.at(frame)).map(|k| (k.to, target(k.to) * k.offset));
            let bones: Vec<(usize, Mat4)> = m.attach_tracks.iter().filter_map(|t| Some((t.bone?, t.at(frame)?))).map(|(b, k)| (b, target(k.to) * k.offset)).collect();
            let m = &mut self.models[i];
            m.attach = whole.and_then(|w| w.0);
            let parent = whole.map_or(Mat4::IDENTITY, |w| w.1);
            if m.is_accessory() {
                if !m.prop_edited {
                    if let Some(k) = crate::attach::eval_prop(&m.prop_keys, frame) {
                        (m.acc_pos, m.acc_rot, m.acc_scale, m.acc_opacity, m.visible) = (k.pos, k.rot, k.scale, k.opacity, k.visible);
                    }
                }
                m.world = parent * crate::attach::prop_local(m.acc_pos, m.acc_rot, m.acc_scale);
                m.evaluate(frame, step, false, &cfg, frame / fps);
            } else {
                m.world = parent;
                // single bones following another model: their parent frame, in model space
                let inv = m.world.inverse();
                for o in m.skel.parent_override.iter_mut() {
                    *o = None;
                }
                for (b, w) in bones {
                    if let Some(o) = m.skel.parent_override.get_mut(b) {
                        *o = Some(inv * w);
                    }
                }
                if let Some(p) = m.physics.as_mut() {
                    p.substeps = substeps;
                }
                // When paused on the same frame, keep simulating gently so hair settles while posing.
                let s = if still { Some(self.still_step) } else { step };
                // "While playing": no simulation while paused on a frame
                m.physics_hold = while_playing && still;
                m.evaluate(frame, s, physics, &cfg, frame / fps);
            }
        }
        if self.camera_follows_motion && !self.camera_edited && !self.view_free {
            if let Some(c) = self.keyed_camera_at(frame) {
                self.camera = c;
            }
        }
        if !self.light_edited {
            if let Some((c, d)) = self.camera_motion.eval_light(frame) {
                self.light.color = c;
                self.light.direction = d;
            }
        }
        self.last_eval_frame = frame;
    }

    /// Last frame the modifier results are kept for (past it, the last one holds).
    pub fn modifier_end(&self) -> u32 {
        self.end_frame().max(self.play_end) + 30
    }

    /// Bring every modifier cache up to date (cheap when nothing changed).
    pub fn refresh_modifiers(&mut self) {
        let check = self.mods_check || self.mods_clock >= 1.0;
        if check {
            self.mods_check = false;
            self.mods_clock = 0.0;
        }
        let end = self.modifier_end();
        let fps = self.fps.max(1.0);
        let bypass = self.mods_bypass;
        for m in self.models.iter_mut().filter(|m| !m.is_accessory()) {
            m.mod_cache.refresh(&m.motion, &m.data, &m.physics_bones, fps, end, check);
            let off = bypass == Some(Bypass::Model(m.id));
            m.mod_cache.bypass = off;
            // the other layers' modifiers
            if m.layers.len() > 1 {
                m.layer_caches.resize_with(m.layers.len(), Default::default);
                for li in 0..m.layers.len() {
                    if li != m.active_layer {
                        let (layers, caches) = (&m.layers, &mut m.layer_caches);
                        caches[li].refresh(&layers[li].motion, &m.data, &m.physics_bones, fps, end, check);
                        caches[li].bypass = off;
                    }
                }
            }
        }
        self.cam_mod_cache.refresh(&self.camera_motion, fps, end, check);
        self.cam_mod_cache.bypass = bypass == Some(Bypass::Camera);
    }

    pub fn force_reset_physics(&mut self) {
        self.last_eval_frame = -1.0;
    }

    pub fn load_path(&mut self, path: &Path) -> Result<String, String> {
        let r = self.load_path_inner(path);
        if r.is_ok() && matches!(formats::kind_of(path), FileKind::Motion | FileKind::OwnMotion | FileKind::Pose | FileKind::Audio) && !self.sources.iter().any(|p| p == path) {
            self.sources.push(path.to_path_buf());
        }
        r
    }

    fn load_path_inner(&mut self, path: &Path) -> Result<String, String> {
        let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if data.is_empty() {
            return Err(format!("{}: this file is empty (0 bytes), so there is nothing to load. Download it again?", path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
        }
        let fname = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        match formats::kind_of(path) {
            FileKind::Model => {
                let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                let mut m = if ext == "pmd" { formats::pmd::read(&data)? } else { formats::pmx::read(&data)? };
                m.path = Some(path.to_path_buf());
                let mut msg = format!(
                    "Loaded model “{}”: {} vertices, {} bones, {} morphs, {} rigid bodies",
                    m.name,
                    m.vertices.len(),
                    m.bones.len(),
                    m.morphs.len(),
                    m.rigid_bodies.len()
                );
                // a damaged file: say so once (the details stay on the ⚠ by its name)
                let n = m.repair_count();
                if n > 0 {
                    msg = format!("{msg} · ⚠ {n} broken link{} in this model {} repaired automatically; it may move differently from the original", if n == 1 { "" } else { "s" }, if n == 1 { "was" } else { "were" });
                }
                let i = self.add_model(m);
                // Apply this model's saved physics tweaks (the model file is never changed).
                self.models[i].file_key = Some(crate::phystune::fingerprint(&data));
                if self.models[i].load_physics_preset() {
                    self.last_eval_frame = -1.0;
                    return Ok(format!("{msg} · your physics tweaks for it were applied"));
                }
                Ok(msg)
            }
            FileKind::Accessory => {
                let read = formats::xfile::read(&data);
                // an MME effect controller: say so (with a built-in effect to use) instead of
                // loading its little handle mesh
                if let Some(msg) = formats::mme::controller_message(path, read.as_ref().ok().map(|m| m.vertices.len())) {
                    return Err(msg);
                }
                let mut m = read?;
                m.name = fname.clone();
                m.path = Some(path.to_path_buf());
                self.add_model(m);
                Ok(format!("Loaded accessory {fname}"))
            }
            FileKind::Motion | FileKind::OwnMotion => {
                let mut file = crate::layerops::parse_motion_file(path, &data)?;
                let keys = file.key_count();
                if file.layers.is_empty() && file.base.is_camera_motion() {
                    let motion = file.base;
                    self.camera_motion.merge(&motion, 0);
                    // the camera's modifiers come back with it (.hmo)
                    if !motion.modifiers.is_empty() {
                        self.camera_motion.modifiers = motion.modifiers;
                        self.mods_check = true;
                    }
                    self.camera_follows_motion = true;
                    self.force_reset_physics();
                    self.play_end = self.play_end.max(self.end_frame());
                    return Ok(format!("Loaded camera/light motion {fname} ({keys} keys)"));
                }
                let Some(sel) = self.selected.filter(|&i| !self.models[i].is_accessory()) else {
                    return Err("Select a model first, then load the motion onto it.".into());
                };
                let m = &mut self.models[sel];
                if !m.motion_files.iter().any(|p| p == path) {
                    m.motion_files.push(path.to_path_buf());
                }
                // a .hmo with layers and modifiers onto a model with no motion: as it was saved
                if file.v3 && m.key_count_all() == 0 && !m.layered() && m.motion.modifiers.is_empty() {
                    file.fit_to_model(&m.data);
                    let cam = file.take_camera_keys();
                    let n = file.layers.len().max(1);
                    crate::project::apply_layers(m, file.base, &file.layers, file.active);
                    if let Some(cam) = cam {
                        self.camera_motion.merge(&cam, 0);
                    }
                    let name = self.models[sel].data.name.clone();
                    self.mods_check = true;
                    self.force_reset_physics();
                    self.play_end = self.play_end.max(self.end_frame());
                    let layers = if n > 1 { format!("{n} layers, ") } else { String::new() };
                    return Ok(format!("Applied motion {fname} to “{name}”: {layers}{keys} keys"));
                }
                let mut motion = file.base;
                motion.fit_to_model(&m.data);
                let matched = motion.bones.keys().filter(|n| m.data.bone_index(n).is_some()).count();
                let total = motion.bones.len();
                // camera, light and self-shadow keys belong to the camera
                let cam = (!motion.camera.is_empty() || !motion.light.is_empty() || !motion.shadow.is_empty())
                    .then(|| Motion { camera: std::mem::take(&mut motion.camera), light: std::mem::take(&mut motion.light), shadow: std::mem::take(&mut motion.shadow), ..Default::default() });
                m.motion.merge_owned(motion, 0);
                if let Some(cam) = cam {
                    self.camera_motion.merge(&cam, 0);
                }
                let name = m.data.name.clone();
                self.force_reset_physics();
                self.play_end = self.play_end.max(self.end_frame());
                Ok(format!("Applied motion {fname} to “{name}”: {keys} keys, {matched}/{total} bones matched"))
            }
            FileKind::Pose => {
                let pose = formats::vpd::read(&data)?;
                let Some(sel) = self.selected else { return Err("Select a model first".into()) };
                let m = &mut self.models[sel];
                let mut n = 0;
                for (name, t, r) in &pose.bones {
                    if let Some(i) = m.data.bone_index(name) {
                        m.pose_edit.insert(i, (*t, *r));
                        n += 1;
                    }
                }
                for (name, w) in &pose.morphs {
                    if let Some(i) = m.data.morph_index(name) {
                        m.morph_edit.insert(i, *w);
                    }
                }
                Ok(format!("Applied pose {fname} ({n} bones). Register keys to keep it."))
            }
            FileKind::Audio => {
                let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                // only WAV is decoded: other songs loaded as 0 seconds and played silent
                if ext != "wav" {
                    return Err(format!("{fname}: only WAV songs can be played for now. Convert it to WAV (any audio editor, or ffmpeg -i song.{ext} song.wav)"));
                }
                let info = formats::wav::read(&data)?;
                let dur = info.duration;
                // Replacing the song keeps its volume and start frame.
                let (offset_frames, volume, muted) = self.audio.as_ref().map(|a| (a.offset_frames, a.volume, a.muted)).unwrap_or((0, 1.0, false));
                self.audio = Some(AudioTrack { path: path.to_path_buf(), info, offset_frames, volume, muted });
                self.play_end = self.play_end.max((dur * self.fps) as u32);
                Ok(format!("Loaded audio {fname} ({dur:.1} s)"))
            }
            _ => Err(format!("{fname}: this file type can't be opened here")),
        }
    }
}

/// Bones moved by physics (not just following their bone).
pub fn physics_bone_flags(data: &ModelData) -> Vec<bool> {
    let mut v = vec![false; data.bones.len()];
    for rb in &data.rigid_bodies {
        if rb.mode != crate::model::RigidMode::FollowBone && rb.bone >= 0 && (rb.bone as usize) < v.len() {
            v[rb.bone as usize] = true;
        }
    }
    v
}

/// Does "Play WAV with frame" play a slice of the song now? Only for a playhead move the user
/// made (`Scene::scrub_pending`), while stopped, with the option on.
pub fn scrub_snippet_due(user_moved: bool, playing: bool, scrub_on: bool) -> bool {
    user_moved && !playing && scrub_on
}

/// Whose modifiers Compare switches off: one model (by id, all its layers) or the camera.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bypass {
    Model(u64),
    Camera,
}

#[cfg(test)]
mod scrub_tests {
    use super::{Bypass, CameraState, Scene};
    use glam::Vec3;

    #[test]
    fn the_camera_keeps_its_look_through_distance_zero() {
        // If this fails, an MMD camera motion that moves through its target (distance 0 or more)
        // turns the picture round 180 degrees, or blanks it at exactly 0.
        for rot in [Vec3::ZERO, Vec3::new(0.3, -0.8, 0.2)] {
            let look = |d: f32| {
                let c = CameraState { rot, distance: d, ..Default::default() };
                assert!(c.view().is_finite(), "distance {d}");
                // the target sits `-d` ahead of the eye
                assert!((c.view().transform_point3(c.target).z - d).abs() < 1e-3, "distance {d}");
                c.view().inverse().transform_vector3(Vec3::NEG_Z)
            };
            let want = look(-42.0);
            for d in [-1.0, -0.01, 0.0, 0.01, 2.4] {
                assert!(look(d).distance(want) < 1e-4, "distance {d}: {:?}", look(d));
            }
        }
    }

    #[test]
    fn opening_a_project_keeps_an_attachment_to_a_bone_the_model_no_longer_has() {
        // If this fails, a prop attached to a bone of a model whose file has fewer bones now is
        // let go when the project opens, and saving loses where it was attached.
        let mut s = Scene::new();
        s.models.clear();
        let a = s.add_model(crate::model::ModelData::default());
        let b = s.add_model(crate::model::ModelData::default());
        let ida = s.models[a].id;
        s.models[b].set_attach(Some((ida, 40)));
        assert!(s.drop_attach_loops().is_empty());
        assert_eq!(s.models[b].attach, Some((ida, 40)));
    }

    #[test]
    fn compare_switches_off_only_the_owner_it_is_on() {
        // If this fails, Compare in one model's (or the camera's) Modifiers tab also switches
        // off the other models' or the camera's modifiers.
        let mut s = Scene::new();
        s.models.clear();
        let a = s.add_model(crate::model::ModelData::default());
        let b = s.add_model(crate::model::ModelData::default());
        let (ida, idb) = (s.models[a].id, s.models[b].id);
        let off = |s: &Scene| (s.models[a].mod_cache.bypass, s.models[b].mod_cache.bypass, s.cam_mod_cache.bypass);
        s.mods_bypass = Some(Bypass::Model(ida));
        s.refresh_modifiers();
        assert_eq!(off(&s), (true, false, false), "model A's Compare: only A");
        s.mods_bypass = Some(Bypass::Model(idb));
        s.refresh_modifiers();
        assert_eq!(off(&s), (false, true, false), "model B's Compare: only B");
        s.mods_bypass = Some(Bypass::Camera);
        s.refresh_modifiers();
        assert_eq!(off(&s), (false, false, true), "the camera's Compare: only the camera");
        s.mods_bypass = None;
        s.refresh_modifiers();
        assert_eq!(off(&s), (false, false, false));
    }

    #[test]
    fn letting_go_of_a_scrub_settles_the_physics_once_and_only_after_a_jump() {
        // If this fails, scrubbing settles the physics on every jump again (slow), or letting
        // go leaves the hair unsettled, or a scrub with no jump (arrow keys) snaps the physics.
        let mut s = Scene::new();
        s.set_frame(0.0);
        s.evaluate();
        s.set_scrubbing(true);
        s.set_frame(1.0);
        s.evaluate();
        s.set_scrubbing(false);
        assert_eq!(s.last_eval_frame, 1.0, "one-frame steps aren't jumps: nothing to settle");
        s.set_scrubbing(true);
        s.set_frame(40.0);
        s.evaluate();
        assert!(s.scrub_unsettled, "a jump while scrubbing skips the settle");
        s.set_scrubbing(true);
        assert_eq!(s.last_eval_frame, 40.0, "still scrubbing: no settle yet");
        s.set_scrubbing(false);
        assert!(s.last_eval_frame < 0.0, "letting go asks for one settle");
        s.evaluate();
        s.set_scrubbing(false);
        assert_eq!(s.last_eval_frame, 40.0, "and only one");
    }
}
