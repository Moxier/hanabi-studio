//! Tools tab → Pose library: save the selected bones, the whole body, a hand or the face as a
//! pose with a picture; click a picture to apply it (Alt+click: mirrored), with a blend amount.

use crate::app::App;
use crate::poselib::{self, PoseEntry, CATEGORIES};
use crate::ui::theme;
use egui::{vec2, RichText};

/// What a new pose takes from the model.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PoseScope {
    Selected,
    Body,
    LeftHand,
    RightHand,
    Face,
}

impl PoseScope {
    fn name(self, nsel: usize) -> String {
        match self {
            PoseScope::Selected => format!("Selected bones ({nsel})"),
            PoseScope::Body => "Whole body".into(),
            PoseScope::LeftHand => "Left hand".into(),
            PoseScope::RightHand => "Right hand".into(),
            PoseScope::Face => "Expressions".into(),
        }
    }
}

/// The "Save pose" form: name, category, what to take.
#[derive(Clone, Debug)]
pub struct PoseSaveForm {
    pub name: String,
    pub category: usize,
    pub scope: PoseScope,
}

impl App {
    fn pose_library(&mut self) -> Vec<PoseEntry> {
        if self.pose_lib.is_none() {
            self.pose_lib = Some(poselib::scan(&poselib::root()));
        }
        self.pose_lib.clone().unwrap_or_default()
    }

    /// Save the form's pose from the selected model, and ask for its picture.
    fn save_pose_to_library(&mut self, mi: usize, form: &PoseSaveForm) {
        let m = &self.scene.models[mi];
        let mut pose = crate::formats::vpd::Pose { model_name: m.data.name.clone(), ..Default::default() };
        let bones: Vec<usize> = match form.scope {
            PoseScope::Selected => self.selected_bones(),
            PoseScope::Body => (0..m.data.bones.len()).filter(|&b| {
                let (p, r) = m.bone_pose(b);
                p.length_squared() > 1e-10 || r.angle_between(glam::Quat::IDENTITY) > 1e-4
            }).collect(),
            PoseScope::LeftHand | PoseScope::RightHand => crate::hands::HandRig::find(&m.data, form.scope == PoseScope::LeftHand).map(|h| h.all_bones()).unwrap_or_default(),
            PoseScope::Face => Vec::new(),
        };
        for b in bones {
            let (p, r) = m.bone_pose(b);
            pose.bones.push((m.data.bones[b].name.clone(), p, r));
        }
        if form.scope == PoseScope::Face {
            for (i, mo) in m.data.morphs.iter().enumerate() {
                let w = m.morph_weights.get(i).copied().unwrap_or(0.0);
                if w > 0.001 {
                    pose.morphs.push((mo.name.clone(), w));
                }
            }
        }
        if pose.bones.is_empty() && pose.morphs.is_empty() {
            self.set_error("Nothing to save: select bones, or pose the body, hand or face first");
            return;
        }
        let path = poselib::free_path(&poselib::root(), CATEGORIES[form.category.min(2)], &form.name);
        match poselib::save(&path, &pose) {
            Ok(()) => {
                self.pending_pose_thumb = Some(path.with_extension("png"));
                self.pose_lib = None;
                self.set_status(format!("Saved pose “{}” ({} bones{})", form.name.trim(), pose.bones.len(), if pose.morphs.is_empty() { String::new() } else { format!(", {} expressions", pose.morphs.len()) }));
            }
            Err(e) => self.set_error(format!("Could not save the pose: {e}")),
        }
    }

    /// Apply a library pose to the selected model: to the selected bones it has (or all its
    /// bones), mirrored if asked, blended by the library's blend amount.
    pub fn apply_library_pose(&mut self, e: &PoseEntry, mirrored: bool) {
        let Some(mi) = self.anim_model() else { return };
        let pose = match poselib::load(&e.path) {
            Ok(p) => p,
            Err(x) => return self.set_error(format!("Can't read {}: {x}", e.name)),
        };
        let m = &self.scene.models[mi];
        let sel: Vec<String> = self.selected_bones().into_iter().filter_map(|b| m.data.bones.get(b).map(|b| b.name.clone())).collect();
        let names: Vec<String> = pose.bones.iter().map(|b| if mirrored { crate::model::mirror_name(&b.0).unwrap_or_else(|| b.0.clone()) } else { b.0.clone() }).collect();
        let only = (sel.iter().any(|s| names.contains(s))).then_some(sel);
        let t = self.pose_blend;
        let targets = poselib::targets(&pose, mirrored, t, only.as_deref(), |n| m.data.bone_index(n).map(|b| m.bone_pose(b)));
        self.checkpoint();
        let mut n = 0;
        for (name, p, r) in targets {
            if let Some(b) = self.scene.models[mi].data.bone_index(&name) {
                self.edit_bone(mi, b, p, r);
                n += 1;
            }
        }
        let m = &mut self.scene.models[mi];
        let mut morphs = Vec::new();
        for (name, w) in &pose.morphs {
            if let Some(i) = m.data.morph_index(name) {
                let cur = m.morph_weights.get(i).copied().unwrap_or(0.0);
                m.morph_edit.insert(i, cur + (w - cur) * t);
                morphs.push(i);
                n += 1;
            }
        }
        self.auto_key_edits(mi, &[], &morphs);
        self.set_status(format!("Applied “{}”{} at {:.0}% to {n} bone(s) / expression(s){}", e.name, if mirrored { " mirrored" } else { "" }, t * 100.0, if self.auto_key { format!(" · keyed at frame {}", self.scene.frame.round().max(0.0) as u32) } else { " · Enter keys it".into() }));
    }

