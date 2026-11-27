//! The Layers panel at the top of the timeline's track list: one row per motion layer (top
//! layer first) with its blend, weight and mute / solo / lock switches. The active layer (where
//! edits go) is highlighted; a locked layer can't be edited.

use crate::app::App;
use crate::layers::{Blend, MotionLayer};
use crate::ui::{icons, theme};
use egui::{vec2, Color32, RichText};

const ROW_H: f32 = 22.0;

/// A layer's switches without its keys (to rebuild the state before a switch was flipped).
#[derive(Clone)]
pub struct LayerSettings {
    blend: Blend,
    weight: f32,
    mute: bool,
    solo: bool,
    lock: bool,
}

impl LayerSettings {
    fn of(l: &MotionLayer) -> Self {
        Self { blend: l.blend, weight: l.weight, mute: l.mute, solo: l.solo, lock: l.lock }
    }
    fn put(&self, l: &mut MotionLayer) {
        l.blend = self.blend;
        l.weight = self.weight;
        l.mute = self.mute;
        l.solo = self.solo;
        l.lock = self.lock;
    }
}

/// A change asked for in the panel (done after drawing).
enum LayerAct {
    Activate(usize),
    Add(Blend),
    Import,
    Duplicate(usize),
    Delete(usize),
    Move(usize, usize),
    Rename(usize, String),
    MergeDown(usize, bool),
    Flatten,
    SplitBones,
}

impl App {
    /// The model whose layers the panel shows (the selected model, not a prop).
    fn layer_model(&self) -> Option<usize> {
        self.anim_model().filter(|&i| !self.scene.models[i].is_accessory())
    }

