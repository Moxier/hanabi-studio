//! Lights section of the Effects workspace: lighting style, main light, placed lights and rigs.

use crate::app::App;
use crate::material::{builtin_light_rigs, LightKind, SceneLight};
use crate::ui::theme;
use egui::{pos2, vec2, Color32, RichText, Stroke};
use glam::Vec3;

impl App {
    pub fn lights_section(&mut self, ui: &mut egui::Ui) {
        self.lighting_style(ui);

        theme::section_tip(ui, "Main light (sun)", "The sun casts the shadows · key it in Animation → Camera & Light");
        let mut fixes: Vec<crate::app::ValueFix> = Vec::new();
        let ld = crate::scene::LightState::default();
        theme::card(ui, |ui| {
            let l = &mut self.scene.light;
            let mut col = l.color.to_array();
            ui.horizontal(|ui| {
                if ui.color_edit_button_rgb(&mut col).changed() {
                    self.scene.light_edited = true;
                }
                if vlabel!(ui, fixes, "Colour and brightness", 0.0, l.color, ld.color, [] |a| Some(&mut a.scene.light.color)) {
                        col = l.color.to_array();
                    self.scene.light_edited = true;
                }
            });
            l.color = Vec3::from(col);
            ui.horizontal(|ui| {
                let mut ch = vlabel!(ui, fixes, "Direction", 0.0, l.direction, ld.direction, [] |a| Some(&mut a.scene.light.direction));
                ch |= ui.add(egui::DragValue::new(&mut l.direction.x).speed(0.01).range(-1.0..=1.0)).changed();
                ch |= ui.add(egui::DragValue::new(&mut l.direction.y).speed(0.01).range(-1.0..=1.0)).changed();
                ch |= ui.add(egui::DragValue::new(&mut l.direction.z).speed(0.01).range(-1.0..=1.0)).changed();
                if ch {
                    self.scene.light_edited = true;
                }
            });
            theme::hint(ui, "The sun casts the shadows. Key it in Animation → Camera & Light.");
        });
        self.apply_value_fixes(fixes);

        theme::section_tip(ui, "Light sources", "Extra lights: drag their icons in the view · they don't cast shadows");
        ui.horizontal(|ui| {
            for k in LightKind::ALL {
                if ui.button((crate::ui::icons::img(crate::ui::icons::PLUS, 14.0, ui.visuals().text_color()), k.label())).clicked() {
                    self.add_light(k);
                }
            }
        });
        if self.scene.lights.is_empty() {
            ui.label(RichText::new("No extra lights · add one above or load a rig").size(11.0).color(theme::TEXT_DIM));
        }
        let mut remove = None;
        let mut dup = None;
        let nl = self.scene.lights.len();
        let mut fixes: Vec<crate::app::ValueFix> = Vec::new();
        for i in 0..nl {
            let lid = self.scene.lights[i].id;
            let sel = self.sel_light == Some(lid);
            let l = &mut self.scene.lights[i].light;
            egui::Frame::new()
                .fill(if sel { theme::ACCENT.linear_multiply(0.18) } else { theme::BG2 })
                .stroke(Stroke::new(1.0, if sel { theme::ACCENT } else { theme::BG3 }))
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(6, 4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut l.enabled, "");
                        let c = Color32::from_rgb((l.color[0] * 255.0) as u8, (l.color[1] * 255.0) as u8, (l.color[2] * 255.0) as u8);
                        ui.label(RichText::new("●").color(c));
                        if ui.selectable_label(sel, RichText::new(&l.name).strong()).clicked() {
                            self.sel_light = if sel { None } else { Some(lid) };
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if crate::ui::icons::icon_button(ui, crate::ui::icons::CLOSE, "Remove this light", false).clicked() {
                                remove = Some(i);
                            }
                            if crate::ui::icons::icon_button(ui, crate::ui::icons::COPY, "Duplicate this light", false).clicked() {
                                dup = Some(i);
                            }
                        });
                    });
                    if sel {
                        let ld = crate::material::SceneLight::new(l.kind);
                        ui.horizontal(|ui| {
                            ui.label("Name");
                            ui.text_edit_singleline(&mut l.name);
                        });
                        egui::ComboBox::from_id_salt(("lk", i)).selected_text(l.kind.label()).show_ui(ui, |ui| {
                            for k in LightKind::ALL {
                                ui.selectable_value(&mut l.kind, k, k.label());
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.color_edit_button_rgb(&mut l.color);
                            ui.horizontal(|ui| {
                                ui.add(egui::Slider::new(&mut l.intensity, 0.0..=20.0));
                                vlabel!(ui, fixes, "Intensity", 0.0, l.intensity, ld.intensity, [i = i] |a| a.scene.lights.get_mut(i).map(|l| &mut l.light.intensity));
                            });
                        });
                        if l.kind != LightKind::Directional {
                            ui.horizontal(|ui| {
                                vlabel!(ui, fixes, "Position", 0.0, l.position, ld.position, [i = i] |a| a.scene.lights.get_mut(i).map(|l| &mut l.light.position));
                                for v in l.position.iter_mut() {
                                    ui.add(egui::DragValue::new(v).speed(0.1));
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.add(egui::Slider::new(&mut l.range, 2.0..=300.0));
                                vlabel!(ui, fixes, "Reach", 0.0, l.range, ld.range, [i = i] |a| a.scene.lights.get_mut(i).map(|l| &mut l.light.range));
                            });
                        }
                        if l.kind != LightKind::Point {
                            ui.horizontal(|ui| {
                                ui.add(egui::Slider::new(&mut l.pitch, -90.0..=90.0));
                                vlabel!(ui, fixes, "Tilt (°)", 0.0, l.pitch, ld.pitch, [i = i] |a| a.scene.lights.get_mut(i).map(|l| &mut l.light.pitch));
                            });
                            ui.horizontal(|ui| {
                                ui.add(egui::Slider::new(&mut l.yaw, -180.0..=180.0));
                                vlabel!(ui, fixes, "Turn (°)", 0.0, l.yaw, ld.yaw, [i = i] |a| a.scene.lights.get_mut(i).map(|l| &mut l.light.yaw));
                            });
                        }
                        if l.kind == LightKind::Spot {
                            ui.horizontal(|ui| {
                                ui.add(egui::Slider::new(&mut l.cone, 2.0..=80.0));
                                vlabel!(ui, fixes, "Cone (°)", 0.0, l.cone, ld.cone, [i = i] |a| a.scene.lights.get_mut(i).map(|l| &mut l.light.cone));
                            });
                            ui.horizontal(|ui| {
                                ui.add(egui::Slider::new(&mut l.softness, 0.0..=1.0));
                                vlabel!(ui, fixes, "Edge softness", 0.0, l.softness, ld.softness, [i = i] |a| a.scene.lights.get_mut(i).map(|l| &mut l.light.softness));
                            });
                        }
                        theme::hint(ui, "Drag the light's icon in the view to move it. Extra lights don't cast shadows.");
                    }
                });
            ui.add_space(2.0);
        }
        self.apply_value_fixes(fixes);
        if let Some(i) = dup {
            self.duplicate_light(self.scene.lights[i].id);
        }
        if let Some(i) = remove {
            self.scene.lights.remove(i);
            self.sel_light = None;
        }

        theme::section(ui, "Light rigs (presets)");
        ui.horizontal_wrapped(|ui| {
            for (name, rig) in builtin_light_rigs() {
                if ui.button(name).on_hover_text("Replace the extra lights with this rig").clicked() {
                    if self.scene.lights.is_empty() {
                        self.set_lights(rig);
                        self.set_status(format!("Loaded light rig “{name}”"));
                    } else {
                        self.ask(
                            "Replace your lights?",
                            &format!("Your {} extra lights will be replaced by the “{name}” rig.", self.scene.lights.len()),
                            "Replace",
                            crate::ui::home::ConfirmAction::SetLights(rig, name.to_string()),
                        );
                    }
                }
            }
        });
        let mine = self.user_presets.light_rigs.clone();
        if !mine.is_empty() {
            ui.label(RichText::new("My rigs").size(11.0).color(theme::TEXT_DIM));
            ui.horizontal_wrapped(|ui| {
                for (name, rig) in &mine {
                    if ui.button(name).clicked() {
                        self.set_lights(rig.clone());
                    }
                }
            });
        }
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.preset_name_buf).hint_text("rig name").desired_width(150.0));
            if ui.add_enabled(!self.scene.lights.is_empty(), egui::Button::new("💾 Save lights as my rig")).clicked() {
                let name = if self.preset_name_buf.trim().is_empty() { format!("My rig {}", self.user_presets.light_rigs.len() + 1) } else { self.preset_name_buf.trim().to_string() };
                self.user_presets.light_rigs.retain(|(n, _)| *n != name);
                self.user_presets.light_rigs.push((name.clone(), self.scene.lights.iter().map(|l| l.light.clone()).collect()));
                match self.user_presets.save() {
                    Ok(_) => self.set_status(format!("Saved light rig “{name}” for every project")),
                    Err(e) => self.set_error(format!("Could not save: {e}")),
                }
            }
        });
    }

    /// Light icons drawn over the viewport (Lights tab): click to select, drag to move.
    pub fn light_overlay(&mut self, ui: &mut egui::Ui) {
        let rect = self.viewport_rect;
        let aspect = rect.width() / rect.height().max(1.0);
        let pm = self.view_proj.unwrap_or_else(|| self.scene.camera.proj(aspect));
        let proj = crate::ui::viewport::Projector { vp: pm * self.scene.camera.view(), rect };
        let painter = ui.painter_at(rect);
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let mut hovered = None;
        for o in &self.scene.lights {
            let l = &o.light;
            let (wpos, wdir) = o.world(&self.scene);
            let pos = if l.kind == LightKind::Directional { self.scene.camera.target + Vec3::new(0.0, 14.0, 0.0) - wdir * 6.0 } else { wpos };
            let Some((sp, _)) = proj.project(pos) else { continue };
            let col = Color32::from_rgb((l.color[0].min(1.0) * 255.0) as u8, (l.color[1].min(1.0) * 255.0) as u8, (l.color[2].min(1.0) * 255.0) as u8);
            let sel = self.sel_light == Some(o.id);
            let alpha = if o.shown() { 255 } else { 90 };
            let col = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), alpha);
            painter.circle_filled(sp, if sel { 9.0 } else { 7.0 }, col);
            painter.circle_stroke(sp, if sel { 12.0 } else { 9.0 }, Stroke::new(if sel { 2.0 } else { 1.0 }, Color32::WHITE));
            for k in 0..8 {
                let a = k as f32 / 8.0 * std::f32::consts::TAU;
                let d = vec2(a.cos(), a.sin());
                painter.line_segment([sp + d * 13.0, sp + d * 17.0], Stroke::new(1.2, col));
            }
            if l.kind != LightKind::Point {
                if let Some((ep, _)) = proj.project(pos + wdir * 6.0) {
                    painter.arrow(sp, (ep - sp).normalized() * 34.0, Stroke::new(1.6, col));
                }
            }
            painter.text(sp + vec2(0.0, 22.0), egui::Align2::CENTER_TOP, &l.name, egui::FontId::proportional(11.0), Color32::from_white_alpha(200));
            if let Some(mp) = pointer {
                if (mp - sp).length() < 14.0 {
                    hovered = Some(o.id);
                }
            }
        }
        let (pressed, down, released, delta) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.primary_released(), i.pointer.delta()));
        if pressed {
            if let Some(h) = hovered {
                self.select_light(h);
                self.light_drag = Some(h);
            }
        }
        if let (true, Some(id)) = (down, self.light_drag) {
            if let Some(k) = self.scene.light_by_id(id) {
                let (wpos, wdir) = self.scene.lights[k].world(&self.scene);
                let mut l = self.scene.lights[k].light.clone();
                if l.kind != LightKind::Directional {
                    let pos = wpos;
                    let depth = (pos - self.scene.camera.eye()).length().max(1.0);
                    let units = depth * 2.0 * (self.scene.camera.fov.to_radians() * 0.5).tan() / rect.height().max(1.0);
                    let inv = self.scene.camera.view().inverse();
                    let right = inv.transform_vector3(Vec3::X).normalize_or_zero();
                    let up = inv.transform_vector3(Vec3::Y).normalize_or_zero();
                    let p = pos + (right * delta.x - up * delta.y) * units;
                    let bone = self.scene.lights[k].bone_matrix(&self.scene);
                    self.scene.lights[k].set_world_in(bone, p, wdir);
                } else {
                    l.yaw += delta.x * 0.4;
                    l.pitch = (l.pitch - delta.y * 0.4).clamp(-90.0, 90.0);
                    self.scene.lights[k].light = l;
                }
            }
        }
        if released {
            self.light_drag = None;
        }
        if hovered.is_some() || self.light_drag.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        let _ = pos2(0.0, 0.0);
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
