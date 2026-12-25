//! The Modifiers section of the inspector, for a model's bones and for the camera.
//! Every change is one undo step (a slider drag is one step).

use crate::app::App;
use crate::modifiers::*;
use crate::motion::TrackId;
use crate::ui::{icons, theme};
use egui::{Id, RichText};

#[derive(Clone, Copy, PartialEq)]
pub enum ModOwner {
    Model(usize),
    Camera,
}

/// Something to do after the cards are drawn.
enum CardAct {
    Delete(usize),
    MoveUp(usize),
}

impl App {
    fn mod_list_mut(&mut self, o: ModOwner) -> &mut Vec<Modifier> {
        match o {
            ModOwner::Model(i) => &mut self.scene.models[i].motion.modifiers,
            ModOwner::Camera => &mut self.scene.camera_motion.modifiers,
        }
    }

    pub fn mod_list(&self, o: ModOwner) -> &Vec<Modifier> {
        match o {
            ModOwner::Model(i) => &self.scene.models[i].motion.modifiers,
            ModOwner::Camera => &self.scene.camera_motion.modifiers,
        }
    }

    /// Add a modifier (one undo step).
    pub fn add_modifier(&mut self, owner: ModOwner, m: Modifier) {
        self.checkpoint();
        let name = format!("Added {} ({})", m.kind.name(), m.target_summary());
        self.mod_list_mut(owner).push(m);
        self.scene.mods_check = true;
        self.set_status(name);
    }

    /// Store an edited copy of the list: a new undo step unless this continues a drag.
    fn store_mod_list(&mut self, owner: ModOwner, list: Vec<Modifier>, pointer_down: bool) {
        if !self.mod_drag {
            self.checkpoint();
        }
        self.mod_drag = pointer_down;
        *self.mod_list_mut(owner) = list;
    }