    pub fn pose_library_section(&mut self, ui: &mut egui::Ui) {
        ui.add_space(theme::SP_2);
        let Some(mi) = self.anim_model() else { return };
        let lib = self.pose_library();
        let nsel = self.selected_bones().len();
        theme::card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let items: Vec<(&str, &str, bool)> = ["All"].iter().chain(CATEGORIES.iter()).enumerate().map(|(i, c)| (*c, "Show the poses in this group", self.pose_cat == i)).collect();
                if let Some(i) = theme::chips(ui, &items) {
                    self.pose_cat = i;
                }
            });
            theme::action_grid(ui, 2, |g| {
                if g.button(true, crate::ui::icons::POSELIB, "Save pose…", "Save the selected bones, the whole body, a hand or the face as a pose").clicked() {
                    let scope = if nsel > 0 { PoseScope::Selected } else { PoseScope::Body };
                    self.pose_save = Some(PoseSaveForm { name: format!("Pose {}", lib.len() + 1), category: self.pose_cat.saturating_sub(1), scope });
                }
                if g.button(true, crate::ui::icons::IMPORT, "Import .vpd…", "Copy pose files into the library").clicked() {
                    if let Some(files) = rfd::FileDialog::new().add_filter("Pose (VPD)", &["vpd", "VPD"]).pick_files() {
                        let cat = CATEGORIES[self.pose_cat.saturating_sub(1).min(2)];
                        let mut n = 0;
                        for f in files {
                            if poselib::load(&f).is_ok() {
                                let to = poselib::free_path(&poselib::root(), cat, &f.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default());
                                if std::fs::create_dir_all(to.parent().unwrap()).and_then(|_| std::fs::copy(&f, &to)).is_ok() {
                                    n += 1;
                                }
                            }
                        }
                        self.pose_lib = None;
                        self.set_status(format!("Imported {n} pose(s) into {cat}"));
                    }
                }
            });
            ui.horizontal(|ui| {
                let mut b = self.pose_blend * 100.0;
                if ui.add(crate::ui::theme::slider(&mut b, 0.0..=100.0).suffix(" %").fixed_decimals(0)).on_hover_text("How much of the pose to apply").changed() {
                    self.pose_blend = b / 100.0;
                }
                if let Some(v) = theme::value_label(ui, "Blend", 0.0, b, 100.0) {
                    self.pose_blend = v / 100.0;
                }
            });
            // the save form
            let mut save: Option<PoseSaveForm> = None;
            let mut cancel = false;
            if let Some(form) = self.pose_save.as_mut() {
                theme::section(ui, "Save pose");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut form.name).desired_width(140.0));
                    egui::ComboBox::from_id_salt("pose_cat").selected_text(CATEGORIES[form.category.min(2)]).width(70.0).show_ui(ui, |ui| {
                        for (i, c) in CATEGORIES.iter().enumerate() {
                            ui.selectable_value(&mut form.category, i, *c);
                        }
                    });
                });
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt("pose_scope").selected_text(form.scope.name(nsel)).width(150.0).show_ui(ui, |ui| {
                        for s in [PoseScope::Selected, PoseScope::Body, PoseScope::LeftHand, PoseScope::RightHand, PoseScope::Face] {
                            ui.selectable_value(&mut form.scope, s, s.name(nsel));
                        }
                    });
                });
                ui.add_space(theme::SP_2);
                theme::action_grid(ui, 2, |g| {
                    if g.button(true, crate::ui::icons::CHECK, "Save", "Save the pose into the library").clicked() {
                        save = Some(form.clone());
                    }
                    if g.button(true, crate::ui::icons::CLOSE, "Cancel", "Don't save").clicked() {
                        cancel = true;
                    }
                });
            }
            if let Some(f) = save {
                self.pose_save = None;
                self.save_pose_to_library(mi, &f);
            }
            if cancel {
                self.pose_save = None;
            }
            // rename field
            let mut rename_done: Option<(PoseEntry, String)> = None;
            // focus once when it opens (every frame, it could never lose it: Enter, Esc and
            // clicks did nothing)
            let rename_id = egui::Id::NULL.with("pose_rename");
            let opened = ui.ctx().data_mut(|d| {
                let was = d.get_temp::<bool>(rename_id).unwrap_or(false);
                d.insert_temp(rename_id, self.pose_rename.is_some());
                !was
            });
            if let Some((e, text)) = self.pose_rename.as_mut() {
                ui.horizontal(|ui| {
                    ui.label("Rename");
                    let r = ui.add(egui::TextEdit::singleline(text).desired_width(140.0));
                    if opened {
                        r.request_focus();
                    }
                    if r.lost_focus() {
                        rename_done = Some((e.clone(), text.clone()));
                    }
                });
            }
            if let Some((e, t)) = rename_done {
                self.pose_rename = None;
                if !t.trim().is_empty() && t.trim() != e.name && ui.input(|i| !i.key_pressed(egui::Key::Escape)) {
                    match poselib::rename(&e, t.trim()) {
                        Ok(_) => {
                            self.pose_lib = None;
                            self.thumbs.clear();
                            self.set_status(format!("Renamed the pose to “{}”", t.trim()));
                        }
                        Err(x) => self.set_error(format!("Could not rename: {x}")),
                    }
                }
            }
            ui.add_space(theme::SP_3);
            // the pictures
            let shown: Vec<PoseEntry> = lib.iter().filter(|e| self.pose_cat == 0 || e.category == CATEGORIES[self.pose_cat - 1]).cloned().collect();
            if shown.is_empty() {
                let text = if lib.is_empty() { "No poses yet" } else { "No poses in this group" };
                if theme::empty_state(ui, crate::ui::icons::POSELIB, text, Some((crate::ui::icons::POSELIB, "Save pose…", "Save the selected bones, the whole body, a hand or the face as a pose"))) {
                    let scope = if nsel > 0 { PoseScope::Selected } else { PoseScope::Body };
                    self.pose_save = Some(PoseSaveForm { name: format!("Pose {}", lib.len() + 1), category: self.pose_cat.saturating_sub(1), scope });
                }
            }
            let mut apply: Option<(PoseEntry, bool)> = None;
            ui.horizontal_wrapped(|ui| {
                for e in &shown {
                    let tex = self.thumb_texture(ui.ctx(), &e.thumb());
                    let resp = ui
                        .vertical(|ui| {
                            ui.set_width(78.0);
                            let (r, resp) = ui.allocate_exact_size(vec2(74.0, 74.0), egui::Sense::click());
                            match &tex {
                                Some(t) => {
                                    ui.painter().image(t.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), theme::TEXT_HI);
                                }
                                None => {
                                    ui.painter().rect_filled(r, theme::R_SM, theme::BG0);
                                    crate::ui::icons::paint(ui, crate::ui::icons::BONE, r, 22.0, theme::TEXT_DIM);
                                }
                            }
                            if resp.hovered() {
                                ui.painter().rect_stroke(r, theme::R_SM, egui::Stroke::new(1.5, theme::ACCENT), egui::StrokeKind::Inside);
                            }
                            ui.add(egui::Label::new(RichText::new(&e.name).size(theme::TEXT_XS)).truncate());
                            resp
                        })
                        .inner
                        .on_hover_text(format!("{} · {} · click: apply · Alt+click: mirrored · right-click: more", e.name, e.category));
                    if resp.clicked() {
                        apply = Some((e.clone(), ui.input(|i| i.modifiers.alt)));
                    }
                    resp.context_menu(|ui| {
                        if ui.button("Apply mirrored").clicked() {
                            apply = Some((e.clone(), true));
                            ui.close();
                        }
                        if ui.button("Rename").clicked() {
                            self.pose_rename = Some((e.clone(), e.name.clone()));
                            ui.close();
                        }
                        if ui.button("Show file").clicked() {
                            if let Some(d) = e.path.parent() {
                                crate::ui::links::open_external(d.as_os_str());
                            }
                            ui.close();
                        }
                        if ui.button("Delete").clicked() {
                            self.ask("Delete this pose?", &format!("“{}” and its picture are removed from the library.", e.name), "Delete pose", crate::ui::home::ConfirmAction::DeletePose(e.path.clone()));
                            ui.close();
                        }
                    });
                }
            });
            if let Some((e, mirrored)) = apply {
                self.apply_library_pose(&e, mirrored);
            }
        });
    }

    /// Pictures for newly saved poses (needs the frame's GL context).
    pub fn take_pending_pose_thumb(&mut self, frame: &mut eframe::Frame) {
        if !self.thumbnail_now() {
            return;
        }
        let Some(path) = self.pending_pose_thumb.take() else { return };
        let Some(gl) = frame.gl().cloned() else { return };
        if let Some(r) = self.renderer.as_mut() {
            r.start_render();
        }
        // one quick frame: a small picture never waits for the render quality's samples
        if let Some((w, h, px)) = self.render_offline_sample(&gl, 160, 160, 0.0, true, 0, true) {
            if image::save_buffer(&path, &px, w, h, image::ColorType::Rgba8).is_ok() {
                self.thumbs.remove(&path);
            }
        }
    }
}
