//! An extra light's settings: the right panel when a light row of the Scene list is selected,
//! and the Project graph's light card. Also the light rig menu (Scene ⋯ → Load light rig…) and
//! the window that saves the scene's lights as a rig.

use crate::app::App;
use crate::material::{builtin_light_rigs, LightKind};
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

    /// One light's settings (the light at `k` in `scene.lights`): on, kind, colour, intensity,
    /// position, reach, direction, spot angle and edge softness.
    pub fn light_settings(&mut self, ui: &mut egui::Ui, k: usize, fixes: &mut Vec<crate::app::ValueFix>) {
        let l = &mut self.scene.lights[k].light;
        let ld = crate::material::SceneLight::new(l.kind);
        let w = theme::LABEL_COL;
        ui.checkbox(&mut l.enabled, "On").on_hover_text("Off: the light gives no light (its row's eye does the same)");
        ui.horizontal(|ui| {
            ui.add_sized([w, 18.0], egui::Label::new(RichText::new("Kind").size(theme::TEXT_SM).color(theme::TEXT_DIM)));
            egui::ComboBox::from_id_salt(("light_kind", k)).selected_text(l.kind.label()).show_ui(ui, |ui| {
                for kind in LightKind::ALL {
                    ui.selectable_value(&mut l.kind, kind, kind.label());
                }
            });
        });
        ui.horizontal(|ui| {
            vlabel!(ui, fixes, "Colour", w, l.color, ld.color, [k = k] |a| a.scene.lights.get_mut(k).map(|l| &mut l.light.color));
            ui.color_edit_button_rgb(&mut l.color);
        });
        ui.horizontal(|ui| {
            vlabel!(ui, fixes, "Intensity", w, l.intensity, ld.intensity, [k = k] |a| a.scene.lights.get_mut(k).map(|l| &mut l.light.intensity));
            ui.add(egui::Slider::new(&mut l.intensity, 0.0..=20.0));
        });
        if l.kind != LightKind::Directional {
            ui.horizontal(|ui| {
                vlabel!(ui, fixes, "Position", w, l.position, ld.position, [k = k] |a| a.scene.lights.get_mut(k).map(|l| &mut l.light.position));
                for v in l.position.iter_mut() {
                    theme::num(ui, egui::DragValue::new(v).speed(0.1));
                }
            });
            ui.horizontal(|ui| {
                vlabel!(ui, fixes, "Reach", w, l.range, ld.range, [k = k] |a| a.scene.lights.get_mut(k).map(|l| &mut l.light.range));
                ui.add(egui::Slider::new(&mut l.range, 2.0..=300.0));
            });
        }
        if l.kind != LightKind::Point {
            ui.horizontal(|ui| {
                vlabel!(ui, fixes, "Tilt (°)", w, l.pitch, ld.pitch, [k = k] |a| a.scene.lights.get_mut(k).map(|l| &mut l.light.pitch));
                ui.add(egui::Slider::new(&mut l.pitch, -90.0..=90.0));
            });
            ui.horizontal(|ui| {
                vlabel!(ui, fixes, "Turn (°)", w, l.yaw, ld.yaw, [k = k] |a| a.scene.lights.get_mut(k).map(|l| &mut l.light.yaw));
                ui.add(egui::Slider::new(&mut l.yaw, -180.0..=180.0));
            });
        }
        if l.kind == LightKind::Spot {
            ui.horizontal(|ui| {
                vlabel!(ui, fixes, "Spot angle (°)", w, l.cone, ld.cone, [k = k] |a| a.scene.lights.get_mut(k).map(|l| &mut l.light.cone));
                ui.add(egui::Slider::new(&mut l.cone, 2.0..=80.0));
            });
            ui.horizontal(|ui| {
                vlabel!(ui, fixes, "Edge softness", w, l.softness, ld.softness, [k = k] |a| a.scene.lights.get_mut(k).map(|l| &mut l.light.softness));
                ui.add(egui::Slider::new(&mut l.softness, 0.0..=1.0));
            });
        }
    }
}