    pub fn modifiers_section(&mut self, ui: &mut egui::Ui, owner: ModOwner) {
        self.mods_panel_seen = true;
        let pointer_down = ui.ctx().input(|i| i.pointer.any_down());
        if !pointer_down {
            self.mod_drag = false;
        }
        let mut list = self.mod_list(owner).clone();
        let on = list.iter().filter(|m| m.enabled).count();
        let note = (on > 0).then(|| format!("{on} on"));
        let id = if owner == ModOwner::Camera { "mods.camera" } else { "mods.model" };
        // Compare only ever covers the owner shown here
        let mine = match owner {
            ModOwner::Model(mi) => crate::scene::Bypass::Model(self.scene.models[mi].id),
            ModOwner::Camera => crate::scene::Bypass::Camera,
        };
        if self.scene.mods_bypass.is_some_and(|b| b != mine) {
            self.scene.mods_bypass = None;
        }
        if !self.fold(ui, id, "Modifiers", note.as_deref().map(|n| (n, theme::ACCENT)), true) {
            self.scene.mods_bypass = None;
            return;
        }

        // what "selected bones" and groups mean for this model
        let (sel_names, groups): (Vec<String>, Vec<String>) = match owner {
            ModOwner::Model(mi) => {
                let m = &self.scene.models[mi];
                let sel = self.selected_bones().into_iter().filter_map(|b| m.data.bones.get(b).map(|b| b.name.clone())).collect();
                let groups = m.data.frames.iter().filter(|f| !f.special && f.items.iter().any(|(is_morph, _)| !is_morph)).map(|f| f.name.clone()).collect();
                (sel, groups)
            }
            ModOwner::Camera => (Vec::new(), Vec::new()),
        };
        let mut add: Option<Modifier> = None;
        let mut add_menu = None;
        ui.horizontal(|ui| {
            // the action-button look, with the menu under it (the empty state opens it too)
            let add_tip = match owner {
                ModOwner::Camera => "Add a live change to the camera motion; the keys stay as they are",
                ModOwner::Model(_) => "Add a live change to the selected bones (or all); the keys stay as they are",
            };
            let add_btn = theme::action_button(ui, crate::ui::icons::PLUS, "Add modifier", add_tip);
            add_menu = Some(egui::Popup::default_response_id(&add_btn));
            egui::Popup::menu(&add_btn).show(|ui| {
                let target = || match owner {
                    ModOwner::Camera => ModTarget::Camera,
                    ModOwner::Model(_) if sel_names.is_empty() => ModTarget::AllBones,
                    ModOwner::Model(_) => ModTarget::Bones(sel_names.clone()),
                };
                if ui.button("Smooth").on_hover_text("Eases into poses and overshoots a little at the ends of moves (or removes jitter)").clicked() {
                    add = Some(Modifier::new(ModKind::Smooth(SmoothParams::default()), target()));
                    ui.close();
                }
                ui.menu_button("Noise", |ui| {
                    for (name, p, tip) in noise_presets(owner == ModOwner::Camera) {
                        if ui.button(name).on_hover_text(tip).clicked() {
                            let mut t = target();
                            // breathing is for the upper body, whatever is selected
                            if name == "Idle breathing" {
                                if let ModOwner::Model(mi) = owner {
                                    let d = &self.scene.models[mi].data;
                                    let upper: Vec<String> = ["上半身", "上半身2"].iter().filter(|n| d.bone_index(n).is_some()).map(|n| n.to_string()).collect();
                                    if !upper.is_empty() {
                                        t = ModTarget::Bones(upper);
                                    }
                                }
                            }
                            add = Some(Modifier::new(ModKind::Noise(p), t));
                            ui.close();
                        }
                    }
                    ui.separator();
                    if ui.button("Custom").on_hover_text("Start from plain settings").clicked() {
                        let mut p = NoiseParams::default();
                        if owner == ModOwner::Camera {
                            p.pos_amp = 0.1;
                        }
                        add = Some(Modifier::new(ModKind::Noise(p), target()));
                        ui.close();
                    }
                });
            });
            if !list.is_empty() {
                let on = self.scene.mods_bypass == Some(mine);
                let tip = if on { "Showing the motion without its modifiers · click to bring them back" } else { "Show the motion without its modifiers (only this one's) · click again to bring them back" };
                if theme::toggle_action(ui, crate::ui::icons::SHOW, "Compare", tip, on).clicked() {
                    self.scene.mods_bypass = (!on).then_some(mine);
                }
            }
        });
        if list.is_empty() {
            if theme::empty_state(ui, crate::ui::icons::MODIFIERS, "No modifiers", Some((crate::ui::icons::PLUS, "Add modifier", "Smooth, noise and more: live changes on top of the keys"))) {
                if let Some(id) = add_menu {
                    egui::Popup::open_id(ui.ctx(), id);
                }
            }
            theme::hint(ui, "Smooth and more: live changes on top of the keys. Turn one off to compare; the keys never change.");
        } else if matches!(owner, ModOwner::Model(_)) {
            theme::hint(ui, "The grey ghost shows the motion without modifiers.");
        }

        // camera cuts (keys one frame apart), counted the way Smooth and Bake find them
        let cam_cuts = (owner == ModOwner::Camera).then(|| crate::keyfit::camera_cuts(&self.scene.camera_motion.camera).len() / 2);
        // Smooth only changes keyed bones: say so when its bones have no keys (noise moves
        // unkeyed bones too, so it needs no note)
        let no_keys: Vec<Option<String>> = list
            .iter()
            .map(|m| {
                let ModOwner::Model(mi) = owner else { return None };
                if !matches!(m.kind, ModKind::Smooth(_)) {
                    return None;
                }
                let md = &self.scene.models[mi];
                let flags = target_flags(m, &md.data, &md.physics_bones);
                let targets: Vec<&str> = flags.iter().enumerate().filter(|(_, on)| **on).map(|(i, _)| md.data.bones[i].name.as_str()).collect();
                let bare: Vec<&str> = targets.iter().copied().filter(|n| md.motion.bones.get(*n).map(|v| v.len() < 2).unwrap_or(true)).collect();
                let explicit = matches!(m.target, ModTarget::Bones(_));
                match (targets.len(), bare.len()) {
                    (0, _) => Some("No bones to change (physics or IK bones are skipped)".to_string()),
                    (_, 0) => None,
                    (1, 1) => Some(format!("{} has no keys yet", bare[0])),
                    (t, b) if b == t => Some(format!("None of the {t} bones has keys yet")),
                    (t, b) if explicit => Some(format!("{b} of {t} bones have no keys")),
                    _ => None,
                }
            })
            .collect();
        let mut changed = false;
        let mut act: Option<CardAct> = None;
        let n = list.len();
        let (play_start, play_end) = (self.scene.play_start, self.scene.play_end);
        for (k, m) in list.iter_mut().enumerate() {
            let id = m.id;
            ui.push_id(id, |ui| {
                theme::card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        changed |= ui.checkbox(&mut m.enabled, "").on_hover_text("Turn this modifier on or off").changed();
                        ui.label(RichText::new(m.kind.name()).strong().color(if m.enabled { theme::ACCENT } else { theme::TEXT_DIM }));
                        ui.label(RichText::new(m.target_summary()).size(theme::TEXT_XS).color(theme::TEXT_DIM));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icons::icon_button(ui, icons::TRASH, "Delete this modifier", false).clicked() {
                                act = Some(CardAct::Delete(k));
                            }
                            if k > 0 && icons::icon_button(ui, icons::CHEVRON_UP, "Move up: modifiers run from top to bottom", false).clicked() {
                                act = Some(CardAct::MoveUp(k));
                            }
                        });
                    });
                    changed |= slider_row(ui, "Strength", &mut m.strength, 0.0..=1.0, 1.0, 2);
                    match &mut m.kind {
                        ModKind::Smooth(p) => changed |= smooth_params(ui, p, cam_cuts),
                        ModKind::Noise(p) => changed |= noise_params(ui, p, owner == ModOwner::Camera),
                    }
                    // target and range
                    if let ModOwner::Model(_) = owner {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Bones").size(theme::TEXT_SM));
                            let cur = m.target_summary();
                            egui::ComboBox::from_id_salt("target").selected_text(cur).width(150.0).show_ui(ui, |ui| {
                                if ui.selectable_label(m.target == ModTarget::AllBones, "All bones").clicked() {
                                    m.target = ModTarget::AllBones;
                                    changed = true;
                                }
                                let sel_label = if sel_names.is_empty() { "Selected bones (none selected)".to_string() } else { format!("Selected bones ({})", sel_names.len()) };
                                if ui.add_enabled(!sel_names.is_empty(), egui::Button::selectable(false, sel_label)).on_disabled_hover_text("Select bones in the list or the view first").clicked() {
                                    m.target = ModTarget::Bones(sel_names.clone());
                                    changed = true;
                                }
                                ui.separator();
                                for g in &groups {
                                    let is = m.target == ModTarget::BoneGroup(g.clone());
                                    if ui.selectable_label(is, format!("Group {g}")).clicked() {
                                        m.target = ModTarget::BoneGroup(g.clone());
                                        changed = true;
                                    }
                                }
                            });
                        });
                        changed |= ui.checkbox(&mut m.include_physics, "Also physics bones (hair, skirt)").on_hover_text("Off: bones moved by physics are left to the physics").changed();
                        if let Some(t) = &no_keys[k] {
                            ui.label(RichText::new(t).size(theme::TEXT_XS).color(theme::KEY)).on_hover_text("Smooth changes keyed motion; bones without keys stay as they are");
                        }
                    }
                    ui.horizontal(|ui| {
                        let mut ranged = m.range.is_some();
                        if ui.checkbox(&mut ranged, "Limit to frames").on_hover_text("Work on part of the motion, fading in and out over 6 frames").changed() {
                            m.range = ranged.then_some((play_start, play_end.max(play_start + 1)));
                            changed = true;
                        }
                        if let Some((a, b)) = &mut m.range {
                            changed |= theme::num(ui, egui::DragValue::new(a).range(0..=*b)).changed();
                            ui.label("–");
                            changed |= theme::num(ui, egui::DragValue::new(b).range(*a..=99999)).changed();
                        }
                    });
                });
            });
            ui.add_space(theme::SP_2);
        }
        // the work it does, so a slow rebuild is visible (debug info: Preferences → Show timings)
        if n > 0 && self.prefs.show_timings {
            let (ms, what) = match owner {
                ModOwner::Model(mi) => {
                    let c = &self.scene.models[mi].mod_cache;
                    (c.last_build_ms, format!("{} bones changed", c.changed_bones()))
                }
                ModOwner::Camera => (self.scene.cam_mod_cache.last_build_ms, "camera".to_string()),
            };
            ui.label(RichText::new(format!("{what} · worked out in {ms:.0} ms")).size(theme::TEXT_XS).color(theme::TEXT_DIM));
        }

        match act {
            Some(CardAct::Delete(k)) => {
                self.checkpoint();
                let m = self.mod_list_mut(owner).remove(k);
                self.set_status(format!("Deleted {} modifier", m.kind.name()));
            }
            Some(CardAct::MoveUp(k)) => {
                self.checkpoint();
                self.mod_list_mut(owner).swap(k, k - 1);
                self.set_status("Moved modifier up");
            }
            None if changed => self.store_mod_list(owner, list, pointer_down),
            None => {}
        }
        if let Some(m) = add {
            self.add_modifier(owner, m);
        }
    }
}

