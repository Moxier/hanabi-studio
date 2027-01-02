//! The Layers panel at the top of the timeline's track list: one row per motion layer (top
//! layer first) with its blend, weight and mute / solo / lock switches. The active layer (where
//! edits go) is highlighted; a locked layer can't be edited.

use crate::app::App;
use crate::layers::{Blend, MotionLayer};
use crate::ui::{icons, theme};
use egui::{vec2, RichText};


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
    /// A mute / solo switch flipped in the chip's menu (already changed).
    Settings,
    RecipeFixBone,
    RecipeHands,
    /// Open the Layers tab.
    Manage,
    MergeDown(usize, bool),
    Flatten,
    SplitBones,
}

/// A layer's weight from a percentage somebody picked, typed or pasted: 10 %, 20 %, … 100 %.
/// (A weight from an older project stays as it is until it is changed.)
fn weight_in_tens(pct: f32) -> f32 {
    (pct / 10.0).round().clamp(1.0, 10.0) / 10.0
}

impl App {
    /// The model whose layers the panel shows (the selected model, not a prop).
    /// The model whose layers apply: the timeline's model (none while the camera or the song is
    /// selected, or a prop).
    fn layer_model(&self) -> Option<usize> {
        self.tl_model()
    }

    /// The layer chip in the timeline header: the active layer's name; a click opens the
    /// layers (to switch, mute, solo), new layers and Manage layers….
    pub fn layer_chip(&mut self, ui: &mut egui::Ui, room: f32) {
        let Some(mi) = self.layer_model() else { return };
        let (n, active) = (self.scene.models[mi].layers.len(), self.scene.models[mi].active_layer);
        let (name, lock) = {
            let l = &self.scene.models[mi].layers[active];
            (l.name.clone(), l.lock)
        };
        let col = if n == 1 { theme::TEXT_DIM } else if active > 0 { theme::ACCENT } else { theme::TEXT };
        // the whole name, cut ("…", tooltip) only when it really doesn't fit the room left
        let font = egui::FontId::proportional(theme::TEXT_SM);
        let fits = |t: &str, ui: &egui::Ui| ui.painter().layout_no_wrap(t.to_string(), font.clone(), col).size().x + 13.0 + 10.0 + 2.0 * ui.spacing().item_spacing.x + 2.0 * ui.spacing().button_padding.x <= room;
        let mut short = name.clone();
        while !fits(&short, ui) && short.chars().count() > 2 {
            let n = short.trim_end_matches('…').chars().count();
            short = format!("{}…", name.chars().take(n - 1).collect::<String>());
        }
        let mut atoms = egui::Atoms::new(());
        atoms.push_right(icons::img(if lock { icons::LOCK } else { icons::LAYER }, 13.0, col));
        atoms.push_right(RichText::new(short).size(theme::TEXT_SM).color(col));
        atoms.push_right(icons::img(icons::CHEVRON_DOWN, 10.0, col));
        let tip = if n == 1 { "Layers: only the Base · click to add one".to_string() } else { format!("Editing layer: {name}{} · click for the layers", if lock { " (locked)" } else { "" }) };
        let r = ui.add(egui::Button::new(atoms).frame(n > 1 && active > 0).min_size(vec2(0.0, 22.0))).on_hover_text(tip);
        let mut act: Option<LayerAct> = None;
        egui::Popup::menu(&r).show(|ui| {
            ui.set_min_width(230.0);
            for li in (0..n).rev() {
                let (lname, mute, solo, blend) = {
                    let l = &self.scene.models[mi].layers[li];
                    (l.name.clone(), l.mute, l.solo, l.blend)
                };
                ui.horizontal(|ui| {
                    // mute and solo first (the Base has neither)
                    if li > 0 {
                        let l = &mut self.scene.models[mi].layers[li];
                        let mut mu = mute;
                        if icons::icon_toggle(ui, &mut mu, icons::MUTE, "Mute: skip this layer").changed() {
                            l.mute = mu;
                            act = act.take().or(Some(LayerAct::Settings));
                        }
                        let mut so = solo;
                        if icons::icon_toggle(ui, &mut so, icons::SOLO, "Solo: play only soloed layers (and the Base)").changed() {
                            l.solo = so;
                            act = act.take().or(Some(LayerAct::Settings));
                        }
                    } else {
                        ui.add_space(2.0 * icons::BUTTON + ui.spacing().item_spacing.x);
                    }
                    let kind = if li == 0 { String::new() } else { format!(" · {}", blend.name()) };
                    if ui.add(egui::Button::selectable(li == active, format!("{lname}{kind}"))).on_hover_text("Edit this layer").clicked() {
                        act = Some(LayerAct::Activate(li));
                    }
                });
            }
            ui.separator();
            if theme::button(ui, "+ Additive layer").on_hover_text("Its keys add to the motion below (offsets)").clicked() {
                act = Some(LayerAct::Add(Blend::Additive));
            }
            if theme::button(ui, "+ Override layer").on_hover_text("Its keys replace the motion below on the bones it keys").clicked() {
                act = Some(LayerAct::Add(Blend::Override));
            }
            if theme::button(ui, "Import VMD as layer…").on_hover_text("A dance or pose file as an Override layer").clicked() {
                act = Some(LayerAct::Import);
            }
            self.layer_recipes(ui, mi, &mut act);
            ui.separator();
            let mut other = self.tl.show_other_layers;
            if ui.checkbox(&mut other, "Show other layers' keys").on_hover_text("Their keys as small dim diamonds in the timeline").changed() {
                self.tl.show_other_layers = other;
            }
            if theme::button(ui, "Manage layers…").on_hover_text("The Layers tab: order, names, blend, weight, merge, split").clicked() {
                act = Some(LayerAct::Manage);
            }
        });
        if let Some(a) = act {
            self.layer_act(mi, a);
        }
    }

