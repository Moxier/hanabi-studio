//! The studio's own project format (.hproj, JSON). It references model/audio files by path
//! and stores motions, effects and grading inline.

use crate::effects::EffectGraph;
use crate::grade::ColorGrade;
use crate::motion::Motion;
use crate::scene::Scene;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize)]
pub struct ProjModel {
    pub path: Option<PathBuf>,
    pub demo: bool,
    #[serde(with = "crate::motionbin")]
    pub motion: Motion,
    pub visible: bool,
    pub physics: bool,
    pub edge_width: f32,
    /// Casts shadows (older projects: on).
    #[serde(default = "yes")]
    pub casts_shadow: bool,
    /// Parts set apart from the model file (hidden everywhere, own shadow setting), by index and
    /// name (older projects: none).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<ProjPart>,
    pub attach: Option<(usize, String)>,
    pub acc_pos: Vec3,
    pub acc_rot: Vec3,
    pub acc_scale: f32,
    pub acc_opacity: f32,
    /// Index into `Project::groups`.
    #[serde(default)]
    pub group: Option<usize>,
    /// The name shown in the scene, when it was renamed (the model file keeps its own name).
    #[serde(default)]
    pub name: Option<String>,
    /// The physics tweaks this project uses for the model (they win over the preset library).
    /// Missing in older projects, which then use the library as before.
    #[serde(default)]
    pub physics_tweaks: Option<crate::phystune::PhysicsTweaks>,
    /// Live motion modifiers (Smooth, Noise…). The motion field above holds the keys only.
    #[serde(default)]
    pub modifiers: Vec<crate::modifiers::Modifier>,
    /// Motion layers. The Base layer's keys and modifiers are `motion` and `modifiers` above
    /// (so older versions still open the Base); its entry here holds only its settings.
    /// Missing in older projects: they open with one Base layer.
    #[serde(default)]
    pub layers: Vec<ProjLayer>,
    #[serde(default)]
    pub active_layer: usize,
    /// Where the file is from the project's folder (with "/"), so a project moved together with
    /// its files still finds them. Missing in older projects, which use `path` only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rel_path: Option<String>,
    /// Attach keys: what the object (or one of its bones) follows over time. Missing in older
    /// projects, which use `attach` (one attach for the whole song).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attach_keys: Vec<ProjAttachTrack>,
    /// Prop keys (placement, opacity, visible).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub prop_keys: Vec<crate::attach::PropKey>,
}

/// One attach track as saved: the object's own bone by name (None: the whole object).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ProjAttachTrack {
    pub bone: Option<String>,
    pub keys: Vec<ProjAttachKey>,
}

/// One attach key as saved: the target by its place in `models` and the bone by name.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ProjAttachKey {
    pub frame: u32,
    pub to: Option<(usize, String)>,
    pub offset: [f32; 16],
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ProjLayer {
    pub name: String,
    #[serde(with = "crate::motionbin")]
    pub motion: Motion,
    #[serde(default)]
    pub modifiers: Vec<crate::modifiers::Modifier>,
    pub blend: crate::layers::Blend,
    pub weight: f32,
    #[serde(default)]
    pub mute: bool,
    #[serde(default)]
    pub solo: bool,
    #[serde(default)]
    pub lock: bool,
    #[serde(default)]
    pub mask: Option<Vec<String>>,
}

impl ProjLayer {
    pub fn of(m: &crate::scene::ModelInstance, i: usize) -> Self {
        let l = &m.layers[i];
        let mo = m.layer_motion(i);
        // the Base's keys are stored in ProjModel::motion
        let motion = if i == 0 { Motion::default() } else { Motion { modifiers: Vec::new(), ..mo.clone() } };
        Self { name: l.name.clone(), motion, modifiers: if i == 0 { Vec::new() } else { mo.modifiers.clone() }, blend: l.blend, weight: l.weight, mute: l.mute, solo: l.solo, lock: l.lock, mask: l.mask.clone() }
    }
    pub fn to_layer(&self) -> crate::layers::MotionLayer {
        let mut l = crate::layers::MotionLayer::new(&self.name, self.blend);
        l.motion = Motion { modifiers: self.modifiers.clone(), ..self.motion.clone() };
        l.weight = self.weight;
        l.mute = self.mute;
        l.solo = self.solo;
        l.lock = self.lock;
        l.mask = self.mask.clone();
        l
    }
}

/// One part's settings in the project file: its index and name (so a changed model file finds
/// it by name), hidden everywhere and its shadow setting.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ProjPart {
    pub index: usize,
    pub name: String,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub casts_shadow: crate::scene::PartShadow,
}

/// The parts of `m` set apart from the model file, for saving.
fn parts_of(m: &crate::scene::ModelInstance) -> Vec<ProjPart> {
    (0..m.data.materials.len())
        .filter(|&mi| m.part(mi) != Default::default())
        .map(|mi| ProjPart { index: mi, name: m.data.materials[mi].name.clone(), hidden: m.part(mi).hidden, casts_shadow: m.part(mi).shadow })
        .collect()
}

