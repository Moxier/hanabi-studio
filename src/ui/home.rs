//! Welcome screen and project library, confirmations before actions that can't be undone,
//! and unsaved-changes tracking.

use crate::app::{App, Workspace};
use crate::effects::EffectGraph;
use crate::grade::ColorGrade;
use crate::material::SceneLight;
use crate::scene::Scene;
use crate::ui::theme;
use egui::{Color32, RichText};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RecentProject {
    pub path: PathBuf,
    pub name: String,
    pub opened_secs: u64,
    pub thumb: Option<PathBuf>,
    /// Pinned projects stay at the top of the library and are never dropped from it.
    #[serde(default)]
    pub pinned: bool,
}

/// The app's settings folder: `<config>/hanabi-studio` (Linux ~/.config, Windows %APPDATA%,
/// macOS Application Support). Portable mode: with a `portable.txt` next to the program, a
/// `config` folder beside it is used instead.
pub fn config_dir() -> PathBuf {
    // tests never read or write the person's own settings, recent list or presets
    if cfg!(test) {
        return std::env::temp_dir().join(format!("hanabi-test-config-{}", std::process::id()));
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.to_path_buf())) {
        if dir.join("portable.txt").is_file() {
            return dir.join("config");
        }
    }
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("hanabi-studio")
}