/// A slider with its value name on the right (double-click the name to reset).
fn slider_row(ui: &mut egui::Ui, name: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>, default: f32, decimals: usize) -> bool {
    ui.horizontal(|ui| {
        let mut ch = ui.add(crate::ui::theme::slider(v, range).fixed_decimals(decimals)).changed();
        if let Some(nv) = theme::value_label(ui, name, 0.0, *v, default) {
            *v = nv;
            ch = true;
        }
        ch
    })
    .inner
}

fn smooth_params(ui: &mut egui::Ui, p: &mut SmoothParams, cam_cuts: Option<usize>) -> bool {
    let d = SmoothParams::default();
    let mut ch = false;
    ui.horizontal(|ui| {
        let modes = [SmoothMode::Spring, SmoothMode::Gaussian];
        let picked = theme::chips(ui, &[
            ("Spring", "Eases into poses and overshoots a little at the ends of moves", p.mode == modes[0]),
            ("Remove jitter", "Averages nearby frames: smooths shaky motion, no overshoot", p.mode == modes[1]),
        ]);
        if let Some(i) = picked {
            if p.mode != modes[i] {
                p.mode = modes[i];
                ch = true;
            }
        }
    });
    match p.mode {
        SmoothMode::Spring => {
            ch |= slider_row(ui, "Smoothness", &mut p.smoothness, 1.0..=30.0, d.smoothness, 1);
            ch |= slider_row(ui, "Bounce", &mut p.bounce, 0.0..=0.6, d.bounce, 2);
            ch |= slider_row(ui, "Settle", &mut p.settle, 0.0..=1.0, d.settle, 2);
        }
        SmoothMode::Gaussian => {
            ch |= slider_row(ui, "Radius", &mut p.radius, 1.0..=15.0, d.radius, 1);
        }
    }
    if let Some(n) = cam_cuts {
        ch |= ui.checkbox(&mut p.keep_cuts, "Keep camera cuts").on_hover_text("Smooth each shot on its own; cuts (keys one frame apart) stay sharp").changed();
        let txt = match n {
            0 => "No cuts found".to_string(),
            1 => "1 cut found".to_string(),
            n => format!("{n} cuts found"),
        };
        ui.label(RichText::new(txt).size(theme::TEXT_XS).color(theme::TEXT_DIM));
    }
    ch
}