    /// One-click recipes in the chip's menu.
    fn layer_recipes(&mut self, ui: &mut egui::Ui, mi: usize, act: &mut Option<LayerAct>) {
        ui.separator();
        let bone = self.sel_bone.and_then(|b| self.scene.models[mi].data.bones.get(b)).map(|b| b.name.clone());
        let tip = match &bone {
            Some(b) => format!("A new Additive layer “{b}”: whatever you rotate now applies to the whole song"),
            None => "Select a bone first".to_string(),
        };
        if ui.add_enabled(bone.is_some(), egui::Button::new("Fix this bone across the whole song").min_size(theme::BUTTON_MIN)).on_hover_text(&tip).on_disabled_hover_text(&tip).clicked() {
            *act = Some(LayerAct::RecipeFixBone);
        }
        let hands = crate::hands::HandRig::find(&self.scene.models[mi].data, true).is_some() || crate::hands::HandRig::find(&self.scene.models[mi].data, false).is_some();
        if ui.add_enabled(hands, egui::Button::new("Hands on their own layer").min_size(theme::BUTTON_MIN)).on_hover_text("Move every finger key (both hands) into a layer “Hands” and open the Hands tab").on_disabled_hover_text("No finger bones found on this model").clicked() {
            *act = Some(LayerAct::RecipeHands);
        }
    }

    /// Recipe: an Additive layer named after the selected bone, active, with a zero key at the
    /// playhead (so a rotation now applies to the whole song). One undo step.
    fn recipe_fix_bone(&mut self, mi: usize) {
        let Some(bi) = self.sel_bone.filter(|&b| b < self.scene.models[mi].data.bones.len()) else { return };
        let name = self.scene.models[mi].data.bones[bi].name.clone();
        let frame = self.scene.frame.round().max(0.0) as u32;
        self.checkpoint();
        let mut layer = MotionLayer::new(&name, Blend::Additive);
        layer.motion.set_bone_key(&name, crate::motion::BoneKey { frame, pos: glam::Vec3::ZERO, rot: glam::Quat::IDENTITY, curves: [crate::motion::Curve::LINEAR; 4] });
        let m = &mut self.scene.models[mi];
        m.pose_edit.remove(&bi);
        m.with_layers(|layers, active| {
            layers.push(layer);
            *active = layers.len() - 1;
        });
        self.scene.mods_check = true;
        self.set_status("Rotate the bone now · it applies to the whole song");
    }