/// Put saved part settings back on `m`: by index when the name still matches there, else by
/// name when exactly one part has it, else dropped (never on the wrong part).
pub fn apply_parts(m: &mut crate::scene::ModelInstance, parts: &[ProjPart]) {
    m.parts.clear();
    for p in parts {
        let mats = &m.data.materials;
        let at = if mats.get(p.index).is_some_and(|x| x.name == p.name) {
            Some(p.index)
        } else {
            let mut same = mats.iter().enumerate().filter(|(_, x)| x.name == p.name).map(|(i, _)| i);
            match (same.next(), same.next()) {
                (Some(i), None) => Some(i),
                _ => None,
            }
        };
        if let Some(i) = at {
            m.set_part(i, crate::scene::PartFlags { hidden: p.hidden, shadow: p.casts_shadow });
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ProjGroup {
    pub name: String,
    pub parent: Option<usize>,
    pub visible: bool,
    pub open: bool,
}

/// What an attachment points at: a loaded model (by id) or a missing one (by its placeholder id).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachTarget {
    Model(u64),
    Missing(u64),
}

/// A model or prop the project uses whose file couldn't be loaded when it opened. Its entry in
/// the project file is kept exactly as read; saving writes it back unchanged (only its place in
/// the list, its attach index and its group index are worked out again, and they come out the
/// same unless other models or groups were removed). It isn't drawn and can't be edited until
/// its file is found again.
#[derive(Clone, Debug)]
pub struct MissingModel {
    /// Placeholder id (for the Scene list and attachments).
    pub id: u64,
    /// The model's entry, exactly as in the project file.
    pub entry: serde_json::Value,
    /// Its place in the project's list of models.
    pub slot: usize,
    /// Where the file was last (as saved).
    pub path: Option<PathBuf>,
    /// A prop (.x) rather than a model.
    pub accessory: bool,
    /// What it was attached to (worked out from its attach index), and the bone.
    pub attach_to: Option<(AttachTarget, String)>,
    pub group: Option<u64>,
    /// Why it couldn't be loaded (file not found, or the reader's message).
    pub reason: String,
    /// The folder of the project file it was opened from (its saved relative path starts there).
    pub base: Option<PathBuf>,
}

impl MissingModel {
    /// The name shown for it: the renamed name, or the file name.
    pub fn label(&self) -> String {
        self.entry.get("name").and_then(|v| v.as_str()).filter(|n| !n.trim().is_empty()).map(str::to_string).or_else(|| self.path.as_ref().and_then(|p| p.file_name()).map(|n| crate::findfile::display_name(n))).unwrap_or_else(|| "Model".into())
    }
}

/// The song, when its file couldn't be loaded: kept as saved and written back unchanged.
#[derive(Clone, Debug, PartialEq)]
pub struct MissingAudio {
    pub path: PathBuf,
    pub offset: i32,
    pub volume: f32,
    pub muted: bool,
    /// Its saved relative path, and the folder of the project file it was opened from.
    pub rel: Option<String>,
    pub base: Option<PathBuf>,
}

/// `target` as seen from the folder `dir`, with "/" (so it reads the same on every system).
/// None when they share nothing but the drive or root, where a relative path wouldn't help.
pub fn relative_path(dir: &std::path::Path, target: &std::path::Path) -> Option<String> {
    use std::path::Component;
    if !dir.is_absolute() || !target.is_absolute() {
        return None;
    }
    let a: Vec<Component> = dir.components().collect();
    let b: Vec<Component> = target.components().collect();
    if a.iter().chain(&b).any(|c| matches!(c, Component::ParentDir)) {
        return None;
    }
    let common = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    if !a[..common].iter().any(|c| matches!(c, Component::Normal(_))) || common == b.len() {
        return None;
    }
    let mut parts: Vec<String> = vec!["..".to_string(); a.len() - common];
    for c in &b[common..] {
        parts.push(c.as_os_str().to_str()?.to_string());
    }
    Some(parts.join("/"))
}

/// A relative path saved by `relative_path`, from the folder `dir`.
pub fn join_relative(dir: &std::path::Path, rel: &str) -> PathBuf {
    let mut p = dir.to_path_buf();
    for part in rel.split(['/', '\\']).filter(|s| !s.is_empty() && *s != ".") {
        if part == ".." {
            p.pop();
        } else {
            p.push(part);
        }
    }
    p
}

/// Where a file the project uses is on this computer now: its place relative to the project
/// (a project moved together with its files), then where it was saved, then a file of the same
/// name in the project's folder or below it, only when exactly one is there. None: not found.
pub fn locate_file(saved: &std::path::Path, rel: Option<&str>, project_dir: Option<&std::path::Path>) -> Option<PathBuf> {
    if let (Some(r), Some(d)) = (rel, project_dir) {
        let p = join_relative(d, r);
        if p.is_file() {
            return Some(p);
        }
    }
    if saved.is_file() {
        return Some(saved.to_path_buf());
    }
    let dir = project_dir?;
    let name = saved.file_name()?.to_str()?;
    let mut found = crate::findfile::find_named(dir, name, 4, 4000);
    (found.len() == 1).then(|| found.remove(0))
}

/// Picture settings that change the rendered image.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Picture {
    pub self_shadow: bool,
    pub ground_shadow: bool,
    pub shadow_distance: f32,
    pub edges: bool,
    pub msaa: bool,
    pub shadow_quality: crate::quality::ShadowQuality,
}

impl Default for Picture {
    fn default() -> Self {
        Self::of(&crate::scene::StageSettings::default())
    }
}

impl Picture {
    pub fn of(s: &crate::scene::StageSettings) -> Self {
        Self { self_shadow: s.self_shadow, ground_shadow: s.ground_shadow, shadow_distance: s.shadow_distance, edges: s.edges, msaa: s.msaa, shadow_quality: s.shadow_quality.clone() }
    }
    pub fn apply(&self, s: &mut crate::scene::StageSettings) {
        s.self_shadow = self.self_shadow;
        s.ground_shadow = self.ground_shadow;
        s.shadow_distance = if self.shadow_distance.is_finite() { self.shadow_distance.clamp(10.0, 300.0) } else { 60.0 };
        s.edges = self.edges;
        s.msaa = self.msaa;
        let mut q = self.shadow_quality.clone();
        q.mode = q.mode.min(crate::quality::MODES.len() - 1);
        q.softness = if q.softness.is_finite() { q.softness.clamp(0.0, 1.0) } else { 0.5 };
        s.shadow_quality = q;
    }
}

/// The project version written on save. 3 (2026-12): also marks that the physics engine
/// settings were saved after "Flexible" locked joints became the default, so an older file
/// holding exactly the old ("Rigid") values held them only because they were the default.
/// 4 (2026-12): picture quality without ceilings (refinement samples, Custom shadow maps up to
/// 16384); older files read with the defaults, which draw as before.
/// 5 (2026-12): per object Casts shadows, and per part hidden everywhere / own shadow setting;
/// older files open with everything shown and shadows as the model files say.
pub const PROJECT_VERSION: u32 = 5;

#[derive(Serialize, Deserialize)]
pub struct Project {
    pub format: String,
    /// See `PROJECT_VERSION`.
    pub version: u32,
    pub models: Vec<ProjModel>,
    #[serde(with = "crate::motionbin")]
    pub camera_motion: Motion,
    pub effects: EffectGraph,
    pub grade: ColorGrade,
    pub audio: Option<(PathBuf, i32)>,
    pub fps: f32,
    pub range: (u32, u32),
    pub background: [f32; 3],
    pub light: (Vec3, Vec3),
    #[serde(default)]
    pub physics: crate::physics::PhysicsCfg,
    /// Motion, pose and song files used (for the credits list).
    #[serde(default)]
    pub sources: Vec<PathBuf>,
    #[serde(default)]
    pub groups: Vec<ProjGroup>,
    #[serde(default = "one")]
    pub audio_volume: f32,
    #[serde(default)]
    pub audio_muted: bool,
    /// Where the playhead was.
    #[serde(default)]
    pub frame: f32,
    #[serde(default)]
    pub markers: Vec<crate::scene::Marker>,
    /// Extra lights (older projects kept them in `effects.lights`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lights: Vec<crate::lightobj::ProjLight>,
    #[serde(default)]
    pub bpm: f32,
    #[serde(default)]
    pub beat_offset: f32,
    // Added later: missing in older projects, which then open with the defaults.
    /// Render settings; the save location is relative to the project (with "/") when it's
    /// inside the project's folder.
    #[serde(default)]
    pub render: Option<crate::export::RenderSettings>,
    /// The camera view when it isn't keyed.
    #[serde(default)]
    pub camera: Option<crate::scene::CameraState>,
    #[serde(default)]
    pub picture: Option<Picture>,
    #[serde(default)]
    pub physics_on: Option<bool>,
    /// Physics "While playing" (missing in older projects: on meant Always).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub physics_while_playing: bool,
    #[serde(default)]
    pub physics_substeps: Option<u32>,
    #[serde(default)]
    pub camera_follows_motion: Option<bool>,
    /// The camera's live modifiers.
    #[serde(default)]
    pub camera_modifiers: Vec<crate::modifiers::Modifier>,
    /// Where the song is from the project's folder (with "/"); see `ProjModel::rel_path`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_rel: Option<String>,
    /// The background picture / video (missing: older projects, which keep the colour).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrop: Option<crate::backdrop::Backdrop>,
    /// The draw order, as places in `models` (first drawn first). Missing in older projects
    /// and when it is the list's order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub draw_order: Vec<usize>,
    /// Where the background picture and video are from the project's folder (like `audio_rel`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrop_picture_rel: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrop_video_rel: Option<String>,
    /// Set by `load` when an older file's old-default locked joints were switched to Flexible
    /// (never saved).
    /// Who made the project, where it's from and its terms of use (for the credits list).
    #[serde(default, skip_serializing_if = "crate::effects::Credit::is_empty")]
    pub credit: crate::effects::Credit,
    #[serde(skip)]
    pub locked_joints_switched: bool,
    /// Set by `load` when the file's effects were from an older version and were converted:
    /// that version (never saved). See `keep_pre_upgrade_copy`.
    #[serde(skip)]
    pub effects_upgraded_from: Option<u32>,
}

/// The render save location as stored in a project: relative (with "/") when it's inside
/// the project's folder, otherwise as it is.
pub fn render_path_for_save(p: &std::path::Path, project_file: Option<&std::path::Path>) -> PathBuf {
    if let Some(dir) = project_file.and_then(|f| f.parent()).filter(|d| !d.as_os_str().is_empty()) {
        if let Ok(rel) = p.strip_prefix(dir) {
            let parts: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect();
            if !parts.is_empty() {
                return PathBuf::from(parts.join("/"));
            }
        }
    }
    p.to_path_buf()
}

/// Where a project's video goes on this computer: a relative location is taken from the
/// project's folder; an absolute one whose folder doesn't exist here falls back to the project
/// folder (with a note for the status line).
pub fn render_path_on_load(stored: &std::path::Path, project_file: &std::path::Path) -> (PathBuf, Option<String>) {
    let dir = project_file.parent().map(|d| d.to_path_buf()).unwrap_or_default();
    let text = stored.to_string_lossy().to_string();
    let looks_absolute = stored.is_absolute() || text.starts_with('/') || text.starts_with('\\') || text.chars().nth(1) == Some(':');
    if !looks_absolute {
        let mut p = dir.clone();
        for part in text.split(['/', '\\']).filter(|s| !s.is_empty() && *s != ".") {
            p.push(part);
        }
        return (p, None);
    }
    if stored.parent().map(|d| d.is_dir()).unwrap_or(false) {
        return (stored.to_path_buf(), None);
    }
    let name = text.rsplit(['/', '\\']).next().filter(|s| !s.is_empty()).unwrap_or("hanabi_render.mp4").to_string();
    let parent = text.rsplit_once(['/', '\\']).map(|(a, _)| a.to_string()).unwrap_or_default();
    (dir.join(&name), Some(format!("The video's save folder ({parent}) isn't on this computer, so it will be saved in the project's folder.")))
}

fn yes() -> bool {
    true
}

fn one() -> f32 {
    1.0
}

pub fn save(scene: &Scene, effects: &EffectGraph, grade: &ColorGrade, render: &crate::export::RenderSettings, project_file: Option<&std::path::Path>) -> Result<String, String> {
    // The list of models: the loaded ones in scene order, with each missing one put back at its
    // place in the list (so the file's order stays as it was when nothing else changed).
    enum Slot {
        Loaded(usize),
        Missing(usize),
    }
    // relative paths are worked out from the project's folder (none for an untitled backup)
    let abs_file = project_file.map(|f| std::path::absolute(f).unwrap_or_else(|_| f.to_path_buf()));
    let project_dir = abs_file.as_deref().and_then(|f| f.parent()).filter(|d| d.is_absolute());
    let mut order: Vec<Slot> = (0..scene.models.len()).map(Slot::Loaded).collect();
    let mut missing: Vec<usize> = (0..scene.missing_models.len()).collect();
    missing.sort_by_key(|&k| scene.missing_models[k].slot);
    for k in missing {
        let at = scene.missing_models[k].slot.min(order.len());
        order.insert(at, Slot::Missing(k));
    }
    let index_of = |t: AttachTarget| -> Option<usize> {
        order.iter().position(|s| match (s, t) {
            (Slot::Loaded(i), AttachTarget::Model(id)) => scene.models[*i].id == id,
            (Slot::Missing(k), AttachTarget::Missing(id)) => scene.missing_models[*k].id == id,
            _ => false,
        })
    };
    let attach_of = |m: &crate::scene::ModelInstance| -> Option<(usize, String)> {
        // (older versions read this one attach: the whole object's first attach key)
        if let Some(k) = crate::attach::whole(&m.attach_tracks).and_then(|t| t.keys.first()) {
            if let Some((pid, b)) = k.to {
                let idx = scene.model_by_id(pid)?;
                return Some((index_of(AttachTarget::Model(pid))?, scene.models[idx].data.bones.get(b)?.name.clone()));
            }
            if let Some((mid, name)) = &k.missing {
                return Some((index_of(AttachTarget::Missing(*mid))?, name.clone()));
            }
            return None;
        }
        if let Some((id, b)) = m.attach {
            let idx = scene.model_by_id(id)?;
            return Some((index_of(AttachTarget::Model(id))?, scene.models[idx].data.bones.get(b)?.name.clone()));
        }
        // attached to a model whose file is missing
        let (_, mid, bone) = scene.pending_attach.iter().find(|p| p.0 == m.id)?;
        Some((index_of(AttachTarget::Missing(*mid))?, bone.clone()))
    };
    let loaded: Vec<ProjModel> = scene
        .models
        .iter()
        .map(|m| ProjModel {
            path: m.data.path.clone(),
            demo: m.data.path.is_none(),
            motion: m.layer_motion(0).clone(),
            visible: m.visible,
            physics: m.physics_enabled,
            edge_width: m.edge_width,
            casts_shadow: m.casts_shadow,
            parts: parts_of(m),
            attach: attach_of(m),
            acc_pos: m.acc_pos,
            acc_rot: m.acc_rot,
            acc_scale: m.acc_scale,
            acc_opacity: m.acc_opacity,
            group: m.group.and_then(|g| scene.group_index(g)),
            name: (m.data.name != m.orig_name).then(|| m.data.name.clone()),
            physics_tweaks: (!m.is_accessory()).then(|| m.phys_tweaks.clone()),
            modifiers: m.layer_motion(0).modifiers.clone(),
            layers: layers_of(m),
            active_layer: m.active_layer,
            rel_path: m.data.path.as_ref().and_then(|p| relative_path(project_dir?, p)),
            attach_keys: m
                .attach_tracks
                .iter()
                .filter(|t| !t.keys.is_empty())
                .map(|t| ProjAttachTrack {
                    bone: t.bone.and_then(|b| m.data.bones.get(b)).map(|b| b.name.clone()),
                    keys: t
                        .keys
                        .iter()
                        .map(|k| ProjAttachKey {
                            frame: k.frame,
                            to: match (&k.to, &k.missing) {
                                (Some((pid, bi)), _) => scene.model_by_id(*pid).and_then(|pi| Some((index_of(AttachTarget::Model(*pid))?, scene.models[pi].data.bones.get(*bi)?.name.clone()))),
                                (None, Some((mid, bone))) => index_of(AttachTarget::Missing(*mid)).map(|i| (i, bone.clone())),
                                _ => None,
                            },
                            offset: k.offset.to_cols_array(),
                        })
                        .collect(),
                })
                .collect(),
            prop_keys: m.prop_keys.clone(),
        })
        .collect();
    let mut models: Vec<serde_json::Value> = Vec::with_capacity(order.len());
    for s in &order {
        match s {
            Slot::Loaded(i) => models.push(serde_json::to_value(&loaded[*i]).map_err(|e| e.to_string())?),
            Slot::Missing(k) => {
                // the saved entry, exactly as read; only its links to other models and groups
                // are worked out again for where things are now
                let mm = &scene.missing_models[*k];
                let mut e = mm.entry.clone();
                if let Some(obj) = e.as_object_mut() {
                    if let Some((t, bone)) = &mm.attach_to {
                        obj.insert("attach".into(), match index_of(*t) {
                            Some(i) => serde_json::json!([i, bone]),
                            None => serde_json::Value::Null,
                        });
                    }
                    if obj.get("group").is_some_and(|g| !g.is_null()) || mm.group.is_some() {
                        obj.insert("group".into(), mm.group.and_then(|g| scene.group_index(g)).map(|i| serde_json::json!(i)).unwrap_or(serde_json::Value::Null));
                    }
                    let old = obj.get("rel_path").and_then(|v| v.as_str()).map(str::to_string);
                    if let Some(r) = missing_rel(old.as_deref(), mm.path.as_deref(), mm.base.as_deref(), project_dir) {
                        obj.insert("rel_path".into(), serde_json::json!(r));
                    }
                }
                models.push(e);
            }
        }
    }
    // a song whose file is missing is written back as it was saved
    let (audio, audio_rel) = match (&scene.audio, &scene.missing_audio) {
        (Some(a), _) => (Some((a.path.clone(), a.offset_frames, a.volume, a.muted)), project_dir.and_then(|d| relative_path(d, &a.path))),
        (None, Some(m)) => (Some((m.path.clone(), m.offset, m.volume, m.muted)), missing_rel(m.rel.as_deref(), Some(&m.path), m.base.as_deref(), project_dir).or_else(|| m.rel.clone())),
        (None, None) => (None, None),
    };
    let lights: Vec<crate::lightobj::ProjLight> = scene
        .lights
        .iter()
        .map(|l| {
            let attach = match (l.attach, &l.attach_missing) {
                (Some((mid, b)), _) => scene.model_by_id(mid).and_then(|i| Some((index_of(AttachTarget::Model(mid))?, scene.models[i].data.bones.get(b)?.name.clone()))),
                (None, Some((slot, bone))) => scene.missing_models.iter().find(|mm| mm.slot == *slot).and_then(|mm| index_of(AttachTarget::Missing(mm.id))).map(|i| (i, bone.clone())),
                _ => None,
            };
            crate::lightobj::ProjLight { light: l.light.clone(), shadows: l.shadows, group: l.group.and_then(|g| scene.group_index(g)), attach, keys: l.keys.clone() }
        })
        .collect();
    let mut p = Project {
        format: "hanabi-project".into(),
        version: PROJECT_VERSION,
        models: Vec::new(),
        camera_motion: scene.camera_motion.clone(),
        effects: effects.clone(),
        grade: grade.clone(),
        audio: audio.as_ref().map(|a| (a.0.clone(), a.1)),
        fps: scene.fps,
        range: (scene.play_start, scene.play_end),
        background: scene.stage.background,
        light: (scene.light.color, scene.light.direction),
        physics: scene.physics_cfg.clone(),
        sources: scene.sources.clone(),
        groups: scene
            .groups
            .iter()
            .map(|g| ProjGroup { name: g.name.clone(), parent: g.parent.and_then(|p| scene.group_index(p)), visible: g.visible, open: g.open })
            .collect(),
        audio_volume: audio.as_ref().map(|a| a.2).unwrap_or(1.0),
        audio_muted: audio.as_ref().map(|a| a.3).unwrap_or(false),
        frame: scene.frame,
        markers: scene.markers.clone(),
        lights,
        credit: scene.credit.clone(),
        bpm: scene.bpm,
        beat_offset: scene.beat_offset,
        render: Some(crate::export::RenderSettings { path: render_path_for_save(&render.path, project_file), ..render.clone() }),
        camera: Some(scene.camera.clone()),
        picture: Some(Picture::of(&scene.stage)),
        physics_on: Some(scene.stage.physics),
        physics_while_playing: scene.stage.physics_while_playing,
        physics_substeps: Some(scene.stage.physics_substeps),
        camera_follows_motion: Some(scene.camera_follows_motion),
        camera_modifiers: scene.camera_motion.modifiers.clone(),
        audio_rel,
        backdrop: (scene.stage.backdrop != crate::backdrop::Backdrop::default()).then(|| scene.stage.backdrop.clone()),
        backdrop_picture_rel: scene.stage.backdrop.picture.as_deref().and_then(|f| relative_path(project_dir?, f)),
        backdrop_video_rel: scene.stage.backdrop.video.as_deref().and_then(|f| relative_path(project_dir?, f)),
        // the draw order by place in the saved list (missing models keep theirs)
        draw_order: scene.draw_order.iter().filter_map(|&id| index_of(AttachTarget::Model(id)).or_else(|| index_of(AttachTarget::Missing(id)))).collect(),
        locked_joints_switched: false,
        effects_upgraded_from: None,
    };
    if scene.missing_models.is_empty() {
        // nothing missing: written exactly as before
        p.models = loaded;
        return serde_json::to_string(&p).map_err(|e| e.to_string());
    }
    let mut v = serde_json::to_value(&p).map_err(|e| e.to_string())?;
    v["models"] = serde_json::Value::Array(models);
    serde_json::to_string(&v).map_err(|e| e.to_string())
}

/// The relative path to save for a missing file: unchanged when the project is saved where it
/// was opened from; otherwise worked out again from where the file was expected (its old
/// relative place, else its saved path). None: leave what was saved.
fn missing_rel(old: Option<&str>, path: Option<&std::path::Path>, base: Option<&std::path::Path>, project_dir: Option<&std::path::Path>) -> Option<String> {
    let dir = project_dir?;
    if old.is_some() && base == Some(dir) {
        return None;
    }
    let expected = match (old, base) {
        (Some(r), Some(b)) => join_relative(b, r),
        _ => path?.to_path_buf(),
    };
    relative_path(dir, &expected)
}

/// A small fingerprint of everything except keyframes, for the unsaved-changes dot.
/// Keyframe edits are counted separately (every key edit makes an undo step).
pub fn fingerprint(scene: &Scene, effects: &EffectGraph, grade: &ColorGrade, render: &crate::export::RenderSettings) -> String {
    #[derive(Serialize)]
    struct Light<'a> {
        models: Vec<(Option<&'a std::path::Path>, bool, bool, f32, Vec3, Vec3, f32, f32, &'a str, usize, bool, &'a [crate::scene::PartFlags])>,
        effects: &'a EffectGraph,
        grade: &'a ColorGrade,
        audio: Option<(&'a std::path::Path, i32, f32, bool)>,
        render: &'a crate::export::RenderSettings,
        picture: Picture,
        backdrop: &'a crate::backdrop::Backdrop,
        draw_order: &'a [u64],
        object_keys: Vec<String>,
        physics: (&'static str, u32, bool),
        fps: f32,
        range: (u32, u32),
        background: [f32; 3],
        light: (Vec3, Vec3),
        physics_cfg: &'a crate::physics::PhysicsCfg,
        groups: Vec<(String, Option<u64>, bool)>,
        membership: Vec<Option<u64>>,
        tweaks: Vec<&'a crate::phystune::PhysicsTweaks>,
        markers: &'a [crate::scene::Marker],
        credit: &'a crate::effects::Credit,
        lights: Vec<(&'a crate::material::SceneLight, bool, Option<u64>, Option<(u64, usize)>, &'a crate::paramkeys::Tracks)>,
        beats: (f32, f32),
        modifiers: Vec<&'a [crate::modifiers::Modifier]>,
        layers: Vec<(String, crate::layers::Blend, f32, bool, bool, bool)>,
    }
    let l = Light {
        models: scene
            .models
            .iter()
            .map(|m| (m.data.path.as_deref(), m.visible, m.physics_enabled, m.edge_width, m.acc_pos, m.acc_rot, m.acc_scale, m.acc_opacity, m.data.name.as_str(), m.key_count_all(), m.casts_shadow, m.parts.as_slice()))
            .collect(),
        effects,
        grade,
        audio: scene.audio.as_ref().map(|a| (a.path.as_path(), a.offset_frames, a.volume, a.muted)),
        render,
        picture: Picture::of(&scene.stage),
        backdrop: &scene.stage.backdrop,
        draw_order: &scene.draw_order,
        object_keys: scene.models.iter().map(|m| format!("{:?}{:?}", m.attach_tracks, m.prop_keys)).collect(),
        physics: (scene.stage.physics_mode().key(), scene.stage.physics_substeps, scene.camera_follows_motion),
        fps: scene.fps,
        range: (scene.play_start, scene.play_end),
        background: scene.stage.background,
        light: (scene.light.color, scene.light.direction),
        physics_cfg: &scene.physics_cfg,
        groups: scene.groups.iter().map(|g| (g.name.clone(), g.parent, g.visible)).collect(),
        membership: scene.models.iter().map(|m| m.group).collect(),
        tweaks: scene.models.iter().map(|m| &m.phys_tweaks).collect(),
        markers: &scene.markers,
        credit: &scene.credit,
        lights: scene.lights.iter().map(|l| (&l.light, l.shadows, l.group, l.attach, &l.keys)).collect(),
        beats: (scene.bpm, scene.beat_offset),
        modifiers: scene.models.iter().flat_map(|m| (0..m.layers.len()).map(move |i| m.layer_motion(i).modifiers.as_slice())).chain([scene.camera_motion.modifiers.as_slice()]).collect(),
        layers: scene.models.iter().flat_map(|m| m.layers.iter().map(|l| (l.name.clone(), l.blend, l.weight, l.mute, l.solo, l.lock))).collect(),
    };
    serde_json::to_string(&l).unwrap_or_default()
}

pub fn load(text: &str) -> Result<Project, String> {
    let mut p: Project = serde_json::from_str(text).map_err(|e| format!("not a valid project: {e}"))?;
    if p.format != "hanabi-project" {
        return Err("not a Hanabi Studio project".into());
    }
    // Locked joints: a file without the settings already gets the default (Flexible). A file
    // from before version 3 that holds exactly the old default values ("Rigid") never chose
    // them (they had no control then): switch it to Flexible once. Other values were set on
    // purpose (over MCP) and stay.
    use crate::physics::LockedJoints;
    if p.version < 3 && LockedJoints::of(&p.physics.engine) == Some(LockedJoints::Rigid) {
        LockedJoints::Flexible.apply(&mut p.physics.engine);
        p.locked_joints_switched = true;
    }
    // Effects saved by an older version are converted now (so the opened project isn't marked
    // changed a frame later); the app keeps a copy of the old file on the first save.
    let fx_version = p.effects.version;
    p.effects.upgrade();
    if fx_version < crate::effects::GRAPH_VERSION {
        p.effects_upgraded_from = Some(fx_version);
    }
    Ok(p)
}

/// Where the copy of a project from before its effects were converted is kept
/// (`name.hproj` → `name.hproj.v0.bak` for a file from version 0).
pub fn pre_upgrade_copy_path(path: &std::path::Path, old_version: u32) -> PathBuf {
    path.with_extension(format!("hproj.v{old_version}.bak"))
}

/// Before the first save over a project whose effects were converted from an older version,
/// copy the file as it was (once: an existing copy is never replaced). The normal `.bak` only
/// keeps the previous save, so without this the original would be gone after two saves.
pub fn keep_pre_upgrade_copy(path: &std::path::Path, old_version: u32) -> Option<PathBuf> {
    let copy = pre_upgrade_copy_path(path, old_version);
    if !path.exists() || copy.exists() {
        return None;
    }
    std::fs::copy(path, &copy).ok().map(|_| copy)
}

/// The one-line note shown when `load` switched an older project's locked joints.
pub const LOCKED_JOINTS_SWITCHED_NOTE: &str = "Physics: this older project now uses Flexible (MMD-like) locked joints, the new default · Physics → Global → Locked joints → Rigid (classic) brings the old behaviour back";

/// Put a model's saved settings on a loaded model (keys, layers, modifiers, name, visibility,
/// physics, outline, prop placement, physics tweaks). Used when a project opens and when a
/// missing model's file is found again.
/// The saved attach tracks of model `i`, with targets found again by place and bone name (a
/// missing target model is kept by its placeholder, so it comes back when it's found).
fn attach_tracks_of(scene: &Scene, targets: &[AttachTarget], i: usize, saved: &[ProjAttachTrack]) -> Vec<crate::attach::AttachTrack> {
    let me = &scene.models[i];
    let mut out = Vec::new();
    for t in saved {
        let bone = match &t.bone {
            None => None,
            Some(n) => match me.data.bone_index(n) {
                Some(b) => Some(b),
                None => continue,
            },
        };
        let mut keys: Vec<crate::attach::AttachKey> = t
            .keys
            .iter()
            .map(|k| {
                let mut key = crate::attach::AttachKey::new(k.frame, None, glam::Mat4::from_cols_array(&k.offset));
                if let Some((ti, name)) = &k.to {
                    match targets.get(*ti) {
                        Some(AttachTarget::Model(pid)) => key.to = scene.model_by_id(*pid).map(|pi| (*pid, scene.models[pi].data.bone_index(name).unwrap_or(0))),
                        Some(AttachTarget::Missing(mid)) => key.missing = Some((*mid, name.clone())),
                        None => {}
                    }
                }
                key
            })
            .collect();
        keys.sort_by_key(|k| k.frame);
        keys.dedup_by_key(|k| k.frame);
        if !keys.is_empty() {
            out.push(crate::attach::AttachTrack { bone, keys });
        }
    }
    out
}

/// A model's layers as saved (projects and .hmo): empty with only the Base; the Base's own
/// entry holds its settings, its keys and modifiers are saved beside them.
pub fn layers_of(m: &crate::scene::ModelInstance) -> Vec<ProjLayer> {
    if m.layered() { (0..m.layers.len()).map(|i| ProjLayer::of(m, i)).collect() } else { Vec::new() }
}

/// Put saved motion on a model, replacing all of its own: `base` is the Base layer's keys and
/// modifiers, `layers` as written by `layers_of` (empty: just the Base).
pub fn apply_layers(m: &mut crate::scene::ModelInstance, base: Motion, layers: &[ProjLayer], active: usize) {
    m.layers = vec![crate::layers::MotionLayer::base()];
    m.active_layer = 0;
    m.layer_caches = vec![Default::default()];
    m.motion = base;
    if layers.len() > 1 {
        m.layers = layers.iter().map(|l| l.to_layer()).collect();
        m.layers[0].motion = Motion::default();
        m.layer_caches = (0..m.layers.len()).map(|_| Default::default()).collect();
        m.set_active_layer(active.min(m.layers.len() - 1));
    }
}

pub fn apply_saved(m: &mut crate::scene::ModelInstance, pm: &ProjModel) {
    // layers (older projects: just the Base); the Base's keys are in `motion`
    apply_layers(m, Motion { modifiers: pm.modifiers.clone(), ..pm.motion.clone() }, &pm.layers, pm.active_layer);
    m.visible = pm.visible;
    m.physics_enabled = pm.physics;
    m.edge_width = pm.edge_width;
    m.casts_shadow = pm.casts_shadow;
    apply_parts(m, &pm.parts);
    m.acc_pos = pm.acc_pos;
    m.acc_rot = pm.acc_rot;
    m.acc_scale = pm.acc_scale;
    m.acc_opacity = pm.acc_opacity;
    m.prop_keys = pm.prop_keys.clone();
    m.prop_keys.sort_by_key(|k| k.frame);
    if let Some(n) = pm.name.as_ref().filter(|n| !n.trim().is_empty()) {
        std::sync::Arc::make_mut(&mut m.data).name = n.clone();
    }
    // the project's own physics tweaks win over the library preset applied on load
    if let Some(t) = &pm.physics_tweaks {
        if &m.phys_tweaks != t {
            m.phys_tweaks = t.clone();
            m.rebuild_physics();
        }
    }
}

/// Open a project's scene from its text: every model, prop and the song it uses, and the
/// scene settings. A model or prop whose file can't be loaded stays as a placeholder with its
/// saved entry kept exactly (see `MissingModel`); a song that can't be loaded keeps its
/// settings. Returns the scene, the project (for the settings the app keeps itself) and what
/// couldn't be loaded.
pub fn open_scene(text: &str, file: &std::path::Path) -> Result<(Scene, Project, Vec<String>), String> {
    let mut p = load(text)?;
    let raw: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("not a valid project: {e}"))?;
    let raw_models = raw.get("models").and_then(|m| m.as_array()).cloned().unwrap_or_default();
    let file = std::path::absolute(file).unwrap_or_else(|_| file.to_path_buf());
    let dir = file.parent().filter(|d| d.is_absolute());
    let mut scene = Scene::new();
    let mut problems = Vec::new();
    // each saved model: loaded (scene index) or a placeholder (its id)
    let mut targets: Vec<AttachTarget> = Vec::with_capacity(p.models.len());
    let mut placed: Vec<(usize, Option<usize>)> = Vec::new();
    for (slot, pm) in p.models.iter().enumerate() {
        let loaded = if pm.demo {
            Ok(scene.add_model(crate::demo::mannequin()))
        } else if let Some(path) = &pm.path {
            match locate_file(path, pm.rel_path.as_deref(), dir) {
                Some(found) => scene.load_path(&found).map(|_| scene.models.len() - 1),
                None => Err("file not found".to_string()),
            }
        } else {
            Err("no file saved for it".to_string())
        };
        match loaded {
            Ok(i) => {
                placed.push((i, pm.group));
                apply_saved(&mut scene.models[i], pm);
                targets.push(AttachTarget::Model(scene.models[i].id));
            }
            Err(e) => {
                let name = pm.path.as_ref().and_then(|p| p.file_name()).map(|n| crate::findfile::display_name(n)).unwrap_or_else(|| "a model".into());
                problems.push(format!("{name}: {e}"));
                let id = crate::scene::new_object_id();
                scene.missing_models.push(MissingModel {
                    id,
                    entry: raw_models.get(slot).cloned().unwrap_or(serde_json::Value::Null),
                    slot,
                    path: pm.path.clone(),
                    accessory: pm.path.as_ref().and_then(|p| p.extension()).is_some_and(|e| e.eq_ignore_ascii_case("x")),
                    attach_to: None,
                    group: None,
                    reason: e,
                    base: dir.map(|d| d.to_path_buf()),
                });
                targets.push(AttachTarget::Missing(id));
            }
        }
    }
    // attachments after all models exist, by their place in the saved list (so a missing model
    // before a prop doesn't move the prop onto another model)
    for (slot, pm) in p.models.iter().enumerate() {
        // attach keys (newer projects) instead of the one attach
        if let (false, AttachTarget::Model(id)) = (pm.attach_keys.is_empty(), targets[slot]) {
            if let Some(i) = scene.model_by_id(id) {
                let tracks = attach_tracks_of(&scene, &targets, i, &pm.attach_keys);
                scene.models[i].attach = crate::attach::whole(&tracks).and_then(|t| t.at(p.frame)).and_then(|k| k.to);
                scene.models[i].attach_tracks = tracks;
            }
            continue;
        }
        let Some((pi, bone)) = &pm.attach else { continue };
        let Some(&to) = targets.get(*pi) else { continue };
        match targets[slot] {
            AttachTarget::Model(id) => {
                let Some(i) = scene.model_by_id(id) else { continue };
                match to {
                    AttachTarget::Model(pid) => {
                        if let Some(bi) = scene.model_by_id(pid).and_then(|pi| scene.models[pi].data.bone_index(bone)) {
                            scene.models[i].set_attach(Some((pid, bi)));
                        }
                    }
                    AttachTarget::Missing(mid) => scene.pending_attach.push((id, mid, bone.clone())),
                }
            }
            AttachTarget::Missing(id) => {
                if let Some(mm) = scene.missing_models.iter_mut().find(|m| m.id == id) {
                    mm.attach_to = Some((to, bone.clone()));
                }
            }
        }
    }
    scene.camera_motion = p.camera_motion.clone();
    scene.camera_motion.modifiers = p.camera_modifiers.clone();
    scene.fps = p.fps;
    scene.stage.background = p.background;
    scene.light.color = p.light.0;
    scene.light.direction = p.light.1;
    scene.physics_cfg = p.physics.clone();
    scene.sources = p.sources.clone();
    // Object groups: make them first, then link parents and members by position.
    let gids: Vec<u64> = p.groups.iter().map(|g| scene.new_group(&g.name, None)).collect();
    for (k, g) in p.groups.iter().enumerate() {
        let gi = scene.group_index(gids[k]).unwrap_or(0);
        scene.groups[gi].parent = g.parent.and_then(|pi| gids.get(pi).copied());
        scene.groups[gi].visible = g.visible;
        scene.groups[gi].open = g.open;
    }
    for (i, g) in placed {
        if let Some(m) = scene.models.get_mut(i) {
            m.group = g.and_then(|gi| gids.get(gi).copied());
        }
    }
    for mm in &mut scene.missing_models {
        mm.group = p.models.get(mm.slot).and_then(|pm| pm.group).and_then(|gi| gids.get(gi).copied());
    }
    // extra lights, then those an older project kept in its effects
    for pl in &p.lights {
        let mut l = crate::lightobj::LightObj::new(pl.light.clone());
        l.shadows = pl.shadows;
        l.keys = pl.keys.clone();
        l.group = pl.group.and_then(|gi| gids.get(gi).copied());
        if let Some((slot, bone)) = &pl.attach {
            match targets.get(*slot) {
                Some(AttachTarget::Model(mid)) => {
                    let b = scene.model_by_id(*mid).and_then(|i| scene.models[i].data.bone_index(bone));
                    l.attach = b.map(|b| (*mid, b));
                }
                Some(AttachTarget::Missing(_)) => l.attach_missing = Some((*slot, bone.clone())),
                None => {}
            }
        }
        scene.lights.push(l);
    }
    crate::lightobj::take_old_lights(&mut scene, &mut p.effects);
    scene.sync_groups();
    scene.markers = p.markers.clone();
    scene.credit = p.credit.clone();
    // settings added later; older projects keep the defaults
    if let Some(c) = &p.camera {
        scene.camera = c.clone();
    }
    if let Some(pic) = &p.picture {
        pic.apply(&mut scene.stage);
    }
    if let Some(v) = p.physics_on {
        scene.stage.physics = v;
    }
    scene.stage.physics_while_playing = p.physics_while_playing;
    if let Some(v) = p.physics_substeps {
        scene.stage.physics_substeps = v.clamp(1, 8);
    }
    if let Some(v) = p.camera_follows_motion {
        scene.camera_follows_motion = v;
    }
    // the background picture / video: found again like the song (a file not found keeps its
    // saved path, so saving again doesn't lose it)
    scene.stage.backdrop = p.backdrop.clone().unwrap_or_default();
    scene.stage.backdrop.sanitize();
    {
        let b = &mut scene.stage.backdrop;
        if let Some(f) = b.picture.as_ref().and_then(|f| locate_file(f, p.backdrop_picture_rel.as_deref(), dir)) {
            b.picture = Some(f);
        }
        if let Some(f) = b.video.as_ref().and_then(|f| locate_file(f, p.backdrop_video_rel.as_deref(), dir)) {
            b.video = Some(f);
        }
    }
    // the draw order (older projects: the list's order)
    scene.draw_order = p
        .draw_order
        .iter()
        .filter_map(|&i| targets.get(i))
        .map(|t| match *t {
            AttachTarget::Model(id) | AttachTarget::Missing(id) => id,
        })
        .collect();
    scene.markers.sort_by_key(|m| m.frame);
    scene.bpm = if p.bpm.is_finite() { p.bpm.clamp(0.0, 400.0) } else { 0.0 };
    scene.beat_offset = if p.beat_offset.is_finite() { p.beat_offset.clamp(-100_000.0, 100_000.0) } else { 0.0 };
    if let Some((a, off)) = &p.audio {
        let found = locate_file(a, p.audio_rel.as_deref(), dir).ok_or_else(|| "file not found".to_string());
        match found.and_then(|f| scene.load_path(&f)) {
            Ok(_) => {
                if let Some(t) = scene.audio.as_mut() {
                    t.offset_frames = *off;
                    t.volume = p.audio_volume.clamp(0.0, 2.0);
                    t.muted = p.audio_muted;
                }
            }
            Err(e) => {
                let name = a.file_name().map(|n| crate::findfile::display_name(n)).unwrap_or_else(|| "the song".into());
                problems.push(format!("{name}: {e}"));
                scene.missing_audio = Some(MissingAudio { path: a.clone(), offset: *off, volume: p.audio_volume, muted: p.audio_muted, rel: p.audio_rel.clone(), base: dir.map(|d| d.to_path_buf()) });
            }
        }
    }
    // Loading the song widens the range to its length; the saved range comes last.
    scene.play_start = p.range.0;
    scene.play_end = p.range.1.max(p.range.0);
    scene.frame = p.frame.max(0.0);
    scene.force_reset_physics();
    for n in scene.drop_attach_loops() {
        problems.push(format!("{n}: no longer attached (it followed something that follows it)"));
    }
    Ok((scene, p, problems))
}

/// One file the project is missing: a model or prop (by placeholder id), or the song.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MissingRef {
    Model(u64),
    Audio,
}

/// Every file the project is missing, with where it was last.
pub fn missing_list(scene: &Scene) -> Vec<(MissingRef, Option<PathBuf>)> {
    let mut v: Vec<(MissingRef, Option<PathBuf>)> = scene.missing_models.iter().map(|m| (MissingRef::Model(m.id), m.path.clone())).collect();
    if let (None, Some(a)) = (&scene.audio, &scene.missing_audio) {
        v.push((MissingRef::Audio, Some(a.path.clone())));
    }
    v
}

/// Bring back a missing model or prop from `file`: loaded, put back at its place in the list,
/// with all its saved work (keys, layers, modifiers, settings), its group and its attachments
/// both ways. Ok: the model's index.
pub fn relink_model(scene: &mut Scene, missing_id: u64, file: &std::path::Path) -> Result<usize, String> {
    use crate::formats::FileKind;
    let k = scene.missing_models.iter().position(|m| m.id == missing_id).ok_or("it was already found")?;
    let shown = file.file_name().map(crate::findfile::display_name).unwrap_or_default();
    if !matches!(crate::formats::kind_of(file), FileKind::Model | FileKind::Accessory) {
        return Err(format!("{shown} isn't a model or prop file"));
    }
    let pm: ProjModel = serde_json::from_value(scene.missing_models[k].entry.clone()).map_err(|e| format!("its saved work couldn't be read: {e}"))?;
    let count = scene.models.len();
    scene.load_path(file)?;
    if scene.models.len() != count + 1 {
        return Err(format!("{shown} didn't load as a model"));
    }
    let mm = scene.missing_models.remove(k);
    let mut inst = scene.models.pop().expect("just loaded");
    apply_saved(&mut inst, &pm);
    inst.group = mm.group.filter(|g| scene.group_index(*g).is_some());
    let id = inst.id;
    // its place: after as many models as came before it in the saved list
    let before = mm.slot - scene.missing_models.iter().filter(|o| o.slot < mm.slot).count();
    let at = before.min(scene.models.len());
    scene.models.insert(at, inst);
    scene.selected = Some(at);
    // what it hangs from
    if let Some((t, bone)) = &mm.attach_to {
        match *t {
            AttachTarget::Model(pid) => {
                if let Some(bi) = scene.model_by_id(pid).and_then(|pi| scene.models[pi].data.bone_index(bone)) {
                    scene.models[at].set_attach(Some((pid, bi)));
                }
            }
            AttachTarget::Missing(pmid) => scene.pending_attach.push((id, pmid, bone.clone())),
        }
    }
    // what hangs from it
    let waiting: Vec<(u64, u64, String)> = scene.pending_attach.iter().filter(|p| p.1 == missing_id).cloned().collect();
    scene.pending_attach.retain(|p| p.1 != missing_id);
    for (child, _, bone) in waiting {
        let bi = scene.models[at].data.bone_index(&bone);
        if let (Some(ci), Some(bi)) = (scene.model_by_id(child), bi) {
            scene.models[ci].set_attach(Some((id, bi)));
        }
    }
    for o in &mut scene.missing_models {
        if let Some((t, _)) = &mut o.attach_to {
            if *t == AttachTarget::Missing(missing_id) {
                *t = AttachTarget::Model(id);
            }
        }
    }
    // attach keys that were waiting for it
    let found = scene.models[at].data.clone();
    for m in &mut scene.models {
        for t in &mut m.attach_tracks {
            for k in &mut t.keys {
                if let Some((mid, name)) = k.missing.clone() {
                    if mid == missing_id {
                        k.to = Some((id, found.bone_index(&name).unwrap_or(0)));
                        k.missing = None;
                    }
                }
            }
        }
    }
    // the found model may close a loop of attachments
    scene.drop_attach_loops();
    // its place in the draw order
    for d in &mut scene.draw_order {
        if *d == missing_id {
            *d = id;
        }
    }
    scene.sync_groups();
    scene.force_reset_physics();
    Ok(at)
}

/// Bring back the missing song from `file`, with its saved offset, volume and mute (and the
/// play range as it was).
pub fn relink_audio(scene: &mut Scene, file: &std::path::Path) -> Result<(), String> {
    let ma = scene.missing_audio.clone().ok_or("the song was already found")?;
    if !matches!(crate::formats::kind_of(file), crate::formats::FileKind::Audio) {
        return Err(format!("{} isn't a song file", file.file_name().map(crate::findfile::display_name).unwrap_or_default()));
    }
    let range = (scene.play_start, scene.play_end);
    scene.load_path(file)?;
    let t = scene.audio.as_mut().ok_or("it didn't load as a song")?;
    t.offset_frames = ma.offset;
    t.volume = ma.volume.clamp(0.0, 2.0);
    t.muted = ma.muted;
    (scene.play_start, scene.play_end) = range;
    scene.missing_audio = None;
    Ok(())
}

/// Bring back one missing file from `file`.
pub fn relink(scene: &mut Scene, what: MissingRef, file: &std::path::Path) -> Result<(), String> {
    match what {
        MissingRef::Model(id) => relink_model(scene, id, file).map(|_| ()),
        MissingRef::Audio => relink_audio(scene, file),
    }
}

/// After one file was found at `new` (it was last at `old`), look for the others the same way:
/// moved along with it (the folders the two paths share by name moved together), then in the
/// new file's folder. Returns how many more were found.
pub fn relink_neighbours(scene: &mut Scene, old: &std::path::Path, new: &std::path::Path) -> usize {
    let (Some(mut o), Some(mut n)) = (old.parent(), new.parent()) else { return 0 };
    let new_dir = n.to_path_buf();
    while let (Some(a), Some(b), Some(op), Some(np)) = (o.file_name(), n.file_name(), o.parent(), n.parent()) {
        if a != b {
            break;
        }
        (o, n) = (op, np);
    }
    let (old_root, new_root) = (o.to_path_buf(), n.to_path_buf());
    let mut found = 0;
    for (what, path) in missing_list(scene) {
        let Some(path) = path else { continue };
        let moved = path.strip_prefix(&old_root).ok().map(|rest| new_root.join(rest)).filter(|p| p.is_file());
        let beside = || {
            let name = path.file_name()?.to_str()?;
            let mut v = crate::findfile::find_named(&new_dir, name, 0, 1);
            (v.len() == 1).then(|| v.remove(0))
        };
        if let Some(f) = moved.or_else(beside) {
            if relink(scene, what, &f).is_ok() {
                found += 1;
            }
        }
    }
    found
}

/// Look in `folder` (and below it) for every missing file by its name: one match is brought
/// back; several are left for the person to pick. Returns each missing file's match count.
pub fn search_missing(scene: &mut Scene, folder: &std::path::Path) -> Vec<(MissingRef, usize)> {
    let mut out = Vec::new();
    for (what, path) in missing_list(scene) {
        let Some(name) = path.as_ref().and_then(|p| p.file_name()).and_then(|n| n.to_str()) else { continue };
        let mut hits = crate::findfile::find_named(folder, name, 6, 20000);
        if hits.len() == 1 && relink(scene, what, &hits.remove(0)).is_ok() {
            continue;
        }
        out.push((what, hits.len()));
    }
    out
}

/// Where the automatic backup of a project goes: next to the project, or in the settings folder
/// for a project that was never saved.
pub fn autosave_path(project: Option<&std::path::Path>) -> PathBuf {
    match project {
        Some(p) => {
            let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "project".into());
            p.with_file_name(format!("{stem}.autosave.hproj"))
        }
        None => crate::ui::home::config_dir().join("autosave").join("untitled.autosave.hproj"),
    }
}