fn noise_params(ui: &mut egui::Ui, p: &mut NoiseParams, camera: bool) -> bool {
    let d = NoiseParams::default();
    let mut ch = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new("Preset").size(theme::TEXT_SM));
        egui::ComboBox::from_id_salt("noise_preset").selected_text("Choose…").width(130.0).show_ui(ui, |ui| {
            for (name, np, tip) in noise_presets(camera) {
                if ui.selectable_label(false, name).on_hover_text(tip).clicked() {
                    *p = NoiseParams { seed: p.seed, restart_at_cuts: p.restart_at_cuts, ..np };
                    ch = true;
                }
            }
        });
    });
    ch |= slider_row(ui, if camera { "Move (target)" } else { "Move" }, &mut p.pos_amp, 0.0..=if camera { 3.0 } else { 1.0 }, d.pos_amp, 2);
    ch |= slider_row(ui, "Turn °", &mut p.rot_amp, 0.0..=15.0, d.rot_amp, 1);
    ch |= ui
        .horizontal(|ui| {
            let mut c = ui.add(crate::ui::theme::slider(&mut p.freq, 0.05..=12.0).logarithmic(true).fixed_decimals(2).suffix(" Hz")).on_hover_text("How quickly it wobbles: times per second").changed();
            if let Some(v) = theme::value_label(ui, "Speed", 0.0, p.freq, d.freq) {
                p.freq = v;
                c = true;
            }
            c
        })
        .inner;
    ch |= ui
        .horizontal(|ui| {
            let mut c = ui.add(crate::ui::theme::slider(&mut p.octaves, 1..=3)).on_hover_text("1 = one smooth sway; 2–3 add finer, quicker detail").changed();
            if let Some(v) = theme::value_label(ui, "Detail", 0.0, p.octaves, d.octaves) {
                p.octaves = v;
                c = true;
            }
            c
        })
        .inner;
    ui.horizontal(|ui| {
        if let Some(v) = theme::value_label(ui, "Seed", 0.0, p.seed, d.seed) {
            p.seed = v;
            ch = true;
        }
        ch |= theme::num(ui, egui::DragValue::new(&mut p.seed).range(0..=99999)).on_hover_text("Each number gives a different wobble; the same number always gives the same one").changed();
        if theme::action_button(ui, crate::ui::icons::SHAKE, "New", "Pick another seed: a different wobble").clicked() {
            p.seed = (p.seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) >> 8) % 100_000;
            ch = true;
        }
        ui.add_space(theme::SP_3);
        for (k, a) in ["X", "Y", "Z"].iter().enumerate() {
            let col = [theme::AXIS_X, theme::AXIS_Y, theme::AXIS_Z][k];
            let b = egui::Button::selectable(p.axes[k], RichText::new(*a).color(if p.axes[k] { col } else { theme::TEXT_DIM }).strong());
            if ui.add(b).on_hover_text(format!("Wobble on the {a} axis")).clicked() {
                p.axes[k] = !p.axes[k];
                ch = true;
            }
        }
    });
    if camera {
        ch |= ui.checkbox(&mut p.restart_at_cuts, "Restart at cuts").on_hover_text("Give each shot after a camera cut a fresh wobble").changed();
    }
    ch
}

/// The "1240 → 186 keys" count for Reduce keys, worked out in the background.
pub struct ReducePreview {
    key: ReduceKey,
    input: std::sync::Arc<ReduceInput>,
    result: std::sync::Arc<std::sync::Mutex<Option<ReduceResult>>>,
}

type ReduceKey = (u64, u64, u64, u32, u32, Vec<String>);

#[derive(PartialEq)]
pub enum ReduceInput {
    Bones(std::collections::BTreeMap<String, Vec<crate::motion::BoneKey>>),
    Camera(Vec<crate::motion::CameraKey>),
}

impl ReduceInput {
    fn reduce(&self, tol: crate::keyfit::Tolerance) -> ReduceResult {
        match self {
            ReduceInput::Bones(tracks) => {
                let (t, a, b) = crate::keyfit::reduce_bones(tracks, tol);
                ReduceResult::Bones(t, a, b)
            }
            ReduceInput::Camera(keys) => {
                let out = crate::keyfit::reduce_camera(keys, tol);
                let (a, b) = (keys.len(), out.len());
                ReduceResult::Camera(out, a, b)
            }
        }
    }
}

#[derive(Clone)]
pub enum ReduceResult {
    Bones(std::collections::BTreeMap<String, Vec<crate::motion::BoneKey>>, usize, usize),
    Camera(Vec<crate::motion::CameraKey>, usize, usize),
}

impl ReduceResult {
    fn counts(&self) -> (usize, usize) {
        match self {
            ReduceResult::Bones(_, a, b) | ReduceResult::Camera(_, a, b) => (*a, *b),
        }
    }
}

pub(crate) fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