    /// Recipe: every finger key (both hands) into a new layer “Hands”, active, Hands tab open.
    /// One undo step.
    fn recipe_hands(&mut self, mi: usize) {
        let a = self.scene.models[mi].active_layer;
        if self.layer_locked(mi, &[a]) {
            return;
        }
        let d = self.scene.models[mi].data.clone();
        let names: Vec<String> = [true, false].iter().filter_map(|&l| crate::hands::HandRig::find(&d, l)).flat_map(|h| h.all_bones()).map(|b| d.bones[b].name.clone()).collect();
        self.checkpoint();
        let n = self.scene.models[mi].split_bones(&names, "Hands");
        if n == 0 {
            self.undo.pop();
            self.set_error("The fingers have no keys on this layer yet · make an empty layer instead");
            return;
        }
        self.scene.mods_check = true;
        self.set_insp_tab(crate::ui::inspector::InspCtx::Bone, crate::ui::inspector::InspTab::Hands);
        self.set_status(format!("Moved {n} finger tracks to layer “Hands” · finger work goes there now"));
    }

    /// Inspector → Layers: every layer, top first, with its settings and actions.
    pub fn layers_tab(&mut self, ui: &mut egui::Ui, mi: usize) {
        let mut act: Option<LayerAct> = None;
        let mut edit_begin = false;
        let n = self.scene.models[mi].layers.len();
        let active = self.scene.models[mi].active_layer;
        ui.add_space(theme::SP_2);
        theme::action_grid(ui, 2, |g| {
            if g.button(true, icons::LAYER_ADD, "Additive", "A layer whose keys add to the motion below").clicked() {
                act = Some(LayerAct::Add(Blend::Additive));
            }
            if g.button(true, icons::LAYER_ADD, "Override", "A layer whose keys replace the motion below").clicked() {
                act = Some(LayerAct::Add(Blend::Override));
            }
            if g.wide(true, icons::IMPORT, "Import VMD…", "A dance or pose file as a new layer").clicked() {
                act = Some(LayerAct::Import);
            }
        });
        for li in (0..n).rev() {
            let (is_active, name, blend, weight, mute, solo, lock, keys) = {
                let m = &self.scene.models[mi];
                let l = &m.layers[li];
                (li == active, l.name.clone(), l.blend, l.weight, l.mute, l.solo, l.lock, m.layer_motion(li).key_count())
            };
            ui.add_space(theme::SP_2);
            egui::Frame::new()
                .fill(if is_active { theme::ACCENT.linear_multiply(0.18) } else { theme::BG2 })
                .stroke(egui::Stroke::new(1.0, if is_active { theme::ACCENT } else { theme::BG3 }))
                .corner_radius(egui::CornerRadius::same(theme::R_MD as u8))
                .inner_margin(egui::Margin::symmetric(theme::SP_3 as i8, theme::SP_2 as i8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let edit_id = ui.make_persistent_id(("layer_rename_edit", li));
                    let row = ui.horizontal(|ui| {
                        let renaming = self.tl.layer_rename.as_ref().filter(|(i, _)| *i == li).is_some();
                        if renaming {
                            let mut done = None;
                            if let Some((_, text)) = self.tl.layer_rename.as_mut() {
                                let t = ui.add(egui::TextEdit::singleline(text).id(edit_id).desired_width(130.0));
                                if t.lost_focus() {
                                    done = Some(text.clone());
                                } else if !t.has_focus() && !ui.memory(|m| m.has_focus(edit_id)) {
                                    // the box never got the keyboard (the first frame): ask again
                                    ui.memory_mut(|m| m.request_focus(edit_id));
                                }
                            }
                            if let Some(t) = done {
                                self.tl.layer_rename = None;
                                if ui.input(|i| !i.key_pressed(egui::Key::Escape)) {
                                    act = Some(LayerAct::Rename(li, t));
                                }
                            }
                        } else {
                            let txt = RichText::new(&name).strong().color(if is_active { theme::TEXT_HI } else { theme::TEXT });
                            ui.add(egui::Label::new(txt).selectable(false).sense(egui::Sense::hover()).truncate());
                        }
                        let icons_rect = ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if li > 0 {
                                ui.menu_button(icons::img(icons::MORE, 14.0, theme::TEXT_SOFT), |ui| {
                                    if ui.add_enabled(li + 1 < n, egui::Button::new("Move up")).on_disabled_hover_text("Already the top layer").clicked() {
                                        act = Some(LayerAct::Move(li, li + 1));
                                    }
                                    if ui.add_enabled(li > 1, egui::Button::new("Move down")).on_hover_text("The Base stays at the bottom").on_disabled_hover_text("The Base stays at the bottom").clicked() {
                                        act = Some(LayerAct::Move(li, li - 1));
                                    }
                                    ui.separator();
                                    if ui.button("Duplicate").clicked() {
                                        act = Some(LayerAct::Duplicate(li));
                                    }
                                    if ui.button("Merge down").on_hover_text("Bake this layer into the one below (a few editable keys)").clicked() {
                                        act = Some(LayerAct::MergeDown(li, false));
                                    }
                                    let (a, b) = (self.scene.play_start, self.scene.play_end);
                                    if ui.button(format!("Merge down, frames {a}–{b}")).on_hover_text("Only the play range").clicked() {
                                        act = Some(LayerAct::MergeDown(li, true));
                                    }
                                    if ui.add_enabled(li == active, egui::Button::new("Split selected bones to a new layer")).on_disabled_hover_text("Make this the active layer first").clicked() {
                                        act = Some(LayerAct::SplitBones);
                                    }
                                    ui.separator();
                                    if ui.button("Delete").clicked() {
                                        act = Some(LayerAct::Delete(li));
                                    }
                                });
                            } else {
                                ui.menu_button(icons::img(icons::MORE, 14.0, theme::TEXT_SOFT), |ui| {
                                    if ui.add_enabled(n > 1, egui::Button::new("Flatten all")).on_hover_text("Merge every layer that isn't muted into the Base").on_disabled_hover_text("Only the Base: nothing to flatten").clicked() {
                                        act = Some(LayerAct::Flatten);
                                    }
                                    if ui.add_enabled(li == active, egui::Button::new("Split selected bones to a new layer")).on_disabled_hover_text("Make this the active layer first").clicked() {
                                        act = Some(LayerAct::SplitBones);
                                    }
                                    if ui.button("Duplicate").clicked() {
                                        act = Some(LayerAct::Duplicate(li));
                                    }
                                });
                            }
                            let l = &mut self.scene.models[mi].layers[li];
                            let mut lk = lock;
                            if icons::icon_toggle(ui, &mut lk, icons::LOCK, "Lock: this layer can't be edited").changed() {
                                edit_begin = true;
                                l.lock = lk;
                            }
                            // mute, solo, blend and weight don't apply to the Base
                            if li > 0 {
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
                            }
                        });
                        (renaming, icons_rect.response.rect.min.x)
                    });
                    // the whole name area (up to the icons) picks the layer; a double-click renames
                    let (renaming, icons_left) = row.inner;
                    if !renaming {
                        let r = row.response.rect;
                        let name_rect = egui::Rect::from_min_max(r.min, egui::pos2((icons_left - 4.0).max(r.min.x + 20.0), r.max.y));
                        let resp = ui.interact(name_rect, ui.make_persistent_id(("layer_name_area", li)), egui::Sense::click()).on_hover_text(format!("{keys} keys · click: edit this layer · double-click: rename"));
                        if resp.double_clicked() {
                            self.tl.layer_rename = Some((li, name.clone()));
                            // the whole name selected, so typing replaces it
                            let mut st = egui::text_edit::TextEditState::default();
                            let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(name.chars().count()));
                            st.cursor.set_char_range(Some(all));
                            st.store(ui.ctx(), edit_id);
                            ui.memory_mut(|m| m.request_focus(edit_id));
                        } else if resp.clicked() {
                            act = Some(LayerAct::Activate(li));
                        }
                    }
                    if li > 0 {
                        let mut b = blend;
                        ui.horizontal(|ui| {
                            if let Some(i) = theme::chips(ui, &[
                                ("Override", "Replaces the motion below on the bones it keys", b == Blend::Override),
                                ("Additive", "Adds to the motion below (offsets from the rest pose)", b == Blend::Additive),
                            ]) {
                                b = [Blend::Override, Blend::Additive][i];
                            }
                        });
                        ui.horizontal(|ui| {
                            let l = &mut self.scene.models[mi].layers[li];
                            if b != blend {
                                edit_begin = true;
                                l.blend = b;
                            }
                            let mut w = weight * 100.0;
                            let s = ui.add(crate::ui::theme::slider(&mut w, 10.0..=100.0).step_by(10.0).suffix(" %").fixed_decimals(0)).on_hover_text("How much of this layer plays, in steps of 10 %. Mute switches it off");
                            if crate::ui::theme::edit_begins(ui, &s) {
                                edit_begin = true;
                            }
                            if s.changed() {
                                l.weight = weight_in_tens(w);
                            }
                            if let Some(v) = theme::value_label(ui, "Weight", 0.0, weight * 100.0, 100.0) {
                                edit_begin = true;
                                l.weight = weight_in_tens(v);
                            }
                        });
                    }
                });
        }
        if edit_begin {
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
                let msg = if li == 0 { "Editing the Base layer".to_string() } else { format!("Editing layer: {} · {}", l.name, l.blend.name()) };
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
            LayerAct::RecipeFixBone => self.recipe_fix_bone(mi),
            LayerAct::RecipeHands => self.recipe_hands(mi),
            LayerAct::Settings => {
                self.layer_settings_undo(mi);
            }
            LayerAct::Manage => {
                self.set_insp_tab(crate::ui::inspector::InspCtx::Bone, crate::ui::inspector::InspTab::Layers);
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

    pub(crate) fn layer_locked(&mut self, mi: usize, layers: &[usize]) -> bool {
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

    /// File → a dance (VMD or .hmo with its layers) as new layer(s) on the selected model.
    pub fn import_vmd_as_layer(&mut self, mi: usize) {
        let Some(p) = rfd::FileDialog::new().add_filter("Motion", &["vmd", "VMD", "hmo"]).pick_file() else { return };
        match crate::layerops::read_motion_full(&p) {
            Ok(mut f) => self.add_motion_layer(mi, &p, &mut f),
            Err(e) => self.set_error(format!("Can't read {}: {e}", p.display())),
        }
    }

    /// Put a motion on a model as a new Override layer (camera keys go to the camera).
    /// A motion file on top of the model's motion (one undo step): its Base as an Override
    /// layer named after the file, then (a version 3 .hmo) its other layers, modifiers kept.
    pub fn add_motion_layer(&mut self, mi: usize, path: &std::path::Path, f: &mut crate::layerops::MotionFile) {
        self.checkpoint();
        let data = self.scene.models[mi].data.clone();
        f.fit_to_model(&data);
        if let Some(cam) = f.take_camera_keys() {
            self.scene.camera_motion.merge(&cam, 0);
        }
        let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Imported".into());
        let keys = f.key_count();
        let mut new = vec![MotionLayer::new(&name, Blend::Override)];
        new[0].motion = std::mem::take(&mut f.base);
        new.extend(f.layers.iter().skip(1).map(|l| l.to_layer()));
        let n = new.len();
        self.scene.models[mi].with_layers(|layers, active| {
            layers.extend(new);
            *active = layers.len() - 1;
        });
        self.scene.sources.push(path.to_path_buf());
        self.scene.mods_check = true;
        self.set_status(if n > 1 { format!("Added {n} layers from “{name}” ({keys} keys)") } else { format!("Added layer “{name}” ({keys} keys)") });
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
        if let Some(e) = self.scene.models.iter_mut().find_map(|m| m.key_refused.take()) {
            self.set_error(e);
        }
        if let Some(name) = blocked {
            // the edit's undo step would undo nothing, unless it changed other keys too
            let now = self.current_snapshot();
            let text = |m: &crate::motion::Motion| serde_json::to_string(m).unwrap_or_default();
            let fp = crate::motion::fingerprint;
            let only = self.undo.last().is_some_and(|s| {
                text(&s.camera) == text(&now.camera)
                    && s.objects == now.objects
                    && s.lights == now.lights
                    && std::sync::Arc::ptr_eq(&s.look, &now.look)
                    && s.motions.len() == now.motions.len()
                    && s.motions.iter().zip(&now.motions).all(|(a, b)| a.0 == b.0 && fp(&a.1) == fp(&b.1))
            });
            if changed_rev && only {
                self.undo.pop();
            }
            self.scene.mods_check = true;
            self.set_error(format!("Layer “{name}” is locked · unlock it in the Layers panel to edit"));
        }
        // the layer settings as they were this frame (undo steps for switches changed in place)
        self.layers_seen = self.layer_model().map(|mi| (self.scene.models[mi].id, self.scene.models[mi].layers.iter().map(LayerSettings::of).collect()));
    }
}
