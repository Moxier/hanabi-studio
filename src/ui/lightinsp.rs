//! An extra light's settings: the right panel when a light row of the Scene list is selected,
//! and the Project graph's light card. Also the light rig menu (Scene ⋯ → Load light rig…) and
//! the window that saves the scene's lights as a rig.

use crate::app::App;
use crate::material::{builtin_light_rigs, LightKind, SceneLight};
use crate::ui::{icons, theme};
use egui::RichText;

impl App {
    /// Built-in rigs and the person's own rigs; picking one replaces the extra lights (asking
    /// first when there are some).
    pub fn light_rig_menu(&mut self, ui: &mut egui::Ui) {
        let mut pick = None;
        ui.label(RichText::new("Built-in rigs").size(theme::TEXT_SM).color(theme::TEXT_DIM));
        for (name, rig) in builtin_light_rigs() {
            if ui.button(name).on_hover_text("Replace the extra lights with this rig").clicked() {
                pick = Some((name.to_string(), rig));
                ui.close();
            }
        }
        if !self.user_presets.light_rigs.is_empty() {
            ui.separator();
            ui.label(RichText::new("My rigs").size(theme::TEXT_SM).color(theme::TEXT_DIM));
            for (name, rig) in &self.user_presets.light_rigs {
                if ui.button(name).on_hover_text("Replace the extra lights with this rig").clicked() {
                    pick = Some((name.clone(), rig.clone()));
                    ui.close();
                }
            }
        }
        ui.separator();
        if ui.add_enabled(!self.scene.lights.is_empty(), egui::Button::new("Save lights as my rig…")).on_disabled_hover_text("No extra lights in the scene yet").clicked() {
            self.show_save_rig = true;
            ui.close();
        }
        if let Some((name, rig)) = pick {
            if self.scene.lights.is_empty() {
                self.set_lights(rig);
                self.set_status(format!("Loaded light rig “{name}”"));
            } else {
                let n = self.scene.lights.len();
                self.ask("Replace your lights?", &format!("Your {n} extra light(s) will be replaced by the “{name}” rig."), "Replace", crate::ui::home::ConfirmAction::SetLights(rig, name));
            }
        }
    }