impl App {
    /// Bake the active modifiers of a model or the camera into keys (whole motion, or a range),
    /// then turn those modifiers off. One undo step.
    pub fn bake_modifiers(&mut self, owner: ModOwner, range: Option<(u32, u32)>) {
        let tol = self.reduce_tol;
        let fps = self.scene.fps.max(1.0);
        let (from, to) = range.unwrap_or((0, self.scene.end_frame()));
        let t0 = std::time::Instant::now();
        let stats = match owner {
            ModOwner::Model(mi) => {
                let m = &self.scene.models[mi];
                if active(&m.motion.modifiers, false).is_empty() {
                    return;
                }
                let (tracks, stats) = bake_bones(&m.motion, &m.data, &m.physics_bones, fps, from, to, tol);
                self.checkpoint();
                let m = &mut self.scene.models[mi];
                m.motion.bones.extend(tracks);
                for md in m.motion.modifiers.iter_mut().filter(|x| x.enabled && x.target != ModTarget::Camera) {
                    md.enabled = false;
                }
                stats
            }
            ModOwner::Camera => {
                let Some((cam, stats)) = bake_camera(&self.scene.camera_motion, fps, from, to, tol) else { return };
                self.checkpoint();
                self.scene.camera_motion.camera = cam;
                for md in self.scene.camera_motion.modifiers.iter_mut().filter(|x| x.enabled) {
                    md.enabled = false;
                }
                stats
            }
        };
        self.scene.mods_check = true;
        let what = if owner == ModOwner::Camera { "the camera".to_string() } else { format!("{} bones", stats.tracks) };
        self.set_status(format!(
            "Baked {what}, frames {from}–{to}: {} keys ({:.0}% of a key on every frame) in {:.1} s. The modifiers are off now (Ctrl+Z goes back).",
            thousands(stats.keys),
            stats.percent(),
            t0.elapsed().as_secs_f32()
        ));
    }

    /// Bone tracks Reduce keys works on: the selected bones, or every bone with keys.
    fn reduce_scope(&self, mi: usize) -> Vec<String> {
        let m = &self.scene.models[mi];
        let sel: Vec<String> = self.selected_bones().into_iter().filter_map(|b| m.data.bones.get(b).map(|b| b.name.clone())).filter(|n| m.motion.bones.contains_key(n)).collect();
        if sel.is_empty() { m.motion.bones.keys().cloned().collect() } else { sel }
    }

    /// What identifies a Reduce keys count: model, layer, edits, tolerance and bones.
    fn reduce_key(&self, owner: ModOwner) -> ReduceKey {
        let (id, layer, scope) = match owner {
            ModOwner::Model(mi) => {
                let m = &self.scene.models[mi];
                (m.id, m.layers.get(m.active_layer).map(|l| l.id).unwrap_or(0), self.reduce_scope(mi))
            }
            ModOwner::Camera => (u64::MAX, 0, Vec::new()),
        };
        (id, layer, self.edit_rev, self.reduce_tol.pos.to_bits(), self.reduce_tol.rot_deg.to_bits(), scope)
    }

    /// The keys Reduce keys works on now.
    fn reduce_input(&self, owner: ModOwner) -> ReduceInput {
        match owner {
            ModOwner::Model(mi) => {
                let m = &self.scene.models[mi];
                ReduceInput::Bones(self.reduce_scope(mi).into_iter().filter_map(|n| m.motion.bones.get(&n).map(|v| (n, v.clone()))).collect())
            }
            ModOwner::Camera => ReduceInput::Camera(self.scene.camera_motion.camera.clone()),
        }
    }

    /// Start (or keep) the background count for the current settings; returns it when ready.
    pub(crate) fn reduce_preview(&mut self, owner: ModOwner, ctx: &egui::Context) -> Option<ReduceResult> {
        let key = self.reduce_key(owner);
        if self.reduce_preview.as_ref().map(|p| p.key != key).unwrap_or(true) {
            let result = std::sync::Arc::new(std::sync::Mutex::new(None));
            let input = std::sync::Arc::new(self.reduce_input(owner));
            let (r, i, c, tol) = (result.clone(), input.clone(), ctx.clone(), self.reduce_tol);
            std::thread::spawn(move || {
                let out = i.reduce(tol);
                *r.lock().unwrap() = Some(out);
                c.request_repaint();
            });
            self.reduce_preview = Some(ReducePreview { key, input, result });
        }
        self.reduce_preview.as_ref().and_then(|p| p.result.lock().ok().and_then(|g| g.clone()))
    }

    /// Replace the keys with the reduced ones (one undo step).
    pub fn reduce_keys(&mut self, owner: ModOwner) {
        let (key, input) = (self.reduce_key(owner), self.reduce_input(owner));
        // only a count made from exactly these keys (some edits don't move edit_rev)
        let ready = self.reduce_preview.as_ref().filter(|p| p.key == key && *p.input == input).and_then(|p| p.result.lock().ok().and_then(|g| g.clone()));
        let r = ready.unwrap_or_else(|| input.reduce(self.reduce_tol));
        let (before, after) = r.counts();
        if after >= before {
            self.set_status("Reduce keys: nothing to save at this tolerance");
            return;
        }
        self.checkpoint();
        match (r, owner) {
            (ReduceResult::Bones(t, ..), ModOwner::Model(mi)) => self.scene.models[mi].motion.bones.extend(t),
            (ReduceResult::Camera(c, ..), ModOwner::Camera) => self.scene.camera_motion.camera = c,
            _ => return,
        }
        self.scene.mods_check = true;
        self.set_status(format!("Reduced keys: {} → {} ({:.0}% left)", thousands(before), thousands(after), 100.0 * after as f32 / before.max(1) as f32));
    }