/// Write a project safely: to a temporary file first, keep the previous save as `.bak`, then
/// move the new file into place, so a crash or full disk never leaves a half-written project.
pub fn write_safely(path: &std::path::Path, text: &str, keep_backup: bool) -> Result<(), String> {
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let tmp = path.with_extension("hproj.saving");
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", path.display()))?;
    if keep_backup && path.exists() {
        let bak = path.with_extension("hproj.bak");
        let _ = std::fs::rename(path, &bak);
    }
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

// Tests for saving and opening projects. They use the built-in demo mannequin and dance (made
// by this program, so no third-party files are needed) and the system's temporary folder.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::{BoneKey, CameraKey, Curve, MorphKey};
    use glam::Quat;

    /// A scene with things in it that people change: a renamed model with bone and face keys,
    /// camera keys and view, a play range, markers and the playhead somewhere in the middle.
    fn busy_scene() -> Scene {
        let mut scene = Scene::new();
        scene.models.clear();
        let i = scene.add_model(crate::demo::mannequin());
        let m = &mut scene.models[i];
        std::sync::Arc::make_mut(&mut m.data).name = "Dancer A".into();
        m.motion = crate::demo::dance();
        let bone = m.data.bones[1].name.clone();
        m.motion.set_bone_key(&bone, BoneKey { frame: 17, pos: Vec3::new(0.25, -1.5, 3.0), rot: Quat::from_rotation_y(0.7), curves: [Curve::EASE_IN_OUT; 4] });
        if let Some(mo) = m.data.morphs.first() {
            let name = mo.name.clone();
            m.motion.set_morph_key(&name, MorphKey { frame: 9, weight: 0.65 });
        }
        m.visible = false;
        m.edge_width = 1.75;
        for (f, d) in [(0, -40.0), (48, -25.5)] {
            scene.camera_motion.set_camera_key(CameraKey { frame: f, target: Vec3::new(0.0, 11.0, 1.0), rot: Vec3::new(0.1, 0.2, 0.0), distance: d, fov: 27.0, ortho: false, curves: [Curve::LINEAR; 6] });
        }
        scene.camera.distance = -33.0;
        scene.camera.fov = 24.0;
        scene.fps = 30.0;
        scene.play_start = 12;
        scene.play_end = 345;
        scene.frame = 77.0;
        scene.markers.push(crate::scene::Marker { frame: 40, name: "Chorus".into() });
        scene
    }

    /// A look and render settings that differ from the defaults.
    /// A saved project of a scene with the demo mannequin, as JSON, with the engine settings
    /// changed by `edit` and the version set (an older file when below PROJECT_VERSION).
    fn locked_file(version: u32, edit: impl FnOnce(&mut serde_json::Value)) -> String {
        let mut scene = Scene::new();
        scene.add_model(crate::demo::mannequin());
        let look = busy_look();
        let mut v: serde_json::Value = serde_json::from_str(&save(&scene, &look.0, &look.1, &look.2, None).unwrap()).unwrap();
        v["version"] = serde_json::json!(version);
        edit(&mut v["physics"]["engine"]);
        v.to_string()
    }

    fn rigid_json(e: &mut serde_json::Value) {
        let mut r = crate::physics::EngineCfg::default();
        crate::physics::LockedJoints::Rigid.apply(&mut r);
        *e = serde_json::to_value(&r).unwrap();
    }

    #[test]
    fn a_new_project_gets_flexible_locked_joints_and_saves_the_version_marker() {
        // If this fails, a new scene doesn't start with the default "Flexible" locked joints, or
        // saving doesn't write the version that tells a chosen Rigid from an old default.
        use crate::physics::LockedJoints;
        let scene = Scene::new();
        assert_eq!(LockedJoints::of(&scene.physics_cfg.engine), Some(LockedJoints::Flexible));
        let text = locked_file(PROJECT_VERSION, |_| {});
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["physics"]["engine"]["weld_locked_joints"], serde_json::json!("none"));
        let p = load(&text).unwrap();
        assert_eq!((p.version, p.locked_joints_switched), (PROJECT_VERSION, false));
        let (mut scene, _, _) = open_scene(&locked_file(2, |_| {}), std::path::Path::new("/tmp/x.hproj")).unwrap();
        scene.models.clear();
        let look = busy_look();
        let saved: serde_json::Value = serde_json::from_str(&save(&scene, &look.0, &look.1, &look.2, None).unwrap()).unwrap();
        assert_eq!(saved["version"], serde_json::json!(PROJECT_VERSION), "every save writes the marker");
    }

    #[test]
    fn an_old_project_without_the_locked_joint_fields_opens_with_flexible() {
        // If this fails, a project saved before the locked-joint settings existed (or without
        // any engine settings) doesn't get the default, or shows a switch it didn't need.
        use crate::physics::LockedJoints;
        for fields in [&["weld_locked_joints", "locked_joint_natural_frequency", "locked_joint_damping_ratio", "locked_joint_softness_scope", "locked_extra_iterations", "hold_joint_distance"][..], &[]] {
            let text = locked_file(2, |e| {
                if fields.is_empty() {
                    *e = serde_json::Value::Null;
                } else {
                    for f in fields {
                        e.as_object_mut().unwrap().remove(*f);
                    }
                }
            });
            let text = if fields.is_empty() { text.replace("\"engine\":null,", "").replace(",\"engine\":null", "") } else { text };
            let p = load(&text).unwrap();
            assert_eq!(LockedJoints::of(&p.physics.engine), Some(LockedJoints::Flexible), "fields removed: {fields:?}");
            assert!(!p.locked_joints_switched);
        }
    }

    #[test]
    fn an_old_default_project_without_the_marker_switches_to_flexible_once() {
        // If this fails, a project saved with the old default values (Rigid, before there was a
        // control for it) keeps behaving the old way, switches without telling, or switches
        // again after it was saved with the marker (when Rigid is a real choice).
        use crate::physics::LockedJoints;
        let file = std::env::temp_dir().join(format!("hanabi-locked-{}.hproj", std::process::id()));
        let old = locked_file(2, rigid_json);
        let p = load(&old).unwrap();
        assert!(p.locked_joints_switched, "the switch is reported (one status line)");
        assert_eq!(LockedJoints::of(&p.physics.engine), Some(LockedJoints::Flexible));
        let (scene, p, _) = open_scene(&old, &file).unwrap();
        assert!(p.locked_joints_switched);
        assert_eq!(LockedJoints::of(&scene.physics_cfg.engine), Some(LockedJoints::Flexible));
        let look = busy_look();
        let saved = save(&scene, &look.0, &look.1, &look.2, Some(&file)).unwrap();
        let again = load(&saved).unwrap();
        assert_eq!((again.version, again.locked_joints_switched), (PROJECT_VERSION, false), "saved with the marker");
        assert_eq!(LockedJoints::of(&again.physics.engine), Some(LockedJoints::Flexible));
        // Rigid saved with the marker is a choice: it stays
        let chosen = load(&locked_file(PROJECT_VERSION, rigid_json)).unwrap();
        assert_eq!(LockedJoints::of(&chosen.physics.engine), Some(LockedJoints::Rigid));
        assert!(!chosen.locked_joints_switched);
    }

    #[test]
    fn an_old_project_with_other_locked_joint_values_keeps_them() {
        // If this fails, values someone set over MCP (neither the old nor the new default) are
        // overwritten when an older project opens.
        for edit in [
            (|e: &mut serde_json::Value| {
                rigid_json(e);
                e["locked_extra_iterations"] = serde_json::json!(2);
            }) as fn(&mut serde_json::Value),
            |e| {
                rigid_json(e);
                e["weld_locked_joints"] = serde_json::json!("no_body_contact");
            },
            |e| e["locked_joint_natural_frequency"] = serde_json::json!(90.0),
        ] {
            let text = locked_file(2, edit);
            let stored: crate::physics::EngineCfg = serde_json::from_value(serde_json::from_str::<serde_json::Value>(&text).unwrap()["physics"]["engine"].clone()).unwrap();
            let p = load(&text).unwrap();
            assert_eq!(p.physics.engine, stored, "kept as stored");
            assert!(!p.locked_joints_switched);
            assert_eq!(crate::physics::LockedJoints::of(&p.physics.engine), None, "shows as Custom");
        }
    }

    fn busy_look() -> (EffectGraph, ColorGrade, crate::export::RenderSettings) {
        let mut fx = (crate::effects::presets()[0].build)();
        if let Some(n) = fx.nodes.first_mut() {
            n.set("Intensity", crate::effects::PVal::F(0.77));
        }
        let grade = ColorGrade { exposure: 0.4, saturation: 1.2, lift: [0.01, 0.02, 0.03], ..ColorGrade::default() };
        let render = crate::export::RenderSettings { width: 1280, height: 720, fps: 24.0, start: 12, end: 300, quality: 22, path: PathBuf::from("/tmp/out/dance.mp4"), ..Default::default() };
        (fx, grade, render)
    }

    fn json<T: Serialize>(v: &T) -> serde_json::Value {
        serde_json::to_value(v).unwrap()
    }

    fn save_and_open() -> (Scene, (EffectGraph, ColorGrade, crate::export::RenderSettings), Project) {
        let scene = busy_scene();
        let look = busy_look();
        let text = save(&scene, &look.0, &look.1, &look.2, None).expect("saving works");
        let back = load(&text).expect("the saved text opens again");
        (scene, look, back)
    }

    // If this fails, a part hidden everywhere or with its own shadow setting comes back shown
    // or casting after the project is reopened, or the setting lands on another model that has
    // a part of the same name.
    #[test]
    fn part_settings_stay_with_their_own_model_through_save_and_reopen() {
        use crate::scene::{PartFlags, PartShadow};
        let mut scene = Scene::new();
        let a = scene.add_model(crate::demo::mannequin());
        scene.add_model(crate::demo::mannequin());
        let hair = scene.models[a].data.materials.iter().position(|m| m.name == "hair").unwrap();
        scene.models[a].set_part(hair, PartFlags { hidden: false, shadow: PartShadow::Off });
        scene.models[a].set_part(0, PartFlags { hidden: true, shadow: PartShadow::File });
        let text = save(&scene, &EffectGraph::empty(), &ColorGrade::default(), &crate::export::RenderSettings::default(), None).unwrap();
        let (back, p, _) = open_scene(&text, std::path::Path::new("parts.hproj")).unwrap();
        assert_eq!(p.version, PROJECT_VERSION);
        assert_eq!(back.models[0].part(hair).shadow, PartShadow::Off);
        assert!(back.models[0].part(0).hidden);
        assert!(back.models[1].parts.is_empty(), "the other model with the same part names is untouched");
        // a project from before part settings opens with every part shown, shadows as the file says
        let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
        for m in v["models"].as_array_mut().unwrap() {
            m.as_object_mut().unwrap().remove("parts");
        }
        let (old, _, _) = open_scene(&v.to_string(), std::path::Path::new("old.hproj")).unwrap();
        assert!(old.models.iter().all(|m| m.parts.is_empty()));
    }

    // If this fails, after the model file changed (parts added or reordered) a saved part
    // setting lands on the wrong part, or is lost though the part is still there by name.
    #[test]
    fn a_saved_part_is_found_by_name_when_the_model_changed_and_dropped_when_unclear() {
        use crate::scene::PartShadow;
        let mut m = crate::scene::ModelInstance::new(1, crate::demo::mannequin());
        let names: Vec<String> = m.data.materials.iter().map(|x| x.name.clone()).collect();
        let hair = names.iter().position(|n| n == "hair").unwrap();
        // saved at another index (the file changed): found by its unique name
        apply_parts(&mut m, &[ProjPart { index: 0, name: "hair".into(), hidden: true, casts_shadow: PartShadow::On }]);
        assert!(m.part(hair).hidden && m.part(hair).shadow == PartShadow::On && !m.part(0).hidden);
        // a name the model has twice: dropped rather than guessed
        std::sync::Arc::make_mut(&mut m.data).materials[0].name = "hair".into();
        apply_parts(&mut m, &[ProjPart { index: 99, name: "hair".into(), hidden: true, casts_shadow: PartShadow::Off }]);
        assert!(m.parts.is_empty());
        // gone from the model: dropped
        apply_parts(&mut m, &[ProjPart { index: 1, name: "no such part".into(), hidden: true, casts_shadow: PartShadow::Off }]);
        assert!(m.parts.is_empty());
    }

    // If this fails, objects' and parts' shadow settings combine wrongly: a hidden or
    // shadowless object's parts still cast, or a part's own setting is ignored.
    #[test]
    fn object_and_part_shadow_settings_combine_with_the_object_winning() {
        use crate::scene::{PartFlags, PartShadow};
        let mut m = crate::scene::ModelInstance::new(1, crate::demo::mannequin());
        assert!(m.part_casts(0, true) && !m.part_casts(0, false), "as the model file says");
        m.set_part(0, PartFlags { hidden: false, shadow: PartShadow::On });
        assert!(m.part_casts(0, false), "on, whatever the file says");
        m.set_part(0, PartFlags { hidden: false, shadow: PartShadow::Off });
        assert!(!m.part_casts(0, true), "off");
        m.set_part(0, PartFlags { hidden: true, shadow: PartShadow::On });
        assert!(!m.part_casts(0, true), "hidden everywhere: no shadow");
        m.set_part(0, PartFlags { hidden: false, shadow: PartShadow::On });
        m.casts_shadow = false;
        assert!(!m.part_casts(0, true), "the object's switch off: no part casts");
        m.set_part(0, PartFlags::default());
        assert!(m.parts.is_empty(), "back to the defaults: nothing stored");
    }

    // If this fails, models go missing or come back as a different kind when a project is
    // opened again.
    #[test]
    fn saved_project_keeps_its_models() {
        let (scene, _, back) = save_and_open();
        assert_eq!(back.models.len(), scene.models.len());
        let m = &back.models[0];
        assert!(m.demo && m.path.is_none(), "the built-in mannequin is saved as the demo model");
        assert!(!m.visible, "the hidden model stays hidden");
        assert_eq!(m.edge_width, 1.75, "the outline width is kept");
    }

    // If this fails, a model the user renamed gets its old name back after opening the project.
    #[test]
    fn saved_project_keeps_renamed_model_name() {
        let (_, _, back) = save_and_open();
        assert_eq!(back.models[0].name.as_deref(), Some("Dancer A"));
    }

    // If this fails, the user's animation (bone and face keys, with their curves) changes or is
    // lost when the project is saved and opened again.
    #[test]
    fn saved_project_keeps_every_keyframe() {
        let (scene, _, back) = save_and_open();
        assert_eq!(json(&back.models[0].motion), json(&scene.models[0].motion));
        let bone = scene.models[0].data.bones[1].name.clone();
        let k = back.models[0].motion.bones[&bone].iter().find(|k| k.frame == 17).expect("the key at frame 17 is there");
        assert_eq!(k.pos, Vec3::new(0.25, -1.5, 3.0));
        assert!(k.rot.angle_between(Quat::from_rotation_y(0.7)) < 1e-6);
        assert_eq!(k.curves, [Curve::EASE_IN_OUT; 4]);
    }

    // If this fails, camera work (keys and the free camera view) is lost on save.
    #[test]
    fn saved_project_keeps_camera_keys_and_view() {
        let (scene, _, back) = save_and_open();
        assert_eq!(json(&back.camera_motion), json(&scene.camera_motion));
        assert_eq!(back.camera_motion.camera.len(), 2);
        assert_eq!(back.camera.as_ref(), Some(&scene.camera));
    }

    // If this fails, the effects and the colour grade the user set up come back different.
    #[test]
    fn saved_project_keeps_effects_and_color_grade() {
        let (_, look, back) = save_and_open();
        assert_eq!(json(&back.effects), json(&look.0));
        assert_eq!(back.grade, look.1);
    }

    // If this fails, the render size, frame rate, range or quality reset when the project is
    // opened, and the next video comes out wrong.
    #[test]
    fn saved_project_keeps_render_settings() {
        let (_, look, back) = save_and_open();
        let r = back.render.expect("render settings are saved");
        assert_eq!(json(&r), json(&look.2));
    }

    // If this fails, the play range, frame rate, playhead or markers move after opening.
    #[test]
    fn saved_project_keeps_play_range_playhead_and_markers() {
        let (scene, _, back) = save_and_open();
        assert_eq!(back.range, (12, 345));
        assert_eq!(back.fps, scene.fps);
        assert_eq!(back.frame, 77.0);
        assert_eq!(back.markers.len(), 1);
        assert_eq!(back.markers[0].frame, 40);
        assert_eq!(back.markers[0].name, "Chorus");
    }

    // If this fails, projects saved by an older version (like the sample in the repo) no
    // longer open after a change to the file format.
    #[test]
    fn sample_demo_dance_project_still_opens() {
        let text = include_str!("../samples/demo-dance.hproj");
        let p = load(text).expect("the sample project opens");
        assert!(!p.models.is_empty(), "it has its model");
        let keys: usize = p.models.iter().map(|m| m.motion.key_count()).sum();
        assert!(keys > 0, "and its dance keys");
        assert!(p.range.1 > p.range.0, "and a play range");
    }

    // If this fails, an empty project file (for example after a crash or a full disk) crashes
    // the program or shows a confusing message instead of a clear one.
    #[test]
    fn empty_project_file_gives_a_clear_error() {
        let e = load("").err().expect("an empty file is refused");
        assert!(e.contains("not a valid project"), "message: {e}");
    }

    // If this fails, a project file cut off half way (copy stopped, disk full) crashes the
    // program instead of saying the file is broken.
    #[test]
    fn half_written_project_file_gives_a_clear_error() {
        let scene = busy_scene();
        let look = busy_look();
        let text = save(&scene, &look.0, &look.1, &look.2, None).unwrap();
        let mut cut = text.len() / 2;
        while !text.is_char_boundary(cut) {
            cut -= 1;
        }
        let e = load(&text[..cut]).err().expect("half a file is refused");
        assert!(e.contains("not a valid project"), "message: {e}");
    }

    // If this fails, a damaged file (wrong JSON) crashes the program or opens as nonsense.
    #[test]
    fn broken_json_gives_a_clear_error() {
        for bad in ["{", "{\"format\": \"hanabi-project\", \"version\": }", "not json at all", "[1, 2, 3]", "\u{0}\u{1}\u{2}"] {
            let e = load(bad).err().unwrap_or_else(|| panic!("{bad:?} should be refused"));
            assert!(e.contains("not a valid project"), "message for {bad:?}: {e}");
        }
    }

    // If this fails, another program's JSON file opens as if it were a project.
    #[test]
    fn other_programs_json_is_refused() {
        let scene = busy_scene();
        let look = busy_look();
        let text = save(&scene, &look.0, &look.1, &look.2, None).unwrap().replacen("hanabi-project", "something-else", 1);
        let e = load(&text).err().expect("a file of another kind is refused");
        assert_eq!(e, "not a Hanabi Studio project");
    }

    // If this fails, saving over a project loses the previous version (no .bak to go back
    // to), or leaves a half-written temporary file behind.
    #[test]
    fn saving_over_a_project_keeps_the_previous_version_as_bak() {
        let dir = std::env::temp_dir().join(format!("hanabi-test-bak-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("song.hproj");
        let bak = dir.join("song.hproj.bak");
        write_safely(&path, "first version", true).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "first version");
        assert!(!bak.exists(), "the first save has nothing to back up");
        write_safely(&path, "second version", true).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "second version");
        assert_eq!(std::fs::read_to_string(&bak).unwrap(), "first version", ".bak holds the version before");
        write_safely(&path, "third version", true).unwrap();
        assert_eq!(std::fs::read_to_string(&bak).unwrap(), "second version", "the .bak follows each save");
        assert!(!dir.join("song.hproj.saving").exists(), "no temporary file is left behind");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // If this fails, a project saved by v0.2.0 or older (effects without a version number)
    // doesn't get its effects brought up to date when it opens, or saving doesn't write the
    // current version back.
    #[test]
    fn an_older_projects_effects_are_converted_on_open_and_saved_with_the_version() {
        use crate::effects::{NodeKind, PVal, GRAPH_VERSION};
        let mut fx = crate::effects::EffectGraph::empty();
        let dof = fx.add(NodeKind::DepthOfField, [0.0, 0.0]);
        // a Depth of Field node as v0.1 saved it: an "Auto focus" switch and fewer settings
        fx.node_mut(dof).unwrap().values = vec![PVal::B(false), PVal::F(12.0)];
        let scene = busy_scene();
        let look = busy_look();
        let mut v: serde_json::Value = serde_json::from_str(&save(&scene, &fx, &look.1, &look.2, None).unwrap()).unwrap();
        v["effects"].as_object_mut().unwrap().remove("version");
        let p = load(&v.to_string()).unwrap();
        assert_eq!((p.effects.version, p.effects_upgraded_from), (GRAPH_VERSION, Some(0)));
        let n = p.effects.node(dof).unwrap();
        assert_eq!(n.values.len(), NodeKind::DepthOfField.info().params.len(), "every setting has a value");
        assert_eq!((n.i("Focus on"), n.f("Focus distance")), (2, 12.0), "Auto focus off became a fixed distance, the distance kept");
        let again: serde_json::Value = serde_json::from_str(&save(&scene, &p.effects, &look.1, &look.2, None).unwrap()).unwrap();
        assert_eq!(again["effects"]["version"], serde_json::json!(GRAPH_VERSION));
        assert_eq!(load(&again.to_string()).unwrap().effects_upgraded_from, None, "a current file isn't converted again");
        // a file from a newer version keeps its number (and still opens)
        v["effects"]["version"] = serde_json::json!(GRAPH_VERSION + 5);
        assert_eq!(load(&v.to_string()).unwrap().effects.version, GRAPH_VERSION + 5);
    }

    // If this fails, who made a project, a look, a material or a light rig (and where it's
    // from, and its terms of use) is lost on save, empty credits clutter every file, or files
    // from before credits existed no longer open.
    #[test]
    fn credits_are_kept_in_projects_and_presets_and_old_files_still_open() {
        use crate::effects::Credit;
        let who = Credit { creator: "ハナビ 作者".into(), source: "https://example.com/looks".into(), terms: "ใช้ได้ ให้เครดิต".into() };
        let mut scene = busy_scene();
        scene.credit = who.clone();
        let mut look = busy_look();
        look.0.credit = Credit { creator: "Look maker".into(), ..Default::default() };
        let mut glass = crate::material::MaterialFx::default();
        glass.credit = Credit { terms: "Free to use".into(), ..Default::default() };
        look.0.mat_fx.insert("Glass".into(), glass.clone());
        let text = save(&scene, &look.0, &look.1, &look.2, None).unwrap();
        let p = load(&text).unwrap();
        assert_eq!(p.credit, who, "the project's credit (in any script)");
        assert_eq!(p.effects.credit, look.0.credit, "the look's credit");
        assert_eq!(p.effects.mat_fx["Glass"].credit, glass.credit, "a material's credit");
        // nothing written when there's no credit; a file without credits opens with them empty
        let plain = save(&busy_scene(), &busy_look().0, &look.1, &look.2, None).unwrap();
        assert!(!plain.contains("\"credit\"") && !plain.contains("\"creator\""), "empty credits aren't saved");
        let p = load(&plain).unwrap();
        assert!(p.credit.is_empty() && p.effects.credit.is_empty());
        // saved presets: materials and screen stacks carry theirs, light rigs by name
        let mut presets = crate::material::UserPresets::default();
        presets.materials.push(("Glass".into(), glass.clone()));
        presets.screen_stacks.push(("Dreamy".into(), look.0.clone()));
        presets.light_rigs.push(("Stage".into(), vec![]));
        presets.light_rig_credits.insert("Stage".into(), who.clone());
        let back: crate::material::UserPresets = serde_json::from_str(&serde_json::to_string(&presets).unwrap()).unwrap();
        assert_eq!((&back.materials[0].1.credit, &back.screen_stacks[0].1.credit, &back.light_rig_credits["Stage"]), (&glass.credit, &look.0.credit, &who));
        let old: crate::material::UserPresets = serde_json::from_str(r#"{"materials": [], "light_rigs": [["Stage", []]], "screen_stacks": []}"#).unwrap();
        assert!(old.light_rig_credits.is_empty() && old.light_rigs.len() == 1, "presets saved before credits still load");
    }

    // If this fails, extra lights lose their settings, group, shadows or the bone they follow
    // when a project is saved and opened, or an older project's lights (kept in its effects)
    // don't come back as scene lights.
    #[test]
    fn extra_lights_are_scene_objects_and_older_projects_lights_move_over() {
        use crate::lightobj::LightObj;
        use crate::material::{LightKind, SceneLight};
        let dir = std::env::temp_dir().join(format!("hanabi-test-lights-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("lights.hproj");
        let mut scene = busy_scene();
        let g = scene.new_group("Stage lights", None);
        let mid = scene.models[0].id;
        let bone = scene.models[0].data.bone_index("頭").or(Some(1)).unwrap();
        let mut spot = LightObj::new(SceneLight { name: "Head torch".into(), intensity: 7.5, ..SceneLight::new(LightKind::Spot) });
        spot.shadows = true;
        spot.group = Some(g);
        spot.attach_to(&scene, Some((mid, bone)));
        let at = spot.world(&scene);
        crate::paramkeys::set_key(&mut spot.keys, "light.enabled", 12, crate::paramkeys::KeyVal::B(false), Some(crate::paramkeys::Interp::Step));
        let point = LightObj::new(SceneLight { name: "Fill".into(), enabled: false, ..SceneLight::new(LightKind::Point) });
        scene.lights = vec![spot, point];
        scene.sync_groups();
        let text = save_to(&scene, &file);
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert!(v["effects"].get("lights").is_none(), "lights aren't written in the effects any more");
        let (back, _, problems) = open_file(&file);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(back.lights.len(), 2);
        let (a, b) = (&back.lights[0], &back.lights[1]);
        assert_eq!((a.light.name.as_str(), a.light.intensity, a.shadows, a.attach.map(|x| x.1)), ("Head torch", 7.5, true, Some(bone)));
        assert_eq!(a.group.and_then(|g| back.group_index(g)).map(|i| back.groups[i].name.as_str()), Some("Stage lights"));
        assert_eq!(a.attach.map(|x| x.0), Some(back.models[0].id), "it follows the same model's bone");
        let now = a.world(&back);
        assert!(now.0.distance(at.0) < 1e-3, "at the same place: {} {}", now.0, at.0);
        assert!(!b.light.enabled && !b.shown() && b.group.is_none());
        assert_eq!(a.keys, scene.lights[0].keys, "its keys come back");

        // an older project: its lights in "effects.lights" become scene lights
        let mut old = v.clone();
        old.as_object_mut().unwrap().remove("lights");
        old["effects"]["lights"] = serde_json::to_value(vec![SceneLight { name: "Old spot".into(), ..SceneLight::new(LightKind::Spot) }]).unwrap();
        old["effects"]["version"] = serde_json::json!(1);
        std::fs::write(&file, old.to_string()).unwrap();
        let (back, p, _) = open_file(&file);
        assert_eq!(back.lights.iter().map(|l| l.light.name.as_str()).collect::<Vec<_>>(), ["Old spot"]);
        assert!(p.effects.lights.is_empty() && p.effects_upgraded_from == Some(1), "moved, and the original is kept on the first save");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // If this fails, hiding a group doesn't turn its lights off, deleting a group leaves its
    // lights behind, or deleting a model leaves the lights that followed it nowhere.
    #[test]
    fn lights_follow_their_group_and_stay_put_when_their_model_goes() {
        use crate::lightobj::LightObj;
        use crate::material::{LightKind, SceneLight};
        let mut scene = busy_scene();
        let g = scene.new_group("Rig", None);
        let mut l = LightObj::new(SceneLight::new(LightKind::Point));
        l.group = Some(g);
        scene.lights.push(l);
        let mut on_bone = LightObj::new(SceneLight::new(LightKind::Spot));
        on_bone.attach_to(&scene, Some((scene.models[0].id, 1)));
        let where_now = on_bone.world(&scene);
        scene.lights.push(on_bone);
        scene.sync_groups();
        assert_eq!(scene.group_object_count(g), 1, "the light counts as one of the group's objects");
        let gi = scene.group_index(g).unwrap();
        scene.groups[gi].visible = false;
        scene.sync_groups();
        assert!(!scene.lights[0].shown(), "a hidden group's light is off");
        scene.remove_model(0);
        let l = &scene.lights[1];
        assert!(l.attach.is_none() && l.world(&scene).0.distance(where_now.0) < 1e-3, "it stays where it was");
        scene.delete_group(g, false);
        assert_eq!(scene.lights.len(), 1, "deleting the group deletes its light");
    }

    // If this fails, the first save over a converted older project doesn't keep the original
    // file, or a later save replaces that copy (after two saves the .bak alone no longer holds
    // the original).
    #[test]
    fn the_original_of_a_converted_project_is_kept_once() {
        let dir = std::env::temp_dir().join(format!("hanabi-test-preupgrade-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("song.hproj");
        assert_eq!(keep_pre_upgrade_copy(&path, 0), None, "nothing to copy before the file exists");
        std::fs::write(&path, "made by v0.2.0").unwrap();
        let copy = keep_pre_upgrade_copy(&path, 0).unwrap();
        assert_eq!(copy, dir.join("song.hproj.v0.bak"));
        write_safely(&path, "saved once", true).unwrap();
        write_safely(&path, "saved twice", true).unwrap();
        std::fs::write(&path, "made by v0.2.0 again").unwrap();
        assert_eq!(keep_pre_upgrade_copy(&path, 0), None, "an existing copy is never replaced");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "made by v0.2.0");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // If this fails, the automatic backup (which must not touch the .bak) starts replacing it.
    #[test]
    fn autosave_does_not_replace_the_bak() {
        let dir = std::env::temp_dir().join(format!("hanabi-test-autosave-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("song.hproj");
        write_safely(&path, "saved", true).unwrap();
        write_safely(&path, "saved again", true).unwrap();
        let auto = autosave_path(Some(&path));
        assert_eq!(auto, dir.join("song.autosave.hproj"));
        write_safely(&auto, "autosaved", false).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("song.hproj.bak")).unwrap(), "saved");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "saved again");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ── Missing files ───────────────────────────────────────────────────────────────────

    /// A folder with three tiny models (a.pmx, b.pmx, c.pmx) and a short song (song.wav),
    /// all written by the tests themselves.
    fn media_folder(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hanabi-test-missing-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("models")).unwrap();
        let pmx = crate::formats::pmx::tests::TinyPmx::default().bytes().0;
        for n in ["a.pmx", "b.pmx", "c.pmx"] {
            std::fs::write(dir.join("models").join(n), &pmx).unwrap();
        }
        // 0.1 s of silence, 16-bit mono 8 kHz
        let samples = 800u32;
        let mut w = Vec::new();
        w.extend(b"RIFF");
        w.extend((36 + samples * 2).to_le_bytes());
        w.extend(b"WAVEfmt ");
        w.extend(16u32.to_le_bytes());
        w.extend(1u16.to_le_bytes());
        w.extend(1u16.to_le_bytes());
        w.extend(8000u32.to_le_bytes());
        w.extend(16000u32.to_le_bytes());
        w.extend(2u16.to_le_bytes());
        w.extend(16u16.to_le_bytes());
        w.extend(b"data");
        w.extend((samples * 2).to_le_bytes());
        w.extend(vec![0u8; samples as usize * 2]);
        std::fs::write(dir.join("song.wav"), w).unwrap();
        dir
    }

    /// A project in `dir` using a, b and c (c attached to b, a with keys, layers, modifiers, a
    /// new name, a group, physics tweaks and prop values) and the song.
    fn media_project(dir: &std::path::Path) -> PathBuf {
        let mut scene = Scene::new();
        scene.models.clear();
        for n in ["a.pmx", "b.pmx", "c.pmx"] {
            scene.load_path(&dir.join("models").join(n)).expect("loads");
        }
        scene.load_path(&dir.join("song.wav")).expect("the song loads");
        if let Some(a) = scene.audio.as_mut() {
            a.offset_frames = 12;
            a.volume = 0.7;
            a.muted = true;
        }
        let g = scene.new_group("Dancers", None);
        let b_id = scene.models[1].id;
        {
            let m = &mut scene.models[0];
            std::sync::Arc::make_mut(&mut m.data).name = "Lead".into();
            m.motion.set_bone_key("センター", BoneKey { frame: 5, pos: Vec3::new(1.0, 2.0, 3.0), rot: Quat::from_rotation_y(0.4), curves: [Curve::EASE_IN_OUT; 4] });
            m.motion.set_bone_key("上半身", BoneKey { frame: 9, pos: Vec3::ZERO, rot: Quat::from_rotation_x(0.2), curves: [Curve::LINEAR; 4] });
            m.motion.set_morph_key("あ", MorphKey { frame: 3, weight: 0.8 });
            m.motion.modifiers.push(crate::modifiers::Modifier::new(crate::modifiers::ModKind::Smooth(Default::default()), crate::modifiers::ModTarget::AllBones));
            m.layers.push(crate::layers::MotionLayer::new("Hands", crate::layers::Blend::Additive));
            m.edge_width = 1.3;
            m.acc_scale = 2.5;
            m.group = Some(g);
            m.phys_tweaks.bodies.insert(1, m.data.rigid_bodies[1].clone());
            m.phys_tweaks.bodies.get_mut(&1).unwrap().mass = 9.0;
        }
        let bone = scene.models[1].data.bone_index("上半身").unwrap();
        scene.models[2].set_attach(Some((b_id, bone)));
        let file = dir.join("dance.hproj");
        let look = busy_look();
        std::fs::write(&file, save(&scene, &look.0, &look.1, &look.2, Some(&file)).unwrap()).unwrap();
        file
    }

    fn entry(text: &str, i: usize) -> serde_json::Value {
        serde_json::from_str::<serde_json::Value>(text).unwrap()["models"][i].clone()
    }

    fn without_paths(mut e: serde_json::Value) -> serde_json::Value {
        let o = e.as_object_mut().unwrap();
        o.remove("path");
        o.remove("rel_path");
        e
    }

    // If this fails, finding a missing model again with Locate… loses some of its work: its
    // keys, layers, modifiers, name, group, physics tweaks and prop values must all come back,
    // and it goes back to its place in the list.
    #[test]
    fn relinking_a_missing_model_brings_back_all_its_work() {
        let dir = media_folder("locate");
        let file = media_project(&dir);
        let before = std::fs::read_to_string(&file).unwrap();
        std::fs::create_dir_all(dir.join("elsewhere")).unwrap();
        std::fs::rename(dir.join("models/a.pmx"), dir.join("elsewhere/renamed.pmx")).unwrap();
        let (mut scene, _, _) = open_file(&file);
        assert_eq!(scene.missing_models.len(), 1);
        let id = scene.missing_models[0].id;
        assert_eq!(relink_model(&mut scene, id, &dir.join("elsewhere/renamed.pmx")).unwrap(), 0, "back at the top of the list");
        assert!(scene.missing_models.is_empty());
        let m = &scene.models[0];
        assert_eq!((m.data.name.as_str(), m.motion.key_count(), m.layers.len(), m.acc_scale), ("Lead", 3, 2, 2.5));
        assert!(m.group.is_some() && m.phys_tweaks.bodies.get(&1).is_some_and(|b| b.mass == 9.0));
        assert!(scene.models[2].attach.is_some(), "the prop stays attached");
        let after = save_to(&scene, &file);
        assert_eq!(without_paths(entry(&after, 0)), without_paths(entry(&before, 0)), "the same work, only the file's place changed");
        assert_eq!(entry(&after, 2), entry(&before, 2));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // If this fails, Search folder… either misses files it should find, or guesses between
    // several files with the same name (it must take a file only when exactly one matches), or
    // the found song loses its offset, volume or mute.
    #[test]
    fn search_folder_relinks_only_single_matches_and_keeps_the_song_settings() {
        let dir = media_folder("search");
        std::fs::create_dir_all(dir.join("proj")).unwrap();
        let (scene, _, _) = open_file(&media_project(&dir));
        let file = dir.join("proj/dance.hproj");
        let before = save_to(&scene, &file);
        let away = dir.join("away/deep");
        std::fs::create_dir_all(away.join("x")).unwrap();
        for n in ["a.pmx", "b.pmx"] {
            std::fs::rename(dir.join("models").join(n), away.join(n)).unwrap();
        }
        std::fs::copy(dir.join("models/c.pmx"), away.join("c.pmx")).unwrap();
        std::fs::rename(dir.join("models/c.pmx"), away.join("x/c.pmx")).unwrap();
        std::fs::rename(dir.join("song.wav"), away.join("song.wav")).unwrap();
        let (mut scene, _, problems) = open_file(&file);
        assert_eq!(problems.len(), 4, "{problems:?}");
        let left = search_missing(&mut scene, &dir.join("away"));
        assert_eq!(left.len(), 1, "only c is left: {left:?}");
        assert_eq!(left[0].1, 2, "two possible matches");
        assert_eq!(scene.models.len(), 2);
        let a = scene.audio.as_ref().expect("the song was found");
        assert_eq!((a.offset_frames, a.volume, a.muted), (12, 0.7, true));
        // c, picked by hand, still hangs from b
        let MissingRef::Model(cid) = left[0].0 else { panic!() };
        relink_model(&mut scene, cid, &away.join("x/c.pmx")).unwrap();
        let b_id = scene.models[1].id;
        assert!(matches!(scene.models[2].attach, Some((p, _)) if p == b_id));
        let after = save_to(&scene, &file);
        for i in 0..3 {
            assert_eq!(without_paths(entry(&after, i)), without_paths(entry(&before, i)), "model {i}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    // If this fails, after finding one file the others that moved along with it still have
    // to be found one by one.
    #[test]
    fn finding_one_file_finds_the_others_that_moved_with_it() {
        let dir = media_folder("neighbours");
        std::fs::create_dir_all(dir.join("proj")).unwrap();
        let (scene, _, _) = open_file(&media_project(&dir));
        let file = dir.join("proj/dance.hproj");
        save_to(&scene, &file);
        let other = dir.join("usb");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::rename(dir.join("models"), other.join("models")).unwrap();
        std::fs::rename(dir.join("song.wav"), other.join("song.wav")).unwrap();
        let (mut scene, _, _) = open_file(&file);
        assert_eq!(scene.missing_models.len(), 3);
        let first = scene.missing_models[0].clone();
        relink_model(&mut scene, first.id, &other.join("models/a.pmx")).unwrap();
        assert_eq!(relink_neighbours(&mut scene, first.path.as_ref().unwrap(), &other.join("models/a.pmx")), 3);
        assert!(scene.missing_models.is_empty() && scene.missing_audio.is_none());
        assert!(scene.models[2].attach.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // If this fails, files or folders named in Japanese, Chinese or Thai don't open, don't
    // save, or aren't found again after the project's folder is moved (paths must stay UTF-8
    // all the way through, on Windows too).
    #[test]
    fn japanese_chinese_and_thai_file_and_folder_names_open_save_and_move() {
        let root = std::env::temp_dir().join(format!("hanabi-test-utf8-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("ハナビ 舞台 中文 สเตจ");
        let models = dir.join("モデル/模型");
        std::fs::create_dir_all(dir.join("テクスチャ")).unwrap();
        std::fs::create_dir_all(&models).unwrap();
        let pmx = crate::formats::pmx::tests::TinyPmx::default().bytes().0;
        let names = ["初音ミク風.pmx", "舞者.pmx", "นางรำ.pmx"];
        for n in names {
            std::fs::write(models.join(n), &pmx).unwrap();
        }
        std::fs::write(dir.join("小道具 ไมค์.x"), "xof 0303txt 0032\nMesh {\n3; 0;0;0;, 1;0;0;, 0;1;0;; 1; 3;0,1,2;;\n}\n").unwrap();
        std::fs::write(dir.join("ダンス 舞蹈 ท่าเต้น.vmd"), crate::formats::vmd::write(&crate::demo::dance())).unwrap();
        let pose = crate::formats::vpd::Pose { model_name: "テスト".into(), bones: vec![("上半身".into(), Vec3::ZERO, Quat::from_rotation_x(0.3))], morphs: vec![] };
        std::fs::write(dir.join("ポーズ ท่า.vpd"), crate::formats::vpd::write(&pose)).unwrap();
        std::fs::copy(media_folder("utf8-song").join("song.wav"), dir.join("歌 เพลง.wav")).unwrap();
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join(format!("hanabi-test-missing-utf8-song-{}", std::process::id())));
        // a texture in a Japanese folder, named in Thai, as a model refers to it
        image::RgbaImage::from_pixel(2, 2, image::Rgba([200, 30, 30, 255])).save(dir.join("テクスチャ/ผิว.png")).unwrap();
        let tex = crate::findfile::find_texture(&dir, "テクスチャ\\ผิว.png").expect("the texture is found");
        assert_eq!(crate::render::decode_image(&tex).map(|t| (t.0, t.1)), Some((2, 2)));

        let mut scene = Scene::new();
        scene.models.clear();
        for n in names {
            scene.load_path(&models.join(n)).unwrap_or_else(|e| panic!("{n}: {e}"));
        }
        scene.selected = Some(0);
        for n in ["ダンス 舞蹈 ท่าเต้น.vmd", "ポーズ ท่า.vpd", "歌 เพลง.wav", "小道具 ไมค์.x"] {
            scene.load_path(&dir.join(n)).unwrap_or_else(|e| panic!("{n}: {e}"));
        }
        assert_eq!(scene.models.len(), 4, "three models and the prop");
        let keys = scene.models[0].motion.key_count();
        assert!(keys > 0);

        // save under a Thai / Chinese / Japanese name, twice (the .bak too), and open again
        let file = dir.join("โปรเจกต์ 项目 プロジェクト.hproj");
        let look = busy_look();
        let text = save(&scene, &look.0, &look.1, &look.2, Some(&file)).unwrap();
        write_safely(&file, &text, true).unwrap();
        write_safely(&file, &text, true).unwrap();
        assert!(dir.join("โปรเจกต์ 项目 プロジェクト.hproj.bak").is_file());
        assert_eq!(autosave_path(Some(&file)), dir.join("โปรเจกต์ 项目 プロジェクト.autosave.hproj"));
        let (back, _, problems) = open_file(&file);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(back.models.iter().map(|m| m.data.path.clone()).collect::<Vec<_>>(), scene.models.iter().map(|m| m.data.path.clone()).collect::<Vec<_>>());
        assert_eq!((back.models[0].motion.key_count(), back.audio.is_some()), (keys, true));

        // the whole folder moved and renamed: everything is found next to the project
        let moved = root.join("移動した 移动 ย้ายแล้ว");
        std::fs::rename(&dir, &moved).unwrap();
        let (back, _, problems) = open_file(&moved.join("โปรเจกต์ 项目 プロジェクト.hproj"));
        assert!(problems.is_empty() && back.missing_models.is_empty(), "{problems:?}");
        assert_eq!(back.models[2].data.path.as_deref(), Some(moved.join("モデル/模型/นางรำ.pmx").as_path()));
        assert!(back.audio.as_ref().is_some_and(|a| a.path == moved.join("歌 เพลง.wav")));
        let _ = std::fs::remove_dir_all(&root);
    }

    fn open_file(file: &std::path::Path) -> (Scene, Project, Vec<String>) {
        open_scene(&std::fs::read_to_string(file).unwrap(), file).unwrap()
    }

    fn save_to(scene: &Scene, file: &std::path::Path) -> String {
        let look = busy_look();
        let text = save(scene, &look.0, &look.1, &look.2, Some(file)).unwrap();
        std::fs::write(file, &text).unwrap();
        text
    }

    // If this fails, relative paths are worked out wrongly, and a moved project can't find
    // the files next to it.
    #[cfg(unix)]
    #[test]
    fn relative_paths_are_worked_out_from_the_project_folder() {
        use std::path::Path;
        assert_eq!(relative_path(Path::new("/m/dance/proj"), Path::new("/m/dance/models/a.pmx")).as_deref(), Some("../models/a.pmx"));
        assert_eq!(relative_path(Path::new("/m/dance"), Path::new("/m/dance/models/a.pmx")).as_deref(), Some("models/a.pmx"));
        assert_eq!(relative_path(Path::new("/m/dance"), Path::new("/x/a.pmx")), None, "only the root in common: no relative path");
        assert_eq!(join_relative(Path::new("/n/dance/proj"), "../models/a.pmx"), Path::new("/n/dance/models/a.pmx"));
    }

    // If this fails, moving a project folder together with its models and song (another drive,
    // another computer) makes them show as missing: their place relative to the project must be
    // saved, and tried first when it opens.
    #[test]
    fn project_moved_together_with_its_files_opens_with_nothing_missing() {
        let dir = media_folder("moved");
        let (scene, _, problems) = open_file(&media_project(&dir));
        assert!(problems.is_empty(), "{problems:?}");
        // saved in its own folder next to the models: only the relative path can find them
        std::fs::create_dir_all(dir.join("proj")).unwrap();
        let text = save_to(&scene, &dir.join("proj/dance.hproj"));
        assert_eq!(entry(&text, 0)["rel_path"], "../models/a.pmx");
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["audio_rel"], "../song.wav");
        let moved = dir.with_file_name(format!("{}-new-place", dir.file_name().unwrap().to_string_lossy()));
        let _ = std::fs::remove_dir_all(&moved);
        std::fs::rename(&dir, &moved).unwrap();
        let (scene, _, problems) = open_file(&moved.join("proj/dance.hproj"));
        assert!(problems.is_empty() && scene.missing_models.is_empty() && scene.missing_audio.is_none(), "{problems:?}");
        assert_eq!(scene.models.len(), 3);
        assert!(scene.models.iter().all(|m| m.data.path.as_ref().unwrap().starts_with(&moved)));
        assert_eq!(scene.models[0].motion.key_count(), 3, "the keys came along");
        assert!(scene.models[2].attach.is_some(), "the prop is still attached");
        let a = scene.audio.as_ref().expect("the song was found");
        assert_eq!((a.offset_frames, a.volume, a.muted), (12, 0.7, true));
        let _ = std::fs::remove_dir_all(&moved);
    }

    // If this fails, a background picture or video isn't saved with the project, isn't found
    // again when the project folder moves, or older projects don't open with the plain colour.
    #[test]
    fn background_picture_moves_with_the_project_and_old_projects_keep_the_colour() {
        let dir = media_folder("backdrop");
        let (mut scene, _, problems) = open_file(&media_project(&dir));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(scene.stage.backdrop, crate::backdrop::Backdrop::default(), "an old project opens with the colour background");
        std::fs::create_dir_all(dir.join("bg")).unwrap();
        std::fs::write(dir.join("bg/sky.png"), b"png").unwrap();
        std::fs::write(dir.join("bg/ref.mp4"), b"mp4").unwrap();
        let b = &mut scene.stage.backdrop;
        b.kind = crate::backdrop::BgKind::Video;
        b.picture = Some(dir.join("bg/sky.png"));
        b.picture_fit = crate::backdrop::BgFit::Stretch;
        b.video = Some(dir.join("bg/ref.mp4"));
        b.video_offset = 15;
        b.video_overlay = true;
        let text = save_to(&scene, &dir.join("dance.hproj"));
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["backdrop_picture_rel"], "bg/sky.png");
        assert_eq!(v["backdrop_video_rel"], "bg/ref.mp4");
        std::fs::write(dir.join("dance.hproj"), &text).unwrap();
        let moved = dir.with_file_name(format!("{}-new-place", dir.file_name().unwrap().to_string_lossy()));
        let _ = std::fs::remove_dir_all(&moved);
        std::fs::rename(&dir, &moved).unwrap();
        let (scene, _, _) = open_file(&moved.join("dance.hproj"));
        let b = &scene.stage.backdrop;
        assert_eq!(b.kind, crate::backdrop::BgKind::Video);
        assert_eq!(b.picture.as_deref(), Some(moved.join("bg/sky.png").as_path()));
        assert_eq!(b.video.as_deref(), Some(moved.join("bg/ref.mp4").as_path()));
        assert_eq!((b.picture_fit, b.video_offset, b.video_overlay), (crate::backdrop::BgFit::Stretch, 15, true));
        // an untouched background isn't written at all (older versions read the file as before)
        let (plain, _, _) = open_file(&media_project(&media_folder("backdrop-plain")));
        let text = save_to(&plain, &std::env::temp_dir().join("hanabi-backdrop-plain.hproj"));
        assert!(serde_json::from_str::<serde_json::Value>(&text).unwrap().get("backdrop").is_none());
        let _ = std::fs::remove_dir_all(&moved);
        let _ = std::fs::remove_dir_all(media_folder("backdrop-plain"));
    }

    // If this fails, the draw order of models and props is lost when the project is saved
    // and opened again (or when one of them is missing), or older projects don't draw in
    // the Scene list's order.
    #[test]
    fn draw_order_is_saved_and_old_projects_keep_the_list_order() {
        let dir = media_folder("draworder");
        let file = media_project(&dir);
        let (mut scene, _, _) = open_file(&file);
        assert!(scene.draw_order.is_empty(), "an old project keeps today's order");
        assert_eq!(scene.draw_sequence(), vec![0, 1, 2]);
        let ids: Vec<u64> = scene.models.iter().map(|m| m.id).collect();
        // the list's own order isn't stored
        scene.set_draw_order(ids.clone());
        assert!(scene.draw_order.is_empty());
        scene.set_draw_order(vec![ids[2], ids[0], ids[1]]);
        assert_eq!(scene.draw_sequence(), vec![2, 0, 1]);
        let text = save_to(&scene, &file);
        assert_eq!(serde_json::from_str::<serde_json::Value>(&text).unwrap()["draw_order"], serde_json::json!([2, 0, 1]));
        let name = |s: &Scene, i: usize| s.models[i].data.path.as_ref().unwrap().file_name().unwrap().to_string_lossy().to_string();
        let (scene, _, _) = open_file(&file);
        let order: Vec<String> = scene.draw_sequence().into_iter().map(|i| name(&scene, i)).collect();
        assert_eq!(order, ["c.pmx", "a.pmx", "b.pmx"]);
        // a missing model keeps its place in the order
        std::fs::remove_file(dir.join("models/a.pmx")).unwrap();
        let (scene, _, _) = open_file(&file);
        let order: Vec<String> = scene.draw_sequence().into_iter().map(|i| name(&scene, i)).collect();
        assert_eq!(order, ["c.pmx", "b.pmx"]);
        let text = save_to(&scene, &file);
        assert_eq!(serde_json::from_str::<serde_json::Value>(&text).unwrap()["draw_order"], serde_json::json!([2, 0, 1]));
        // a new model goes last
        let mut scene = scene;
        scene.load_path(&dir.join("models/b.pmx")).unwrap();
        assert_eq!(scene.draw_sequence().last(), Some(&2));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // If this fails, attach keys (whole object and single bones) or prop keys are lost when the
    // project is saved and opened again, or a key on a missing model doesn't come back when
    // the model is found.
    #[test]
    fn attach_keys_and_prop_keys_survive_save_and_reopen() {
        let dir = media_folder("attachkeys");
        let file = media_project(&dir);
        let (mut scene, _, _) = open_file(&file);
        let (a, b) = (scene.models[0].id, scene.models[1].id);
        // c (a prop-like object, already on b) gets keys: b's bone 1, then the world, then a
        scene.frame = 0.0;
        scene.evaluate();
        scene.frame = 30.0;
        scene.evaluate();
        scene.key_attach(2, None, None).unwrap();
        scene.frame = 60.0;
        scene.evaluate();
        scene.key_attach(2, None, Some((a, 1))).unwrap();
        // a's bone 1 holds b's bone 1
        scene.key_attach(0, Some(1), Some((b, 1))).unwrap();
        scene.models[2].prop_keys = vec![crate::attach::PropKey { frame: 5, pos: Vec3::new(1.0, 2.0, 3.0), rot: Vec3::new(0.0, 90.0, 0.0), scale: 2.0, opacity: 0.5, visible: false }];
        let before: Vec<(Vec<crate::attach::AttachTrack>, Vec<crate::attach::PropKey>)> = scene.models.iter().map(|m| (m.attach_tracks.clone(), m.prop_keys.clone())).collect();
        save_to(&scene, &file);
        let (again, _, _) = open_file(&file);
        let ids = |s: &Scene| s.models.iter().map(|m| m.id).collect::<Vec<u64>>();
        let (old_ids, new_ids) = (ids(&scene), ids(&again));
        let renamed = |t: &[crate::attach::AttachTrack]| -> Vec<crate::attach::AttachTrack> {
            t.iter().cloned().map(|mut t| {
                for k in &mut t.keys {
                    k.to = k.to.map(|(id, bi)| (new_ids[old_ids.iter().position(|x| *x == id).unwrap()], bi));
                }
                t
            }).collect()
        };
        for (i, (tracks, props)) in before.iter().enumerate() {
            assert_eq!(again.models[i].attach_tracks, renamed(tracks), "model {i}'s attach keys");
            assert_eq!(&again.models[i].prop_keys, props, "model {i}'s prop keys");
        }
        assert_eq!(again.models[2].attach_tracks[0].keys.len(), 3);
        // an older project (only "attach"): the prop's attach becomes one key at frame 0
        let mut old: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        for m in old["models"].as_array_mut().unwrap() {
            m.as_object_mut().unwrap().remove("attach_keys");
        }
        old["models"][2]["attach"] = serde_json::json!([1, scene.models[1].data.bones[1].name]);
        let (older, _, _) = open_scene(&old.to_string(), &file).unwrap();
        let t = &older.models[2].attach_tracks;
        assert_eq!((t.len(), t[0].keys.len(), t[0].keys[0].frame), (1, 1, 0));
        assert_eq!(t[0].keys[0].to, Some((older.models[1].id, 1)));
        assert!(older.models[0].attach_tracks.is_empty());
        // b missing: the keys on it wait, and come back when it's found
        std::fs::rename(dir.join("models/b.pmx"), dir.join("b-moved.pmx")).unwrap();
        let (mut gone, _, _) = open_file(&file);
        let waiting = gone.models[0].attach_tracks.iter().find(|t| t.bone == Some(1)).unwrap().keys[0].clone();
        assert!(waiting.to.is_none() && waiting.missing.as_ref().is_some_and(|m| m.1 == scene.models[1].data.bones[1].name));
        let text = save_to(&gone, &dir.join("gone.hproj"));
        assert!(text.contains("attach_keys"));
        let mid = gone.missing_models[0].id;
        let at = relink_model(&mut gone, mid, &dir.join("b-moved.pmx")).unwrap();
        let back = gone.models[0].attach_tracks.iter().find(|t| t.bone == Some(1)).unwrap().keys[0].clone();
        assert_eq!(back.to, Some((gone.models[at].id, 1)), "back on b's bone when b is found");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // If this fails, projects saved before relative paths existed stop opening, or don't
    // start saving relative paths.
    #[test]
    fn old_project_with_only_full_paths_opens_and_a_new_save_adds_relative_paths() {
        let dir = media_folder("oldpaths");
        let file = media_project(&dir);
        let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        v.as_object_mut().unwrap().remove("audio_rel");
        for m in v["models"].as_array_mut().unwrap() {
            m.as_object_mut().unwrap().remove("rel_path");
        }
        std::fs::write(&file, v.to_string()).unwrap();
        let (scene, _, problems) = open_file(&file);
        assert!(problems.is_empty() && scene.models.len() == 3 && scene.audio.is_some(), "{problems:?}");
        let text = save_to(&scene, &file);
        assert_eq!(entry(&text, 1)["rel_path"], "models/b.pmx");
        assert_eq!(serde_json::from_str::<serde_json::Value>(&text).unwrap()["audio_rel"], "song.wav");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // If this fails, a file moved to another sub-folder of the project isn't found by its name,
    // or a name that matches several files picks one at random (it must ask instead).
    #[test]
    fn file_moved_inside_the_project_folder_is_found_by_name_only_when_one_matches() {
        let dir = media_folder("byname");
        let file = media_project(&dir);
        std::fs::create_dir_all(dir.join("deep/er")).unwrap();
        std::fs::rename(dir.join("models/b.pmx"), dir.join("deep/er/b.pmx")).unwrap();
        // two copies of c: which one is meant can't be told
        std::fs::create_dir_all(dir.join("one")).unwrap();
        std::fs::create_dir_all(dir.join("two")).unwrap();
        std::fs::copy(dir.join("models/c.pmx"), dir.join("one/c.pmx")).unwrap();
        std::fs::rename(dir.join("models/c.pmx"), dir.join("two/c.pmx")).unwrap();
        let (scene, _, _) = open_file(&file);
        assert_eq!(scene.models.len(), 2, "a and b loaded");
        assert!(scene.models.iter().any(|m| m.data.path.as_deref() == Some(&dir.join("deep/er/b.pmx"))));
        assert_eq!(scene.missing_models.len(), 1);
        assert!(scene.missing_models[0].path.as_ref().unwrap().ends_with("c.pmx"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // If this fails, saving a project somewhere else while a file is missing leaves that file's
    // relative path pointing from the old folder (or changes more than that path).
    #[test]
    fn missing_file_gets_a_new_relative_path_when_saved_elsewhere() {
        let dir = media_folder("saveas");
        let file = media_project(&dir);
        let before = entry(&std::fs::read_to_string(&file).unwrap(), 1);
        std::fs::remove_file(dir.join("models/b.pmx")).unwrap();
        let (scene, _, _) = open_file(&file);
        std::fs::create_dir_all(dir.join("proj")).unwrap();
        let text = save_to(&scene, &dir.join("proj/dance.hproj"));
        let mut after = entry(&text, 1);
        assert_eq!(after["rel_path"], "../models/b.pmx");
        after["rel_path"] = before["rel_path"].clone();
        assert_eq!(after, before, "nothing else changed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // If this fails, opening a project whose model file is missing and saving it loses that
    // model's work (keys, curves, layers, modifiers, name, group, attach, physics tweaks, prop
    // values): its saved entry must come back unchanged, save after save.
    #[test]
    fn missing_model_keeps_all_its_saved_data_through_three_saves() {
        let dir = media_folder("keep");
        let file = media_project(&dir);
        let original = std::fs::read_to_string(&file).unwrap();
        std::fs::remove_file(dir.join("models").join("a.pmx")).unwrap();
        let look = busy_look();
        let mut text = original.clone();
        for round in 0..3 {
            let (scene, _, problems) = open_scene(&text, &file).expect("opens");
            assert_eq!(scene.models.len(), 2, "round {round}: the other two load");
            assert_eq!(scene.missing_models.len(), 1, "round {round}: the missing one is kept");
            assert!(!problems.is_empty());
            text = save(&scene, &look.0, &look.1, &look.2, Some(&file)).unwrap();
            assert_eq!(entry(&text, 0), entry(&original, 0), "round {round}: the missing model's entry is unchanged");
        }
        let back = load(&text).unwrap();
        assert_eq!(back.models.len(), 3);
        assert_eq!(back.models[0].motion.key_count(), load(&original).unwrap().models[0].motion.key_count());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // If this fails, a missing model listed before a prop makes the prop attach to the wrong
    // model (attachments went by place in the list).
    #[test]
    fn missing_model_before_an_attached_one_keeps_the_attachment_right() {
        let dir = media_folder("attach");
        let file = media_project(&dir);
        std::fs::remove_file(dir.join("models").join("a.pmx")).unwrap();
        let (scene, _, _) = open_scene(&std::fs::read_to_string(&file).unwrap(), &file).unwrap();
        let (b, c) = (&scene.models[0], &scene.models[1]);
        assert_eq!(b.data.path.as_ref().unwrap().file_name().unwrap(), "b.pmx");
        assert_eq!(c.attach.map(|a| a.0), Some(b.id), "c is still attached to b");
        let look = busy_look();
        let text = save(&scene, &look.0, &look.1, &look.2, Some(&file)).unwrap();
        assert_eq!(load(&text).unwrap().models[2].attach.as_ref().map(|a| a.0), Some(1), "and saves as attached to b's place");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // If this fails, a missing song loses its start frame, volume or mute when the project is
    // saved.
    #[test]
    fn missing_song_keeps_its_settings() {
        let dir = media_folder("song");
        let file = media_project(&dir);
        std::fs::remove_file(dir.join("song.wav")).unwrap();
        let (scene, _, problems) = open_scene(&std::fs::read_to_string(&file).unwrap(), &file).unwrap();
        assert!(scene.audio.is_none());
        let m = scene.missing_audio.clone().expect("kept");
        assert_eq!((m.offset, m.volume, m.muted), (12, 0.7, true));
        assert!(problems.iter().any(|p| p.contains("song.wav")));
        let look = busy_look();
        let back = load(&save(&scene, &look.0, &look.1, &look.2, Some(&file)).unwrap()).unwrap();
        assert_eq!(back.audio.as_ref().map(|a| a.1), Some(12));
        assert_eq!((back.audio_volume, back.audio_muted), (0.7, true));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // If this fails, a project with nothing missing opens with placeholders or saves
    // differently than before.
    #[test]
    fn nothing_missing_opens_and_saves_as_before() {
        let dir = media_folder("none");
        let file = media_project(&dir);
        let original = std::fs::read_to_string(&file).unwrap();
        let (scene, _, problems) = open_scene(&original, &file).unwrap();
        assert!(problems.is_empty() && scene.missing_models.is_empty() && scene.missing_audio.is_none());
        let look = busy_look();
        let text = save(&scene, &look.0, &look.1, &look.2, Some(&file)).unwrap();
        let (a, b) = (serde_json::from_str::<serde_json::Value>(&text).unwrap(), serde_json::from_str::<serde_json::Value>(&original).unwrap());
        assert_eq!(a["models"], b["models"], "the models are saved the same");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // If this fails, a colour LUT whose file is missing loses its path when the project is
    // saved (it must stay, so the look comes back when the file does).
    #[test]
    fn missing_lut_path_is_saved_back_unchanged() {
        let scene = busy_scene();
        let (fx, mut grade, render) = busy_look();
        grade.lut = Some(PathBuf::from("/nowhere/look.cube"));
        let back = load(&save(&scene, &fx, &grade, &render, None).unwrap()).unwrap();
        assert_eq!(back.grade.lut, Some(PathBuf::from("/nowhere/look.cube")));
    }

    #[test]
    fn opening_a_project_plays_no_song_slice_but_a_frame_step_does() {
        // If this fails, "Play WAV with frame" blips the song when a project opens (or after
        // undo / an AI command), or stays silent when the user steps a frame: only
        // Scene::user_set_frame may queue the slice (scrub_pending).
        let dir = media_folder("scrub");
        let (mut scene, _, _) = open_file(&media_project(&dir));
        scene.audio_scrub = true;
        assert_eq!(scene.audio.as_ref().map(|a| a.offset_frames), Some(12), "the song starts later than frame 0");
        let due = |s: &mut Scene| crate::scene::scrub_snippet_due(std::mem::take(&mut s.scrub_pending), s.playing, s.audio_scrub);
        assert!(!due(&mut scene), "opening the project queued a slice");
        // moves that aren't the user's: AI / scripted frame changes, undo restoring a frame
        scene.set_frame(scene.frame + 5.0);
        assert!(!due(&mut scene), "a non-user frame change queued a slice");
        // a frame step by the user
        scene.user_set_frame(scene.frame + 1.0);
        assert!(due(&mut scene), "a frame step didn't queue the slice");
        assert!(!due(&mut scene), "the slice plays once per move");
        // while playing the song follows by itself, no slice
        scene.user_set_frame(scene.frame + 1.0);
        assert!(!crate::scene::scrub_snippet_due(std::mem::take(&mut scene.scrub_pending), true, true));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
