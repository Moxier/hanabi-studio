//! The Modifiers section of the inspector, for a model's bones and for the camera.
//! Every change is one undo step (a slider drag is one step).

use crate::app::App;
use crate::modifiers::*;
use crate::ui::{icons, theme};
use egui::{vec2, RichText};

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
        theme::section_with_note(ui, "Modifiers", note.as_deref().map(|n| (n, theme::ACCENT)));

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
        ui.horizontal(|ui| {
            let r = ui.menu_button(RichText::new("+ Add modifier"), |ui| {
                let target = || match owner {
                    ModOwner::Camera => ModTarget::Camera,
                    ModOwner::Model(_) if sel_names.is_empty() => ModTarget::AllBones,
                    ModOwner::Model(_) => ModTarget::Bones(sel_names.clone()),
                };
                if ui.button("Smooth").on_hover_text("Eases into poses and overshoots a little at the ends of moves (or removes jitter)").clicked() {
                    add = Some(Modifier::new(ModKind::Smooth(SmoothParams::default()), target()));
                    ui.close();
                }
            });
            r.response.on_hover_text(match owner {
                ModOwner::Camera => "Add a live change to the camera motion; the keys stay as they are (no shortcut)",
                ModOwner::Model(_) => "Add a live change to the selected bones (all bones when none is selected); the keys stay as they are (no shortcut)",
            });
            if !list.is_empty() {
                let r = ui.add(egui::Button::new("Compare").sense(egui::Sense::click_and_drag()));
                let held = r.is_pointer_button_down_on();
                r.on_hover_text("Hold to see the motion without its modifiers (no shortcut)");
                self.scene.mods_bypass = held;
            }
        });
        if list.is_empty() {
            ui.label(RichText::new("Smooth and more: live changes on top of the keys. Turn one off to compare; the keys never change.").size(10.5).color(theme::TEXT_DIM));
        } else if matches!(owner, ModOwner::Model(_)) {
            ui.label(RichText::new("The grey ghost shows the motion without modifiers.").size(10.0).color(theme::TEXT_DIM));
        }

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
                        changed |= ui.checkbox(&mut m.enabled, "").on_hover_text("Turn this modifier on or off (no shortcut)").changed();
                        ui.label(RichText::new(m.kind.name()).strong().color(if m.enabled { theme::ACCENT } else { theme::TEXT_DIM }));
                        ui.label(RichText::new(m.target_summary()).size(10.5).color(theme::TEXT_DIM));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icons::icon_button(ui, icons::TRASH, "Delete this modifier (no shortcut)", false).clicked() {
                                act = Some(CardAct::Delete(k));
                            }
                            if k > 0 && ui.small_button("↑").on_hover_text("Move up: modifiers run from top to bottom (no shortcut)").clicked() {
                                act = Some(CardAct::MoveUp(k));
                            }
                        });
                    });
                    changed |= slider_row(ui, "Strength", &mut m.strength, 0.0..=1.0, 1.0, 2);
                    match &mut m.kind {
                        ModKind::Smooth(p) => changed |= smooth_params(ui, p),
                    }
                    // target and range
                    if let ModOwner::Model(_) = owner {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Bones").size(11.0));
                            let cur = m.target_summary();
                            egui::ComboBox::from_id_salt("target").selected_text(cur).width(150.0).show_ui(ui, |ui| {
                                if ui.selectable_label(m.target == ModTarget::AllBones, "All bones").clicked() {
                                    m.target = ModTarget::AllBones;
                                    changed = true;
                                }
                                let sel_label = if sel_names.is_empty() { "Selected bones (none selected)".to_string() } else { format!("Selected bones ({})", sel_names.len()) };
                                if ui.add_enabled(!sel_names.is_empty(), egui::Button::selectable(false, sel_label)).clicked() {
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
                        changed |= ui.checkbox(&mut m.include_physics, "Also physics bones (hair, skirt)").on_hover_text("Off: bones moved by physics are left to the physics (no shortcut)").changed();
                    }
                    ui.horizontal(|ui| {
                        let mut ranged = m.range.is_some();
                        if ui.checkbox(&mut ranged, "Only frames").on_hover_text("Work on part of the motion, fading in and out over 6 frames (no shortcut)").changed() {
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
            ui.add_space(4.0);
        }
        // the work it does, so a slow rebuild is visible
        if n > 0 {
            let (ms, what) = match owner {
                ModOwner::Model(mi) => {
                    let c = &self.scene.models[mi].mod_cache;
                    (c.last_build_ms, format!("{} bones changed", c.changed_bones()))
                }
                ModOwner::Camera => (self.scene.cam_mod_cache.last_build_ms, "camera".to_string()),
            };
            ui.label(RichText::new(format!("{what} · worked out in {ms:.0} ms")).size(10.0).color(theme::TEXT_DIM));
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
        let mut ch = ui.add(egui::Slider::new(v, range).fixed_decimals(decimals)).changed();
        if let Some(nv) = theme::value_label(ui, name, 0.0, *v, default) {
            *v = nv;
            ch = true;
        }
        ch
    })
    .inner
}

fn smooth_params(ui: &mut egui::Ui, p: &mut SmoothParams) -> bool {
    let d = SmoothParams::default();
    let mut ch = false;
    ui.horizontal(|ui| {
        for (mode, label, tip) in [
            (SmoothMode::Spring, "Spring", "Eases into poses and overshoots a little at the ends of moves (no shortcut)"),
            (SmoothMode::Gaussian, "Remove jitter", "Averages nearby frames: smooths shaky motion, no overshoot (no shortcut)"),
        ] {
            if ui.add(egui::Button::selectable(p.mode == mode, label).min_size(vec2(0.0, 22.0))).on_hover_text(tip).clicked() && p.mode != mode {
                p.mode = mode;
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
    ch
}