    /// The selected keys "Remove unchanged keys" works on (none: every key).
    fn unchanged_scope(&self, owner: ModOwner) -> Vec<(TrackId, u32)> {
        let cam = owner == ModOwner::Camera;
        self.sel_keys.iter().filter(|(t, _)| matches!(t, TrackId::Camera | TrackId::Light | TrackId::Shadow) == cam).cloned().collect()
    }

    /// "Remove unchanged keys" (one undo step): keys holding the same value as both neighbours.
    pub fn remove_unchanged(&mut self, owner: ModOwner) {
        let sel = self.unchanged_scope(owner);
        let scope = |t: &TrackId, f: u32| sel.is_empty() || sel.iter().any(|(st, sf)| st == t && *sf == f);
        let mut probe = match owner {
            ModOwner::Camera => self.scene.camera_motion.clone(),
            ModOwner::Model(mi) => match self.scene.models.get(mi) {
                Some(m) => m.motion.clone(),
                None => return,
            },
        };
        let n = crate::tools::remove_unchanged_keys(&mut probe, scope);
        if n == 0 {
            self.set_status(if sel.is_empty() { "No unchanged keys to remove" } else { "No unchanged keys among the selected ones" });
            return;
        }
        self.checkpoint();
        match owner {
            ModOwner::Camera => self.scene.camera_motion = probe,
            ModOwner::Model(mi) => self.scene.models[mi].motion = probe,
        }
        self.sel_keys.retain(|(t, f)| match owner {
            ModOwner::Camera => self.scene.camera_motion.track_frames(t).contains(f) || !matches!(t, TrackId::Camera | TrackId::Light | TrackId::Shadow),
            ModOwner::Model(mi) => self.scene.models[mi].motion.track_frames(t).contains(f) || matches!(t, TrackId::Camera | TrackId::Light | TrackId::Shadow),
        });
        self.scene.mods_check = true;
        self.set_status(format!("Removed {n} keys"));
    }