    /// "Save lights as my rig": a name, then every extra light is kept for other projects.
    pub fn save_rig_window(&mut self, ctx: &egui::Context) {
        if !self.show_save_rig {
            return;
        }
        let mut open = true;
        let mut save = false;
        egui::Window::new("Save lights as my rig").open(&mut open).collapsible(false).resizable(false).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(format!("The scene's {} extra light(s) become a rig you can load in any project (Scene ⋯ → Load light rig…).", self.scene.lights.len())).size(theme::TEXT_SM).color(theme::TEXT_DIM));
            let r = ui.add(egui::TextEdit::singleline(&mut self.preset_name_buf).hint_text("rig name").desired_width(240.0));
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                save = true;
            }
            ui.horizontal(|ui| {
                save |= ui.button("Save").clicked();
            });
        });
        if save {
            let name = if self.preset_name_buf.trim().is_empty() { format!("My rig {}", self.user_presets.light_rigs.len() + 1) } else { self.preset_name_buf.trim().to_string() };
            self.user_presets.light_rigs.retain(|(n, _)| *n != name);
            self.user_presets.light_rigs.push((name.clone(), self.scene.lights.iter().map(|l| l.light.clone()).collect()));
            match self.user_presets.save() {
                Ok(_) => self.set_status(format!("Saved light rig “{name}” for every project")),
                Err(e) => self.set_error(format!("Could not save: {e}")),
            }
            open = false;
        }
        self.show_save_rig = open;
    }

    /// The right panel for a selected light.
    pub fn light_inspector(&mut self, ui: &mut egui::Ui) {
        let Some(k) = self.sel_light.and_then(|id| self.scene.light_by_id(id)) else {
            ui.label(RichText::new("The light is gone").color(theme::TEXT_DIM));
            return;
        };
        let id = self.scene.lights[k].id;
        let mut fixes: Vec<crate::app::ValueFix> = Vec::new();
        theme::card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.add(icons::img(icons::LIGHT, 16.0, theme::KIND_LIGHT));
                ui.add(egui::TextEdit::singleline(&mut self.scene.lights[k].light.name).desired_width(ui.available_width() - 8.0));
            });
        });
        if self.fold(ui, "light.settings", "Light", None, true) {
            theme::card(ui, |ui| {
                ui.set_width(ui.available_width());
                self.light_settings(ui, k, &mut fixes);
            });
        }
        self.apply_value_fixes(fixes);
        if self.fold(ui, "light.follows", "Follows", None, true) {
            theme::card(ui, |ui| {
                ui.set_width(ui.available_width());
                self.light_follow_rows(ui, k);
            });
        }
        ui.horizontal(|ui| {
            if icons::icon_text_button(ui, icons::COPY, "Duplicate", "A copy of this light, a little to the side").clicked() {
                self.duplicate_light(id);
            }
            if icons::icon_text_button(ui, icons::TRASH, "Delete…", "Remove this light from the project").clicked() {
                let name = self.scene.lights[k].light.name.clone();
                self.ask("Delete the light?", &format!("“{name}” will be removed from the project."), "Delete", crate::ui::home::ConfirmAction::DeleteLight(id));
            }
        });
    }

    /// "Follows": nothing (stays where it is) or a model's bone (a hand, the head…). Changing it
    /// keeps the light where it is now; from then on it moves and turns with the bone.
    pub fn light_follow_rows(&mut self, ui: &mut egui::Ui, k: usize) {
        let id = self.scene.lights[k].id;
        let cur = self.scene.lights[k].attach;
        let models: Vec<(u64, String)> = self.scene.models.iter().filter(|m| !m.is_accessory()).map(|m| (m.id, m.name().to_string())).collect();
        let mut set: Option<Option<(u64, usize)>> = None;
        ui.horizontal(|ui| {
            ui.add_sized([theme::LABEL_COL, 18.0], egui::Label::new(RichText::new("Model").size(theme::TEXT_SM).color(theme::TEXT_DIM)));
            let name = cur.and_then(|(mid, _)| models.iter().find(|m| m.0 == mid)).map(|m| m.1.clone()).unwrap_or_else(|| "Nothing (stays put)".into());
            egui::ComboBox::from_id_salt(("light_follow", id)).selected_text(name).width(170.0).show_ui(ui, |ui| {
                if ui.selectable_label(cur.is_none(), "Nothing (stays put)").clicked() && cur.is_some() {
                    set = Some(None);
                }
                for (mid, mname) in &models {
                    if ui.selectable_label(cur.is_some_and(|c| c.0 == *mid), mname).clicked() && cur.map(|c| c.0) != Some(*mid) {
                        // a new model: its head to start with (or its first bone)
                        let d = &self.scene.models[self.scene.model_by_id(*mid).unwrap_or(0)].data;
                        let b = crate::ui::bonepick::common_bones(d).iter().find(|c| c.0 == "Head").map(|c| c.1).unwrap_or(0);
                        set = Some(Some((*mid, b)));
                    }
                }
            });
        });
        if let Some((mid, bi)) = cur {
            if let Some(mi) = self.scene.model_by_id(mid) {
                let data = self.scene.models[mi].data.clone();
                ui.horizontal(|ui| {
                    ui.add_sized([theme::LABEL_COL, 18.0], egui::Label::new(RichText::new("Bone").size(theme::TEXT_SM).color(theme::TEXT_DIM)));
                    let w = (ui.available_width() - 4.0).max(120.0);
                    if let Some(Some(b)) = theme::bone_picker(ui, egui::Id::NULL.with(("light_bone", id)), &data, mid, Some(bi), None, w, &mut self.bone_pick) {
                        set = Some(Some((mid, b)));
                    }
                });
                theme::hint(ui, "Its position is now relative to the bone, and it turns with it.");
            }
        } else if self.scene.lights[k].attach_missing.is_some() {
            theme::hint(ui, "It follows a bone of a model whose file wasn't found.");
        }
        if let Some(to) = set {
            self.checkpoint();
            let scene = &self.scene;
            let mut l = scene.lights[k].clone();
            l.attach_to(scene, to);
            self.scene.lights[k] = l;
            self.set_status(match to {
                Some(t) => format!("The light follows {}", self.attach_name(Some(t))),
                None => "The light stays where it is".to_string(),
            });
        }
    }

    /// One light's settings (the light at `k` in `scene.lights`): on, kind, colour, intensity,
    /// position, reach, direction, spot angle and edge softness.
    pub fn light_settings(&mut self, ui: &mut egui::Ui, k: usize, fixes: &mut Vec<crate::app::ValueFix>) {
        // each setting's ◆: its state first, the clicks done after (they need the whole app)
        let owner = crate::ui::keying::KeyOwner::Light(self.scene.lights[k].id);
        let ids = ["light.enabled", "light.kind", "light.color", "light.intensity", "light.position", "light.range", "light.pitch", "light.yaw", "light.cone", "light.softness"];
        let marks: Vec<(&str, (crate::paramkeys::Mark, Option<crate::paramkeys::Interp>))> = ids.iter().map(|id| (*id, self.param_mark(owner, id))).collect();
        let mut clicks: Vec<(&str, crate::paramkeys::KeyClick)> = Vec::new();
        let dia = |ui: &mut egui::Ui, pid: &'static str, clicks: &mut Vec<(&str, crate::paramkeys::KeyClick)>| {
            let (m, here) = marks.iter().find(|x| x.0 == pid).map(|x| x.1).unwrap_or_default();
            if let Some(c) = crate::paramkeys::diamond(ui, m, here) {
                clicks.push((pid, c));
            }
        };
        // shadows: only the first few lights that ask get them (each costs a shadow map)
        let shadow_place = self.scene.lights[..k].iter().filter(|o| o.shadows && o.shown() && o.light.enabled).count();
        let o = &mut self.scene.lights[k];
        let l = &mut o.light;
        let ld = crate::material::SceneLight::new(l.kind);
        let w = theme::LABEL_COL;
        ui.horizontal(|ui| {
            dia(ui, "light.enabled", &mut clicks);
            ui.checkbox(&mut l.enabled, "On").on_hover_text("Off: the light gives no light (its row's eye does the same) · key it to switch lights on and off in time");
            ui.add_space(theme::SP_3);
            let tip = match l.kind {
                LightKind::Point => "This light's objects throw shadows. A point light's shadows fall away from it toward the camera's target (where the performers are)",
                _ => "This light's objects throw shadows (in the view, pictures and videos alike)",
            };
            ui.checkbox(&mut o.shadows, "Shadows").on_hover_text(format!("{tip} · up to {} lights at once", crate::render::XSHADOW_MAX));
        });
        if o.shadows && shadow_place >= crate::render::XSHADOW_MAX {
            theme::hint(ui, &format!("Only the first {} lights with Shadows on throw them; turn it off on another light", crate::render::XSHADOW_MAX));
        }
        ui.horizontal(|ui| {
            dia(ui, "light.kind", &mut clicks);
            ui.add_sized([w, 18.0], egui::Label::new(RichText::new("Kind").size(theme::TEXT_SM).color(theme::TEXT_DIM)));
            egui::ComboBox::from_id_salt(("light_kind", k)).selected_text(l.kind.label()).show_ui(ui, |ui| {
                for kind in LightKind::ALL {
                    ui.selectable_value(&mut l.kind, kind, kind.label());
                }
            });
        });
        ui.horizontal(|ui| {
            dia(ui, "light.color", &mut clicks);
            vlabel!(ui, fixes, "Colour", w, l.color, ld.color, [k = k] |a| a.scene.lights.get_mut(k).map(|l| &mut l.light.color));
            ui.color_edit_button_rgb(&mut l.color);
        });
        ui.horizontal(|ui| {
            dia(ui, "light.intensity", &mut clicks);
            vlabel!(ui, fixes, "Intensity", w, l.intensity, ld.intensity, [k = k] |a| a.scene.lights.get_mut(k).map(|l| &mut l.light.intensity));
            ui.add(egui::Slider::new(&mut l.intensity, 0.0..=20.0));
        });
        if l.kind != LightKind::Directional {
            ui.horizontal(|ui| {
                dia(ui, "light.position", &mut clicks);
                vlabel!(ui, fixes, "Position", w, l.position, ld.position, [k = k] |a| a.scene.lights.get_mut(k).map(|l| &mut l.light.position));
                for v in l.position.iter_mut() {
                    theme::num(ui, egui::DragValue::new(v).speed(0.1));
                }
            });
            ui.horizontal(|ui| {
                dia(ui, "light.range", &mut clicks);
                vlabel!(ui, fixes, "Reach", w, l.range, ld.range, [k = k] |a| a.scene.lights.get_mut(k).map(|l| &mut l.light.range));
                ui.add(egui::Slider::new(&mut l.range, 2.0..=300.0));
            });
        }
        if l.kind != LightKind::Point {
            ui.horizontal(|ui| {
                dia(ui, "light.pitch", &mut clicks);
                vlabel!(ui, fixes, "Tilt (°)", w, l.pitch, ld.pitch, [k = k] |a| a.scene.lights.get_mut(k).map(|l| &mut l.light.pitch));
                ui.add(egui::Slider::new(&mut l.pitch, -90.0..=90.0));
            });
            ui.horizontal(|ui| {
                dia(ui, "light.yaw", &mut clicks);
                vlabel!(ui, fixes, "Turn (°)", w, l.yaw, ld.yaw, [k = k] |a| a.scene.lights.get_mut(k).map(|l| &mut l.light.yaw));
                ui.add(egui::Slider::new(&mut l.yaw, -180.0..=180.0));
            });
        }
        if l.kind == LightKind::Spot {
            ui.horizontal(|ui| {
                dia(ui, "light.cone", &mut clicks);
                vlabel!(ui, fixes, "Spot angle (°)", w, l.cone, ld.cone, [k = k] |a| a.scene.lights.get_mut(k).map(|l| &mut l.light.cone));
                ui.add(egui::Slider::new(&mut l.cone, 2.0..=80.0));
            });
            ui.horizontal(|ui| {
                dia(ui, "light.softness", &mut clicks);
                vlabel!(ui, fixes, "Edge softness", w, l.softness, ld.softness, [k = k] |a| a.scene.lights.get_mut(k).map(|l| &mut l.light.softness));
                ui.add(egui::Slider::new(&mut l.softness, 0.0..=1.0));
            });
        }
        for (pid, c) in clicks {
            self.param_key(owner, pid, c);
        }
    }

    /// Select an extra light (its Scene row and its settings in the inspector).
    pub fn select_light(&mut self, id: u64) {
        self.sel_light = Some(id);
        self.sel_light_from = self.scene.selected;
        self.sel_camera = false;
        self.sel_audio = false;
    }

    /// Add a light of this kind to the scene and select it.
    pub fn add_light(&mut self, kind: LightKind) -> u64 {
        let l = crate::lightobj::LightObj::new(crate::lightobj::new_light(kind, self.scene.lights.len()));
        let id = l.id;
        self.scene.lights.push(l);
        self.select_light(id);
        id
    }

    /// A copy of a light, a little to the side, selected.
    pub fn duplicate_light(&mut self, id: u64) {
        let Some(k) = self.scene.light_by_id(id) else { return };
        let mut l = self.scene.lights[k].clone();
        l.id = crate::scene::new_object_id();
        l.light.name.push_str(" copy");
        l.light.position[0] += 4.0;
        let nid = l.id;
        self.scene.lights.insert(k + 1, l);
        self.select_light(nid);
    }

    /// Replace every extra light with these (a light rig).
    pub fn set_lights(&mut self, rig: Vec<SceneLight>) {
        self.scene.lights = rig.into_iter().map(crate::lightobj::LightObj::new).collect();
        self.sel_light = None;
        self.scene.sync_groups();
    }
}