pub fn load_recent() -> Vec<RecentProject> {
    std::fs::read_to_string(config_dir().join("recent.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn save_recent(v: &[RecentProject]) {
    if let Ok(s) = serde_json::to_string_pretty(v) {
        let _ = crate::prefs::write_atomic(&config_dir().join("recent.json"), &s);
    }
}

pub fn thumb_path_for(project: &Path) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    project.hash(&mut h);
    config_dir().join("thumbs").join(format!("{:016x}.png", h.finish()))
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// "2026-11-10 14:05" (UTC) from Unix seconds, without a date library.
pub fn fmt_date(secs: u64) -> String {
    let days = (secs / 86400) as i64;
    let rem = secs % 86400;
    // civil-from-days (proleptic Gregorian)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02} UTC", rem / 3600, (rem / 60) % 60)
}

/// Actions that need a "are you sure?" first.
#[derive(Clone)]
pub enum ConfirmAction {
    DeleteModel(u64),
    DeleteGroup(u64),
    NewProject,
    OpenProject(PathBuf),
    OpenProjectDialog,
    OpenSample,
    GoHome,
    Quit,
    /// "Start from a model…": a new project with this model (the file was picked first).
    NewWithModel(PathBuf),
    ClearScreenFx,
    ClearGraph,
    ReplaceGraph(String),
    MaterialAuto(String),
    RemoveAudio,
    ClearMotion(u64),
    /// (model id, layer id)
    DeleteLayer(u64, u64),
    DeletePose(PathBuf),
    ClearCameraMotion,
    SetLights(Vec<SceneLight>, String),
    DeleteLight(u64),
    /// Render, replacing the last render's file.
    RenderReplace,
    /// Render to the next free name ("dance 2.mp4"), which becomes the output path.
    RenderKeepBoth,
}

#[derive(Clone)]
pub struct Confirm {
    pub title: String,
    pub message: String,
    pub ok: String,
    pub action: ConfirmAction,
    /// A second way to go on ("Keep both"), between the first and Cancel.
    pub other: Option<(String, ConfirmAction)>,
}

pub const WAIT_FOR_RENDER: &str = "Wait for the render or cancel it first";

impl App {
    pub fn ask(&mut self, title: &str, message: &str, ok: &str, action: ConfirmAction) {
        self.confirm = Some(Confirm { title: title.into(), message: message.into(), ok: ok.into(), action, other: None });
    }

    /// A render works on the open project: nothing may replace it meanwhile (says so and
    /// returns true).
    pub fn render_blocks(&mut self, action: &ConfirmAction) -> bool {
        use ConfirmAction as A;
        let replaces = matches!(action, A::NewProject | A::NewWithModel(_) | A::OpenProject(_) | A::OpenProjectDialog | A::OpenSample);
        if replaces && self.rendering() {
            self.set_error(WAIT_FOR_RENDER);
            return true;
        }
        false
    }

    pub fn rendering(&self) -> bool {
        self.job.is_some() || self.still_job.is_some()
    }

    /// Ask only when there are unsaved changes; otherwise do it straight away.
    pub fn guard_unsaved(&mut self, action: ConfirmAction, what: &str) {
        if self.render_blocks(&action) {
            return;
        }
        self.refresh_dirty(true);
        if self.dirty {
            self.ask("Unsaved changes", &format!("Your project has changes that aren't saved. {what} anyway? The changes will be lost."), "Discard changes", action);
        } else {
            self.run_confirmed(action);
        }
    }

    pub fn run_confirmed(&mut self, action: ConfirmAction) {
        // (a question asked before the render started)
        if self.render_blocks(&action) {
            return;
        }
        match action {
            ConfirmAction::DeleteLayer(m, l) => self.delete_layer(m, l),
            ConfirmAction::DeletePose(p) => {
                let e = crate::poselib::PoseEntry { name: p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), category: String::new(), path: p };
                match crate::poselib::delete(&e) {
                    Ok(()) => {
                        self.pose_lib = None;
                        self.set_status(format!("Deleted pose “{}”", e.name));
                    }
                    Err(x) => self.set_error(format!("Could not delete the pose: {x}")),
                }
            }
            ConfirmAction::DeleteLight(id) => {
                if let Some(k) = self.scene.light_by_id(id) {
                    let name = self.scene.lights.remove(k).light.name;
                    if self.sel_light == Some(id) {
                        self.sel_light = None;
                    }
                    self.set_status(format!("Removed light “{name}”"));
                }
            }
            ConfirmAction::DeleteModel(id) => {
                if let Some(i) = self.scene.model_by_id(id) {
                    let name = self.scene.models[i].name().to_string();
                    self.scene.remove_model(i);
                    self.sel_bone = None;
                    self.reset_material_view();
                    self.set_status(format!("Removed “{name}”"));
                }
            }
            ConfirmAction::DeleteGroup(id) => {
                let name = self.scene.group_index(id).map(|g| self.scene.groups[g].name.clone()).unwrap_or_default();
                self.scene.delete_group(id, false);
                self.sel_bone = None;
                self.reset_material_view();
                self.set_status(format!("Deleted group “{name}” and everything in it"));
            }
            ConfirmAction::NewProject => self.new_project(),
            ConfirmAction::RenderReplace => self.start_render_job(),
            ConfirmAction::RenderKeepBoth => {
                self.render_settings.path = crate::export::next_free(&self.render_settings.path);
                self.start_render_job();
            }
            ConfirmAction::NewWithModel(p) => {
                self.new_project();
                self.open_path(&p);
            }
            ConfirmAction::OpenProject(p) => {
                match self.load_project(&p) {
                    Ok(m) => self.set_status(m),
                    Err(e) => self.set_error(e),
                }
                self.home = false;
            }
            ConfirmAction::OpenProjectDialog => {
                if let Some(p) = rfd::FileDialog::new().add_filter("Hanabi project", &["hproj"]).pick_file() {
                    match self.load_project(&p) {
                        Ok(m) => self.set_status(m),
                        Err(e) => self.set_error(e),
                    }
                    self.home = false;
                }
            }
            ConfirmAction::OpenSample => self.open_sample(),
            ConfirmAction::GoHome => {
                self.audio.stop();
                self.scene.playing = false;
                self.recent = load_recent();
                self.home = true;
            }
            ConfirmAction::Quit => {
                self.allow_close = true;
                self.ctx_close = true;
            }
            ConfirmAction::ClearScreenFx => {
                for id in self.graph.chain_ids() {
                    self.graph.remove(id);
                }
            }
            ConfirmAction::ClearGraph => {
                self.graph = EffectGraph::empty();
                self.nodes.multi.clear();
                self.nodes.selected = None;
                self.nodes.fit_pending = true;
            }
            ConfirmAction::ReplaceGraph(name) => {
                self.apply_preset(&name, true);
            }
            ConfirmAction::MaterialAuto(name) => {
                self.graph.mat_fx.remove(&name);
            }
            ConfirmAction::RemoveAudio => {
                self.audio.stop();
                self.scene.audio = None;
            }
            ConfirmAction::ClearMotion(id) => {
                if let Some(i) = self.scene.model_by_id(id) {
                    self.checkpoint();
                    let name = self.scene.models[i].motion.model_name.clone();
                    self.scene.models[i].motion = crate::motion::Motion { model_name: name, ..Default::default() };
                    self.set_status("Cleared the motion (Ctrl+Z to undo)");
                }
            }
            ConfirmAction::ClearCameraMotion => {
                self.checkpoint();
                self.scene.camera_motion = Default::default();
                self.set_status("Cleared the camera motion (Ctrl+Z to undo)");
            }
            ConfirmAction::SetLights(l, name) => {
                self.set_lights(l);
                self.set_status(format!("Loaded light rig “{name}”"));
            }
        }
    }

    pub fn confirm_window(&mut self, ctx: &egui::Context) {
        let Some(c) = self.confirm.clone() else { return };
        let mut result = None;
        let mut other = None;
        egui::Modal::new(egui::Id::new("confirm")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new(&c.title).strong().size(16.0));
            ui.add_space(4.0);
            ui.label(&c.message);
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(RichText::new(&c.ok).color(Color32::WHITE)).min_size(theme::BUTTON_MIN).fill(Color32::from_rgb(190, 60, 70))).clicked() {
                    result = Some(true);
                }
                if let Some((label, a)) = &c.other {
                    if theme::button(ui, label).clicked() {
                        other = Some(a.clone());
                    }
                }
                if theme::button(ui, "Cancel").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    result = Some(false);
                }
            });
        });
        if let Some(a) = other {
            self.confirm = None;
            self.run_confirmed(a);
            return;
        }
        match result {
            Some(true) => {
                self.confirm = None;
                self.run_confirmed(c.action);
            }
            Some(false) => self.confirm = None,
            None => {}
        }
    }

    /// Compare the project with what was last saved (checked every second, or now when `force`).
    pub fn refresh_dirty(&mut self, force: bool) {
        if !force && self.frame_count % 60 != 0 {
            return;
        }
        // Settings are compared through a small fingerprint (no keyframes); keyframe edits are
        // counted through undo steps. Serialising a dense dance every second made the app stutter.
        let cur = crate::project::fingerprint(&self.scene, &self.graph, &self.grade, &self.render_settings);
        self.dirty = cur != self.saved_state || self.edit_rev != self.saved_rev;
    }

    pub fn mark_saved(&mut self) {
        self.saved_state = crate::project::fingerprint(&self.scene, &self.graph, &self.grade, &self.render_settings);
        self.saved_rev = self.edit_rev;
        self.dirty = false;
    }

    pub fn new_project(&mut self) {
        self.audio.stop();
        let view = self.capture_ui_state();
        self.scene = Scene::new();
        self.free_view = None;
        self.scene.fps = self.prefs.new_project_fps;
        self.graph = EffectGraph::empty();
        self.grade = ColorGrade::default();
        self.apply_scene_view(&view);
        self.project_path = None;
        self.render_settings = crate::export::RenderSettings { path: self.prefs.render_folder_or_home().join("hanabi_render.mp4"), ..Default::default() };
        self.undo.clear();
        self.redo.clear();
        self.pose_clip = None;
        self.sel_bone = None;
        self.sel_keys.clear();
        (self.active_key, self.sel_of) = (None, None);
        self.reset_material_view();
        self.home = false;
        self.ws = Workspace::Animation;
        self.mark_saved();
        self.edits_restart();
        self.set_status("New project. Load a model with Add (Scene panel), then a motion and a song.");
    }

    /// The built-in sample: the demo mannequin with its dance.
    pub fn open_sample(&mut self) {
        self.new_project();
        let i = self.scene.add_model(crate::demo::mannequin());
        self.scene.models[i].motion = crate::demo::dance();
        self.scene.frame = 42.0;
        self.scene.play_end = 240;
        self.sel_bone = self.scene.models[i].data.bone_index("arm_L");
        self.mark_saved();
        self.set_status("Opened the sample project (demo mannequin and dance).");
    }

    pub fn add_recent(&mut self, path: &Path) {
        let mut v = load_recent();
        let pinned = v.iter().any(|r| r.path == path && r.pinned);
        v.retain(|r| r.path != path);
        let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "project".into());
        let thumb = Some(thumb_path_for(path)).filter(|t| t.exists());
        v.insert(0, RecentProject { path: path.to_path_buf(), name, opened_secs: now_secs(), thumb, pinned });
        // Keep up to 100 recent projects (pinned ones always stay).
        let mut unpinned = 0;
        v.retain(|r| {
            if r.pinned {
                return true;
            }
            unpinned += 1;
            unpinned <= 100
        });
        save_recent(&v);
        self.recent = v;
    }

    /// After saving, take a small picture of the scene for the project library.
    pub fn take_pending_thumbnail(&mut self, frame: &mut eframe::Frame) {
        if !self.thumbnail_now() {
            return;
        }
        let Some(project) = self.pending_thumb.take() else { return };
        let Some(gl) = frame.gl().cloned() else { return };
        if let Some(r) = self.renderer.as_mut() {
            r.start_render();
        }
        // one quick frame: a thumbnail never waits for the render quality's samples
        if let Some((w, h, px)) = self.render_offline_sample(&gl, 320, 180, 0.0, true, 0, true) {
            let t = thumb_path_for(&project);
            if let Some(d) = t.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            if image::save_buffer(&t, &px, w, h, image::ColorType::Rgba8).is_ok() {
                self.thumbs.remove(&t);
                self.add_recent(&project);
            }
        }
    }

    pub fn thumb_texture(&mut self, ctx: &egui::Context, path: &Path) -> Option<egui::TextureHandle> {
        if let Some(t) = self.thumbs.get(path) {
            return t.clone();
        }
        let tex = image::open(path).ok().map(|img| {
            let rgba = img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            ctx.load_texture(path.display().to_string(), egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()), egui::TextureOptions::LINEAR)
        });
        self.thumbs.insert(path.to_path_buf(), tex.clone());
        tex
    }
}