    /// Bake and Reduce keys, for a model (Tools tab) or the camera (camera panel).
    pub fn operations_card(&mut self, ui: &mut egui::Ui, owner: ModOwner) {
        let (id, title) = if owner == ModOwner::Camera { ("ops.camera", "Camera key tools") } else { ("ops.model", "Bake & reduce keys") };
        // (closed at first in the model's Tools tab, where Timing comes first)
        if !self.fold(ui, id, title, None, owner == ModOwner::Camera) {
            return;
        }
        let nsel = if owner == ModOwner::Camera { 0 } else { self.selected_bones().len() };
        let mut smooth = false;
        let has_mods = !active(self.mod_list(owner), owner == ModOwner::Camera).is_empty();
        let (a, b) = (self.scene.play_start, self.scene.play_end);
        let mut bake: Option<Option<(u32, u32)>> = None;
        let mut reduce = false;
        let mut unchanged = false;
        let nsel_keys = self.unchanged_scope(owner).len();
        let mut fixes_tol = None;
        let d = crate::keyfit::Tolerance::default();
        theme::card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Bake modifiers to keys").strong()).on_hover_text("Turns modifiers into a few clean, editable keys, then turns them off");
            theme::hint(ui, "Turns the modifiers into normal, editable keys (a few clean ones, not one per frame), then turns the modifiers off.");
            theme::action_grid(ui, 2, |g| {
                let tip = if has_mods { "Bake every frame of the motion" } else { "No modifier is on" };
                if g.button(has_mods, crate::ui::icons::BAKE, "Whole motion", tip).clicked() {
                    bake = Some(None);
                }
                let tip = if has_mods { "Bake only the play range; keys outside it stay as they are" } else { "No modifier is on" };
                if g.button(has_mods && b > a, crate::ui::icons::BAKE, &format!("Range {a}–{b}"), tip).clicked() {
                    bake = Some(Some((a, b)));
                }
            });
            theme::section_tip(ui, "Reduce keys", "Fewer keys for dense motion (a key on every frame), within the tolerance");
            let what = match owner {
                ModOwner::Camera => "camera keys".to_string(),
                ModOwner::Model(mi) => {
                    let n = self.selected_bones().len();
                    let _ = mi;
                    if n > 0 { format!("keys of the {n} selected bones") } else { "keys of every bone".to_string() }
                }
            };
            theme::hint(ui, &format!("Replaces dense {what} (captured motion, a key on every frame) with as few as keep the motion within the tolerance."));
            let mut tol = self.reduce_tol;
            let mut ch = false;
            ui.horizontal(|ui| {
                if let Some(v) = theme::value_label(ui, "Move", theme::LABEL_COL, tol.pos, d.pos) {
                    tol.pos = v;
                    ch = true;
                }
                ch |= ui.add(crate::ui::theme::slider(&mut tol.pos, 0.005..=0.5).logarithmic(true).fixed_decimals(3)).on_hover_text("Largest allowed difference in position (model units)").changed();
            });
            ui.horizontal(|ui| {
                if let Some(v) = theme::value_label(ui, "Turn", theme::LABEL_COL, tol.rot_deg, d.rot_deg) {
                    tol.rot_deg = v;
                    ch = true;
                }
                ch |= ui.add(crate::ui::theme::slider(&mut tol.rot_deg, 0.05..=3.0).logarithmic(true).fixed_decimals(2).suffix("°")).on_hover_text("Largest allowed difference in angle").changed();
            });
            if ch {
                fixes_tol = Some(tol);
            }
            let dragging = ui.ctx().input(|i| i.pointer.any_down());
            let preview = if dragging { None } else { self.reduce_preview(owner, ui.ctx()) };
            let (txt, can) = match preview.as_ref().map(|r| r.counts()) {
                Some((x, y)) if y < x => (format!("{} → {} keys", thousands(x), thousands(y)), true),
                Some((x, _)) => (format!("{} keys: already as few as this allows", thousands(x)), false),
                None => ("counting…".to_string(), true),
            };
            ui.label(RichText::new(txt).size(theme::TEXT_SM).color(theme::TEXT_DIM));
            let model = owner != ModOwner::Camera;
            theme::action_grid(ui, if model { 2 } else { 1 }, |g| {
                if g.button(can, crate::ui::icons::REDUCE, "Reduce keys", "Replace the keys with fewer (Ctrl+Z goes back; no shortcut)").clicked() {
                    reduce = true;
                }
                if model && g.button(nsel > 0, crate::ui::icons::CURVE_EASE, "Smooth keys", "Smooth the selected bones' keys: softens jittery captured motion").clicked() {
                    smooth = true;
                }
            });
            theme::section_tip(ui, "Remove unchanged keys", "Keys where nothing changes: the same value as the keys on both sides");
            let what = if owner == ModOwner::Camera { "camera and light" } else { "bone and expression" };
            let scope = if nsel_keys > 0 { format!("the {nsel_keys} selected keys") } else { format!("every {what} key") };
            theme::hint(ui, &format!("Deletes keys that hold the same value as their neighbours on both sides, among {scope}. Exact: the motion plays the same."));
            theme::action_grid(ui, 1, |g| {
                let label = if nsel_keys > 0 { "Remove unchanged (selection)" } else { "Remove unchanged keys" };
                if g.button(true, crate::ui::icons::REDUCE, label, "Delete keys where nothing changes (Ctrl+Z goes back; no shortcut). Select keys first to limit it to them").clicked() {
                    unchanged = true;
                }
            });
        });
        if unchanged {
            self.remove_unchanged(owner);
        }
        if let Some(t) = fixes_tol {
            self.reduce_tol = t;
        }
        if let Some(r) = bake {
            self.bake_modifiers(owner, r);
        }
        if reduce {
            self.reduce_keys(owner);
        }
        if let (true, ModOwner::Model(mi)) = (smooth, owner) {
            self.checkpoint();
            let names: Vec<String> = self.selected_bones().iter().map(|&b| self.scene.models[mi].data.bones[b].name.clone()).collect();
            for name in &names {
                if let Some(v) = self.scene.models[mi].motion.bones.get_mut(name) {
                    crate::tools::smooth_track(v, 0.8);
                }
            }
            self.scene.mods_check = true;
            self.set_status(format!("Smoothed the keys of {} bone(s)", names.len()));
        }
    }

    /// Asked before writing a VMD while modifiers are on.
    pub fn vmd_bake_window(&mut self, ctx: &egui::Context) {
        let Some((path, camera)) = self.vmd_ask.clone() else { return };
        let mut answer: Option<Option<bool>> = None;
        let layered = !camera && self.scene.selected.and_then(|i| self.scene.models.get(i)).map(|m| m.layered()).unwrap_or(false);
        egui::Modal::new(Id::NULL.with("vmd_bake_ask")).show(ctx, |ui| {
            ui.set_width(400.0);
            ui.label(RichText::new(if layered { "Bake all layers into the exported file?" } else { "Bake modifiers into the exported file?" }).strong().size(theme::TEXT_LG));
            ui.add_space(theme::SP_2);
            ui.label(if layered { "MMD plays one motion: the layers (and any modifiers) are baked into a few keys. Only the exported file changes, not your project." } else { "MMD doesn't know modifiers (Smooth, Noise…): they're baked into a few keys. Only the exported file changes, not your project." });
            if self.scene.models.iter().any(|m| !m.attach_tracks.is_empty() || !m.prop_keys.is_empty()) {
                ui.label(RichText::new(format!("Note: {}.", crate::app::VMD_OBJECT_NOTE)).size(theme::TEXT_SM).color(theme::TEXT_DIM));
            }
            ui.add_space(theme::SP_4);
            ui.horizontal(|ui| {
                let yes = theme::main_button(ui, crate::ui::icons::BAKE, "Bake (recommended)", Some("Enter"), "Bake the layers and modifiers into a few keys in the exported file · Enter");
                if yes.clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    answer = Some(Some(true));
                }
                if layered {
                    if theme::action_button(ui, crate::ui::icons::LAYER, "Active layer only", "Write the keys of the layer you're editing, as they are").clicked() {
                        self.export_active_only = true;
                        answer = Some(Some(false));
                    }
                } else if theme::action_button(ui, crate::ui::icons::KEY_OUTLINE, "Keys only", "Write the keys without the modifiers").clicked() {
                    answer = Some(Some(false));
                }
                if theme::action_button(ui, crate::ui::icons::CLOSE, "Cancel", "Close without doing anything · Esc").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    answer = Some(None);
                }
            });
        });
        if let Some(a) = answer {
            self.vmd_ask = None;
            if let Some(bake) = a {
                match self.save_motion_to_opts(&path, camera, bake) {
                    Ok(m) => self.set_status(m),
                    Err(e) => self.set_error(e),
                }
            }
            self.export_active_only = false;
        }
    }
}

