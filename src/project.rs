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

#[derive(Serialize, Deserialize, Clone)]
pub struct ProjGroup {
    pub name: String,
    pub parent: Option<usize>,
    pub visible: bool,
    pub open: bool,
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
}

impl Default for Picture {
    fn default() -> Self {
        let s = crate::scene::StageSettings::default();
        Self { self_shadow: s.self_shadow, ground_shadow: s.ground_shadow, shadow_distance: s.shadow_distance, edges: s.edges, msaa: s.msaa }
    }
}

impl Picture {
    pub fn of(s: &crate::scene::StageSettings) -> Self {
        Self { self_shadow: s.self_shadow, ground_shadow: s.ground_shadow, shadow_distance: s.shadow_distance, edges: s.edges, msaa: s.msaa }
    }
    pub fn apply(&self, s: &mut crate::scene::StageSettings) {
        s.self_shadow = self.self_shadow;
        s.ground_shadow = self.ground_shadow;
        s.shadow_distance = if self.shadow_distance.is_finite() { self.shadow_distance.clamp(10.0, 300.0) } else { 60.0 };
        s.edges = self.edges;
        s.msaa = self.msaa;
    }
}

#[derive(Serialize, Deserialize)]
pub struct Project {
    pub format: String,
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
    #[serde(default)]
    pub physics_substeps: Option<u32>,
    #[serde(default)]
    pub camera_follows_motion: Option<bool>,
    /// The camera's live modifiers.
    #[serde(default)]
    pub camera_modifiers: Vec<crate::modifiers::Modifier>,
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

fn one() -> f32 {
    1.0
}

pub fn save(scene: &Scene, effects: &EffectGraph, grade: &ColorGrade, render: &crate::export::RenderSettings, project_file: Option<&std::path::Path>) -> Result<String, String> {
    let models = scene
        .models
        .iter()
        .map(|m| ProjModel {
            path: m.data.path.clone(),
            demo: m.data.path.is_none(),
            motion: m.layer_motion(0).clone(),
            visible: m.visible,
            physics: m.physics_enabled,
            edge_width: m.edge_width,
            attach: m.attach.and_then(|(id, b)| {
                let idx = scene.model_by_id(id)?;
                Some((idx, scene.models[idx].data.bones.get(b)?.name.clone()))
            }),
            acc_pos: m.acc_pos,
            acc_rot: m.acc_rot,
            acc_scale: m.acc_scale,
            acc_opacity: m.acc_opacity,
            group: m.group.and_then(|g| scene.group_index(g)),
            name: (m.data.name != m.orig_name).then(|| m.data.name.clone()),
            physics_tweaks: (!m.is_accessory()).then(|| m.phys_tweaks.clone()),
            modifiers: m.layer_motion(0).modifiers.clone(),
            layers: if m.layered() { (0..m.layers.len()).map(|i| ProjLayer::of(m, i)).collect() } else { Vec::new() },
            active_layer: m.active_layer,
        })
        .collect();
    let p = Project {
        format: "hanabi-project".into(),
        version: 2,
        models,
        camera_motion: scene.camera_motion.clone(),
        effects: effects.clone(),
        grade: grade.clone(),
        audio: scene.audio.as_ref().map(|a| (a.path.clone(), a.offset_frames)),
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
        audio_volume: scene.audio.as_ref().map(|a| a.volume).unwrap_or(1.0),
        audio_muted: scene.audio.as_ref().map(|a| a.muted).unwrap_or(false),
        frame: scene.frame,
        markers: scene.markers.clone(),
        bpm: scene.bpm,
        beat_offset: scene.beat_offset,
        render: Some(crate::export::RenderSettings { path: render_path_for_save(&render.path, project_file), ..render.clone() }),
        camera: Some(scene.camera.clone()),
        picture: Some(Picture::of(&scene.stage)),
        physics_on: Some(scene.stage.physics),
        physics_substeps: Some(scene.stage.physics_substeps),
        camera_follows_motion: Some(scene.camera_follows_motion),
        camera_modifiers: scene.camera_motion.modifiers.clone(),
    };
    serde_json::to_string(&p).map_err(|e| e.to_string())
}

/// A small fingerprint of everything except keyframes, for the unsaved-changes dot.
/// Keyframe edits are counted separately (every key edit makes an undo step).
pub fn fingerprint(scene: &Scene, effects: &EffectGraph, grade: &ColorGrade, render: &crate::export::RenderSettings) -> String {
    #[derive(Serialize)]
    struct Light<'a> {
        models: Vec<(Option<&'a std::path::Path>, bool, bool, f32, Vec3, Vec3, f32, f32, &'a str, usize)>,
        effects: &'a EffectGraph,
        grade: &'a ColorGrade,
        audio: Option<(&'a std::path::Path, i32, f32, bool)>,
        render: &'a crate::export::RenderSettings,
        picture: Picture,
        physics: (bool, u32, bool),
        fps: f32,
        range: (u32, u32),
        background: [f32; 3],
        light: (Vec3, Vec3),
        physics_cfg: &'a crate::physics::PhysicsCfg,
        groups: Vec<(String, Option<u64>, bool)>,
        membership: Vec<Option<u64>>,
        tweaks: Vec<&'a crate::phystune::PhysicsTweaks>,
        markers: &'a [crate::scene::Marker],
        beats: (f32, f32),
        modifiers: Vec<&'a [crate::modifiers::Modifier]>,
        layers: Vec<(String, crate::layers::Blend, f32, bool, bool, bool)>,
    }
    let l = Light {
        models: scene
            .models
            .iter()
            .map(|m| (m.data.path.as_deref(), m.visible, m.physics_enabled, m.edge_width, m.acc_pos, m.acc_rot, m.acc_scale, m.acc_opacity, m.data.name.as_str(), m.key_count_all()))
            .collect(),
        effects,
        grade,
        audio: scene.audio.as_ref().map(|a| (a.path.as_path(), a.offset_frames, a.volume, a.muted)),
        render,
        picture: Picture::of(&scene.stage),
        physics: (scene.stage.physics, scene.stage.physics_substeps, scene.camera_follows_motion),
        fps: scene.fps,
        range: (scene.play_start, scene.play_end),
        background: scene.stage.background,
        light: (scene.light.color, scene.light.direction),
        physics_cfg: &scene.physics_cfg,
        groups: scene.groups.iter().map(|g| (g.name.clone(), g.parent, g.visible)).collect(),
        membership: scene.models.iter().map(|m| m.group).collect(),
        tweaks: scene.models.iter().map(|m| &m.phys_tweaks).collect(),
        markers: &scene.markers,
        beats: (scene.bpm, scene.beat_offset),
        modifiers: scene.models.iter().flat_map(|m| (0..m.layers.len()).map(move |i| m.layer_motion(i).modifiers.as_slice())).chain([scene.camera_motion.modifiers.as_slice()]).collect(),
        layers: scene.models.iter().flat_map(|m| m.layers.iter().map(|l| (l.name.clone(), l.blend, l.weight, l.mute, l.solo, l.lock))).collect(),
    };
    serde_json::to_string(&l).unwrap_or_default()
}

pub fn load(text: &str) -> Result<Project, String> {
    let p: Project = serde_json::from_str(text).map_err(|e| format!("not a valid project: {e}"))?;
    if p.format != "hanabi-project" {
        return Err("not a Hanabi Studio project".into());
    }
    Ok(p)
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
}