    pub fn layers_panel(&mut self, ui: &mut egui::Ui, width: f32) {
        let Some(mi) = self.layer_model() else { return };
        let mut act: Option<LayerAct> = None;
        let mut edit_begin = false;
        let n = self.scene.models[mi].layers.len();
        let active = self.scene.models[mi].active_layer;
        let open = self.tl.layers_open;
        // header
        ui.allocate_ui_with_layout(vec2(width, ROW_H), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_size(vec2(width, ROW_H));
            let r = ui.max_rect();
            ui.painter().rect_filled(r, 0.0, theme::BG3);
            ui.add_space(4.0);
            if icons::icon_button(ui, if open { icons::CHEVRON_DOWN } else { icons::CHEVRON_RIGHT }, if open { "Fold the layers" } else { "Show the layers" }, false).clicked() {
                self.tl.layers_open = !open;
            }
            ui.add(icons::img(icons::LAYER, 14.0, Color32::from_gray(200)));
            ui.label(RichText::new("Layers").size(12.5).color(Color32::WHITE));
            let m = &self.scene.models[mi];
            let al = &m.layers[active];
            let note = if n == 1 { "Base only".to_string() } else { format!("{n} · editing {} ({})", al.name, if active == 0 { "Base" } else { al.blend.name() }) };
            ui.label(RichText::new(note).size(11.0).color(if al.lock { theme::KEY } else { theme::TEXT_DIM }));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(4.0);
                let mut other = self.tl.show_other_layers;
                if icons::icon_toggle(ui, &mut other, icons::KEY_OUTLINE, "Show other layers' keys as dim diamonds").changed() {
                    self.tl.show_other_layers = other;
                }
                let add = ui.menu_button(icons::img(icons::LAYER_ADD, 15.0, Color32::from_gray(220)), |ui| {
                    if ui.button("Empty layer (Additive)").on_hover_text("Its keys add to the motion below (offsets)").clicked() {
                        act = Some(LayerAct::Add(Blend::Additive));
                        ui.close();
                    }
                    if ui.button("Empty layer (Override)").on_hover_text("Its keys replace the motion below on the bones it keys").clicked() {
                        act = Some(LayerAct::Add(Blend::Override));
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Import VMD as new layer…").on_hover_text("A dance or pose file as an Override layer").clicked() {
                        act = Some(LayerAct::Import);
                        ui.close();
                    }
                });
                add.response.on_hover_text("Add a layer");
            });
        });
        if open {
            let rows: Vec<usize> = (0..n).rev().collect();
            let row_top = ui.cursor().top();
            for &li in &rows {
                let (is_active, name, blend, weight, mute, solo, lock, keys) = {
                    let m = &self.scene.models[mi];
                    let l = &m.layers[li];
                    (li == active, l.name.clone(), l.blend, l.weight, l.mute, l.solo, l.lock, m.layer_motion(li).key_count())
                };
                ui.allocate_ui_with_layout(vec2(width, ROW_H), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_min_size(vec2(width, ROW_H));
                    let r = ui.max_rect();
                    ui.painter().rect_filled(r, 0.0, if is_active { theme::ACCENT.linear_multiply(0.22) } else if li % 2 == 0 { theme::BG1 } else { theme::BG2 });
                    if is_active {
                        ui.painter().rect_filled(egui::Rect::from_min_size(r.min, vec2(3.0, r.height())), 0.0, theme::ACCENT);
                    }
                    ui.add_space(6.0);
                    // grip: drag to reorder (the Base stays at the bottom)
                    if li > 0 {
                        let g = ui.add(icons::img(icons::GRIP, 13.0, theme::TEXT_DIM).sense(egui::Sense::drag())).on_hover_text("Drag to reorder");
                        if g.dragged() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                            self.tl.layer_drag = Some(li);
                        }
                        if g.drag_stopped() {
                            if let Some(y) = ui.ctx().pointer_interact_pos().map(|p| p.y) {
                                let pos = ((y - row_top) / ROW_H).floor().clamp(0.0, (n - 1) as f32) as usize;
                                let to = (n - 1 - pos).max(1);
                                if to != li {
                                    act = Some(LayerAct::Move(li, to));
                                }
                            }
                            self.tl.layer_drag = None;
                        }
                    } else {
                        ui.add_space(13.0 + ui.spacing().item_spacing.x);
                    }
                    // name: click to make it active, double-click to rename
                    let renaming = self.tl.layer_rename.as_ref().filter(|(i, _)| *i == li).is_some();
                    if renaming {
                        let mut done = None;
                        if let Some((_, text)) = self.tl.layer_rename.as_mut() {
                            let t = ui.add(egui::TextEdit::singleline(text).desired_width(110.0));
                            t.request_focus();
                            if t.lost_focus() {
                                done = Some(text.clone());
                            }
                        }
                        if let Some(t) = done {
                            self.tl.layer_rename = None;
                            if ui.input(|i| !i.key_pressed(egui::Key::Escape)) {
                                act = Some(LayerAct::Rename(li, t));
                            }
                        }
                    } else {
                        let txt = RichText::new(&name).size(12.0).color(if is_active { Color32::WHITE } else { Color32::from_gray(200) });
                        let resp = ui.add(egui::Label::new(txt).sense(egui::Sense::click()).truncate()).on_hover_text(format!("{name}: {keys} keys · click: edit this layer · double-click: rename"));
                        if resp.double_clicked() {
                            self.tl.layer_rename = Some((li, name.clone()));
                        } else if resp.clicked() {
                            act = Some(LayerAct::Activate(li));
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(4.0);
                        ui.menu_button(icons::img(icons::MORE, 14.0, Color32::from_gray(200)), |ui| {
                            if ui.button("Duplicate").clicked() {
                                act = Some(LayerAct::Duplicate(li));
                                ui.close();
                            }
                            if ui.add_enabled(li > 0, egui::Button::new("Merge down")).on_hover_text("Bake this layer into the one below (a few editable keys)").clicked() {
                                act = Some(LayerAct::MergeDown(li, false));
                                ui.close();
                            }
                            let (a, b) = (self.scene.play_start, self.scene.play_end);
                            if ui.add_enabled(li > 0, egui::Button::new(format!("Merge down, frames {a}–{b}"))).on_hover_text("Only the play range; the layer keeps its keys outside it").clicked() {
                                act = Some(LayerAct::MergeDown(li, true));
                                ui.close();
                            }
                            if ui.add_enabled(n > 1, egui::Button::new("Flatten all")).on_hover_text("Merge every layer that isn't muted into the Base").clicked() {
                                act = Some(LayerAct::Flatten);
                                ui.close();
                            }
                            if ui.add_enabled(li == active, egui::Button::new("Split selected bones to a new layer")).on_hover_text("Move the selected bones' keys out of this layer into a new one").clicked() {
                                act = Some(LayerAct::SplitBones);
                                ui.close();
                            }
                            ui.separator();
                            if ui.add_enabled(li > 0, egui::Button::new("Delete")).clicked() {
                                act = Some(LayerAct::Delete(li));
                                ui.close();
                            }
                        });
                        let l = &mut self.scene.models[mi].layers[li];
                        let mut lk = lock;
                        if icons::icon_toggle(ui, &mut lk, icons::LOCK, "Lock: this layer can't be edited").changed() {
                            edit_begin = true;
                            l.lock = lk;
                        }
                        let mut so = solo;
                        if icons::icon_toggle(ui, &mut so, icons::SOLO, "Solo: play only soloed layers (and the Base)").changed() {
                            edit_begin = true;
                            l.solo = so;
                        }
                        let mut mu = mute;
                        if icons::icon_toggle(ui, &mut mu, icons::MUTE, "Mute: skip this layer").changed() {
                            edit_begin = true;
                            l.mute = mu;
                        }
                        let mut w = weight;
                        let s = ui.add_sized(vec2(70.0, 16.0), egui::Slider::new(&mut w, 0.0..=1.0).show_value(false)).on_hover_text(format!("Weight {:.0}% · double-click the % to reset", w * 100.0));
                        if s.drag_started() || (s.changed() && !s.dragged()) {
                            edit_begin = true;
                        }
                        if s.changed() {
                            l.weight = w;
                        }
                        if let Some(v) = theme::value_label(ui, &format!("{:.0}%", weight * 100.0), 34.0, weight, 1.0) {
                            edit_begin = true;
                            l.weight = v;
                        }
                        if li == 0 {
                            ui.label(RichText::new("Base").size(11.0).color(theme::TEXT_DIM)).on_hover_text("The bottom layer: its keys are the pose");
                        } else {
                            let mut b = blend;
                            egui::ComboBox::from_id_salt(("layer_blend", li)).selected_text(RichText::new(b.name()).size(11.0)).width(76.0).show_ui(ui, |ui| {
                                ui.selectable_value(&mut b, Blend::Override, "Override").on_hover_text("Replaces the motion below on the bones it keys");
                                ui.selectable_value(&mut b, Blend::Additive, "Additive").on_hover_text("Adds to the motion below (offsets from the rest pose)");
                            });
                            if b != blend {
                                edit_begin = true;
                                l.blend = b;
                            }
                        }
                    });
                });
            }
        }
        if edit_begin {
            // the switch already changed: an undo step for what it was before
            self.layer_settings_undo(mi);
            self.scene.mods_check = true;
        }
        if let Some(a) = act {
            self.layer_act(mi, a);
        }
    }

    /// Undo step for a layer setting changed in place (the snapshot is taken after the change,
    /// so the previous state is rebuilt from the last frame's copy).
    fn layer_settings_undo(&mut self, mi: usize) {
        let now: Vec<LayerSettings> = self.scene.models[mi].layers.iter().map(LayerSettings::of).collect();
        if let Some(prev) = self.layers_seen.clone().filter(|p| p.0 == self.scene.models[mi].id && p.1.len() == now.len()) {
            for (l, s) in self.scene.models[mi].layers.iter_mut().zip(&prev.1) {
                s.put(l);
            }
            self.checkpoint();
            for (l, s) in self.scene.models[mi].layers.iter_mut().zip(&now) {
                s.put(l);
            }
            self.set_status("Changed a layer setting");
        }
    }

    fn layer_act(&mut self, mi: usize, a: LayerAct) {
        match a {
            LayerAct::Activate(li) => {
                self.scene.models[mi].set_active_layer(li);
                let l = &self.scene.models[mi].layers[li];
                let msg = format!("Editing layer: {} ({})", l.name, if li == 0 { "Base" } else { l.blend.name() });
                self.set_status(msg);
            }
            LayerAct::Add(blend) => {
                self.checkpoint();
                let n = self.scene.models[mi].layers.len();
                let name = if blend == Blend::Additive { format!("Additive {n}") } else { format!("Layer {n}") };
                self.scene.models[mi].with_layers(|layers, active| {
                    layers.push(MotionLayer::new(&name, blend));
                    *active = layers.len() - 1;
                });
                self.tl.layers_open = true;
                self.set_status(format!("Added layer “{name}” ({}) · new keys go there", blend.name()));
            }
            LayerAct::Import => self.import_vmd_as_layer(mi),
            LayerAct::Duplicate(li) => {
                self.checkpoint();
                self.scene.models[mi].with_layers(|layers, active| {
                    let mut c = layers[li].clone();
                    c.id = crate::modifiers::new_mod_id();
                    c.name = format!("{} copy", c.name);
                    if li == 0 {
                        c.blend = Blend::Override;
                    }
                    layers.insert(li + 1, c);
                    *active = li + 1;
                });
                self.set_status("Duplicated the layer");
            }
            LayerAct::Delete(li) => {
                let m = &self.scene.models[mi];
                let keys = m.layer_motion(li).key_count();
                let (id, lid, name) = (m.id, m.layers[li].id, m.layers[li].name.clone());
                if keys > 0 {
                    self.ask("Delete this layer?", &format!("“{name}” has {keys} keys. Ctrl+Z brings it back."), "Delete layer", crate::ui::home::ConfirmAction::DeleteLayer(id, lid));
                } else {
                    self.delete_layer(id, lid);
                }
            }
            LayerAct::Move(from, to) => {
                self.checkpoint();
                self.scene.models[mi].with_layers(|layers, active| {
                    let act_id = layers[*active].id;
                    let l = layers.remove(from);
                    layers.insert(to, l);
                    *active = layers.iter().position(|l| l.id == act_id).unwrap_or(0);
                });
                self.set_status("Moved the layer");
            }
            LayerAct::MergeDown(li, ranged) => {
                let r = ranged.then_some((self.scene.play_start, self.scene.play_end));
                self.merge_layer_down(mi, li, r);
            }
            LayerAct::Flatten => self.flatten_layers(mi),
            LayerAct::SplitBones => self.split_bones_to_layer(mi),
            LayerAct::Rename(li, t) => {
                let t = t.trim().to_string();
                if !t.is_empty() && t != self.scene.models[mi].layers[li].name {
                    self.checkpoint();
                    self.scene.models[mi].layers[li].name = t.clone();
                    self.set_status(format!("Renamed the layer to “{t}”"));
                }
            }
        }
        self.scene.mods_check = true;
    }

    fn layer_locked(&mut self, mi: usize, layers: &[usize]) -> bool {
        let m = &self.scene.models[mi];
        if let Some(l) = layers.iter().filter_map(|&i| m.layers.get(i)).find(|l| l.lock) {
            let msg = format!("Layer “{}” is locked · unlock it in the Layers panel first", l.name);
            self.set_error(msg);
            return true;
        }
        false
    }

    pub fn merge_layer_down(&mut self, mi: usize, li: usize, range: Option<(u32, u32)>) {
        if li == 0 || self.layer_locked(mi, &[li, li - 1]) {
            return;
        }
        self.checkpoint();
        let (top, low) = (self.scene.models[mi].layers[li].name.clone(), self.scene.models[mi].layers[li - 1].name.clone());
        let st = self.scene.models[mi].merge_down(li, range);
        self.scene.mods_check = true;
        self.set_status(format!("Merged “{top}” into “{low}”: {} bones, {} keys over {} frames", st.bones, st.keys, st.frames));
    }

    pub fn flatten_layers(&mut self, mi: usize) {
        let locked: Vec<usize> = (0..self.scene.models[mi].layers.len()).filter(|&i| !self.scene.models[mi].layers[i].mute).collect();
        if self.layer_locked(mi, &locked) {
            return;
        }
        self.checkpoint();
        let st = self.scene.models[mi].flatten();
        self.scene.mods_check = true;
        self.set_status(format!("Flattened into the Base: {} bones, {} keys", st.bones, st.keys));
    }

    pub fn split_bones_to_layer(&mut self, mi: usize) {
        let a = self.scene.models[mi].active_layer;
        if self.layer_locked(mi, &[a]) {
            return;
        }
        let names: Vec<String> = self.selected_bones().into_iter().filter_map(|b| self.scene.models[mi].data.bones.get(b).map(|b| b.name.clone())).collect();
        if names.is_empty() {
            self.set_error("Select the bones to split off first (e.g. all finger bones)");
            return;
        }
        self.checkpoint();
        let n = self.scene.models[mi].split_bones(&names, "Split");
        if n == 0 {
            self.undo.pop();
            self.set_error("The selected bones have no keys on this layer");
            return;
        }
        self.scene.mods_check = true;
        self.set_status(format!("Moved {n} bone track(s) to a new layer “Split” (rename it with a double-click)"));
    }

    /// Right-click on keys → Move / Copy to layer.
    pub fn selected_keys_to_layer(&mut self, target: usize, keep: bool) {
        let Some(mi) = self.layer_model() else { return };
        let a = self.scene.models[mi].active_layer;
        let check: Vec<usize> = if keep { vec![target] } else { vec![target, a] };
        if self.layer_locked(mi, &check) {
            return;
        }
        let keys = self.sel_keys.clone();
        self.checkpoint();
        let n = self.scene.models[mi].keys_to_layer(&keys, target, keep);
        let name = self.scene.models[mi].layers[target].name.clone();
        if !keep {
            self.sel_keys.clear();
        }
        self.scene.mods_check = true;
        self.set_status(format!("{} {n} key(s) to layer “{name}”", if keep { "Copied" } else { "Moved" }));
    }

    pub fn delete_layer(&mut self, model_id: u64, layer_id: u64) {
        let Some(mi) = self.scene.model_by_id(model_id) else { return };
        let Some(li) = self.scene.models[mi].layers.iter().position(|l| l.id == layer_id).filter(|&i| i > 0) else { return };
        self.checkpoint();
        let name = self.scene.models[mi].with_layers(|layers, active| {
            let l = layers.remove(li);
            if *active >= li {
                *active = active.saturating_sub(1);
            }
            l.name
        });
        self.set_status(format!("Deleted layer “{name}” (Ctrl+Z brings it back)"));
    }

    /// File → a dance or pose as a new Override layer on the selected model.
    pub fn import_vmd_as_layer(&mut self, mi: usize) {
        let Some(p) = rfd::FileDialog::new().add_filter("Motion (VMD)", &["vmd", "VMD"]).pick_file() else { return };
        match std::fs::read(&p).map_err(|e| e.to_string()).and_then(|b| crate::formats::vmd::read(&b)) {
            Ok(mut mo) => self.add_motion_layer(mi, &p, &mut mo),
            Err(e) => self.set_error(format!("Can't read {}: {e}", p.display())),
        }
    }

    /// Put a motion on a model as a new Override layer (camera keys go to the camera).
    pub fn add_motion_layer(&mut self, mi: usize, path: &std::path::Path, mo: &mut crate::motion::Motion) {
        self.checkpoint();
        let data = self.scene.models[mi].data.clone();
        mo.fit_to_model(&data);
        if !mo.camera.is_empty() || !mo.light.is_empty() {
            let cam = crate::motion::Motion { camera: std::mem::take(&mut mo.camera), light: std::mem::take(&mut mo.light), ..Default::default() };
            self.scene.camera_motion.merge(&cam, 0);
        }
        let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Imported".into());
        let keys = mo.key_count();
        let motion = std::mem::take(mo);
        self.scene.models[mi].with_layers(|layers, active| {
            let mut l = MotionLayer::new(&name, Blend::Override);
            l.motion = motion;
            layers.push(l);
            *active = layers.len() - 1;
        });
        self.scene.sources.push(path.to_path_buf());
        self.tl.layers_open = true;
        self.set_status(format!("Added layer “{name}” ({keys} keys)"));
    }

    /// Locked layers: an edit that changed a locked active layer is put back, with a message.
    /// Runs once per frame, after the panels.
    pub fn lock_guard_tick(&mut self, ctx: &egui::Context) {
        let busy = ctx.input(|i| i.pointer.any_down());
        let changed_rev = self.edit_rev != self.lock_rev;
        self.lock_rev = self.edit_rev;
        let mut keep = Vec::new();
        let mut blocked: Option<String> = None;
        for m in self.scene.models.iter_mut() {
            let l = &m.layers[m.active_layer.min(m.layers.len() - 1)];
            if !l.lock {
                continue;
            }
            let key = (m.id, l.id);
            let fp = || crate::motion::fingerprint(&m.motion);
            match self.lock_copies.iter().position(|c| c.0 == key) {
                Some(i) => {
                    let c = &self.lock_copies[i];
                    if (changed_rev || busy) && fp() != c.2 {
                        m.motion = c.1.clone();
                        blocked = Some(l.name.clone());
                    }
                    keep.push(self.lock_copies[i].clone());
                }
                None => keep.push((key, m.motion.clone(), fp())),
            }
        }
        self.lock_copies = keep;
        if let Some(name) = blocked {
            if changed_rev && self.undo.len() > 0 {
                // the edit's undo step would undo nothing
                self.undo.pop();
            }
            self.scene.mods_check = true;
            self.set_error(format!("Layer “{name}” is locked · unlock it in the Layers panel to edit"));
        }
        // the layer settings as they were this frame (undo steps for switches changed in place)
        self.layers_seen = self.layer_model().map(|mi| (self.scene.models[mi].id, self.scene.models[mi].layers.iter().map(LayerSettings::of).collect()));
    }
}