impl App {
    /// Asked when a dance is dropped or loaded onto a model that already moves.
    pub fn import_layer_window(&mut self, ctx: &egui::Context) {
        let Some(path) = self.import_ask.clone() else { return };
        let mut answer: Option<Option<bool>> = None;
        let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        // a version 3 .hmo brings its own layers and modifiers (read once while asking)
        let v3 = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(Id::NULL.with(("import_v3", &path)), || crate::layerops::read_motion_full(&path).is_ok_and(|f| f.v3)));
        egui::Modal::new(Id::NULL.with("import_layer_ask")).show(ctx, |ui| {
            ui.set_width(400.0);
            ui.label(RichText::new(format!("Load “{name}”")).strong().size(theme::TEXT_LG));
            ui.add_space(theme::SP_2);
            ui.label("This model already has motion.");
            ui.add_space(theme::SP_4);
            ui.horizontal(|ui| {
                let tip = if v3 { "On top of the motion: the file's Base as an Override layer, then its other layers · Enter" } else { "On top of the motion, as an Override layer · Enter" };
                let yes = theme::main_button(ui, crate::ui::icons::LAYER_ADD, "Add as new layer", Some("Enter"), tip);
                if yes.clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    answer = Some(Some(true));
                }
                let (label, tip) = if v3 { ("Replace", "The file's layers and modifiers replace this model's") } else { ("Replace base", "The Base layer's keys become this motion") };
                if theme::action_button(ui, crate::ui::icons::IMPORT, label, tip).clicked() {
                    answer = Some(Some(false));
                }
                if theme::action_button(ui, crate::ui::icons::CLOSE, "Cancel", "Close without doing anything · Esc").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    answer = Some(None);
                }
            });
        });
        let Some(a) = answer else { return };
        self.import_ask = None;
        if let Some(as_layer) = a {
            self.answer_import(&path, as_layer);
        }
    }

    /// The Load question's answer (one undo step): the file as new layer(s) on top, or replacing
    /// the Base (a version 3 .hmo: replacing every layer and modifier).
    pub fn answer_import(&mut self, path: &std::path::Path, as_layer: bool) {
        let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let Some(mi) = self.scene.selected.filter(|&i| i < self.scene.models.len()) else { return };
        match crate::layerops::read_motion_full(path) {
            Ok(mut f) if as_layer => self.add_motion_layer(mi, path, &mut f),
            Ok(mut f) if f.v3 => {
                self.checkpoint();
                f.fit_to_model(&self.scene.models[mi].data);
                if let Some(cam) = f.take_camera_keys() {
                    self.scene.camera_motion.merge(&cam, 0);
                }
                let (keys, n) = (f.key_count(), f.layers.len().max(1));
                let m = &mut self.scene.models[mi];
                crate::project::apply_layers(m, f.base, &f.layers, f.active);
                m.motion_files.push(path.to_path_buf());
                self.scene.sources.push(path.to_path_buf());
                self.scene.mods_check = true;
                self.set_status(format!("Replaced the motion with {name}: {n} layer{}, {keys} keys", if n == 1 { "" } else { "s" }));
            }
            Ok(f) => {
                let mut mo = f.base;
                self.checkpoint();
                let data = self.scene.models[mi].data.clone();
                mo.fit_to_model(&data);
                if !mo.camera.is_empty() || !mo.light.is_empty() || !mo.shadow.is_empty() {
                    let cam = crate::motion::Motion { camera: std::mem::take(&mut mo.camera), light: std::mem::take(&mut mo.light), shadow: std::mem::take(&mut mo.shadow), ..Default::default() };
                    self.scene.camera_motion.merge(&cam, 0);
                }
                let keys = mo.key_count();
                let m = &mut self.scene.models[mi];
                let mods = std::mem::take(&mut m.layer_motion_mut(0).modifiers);
                *m.layer_motion_mut(0) = crate::motion::Motion { modifiers: mods, ..mo };
                m.motion_files.push(path.to_path_buf());
                self.scene.sources.push(path.to_path_buf());
                self.scene.mods_check = true;
                self.set_status(format!("Replaced the Base layer with {name} ({keys} keys)"));
            }
            Err(e) => self.set_error(format!("Can't read {name}: {e}")),
        }
    }
}
