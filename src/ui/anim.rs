//! Animation workspace: outliner, bone list, inspector (pose, curves, morphs, tools) and editing actions.

use crate::app::{App, GizmoMode, KeyClip};
use crate::motion::*;
use crate::tools::{self, PoseClip};
use crate::ui::theme;
use egui::{pos2, vec2, Color32, Rect, RichText, Sense, Stroke};
use glam::{Quat, Vec3};

/// Height of the viewport toolbar strip above the 3D picture.
/// The bar above the view: 30 px buttons (bigger targets than the panels' 26 px), 5 px above
/// and below.
const TOOLBAR_H: f32 = 40.0;
const TB_BUTTON: f32 = 30.0;
const TOOLBAR_GROUPS: usize = 5;

impl App {
    pub fn edit_bone(&mut self, mi: usize, bi: usize, p: Vec3, r: Quat) {
        let frame = self.scene.frame.round() as u32;
        let curves = [self.default_curve; 4];
        let m = &mut self.scene.models[mi];
        m.pose_edit.insert(bi, (p, r));
        m.skel.states[bi].anim_pos = p;
        m.skel.states[bi].anim_rot = r;
        if self.auto_key && self.gizmo_drag.is_none() {
            m.register_bone_key(bi, frame, curves);
        }
    }

    /// Put these poses on model `mi` as hand edits. With Auto key on, also key them at the
    /// playhead: the bones whose pose really changed or that already have keys in the active
    /// layer (never hundreds of untouched ones), and the expressions in `morphs` (their values
    /// already in morph_edit). The caller makes the undo step. Returns the number of keys.
    pub fn auto_key_edits(&mut self, mi: usize, poses: &[(usize, Vec3, Quat)], morphs: &[usize]) -> usize {
        let frame = self.scene.frame.round().max(0.0) as u32;
        let curves = [self.default_curve; 4];
        let auto = self.auto_key;
        let m = &mut self.scene.models[mi];
        let mut n = 0;
        for &(b, p, r) in poses {
            if b >= m.data.bones.len() {
                continue;
            }
            let (op, or) = m.bone_pose(b);
            m.pose_edit.insert(b, (p, r));
            let changed = (op - p).length() > 1e-5 || or.dot(r).abs() < 1.0 - 1e-6;
            let keyed = m.motion.bones.get(&m.data.bones[b].name).is_some_and(|v| !v.is_empty());
            if auto && (changed || keyed) {
                m.register_bone_key(b, frame, curves);
                n += 1;
            }
        }
        if auto {
            let count = m.data.morphs.len();
            for &i in morphs.iter().filter(|&&i| i < count) {
                m.register_morph_key(i, frame);
                n += 1;
            }
        }
        n
    }

    /// The Auto key button and K.
    pub fn toggle_auto_key(&mut self) {
        self.auto_key = !self.auto_key;
        self.set_status(if self.auto_key { "Auto key on" } else { "Auto key off" });
    }

    /// Auto key applies to the camera: it is selected, already has keys and the view isn't free.
    pub fn camera_auto_keys(&self) -> bool {
        self.auto_key && self.sel_camera && !self.scene.camera_motion.camera.is_empty() && !self.scene.view_free
    }

    /// " · keyed at frame N" with Auto key on, else the hint to press Enter.
    pub fn keyed_note(&self, n: usize) -> String {
        if self.auto_key {
            if n == 0 { " · nothing changed to key".into() } else { format!(" · keyed at frame {}", self.scene.frame.round().max(0.0) as u32) }
        } else {
            " · press Enter to key it".into()
        }
    }

    pub fn register_selected(&mut self) {
        let frame = self.scene.frame.round() as u32;
        if self.sel_camera {
            // Enter keys the camera, and the light too only if it was changed.
            let light = self.scene.light_edited;
            let shadow = self.shadow_changed();
            self.key_camera();
            if light {
                self.key_light();
                self.set_status(format!("Camera and light keys at frame {frame}"));
            }
            if shadow {
                self.key_shadow();
                self.set_status(format!("Camera{} and self-shadow keys at frame {frame}", if light { ", light" } else { "" }));
            }
            return;
        }
        let Some(mi) = self.scene.selected else { return };
        // a prop: its placement, opacity and visibility
        if self.scene.models.get(mi).is_some_and(|m| m.is_accessory()) {
            self.key_prop(mi);
            return;
        }
        // refused with the reason before there is an undo step; the pose stays on screen
        let m = &self.scene.models[mi];
        let bones: Vec<usize> = m.pose_edit.keys().copied().chain(self.selected_bones()).collect();
        if let Err(e) = m.layer_takes_poses(&bones, frame as f32) {
            self.set_error(e);
            return;
        }
        self.checkpoint();
        let n = self.key_selected_now(mi);
        self.set_status(format!("Registered {n} key(s) at frame {frame}"));
    }

    /// Key every edited bone and expression of model `mi` (and the selected bones even if
    /// untouched) at the playhead, with no undo step of its own. Returns how many keys.
    pub fn key_selected_now(&mut self, mi: usize) -> usize {
        let frame = self.scene.frame.round().max(0.0) as u32;
        let selected = self.selected_bones();
        let curves = [self.default_curve; 4];
        let m = &mut self.scene.models[mi];
        let mut n = 0;
        // Key every edited bone and morph (and the selected bone even if untouched).
        let mut bones: Vec<usize> = m.pose_edit.keys().copied().collect();
        for b in selected {
            if !bones.contains(&b) {
                bones.push(b);
            }
        }
        for b in bones {
            if b < m.data.bones.len() {
                m.register_bone_key(b, frame, curves);
                n += 1;
            }
        }
        let mut morphs: Vec<usize> = m.morph_edit.keys().copied().collect();
        if let Some(s) = self.sel_morph {
            if !morphs.contains(&s) && s < m.data.morphs.len() && self.sel_bone.is_none() {
                morphs.push(s);
            }
        }
        for mo in morphs {
            m.register_morph_key(mo, frame);
            n += 1;
        }
        n
    }

    pub fn key_all_bones(&mut self) {
        let Some(mi) = self.scene.selected else { return };
        let frame = self.scene.frame.round() as u32;
        let curves = [self.default_curve; 4];
        let m = &self.scene.models[mi];
        let ops: Vec<usize> = (0..m.data.bones.len()).filter(|&i| m.data.bones[i].operable && (m.data.bones[i].rotatable || m.data.bones[i].movable)).collect();
        if let Err(e) = m.layer_takes_poses(&ops, frame as f32) {
            self.set_error(e);
            return;
        }
        self.checkpoint();
        let m = &mut self.scene.models[mi];
        for &i in &ops {
            m.register_bone_key(i, frame, curves);
        }
        self.set_status(format!("Keyed {} bones at frame {frame}", ops.len()));
    }

    pub fn jump_key(&mut self, next: bool) {
        let track = if self.sel_camera {
            Some(TrackId::Camera)
        } else {
            let mi = self.scene.selected;
            match (mi, self.sel_bone) {
                (Some(mi), Some(b)) => self.scene.models.get(mi).and_then(|m| m.data.bones.get(b)).map(|b| TrackId::Bone(b.name.clone())),
                _ => None,
            }
        };
        let frames: Vec<u32> = match &track {
            Some(TrackId::Camera) => self.scene.camera_motion.track_frames(&TrackId::Camera),
            Some(t) => self.scene.selected.map(|mi| self.scene.models[mi].motion.track_frames(t)).unwrap_or_default(),
            None => {
                let mut all: Vec<u32> = self.scene.models.iter().flat_map(|m| m.motion.bones.values().flatten().map(|k| k.frame)).collect();
                all.sort();
                all.dedup();
                all
            }
        };
        let cur = self.scene.frame.round() as u32;
        let f = if next { frames.iter().find(|&&f| f > cur).copied() } else { frames.iter().rev().find(|&&f| f < cur).copied() };
        if let Some(f) = f {
            self.scene.user_set_frame(f as f32);
        }
    }

    pub fn delete_selected_keys(&mut self) {
        if self.sel_keys.is_empty() {
            return;
        }
        self.checkpoint();
        let mut n = 0;
        let keys = std::mem::take(&mut self.sel_keys);
        for (t, f) in &keys {
            let removed = match t {
                TrackId::Camera | TrackId::Light | TrackId::Shadow => self.scene.camera_motion.delete_key(t, *f),
                TrackId::Attach(..) | TrackId::Prop(_) => self.scene.obj_key_op(t, *f, None, false),
                TrackId::FxParam(..) | TrackId::LightParam(..) => self.param_key_op(t, *f, None, false),
                _ => self.scene.selected.map(|mi| self.scene.models[mi].motion.delete_key(t, *f)).unwrap_or(false),
            };
            n += removed as usize;
        }
        self.set_status(format!("Deleted {n} key(s)"));
    }

    pub fn copy_keys_or_pose(&mut self) {
        self.copy_keys_or(false);
    }

    /// Copy the selected keys; with none, the selected bones' pose (none selected or `whole`:
    /// every bone's).
    pub fn copy_keys_or(&mut self, whole: bool) {
        // camera and light keys need no model
        let model = self.scene.selected.and_then(|i| self.scene.models.get(i));
        if !self.sel_keys.is_empty() {
            let base = self.sel_keys.iter().map(|k| k.1).min().unwrap_or(0) as i64;
            let mut clip = Vec::new();
            for (t, f) in &self.sel_keys {
                let rel = *f as i64 - base;
                let item = match t {
                    TrackId::Bone(n) => model.and_then(|m| m.motion.bones.get(n)).and_then(|v| v.iter().find(|k| k.frame == *f)).cloned().map(KeyClip::Bone),
                    TrackId::Morph(n) => model.and_then(|m| m.motion.morphs.get(n)).and_then(|v| v.iter().find(|k| k.frame == *f)).cloned().map(KeyClip::Morph),
                    TrackId::Camera => self.scene.camera_motion.camera.iter().find(|k| k.frame == *f).cloned().map(KeyClip::Camera),
                    TrackId::Light => self.scene.camera_motion.light.iter().find(|k| k.frame == *f).cloned().map(KeyClip::Light),
                    // attach, prop and self-shadow keys move with the timeline but aren't copied
                    TrackId::Attach(..) | TrackId::Prop(_) | TrackId::Shadow | TrackId::FxParam(..) | TrackId::LightParam(..) => None,
                };
                if let Some(it) = item {
                    clip.push((t.clone(), rel, it));
                }
            }
            self.set_status(format!("Copied {} key(s)", clip.len()));
            self.key_clip = clip;
            self.pose_clip = None;
        } else if let Some(m) = model {
            let sel = if whole { Vec::new() } else { self.selected_bones() };
            let bones: Vec<(String, Vec3, Quat)> = m
                .data
                .bones
                .iter()
                .enumerate()
                .filter(|(i, b)| b.operable && (sel.is_empty() || sel.contains(i)))
                .map(|(i, b)| {
                    let (p, r) = m.bone_pose(i);
                    (b.name.clone(), p, r)
                })
                .collect();
            let status = match bones.len() {
                _ if sel.is_empty() => "Copied the whole pose".to_string(),
                1 => format!("Copied {}", bones[0].0),
                n => format!("Copied {n} bones"),
            };
            self.pose_clip = Some(PoseClip { bones });
            self.key_clip.clear();
            self.set_status(status);
        }
    }

    pub fn paste_keys_or_pose(&mut self, mirrored: bool) {
        let model = self.scene.selected.filter(|&i| i < self.scene.models.len());
        let frame = self.scene.frame.round() as i64;
        if !self.key_clip.is_empty() {
            if model.is_none() && !self.key_clip.iter().any(|c| matches!(c.2, KeyClip::Camera(_) | KeyClip::Light(_))) {
                self.set_status("Nothing pasted: select a model first");
                return;
            }
            self.checkpoint();
            let clip: Vec<(TrackId, i64, KeyClip)> = self.key_clip.iter().map(|(t, r, k)| (t.clone(), *r, clone_clip(k))).collect();
            let mut n = 0;
            for (t, rel, k) in clip {
                let f = (frame + rel).max(0) as u32;
                match (t, k) {
                    (TrackId::Bone(name), KeyClip::Bone(mut k)) => {
                        let Some(mi) = model else { continue };
                        k.frame = f;
                        let mut name = name;
                        if mirrored {
                            let (p, r) = tools::mirror_rt(k.pos, k.rot);
                            k.pos = p;
                            k.rot = r;
                            name = crate::model::mirror_name(&name).unwrap_or(name);
                        }
                        self.scene.models[mi].motion.set_bone_key(&name, k);
                    }
                    (TrackId::Morph(name), KeyClip::Morph(mut k)) => {
                        let Some(mi) = model else { continue };
                        k.frame = f;
                        self.scene.models[mi].motion.set_morph_key(&name, k);
                    }
                    (_, KeyClip::Camera(mut k)) => {
                        k.frame = f;
                        self.scene.camera_motion.set_camera_key(k);
                    }
                    (_, KeyClip::Light(mut k)) => {
                        k.frame = f;
                        self.scene.camera_motion.set_light_key(k);
                    }
                    _ => continue,
                }
                n += 1;
            }
            self.set_status(format!("Pasted {n} key(s) at frame {frame}"));
        } else if let (Some(mi), Some(clip)) = (model, self.pose_clip.clone()) {
            // mirrored: each copied bone onto the other side (a middle bone onto itself); the side
            // it came from stays, unless the whole pose was copied (then both swap)
            let clip = if mirrored { tools::mirror_pose(&clip) } else { clip };
            let m = &self.scene.models[mi];
            let poses: Vec<(usize, Vec3, Quat)> = clip.bones.iter().filter_map(|(n, p, r)| Some((m.data.bone_index(n)?, *p, *r))).collect();
            if poses.is_empty() {
                let names: Vec<&str> = clip.bones.iter().take(3).map(|b| b.0.as_str()).collect();
                self.set_status(format!("Nothing pasted: this model has no {}", names.join(", ")));
                return;
            }
            self.checkpoint();
            let n = self.auto_key_edits(mi, &poses, &[]);
            self.set_status(format!("Pasted {}pose{}", if mirrored { "mirrored " } else { "" }, self.keyed_note(n)));
        }
    }

    pub fn mirror_current_pose(&mut self) {
        let Some(mi) = self.scene.selected else { return };
        let m = &self.scene.models[mi];
        let poses: Vec<(String, Vec3, Quat)> = m.data.bones.iter().enumerate().map(|(i, b)| {
            let (p, r) = m.bone_pose(i);
            (b.name.clone(), p, r)
        }).collect();
        let mirrored = tools::mirror_pose(&PoseClip { bones: poses });
        let poses: Vec<(usize, Vec3, Quat)> = mirrored.bones.iter().filter_map(|(n, p, r)| Some((m.data.bone_index(n)?, *p, *r))).collect();
        self.checkpoint();
        let n = self.auto_key_edits(mi, &poses, &[]);
        self.set_status(format!("Mirrored the pose (left ↔ right){}", self.keyed_note(n)));
    }

    pub fn reset_pose(&mut self, only_selected: bool) {
        let Some(mi) = self.scene.selected else { return };
        if only_selected {
            self.reset_selected(true, true);
            return;
        }
        let n = self.reset_model_pose(mi);
        if self.auto_key {
            self.set_status(format!("Reset the whole pose{}", self.keyed_note(n)));
        }
    }

    /// Every bone of model `mi` back to rest (Pose tab "Reset whole pose", Scene list "Reset
    /// pose"); with Auto key on, one undo step and keys (see auto_key_edits).
    pub fn reset_model_pose(&mut self, mi: usize) -> usize {
        let poses: Vec<(usize, Vec3, Quat)> = (0..self.scene.models[mi].data.bones.len()).map(|i| (i, Vec3::ZERO, Quat::IDENTITY)).collect();
        self.checkpoint();
        self.auto_key_edits(mi, &poses, &[])
    }

    pub fn animation_ws(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let target = (ui.available_height() * 0.27).clamp(170.0, 330.0);
        let tl_panel = egui::Panel::bottom("timeline").resizable(true).default_size(target).size_range(120.0..=700.0);
        // Full height: the right panel is laid out first, so the timeline stops at its edge.
        // Read once: the switch inside the panel may flip it mid-frame, which would draw the
        // panel a second time (a flash of "ID clash" warnings).
        let full = self.inspector_full;
        let mut insp = Rect::NOTHING;
        if full {
            insp = self.inspector_panel(ui);
        }
        let tl = tl_panel
            .show(ui, |ui| {
                self.timeline(ui);
            })
            .response
            .rect;
        egui::Panel::left("outliner").resizable(true).default_size(230.0).size_range(180.0..=420.0).show(ui, |ui| {
            self.outliner(ui);
        });
        if !full {
            insp = self.inspector_panel(ui);
        }
        // double-click on the line between the timeline and the right panel: full height on /
        // off (that line is the right panel's left edge when full, the timeline's top edge when not)
        let edge = ui.scope_id().with_salt(egui::IdSalt::new(if full { "inspector" } else { "timeline" })).with("__resize");
        if let Some(r) = ui.ctx().read_response(edge).filter(|r| r.double_clicked()) {
            if let Some(p) = r.interact_pointer_pos().or_else(|| ui.ctx().pointer_latest_pos()) {
                if on_timeline_panel_line(full, p, tl, insp) {
                    self.set_inspector_full(!full);
                }
            }
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::BG0)).show(ui, |ui| {
            let rect = ui.max_rect();
            self.viewport_toolbar(ui, rect);
            let vr = Rect::from_min_max(rect.min + vec2(0.0, TOOLBAR_H), rect.max);
            self.viewport(ui, frame, vr, true);
        });
    }

    fn viewport_toolbar(&mut self, ui: &mut egui::Ui, rect: Rect) {
        use crate::ui::icons;
        // its own strip above the picture: panel colour, a line under it, 5 px top and bottom
        let bar = Rect::from_min_size(rect.min, vec2(rect.width(), TOOLBAR_H));
        ui.painter().rect_filled(bar, 0.0, theme::BG1);
        ui.painter().line_segment([pos2(bar.left(), bar.bottom() - 0.5), pos2(bar.right(), bar.bottom() - 0.5)], Stroke::new(1.0, theme::BG3));
        let inner = bar.shrink2(vec2(8.0, 5.0));
        // right side, right to left: Reset view, frame mode, the view's controls (go to camera,
        // follow model / bone, track = the camera follows its motion)
        let right = ui
            .scope_builder(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
                ui.spacing_mut().interact_size.y = TB_BUTTON;
                ui.spacing_mut().item_spacing.x = theme::SP_2;
                if icons::icon_button(ui, icons::RESET_VIEW, "Reset view: target 0, 10, 0 · angle 0, 0, 0", false).clicked() {
                    self.scene.camera = crate::scene::CameraState::default();
                    self.scene.camera_edited = !self.scene.camera_motion.camera.is_empty();
                }
                if let Some(i) = self.frame_mode_buttons(ui) {
                    self.frame_mode = crate::ui::viewport::FRAME_MODES[i];
                }
                theme::toolbar_sep(ui);
                self.view_bar(ui);
            })
            .response
            .rect;
        let left = inner.with_max_x(right.left() - 8.0);
        // the left groups in order; what doesn't fit goes into a ⋯ menu at the end
        let gap = theme::SP_2;
        let sep = 13.0 + 2.0 * gap;
        let phys_text = ui.painter().layout_no_wrap("Physics…".into(), egui::FontId::proportional(theme::TEXT_MD), theme::TEXT_HI).size().x;
        let widths = |text: bool| -> [f32; TOOLBAR_GROUPS] {
            let b = TB_BUTTON;
            let phys = if text { 8.0 + 18.0 + 6.0 + phys_text + 10.0 } else { b };
            [2.0 * b + 4.0 + gap + b, 3.0 * b + 4.0, 2.0 * b + gap, phys + 2.0 * (gap + b), 3.0 * b + 2.0 * gap]
        };
        let total = |w: &[f32]| w.iter().sum::<f32>() + sep * (w.len() as f32 - 1.0);
        let text = total(&widths(true)) <= left.width();
        let w = widths(text);
        let mut shown = TOOLBAR_GROUPS;
        while shown > 1 && total(&w[..shown]) + sep + TB_BUTTON > left.width() && total(&w) > left.width() {
            shown -= 1;
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().interact_size.y = TB_BUTTON;
                ui.spacing_mut().item_spacing.x = gap;
                for g in 0..shown {
                    if g > 0 {
                        theme::toolbar_sep(ui);
                    }
                    self.toolbar_group(ui, g, text);
                }
                if shown < TOOLBAR_GROUPS {
                    theme::toolbar_sep(ui);
                    let more = icons::icon_button(ui, icons::MORE, "More view tools (the bar is too narrow for all of them)", false);
                    egui::Popup::menu(&more).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                        for g in shown..TOOLBAR_GROUPS {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().interact_size.y = TB_BUTTON;
                                ui.spacing_mut().item_spacing.x = gap;
                                self.toolbar_group(ui, g, true);
                            });
                        }
                    });
                } else {
                    let n = self.selected_bones().len();
                    if !self.sel_camera && n > 1 && ui.available_width() > 110.0 {
                        ui.label(RichText::new(format!("{n} bones selected")).size(theme::TEXT_SM).color(theme::KEY));
                    }
                }
            });
        });
    }

    /// One group of the viewport toolbar (or its ⋯ menu): 0 gizmo, 1 selection method,
    /// 2 onion skin and motion path, 3 physics, 4 effects / bones / floor.
    fn toolbar_group(&mut self, ui: &mut egui::Ui, g: usize, physics_text: bool) {
        use crate::ui::icons;
        match g {
            0 => {
                let cur = if self.gizmo == GizmoMode::Move { 1 } else { 0 };
                match icons::segmented(ui, &[(icons::ROTATE, "Rotate · R"), (icons::MOVE, "Move · T")], cur) {
                    Some(0) => self.gizmo = GizmoMode::Rotate,
                    Some(1) => self.gizmo = GizmoMode::Move,
                    _ => {}
                }
                icons::icon_toggle(ui, &mut self.gizmo_local, icons::LOCAL_AXES, "Local axes: the gizmo follows the bone's own axes");
            }
            1 => {
                // bone dots, the model's surface, or both
                use crate::meshpick::SelectMethod;
                let items = [
                    (icons::PICK_BONES, "Select by bones: only the bone dots are clickable · Q cycles"),
                    (icons::PICK_MESH, "Select by mesh: click the model's surface to pick the bone that moves it · Q cycles"),
                    (icons::PICK_BOTH, "Select by both: a bone dot wins, anywhere else on the model picks by surface · Q cycles"),
                ];
                if let Some(i) = icons::segmented(ui, &items, self.select_method.index()) {
                    self.select_method = SelectMethod::from_index(i);
                    self.mesh_tint = None;
                }
            }
            2 => {
                if icons::icon_toggle(ui, &mut self.onion, icons::ONION_SKIN, "Onion skin: ghosts at the previous (blue) and next (orange) keys · O").changed() {
                    self.onion_cache = None;
                }
                if icons::icon_toggle(ui, &mut self.motion_path, icons::MOTION_PATH, "Motion path: where the selected bone travels, a dot per key · P").changed() {
                    self.path_cache = None;
                }
            }
            3 => {
                let phys_open = self.physics_tool_open();
                let phys_tip = "Physics tool (a tab in the right panel): pick hair and skirt parts in the view, tune them, gravity, wind";
                let phys_btn = if physics_text { icons::icon_text_button_sel(ui, icons::PHYSICS, "Physics…", phys_tip, phys_open) } else { icons::icon_button(ui, icons::PHYSICS, phys_tip, phys_open) };
                if phys_btn.clicked() {
                    if self.show_physics {
                        self.show_physics = false;
                    } else if phys_open {
                        // back to the tab before
                        self.set_insp_tab(crate::ui::inspector::InspCtx::Bone, crate::ui::inspector::InspTab::Pose);
                    } else {
                        self.open_physics_tab();
                    }
                }
                if icons::icon_button(ui, icons::PHYS_OVERLAY, "Physics overlay: show/hide rigid-body shapes and joints in the view · Shift+P", self.phys_overlay_on()).clicked() {
                    self.toggle_phys_overlay();
                }
                if icons::icon_button(ui, icons::PHYSICS_RESET, "Reset physics to the animation pose · Alt+P", false).clicked() {
                    self.reset_physics_now();
                }
            }
            _ => {
                // Effects in the view: lit while on; while off it keeps a dim accent (and the
                // status bar says "effects off"), so a flat picture never looks like a fault
                let on = self.effects_preview;
                let tip = if on { "Effects in the view: on · E\nOff draws only the basic lighting and shadows (faster, a clear look at the pose); renders always use the effects" } else { "Effects in the view: OFF · E\nThe view shows only the basic lighting and shadows; renders still use the effects" };
                let r = icons::icon_button(ui, icons::FX, tip, on);
                if !on {
                    let icon = icons::sizes(ui).1;
                    ui.painter().rect_filled(r.rect, theme::RADIUS, theme::ACCENT.linear_multiply(0.12));
                    ui.painter().rect_stroke(r.rect, theme::RADIUS, egui::Stroke::new(1.0, theme::ACCENT.linear_multiply(0.45)), egui::StrokeKind::Inside);
                    icons::paint(ui, icons::FX, r.rect, icon, theme::ACCENT.linear_multiply(0.6));
                }
                if r.clicked() {
                    self.toggle_effects_preview();
                }
                // the most-used view toggles (everything else is in the View menu)
                icons::icon_toggle(ui, &mut self.scene.stage.show_bones, icons::BONE, "Bones: show/hide the bone dots in the view · H");
                if icons::icon_button(ui, icons::FLOOR_GRID, "Floor & grid: show/hide the floor and its grid · Shift+G", self.floor_grid_on()).clicked() {
                    self.toggle_floor_grid();
                }
            }
        }
    }

    fn outliner(&mut self, ui: &mut egui::Ui) {
        // The object list scrolls on its own; the bones and expressions sit below it (the
        // selection's properties, the song's too, are in the right panel).
        // The line under it can be dragged to share the height between the two.
        let total = ui.available_height().max(1.0);
        if self.scene_header(ui) {
            let dragged = self.outliner_split_set.then_some(self.outliner_split);
            let list_h = crate::ui::outliner::scene_list_height(self.scene_rows_h, total, dragged);
            let top = ui.cursor().top();
            // untouched, the list is as tall as its rows (measured last frame); dragged, it keeps
            // the dragged height
            let out = egui::ScrollArea::vertical().id_salt("scene_list").max_height(list_h).auto_shrink([false, dragged.is_none()]).show(ui, |ui| self.scene_panel(ui));
            if (out.content_size.y - self.scene_rows_h).abs() > 0.5 {
                self.scene_rows_h = out.content_size.y;
                ui.ctx().request_repaint();
            }
            let w = ui.available_width();
            let (r, resp) = ui.allocate_exact_size(vec2(w, 9.0), Sense::click_and_drag());
            let resp = resp.on_hover_cursor(egui::CursorIcon::ResizeVertical).on_hover_text("Drag to give the scene list or the bones more room · double-click to fit the list to its rows");
            let hot = resp.hovered() || resp.dragged();
            let p = ui.painter();
            p.line_segment([pos2(r.left(), r.center().y), pos2(r.right(), r.center().y)], Stroke::new(if hot { 2.0 } else { 1.0 }, if hot { theme::ACCENT } else { theme::BG3 }));
            for k in -1..=1 {
                p.circle_filled(pos2(r.center().x + k as f32 * 6.0, r.center().y), 1.6, if hot { theme::ACCENT } else { theme::TEXT_DIM });
            }
            if resp.dragged() {
                if let Some(mp) = resp.interact_pointer_pos() {
                    self.outliner_split = ((mp.y - top) / total).clamp(0.05, 0.9);
                    self.outliner_split_set = true;
                }
            }
            if resp.double_clicked() {
                self.outliner_split_set = false;
            }
        } else {
            // folded: what's selected stays in sight under the header
            ui.indent("scene_sel", |ui| self.scene_selection_row(ui));
            ui.add_space(theme::SP_2);
        }
        // Bones by display frame
        let Some(mi) = self.scene.selected.filter(|_| !self.sel_camera) else {
            if self.sel_camera {
                theme::empty_state(ui, crate::ui::icons::CAMERA, "Camera selected · pick a model to pose it", None);
            } else if theme::empty_state(ui, crate::ui::icons::MODEL, "No model selected · pick one above", Some((crate::ui::icons::PLUS, "Add", "Add models, stages, props, dances, poses, cameras and songs · or drop files"))) {
                self.open_dialog();
            }
            return;
        };
        if mi >= self.scene.models.len() {
            return;
        }
        ui.horizontal(|ui| {
            theme::section(ui, "Bones & expressions");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button(("Select", crate::ui::icons::img(crate::ui::icons::CHEVRON_DOWN, 12.0, theme::TEXT_DIM)), |ui| {
                    for (op, label) in [
                        (crate::ui::animtools::SelOp::All, "All  (A)"),
                        (crate::ui::animtools::SelOp::None, "None  (Alt+A)"),
                        (crate::ui::animtools::SelOp::Invert, "Invert  (Ctrl+I)"),
                        (crate::ui::animtools::SelOp::Mirror, "Add mirror side"),
                        (crate::ui::animtools::SelOp::Children, "Add children"),
                        (crate::ui::animtools::SelOp::Parent, "Add parents"),
                        (crate::ui::animtools::SelOp::Group, "Add same group"),
                        (crate::ui::animtools::SelOp::Keyed, "Keyed at playhead"),
                    ] {
                        if ui.button(label).clicked() {
                            self.select_op(op);
                            ui.close();
                        }
                    }
                });
            });
        });
        crate::ui::icons::search_field(ui, &mut self.bone_search, "Find bone or expression", f32::INFINITY);
        let q = self.bone_search.trim().to_lowercase();
        let frame = self.key_frame(); // key icons: frozen while playing
        let mods = ui.input(|i| i.modifiers);
        let mut clicked_bone = None;
        egui::ScrollArea::vertical().id_salt("bones").auto_shrink([false, false]).show(ui, |ui| {
            let m = &self.scene.models[mi];
            let data = m.data.clone();
            for (fi, fr) in data.frames.iter().enumerate() {
                if fr.items.is_empty() {
                    continue;
                }
                let matches = |name: &str| q.is_empty() || name.to_lowercase().contains(&q);
                let any = fr.items.iter().any(|&(is_m, i)| {
                    i >= 0 && if is_m { data.morphs.get(i as usize).map(|x| matches(&x.name)).unwrap_or(false) } else { data.bones.get(i as usize).map(|x| matches(&x.name) || matches(&x.name_en)).unwrap_or(false) }
                });
                if !any {
                    continue;
                }
                let id = ui.make_persistent_id(("frame", mi, fi));
                let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, fi < 4);
                if !q.is_empty() {
                    state.set_open(true);
                }
                let open = state.is_open();
                let (toggle, header, _) = state
                    .show_header(ui, |ui| {
                        ui.label(RichText::new(&fr.name).strong());
                    })
                    .body(|ui| {
                        for &(is_morph, idx) in &fr.items {
                            if let Some(b) = self.bone_list_row(ui, mi, &data, is_morph, idx, frame, &q, false) {
                                clicked_bone = Some(b);
                            }
                        }
                    });
                // folded: its selected bones (and expression) stay in sight and clickable
                if !open {
                    let picked: Vec<(bool, i32)> = fr.items.iter().copied().filter(|&(is_m, i)| i >= 0 && if is_m { self.sel_morph == Some(i as usize) && self.sel_bone.is_none() } else { self.is_bone_selected(mi, i as usize) }).collect();
                    if !picked.is_empty() {
                        ui.indent(("frame_sel", mi, fi), |ui| {
                            ui.multiply_opacity(0.85);
                            for (is_morph, idx) in picked {
                                if let Some(b) = self.bone_list_row(ui, mi, &data, is_morph, idx, frame, &q, true) {
                                    clicked_bone = Some(b);
                                }
                            }
                        });
                    }
                }
                theme::fold_focus(ui, &toggle, header.response.rect);
            }
        });
        if let Some(b) = clicked_bone {
            self.click_bone(b, mods);
        }
    }

    /// One row of the bone list: an expression or a bone (with its key mark and colour).
    /// Returns the bone clicked. `shown`: drawn even when hidden by search or physics bones
    /// (the selected rows under a folded group).
    #[allow(clippy::too_many_arguments)]
    fn bone_list_row(&mut self, ui: &mut egui::Ui, mi: usize, data: &crate::model::ModelData, is_morph: bool, idx: i32, frame: u32, q: &str, shown: bool) -> Option<usize> {
        if idx < 0 {
            return None;
        }
        let idx = idx as usize;
        let matches = |name: &str| shown || q.is_empty() || name.to_lowercase().contains(q);
        if is_morph {
            let mo = data.morphs.get(idx)?;
            if !matches(&mo.name) {
                return None;
            }
            let keyed = self.scene.models[mi].motion.morph_key_at(&mo.name, frame);
            let mark = if keyed { crate::ui::icons::img(crate::ui::icons::KEY, 11.0, theme::KEY) } else { crate::ui::icons::img(crate::ui::icons::KEY_OUTLINE, 11.0, theme::TEXT_DIM) };
            if ui.add(egui::Button::selectable(self.sel_morph == Some(idx) && self.sel_bone.is_none(), (mark, RichText::new(&mo.name))).truncate()).on_hover_text(&mo.name).clicked() {
                self.sel_morph = Some(idx);
                self.sel_bone = None;
                self.set_insp_tab(crate::ui::inspector::InspCtx::Bone, crate::ui::inspector::InspTab::Expressions);
            }
            return None;
        }
        let b = data.bones.get(idx)?;
        if !matches(&b.name) && !matches(&b.name_en) {
            return None;
        }
        if !shown && !self.scene.stage.show_physics_bones && self.scene.models[mi].physics_bones.get(idx).copied().unwrap_or(false) {
            return None;
        }
        let has = self.scene.models[mi].motion.bones.get(&b.name);
        let keyed = has.map(|v| v.binary_search_by_key(&frame, |k| k.frame).is_ok()).unwrap_or(false);
        // key icon: keyed here (filled) / has keys elsewhere (outline) / none (blank)
        let mark = if keyed {
            crate::ui::icons::img(crate::ui::icons::KEY, 11.0, theme::KEY)
        } else {
            crate::ui::icons::img(crate::ui::icons::KEY_OUTLINE, 11.0, if has.is_some() { theme::TEXT_DIM } else { Color32::TRANSPARENT })
        };
        let tag = if b.ik.is_some() { " (IK)" } else { "" };
        let col = if keyed {
            theme::KEY
        } else if b.ik.is_some() {
            theme::BONE_IK
        } else if b.movable {
            theme::BONE_MOVE
        } else {
            theme::TEXT
        };
        let active = self.sel_bone == Some(idx);
        let label = RichText::new(format!("{}{tag}", b.name)).color(col);
        let label = if active { label.strong() } else { label };
        ui.add(egui::Button::selectable(self.is_bone_selected(mi, idx), (mark, label)).truncate()).on_hover_text(format!("{}{tag}\nCtrl+click: add/remove · Shift+click: add", b.name)).clicked().then_some(idx)
    }

    pub fn set_inspector_full(&mut self, on: bool) {
        self.inspector_full = on;
        self.set_status(if on { "Right panel: full height" } else { "Right panel: above the timeline" });
    }

    /// The right panel (its full-height switch is at the bottom of its tab column, in View and
    /// on `FULL_HEIGHT_KEY`). Returns where it is.
    fn inspector_panel(&mut self, ui: &mut egui::Ui) -> Rect {
        egui::Panel::right("inspector")
            .resizable(true)
            .default_size(346.0)
            .size_range(296.0..=516.0)
            .show(ui, |ui| {
                // every inspector row is one height (ACTION_H): buttons, fields, number boxes,
                // checkboxes and drop-downs line up in mixed rows
                ui.spacing_mut().interact_size.y = theme::ACTION_H;
                self.inspector(ui);
            })
            .response
            .rect
    }

    /// The line above every tab: the model's name and how many bones are selected (and the
    /// layer edits go to, when it isn't the Base). The rest is on the Model tab.
    pub fn model_header(&mut self, ui: &mut egui::Ui, mi: usize) {
        let nsel = if self.sel_camera { 0 } else { self.selected_bones().len() };
        theme::card(ui, |ui| {
            ui.set_width(ui.available_width());
            let m = &self.scene.models[mi];
            ui.horizontal(|ui| {
                // the selection count stays in sight on every tab (selection tools: the bone
                // list's Select menu)
                if nsel > 0 && !m.is_accessory() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(format!("{nsel} selected")).size(theme::TEXT_SM).color(if nsel > 1 { theme::KEY } else { theme::TEXT_DIM }))
                            .on_hover_text("Bones selected · Ctrl+click toggles, Shift+click adds · more in the bone list's Select menu");
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(egui::Label::new(RichText::new(m.name()).strong().size(theme::TEXT_LG)).truncate().selectable(true));
                        });
                    });
                } else {
                    ui.add(egui::Label::new(RichText::new(m.name()).strong().size(theme::TEXT_LG)).truncate().selectable(true));
                }
            });
            // which layer edits go to, when it isn't the Base (stays at the top of every tab)
            if let Some(t) = m.editing_layer_label() {
                ui.label(RichText::new(t).size(theme::TEXT_SM).color(theme::ACCENT)).on_hover_text("Values show the final pose of all layers; keys go into this layer · switch layers with the chip in the timeline");
            }
        });
    }

    /// The Model tab (and the top of a prop's panel): the file and its counts, the animation
    /// with Load motion…, and the model's settings.
    pub fn model_tab(&mut self, ui: &mut egui::Ui, mi: usize) {
        let mut fixes: Vec<crate::app::ValueFix> = Vec::new();
        // what the Scene list's cards used to show: kind, file type, counts, animation
        let sum = crate::ui::outliner::object_summary(&self.scene.models[mi]);
        let repairs = self.scene.models[mi].data.repairs_text();
        let mut load_anim = false;
        // Casts shadows goes through set_casts_shadow (one undo step, a status line)
        let mut casts = self.scene.models[mi].casts_shadow;
        theme::section(ui, "Model");
        theme::card(ui, |ui| {
            ui.set_width(ui.available_width());
            let m = &mut self.scene.models[mi];
            let about = match &sum.comment {
                Some(c) => format!("{c}\n{}", sum.counts),
                None => sum.counts.clone(),
            };
            ui.add(egui::Label::new(RichText::new(format!("{} · {} · {}", sum.kind.name(), sum.ext, sum.counts)).size(theme::TEXT_SM).color(theme::TEXT_DIM)).truncate()).on_hover_text(about);
            if let Some(f) = m.data.path.as_ref().and_then(|p| p.file_name()) {
                ui.add(egui::Label::new(RichText::new(f.to_string_lossy()).size(theme::TEXT_SM).color(theme::TEXT_DIM)).truncate().selectable(true)).on_hover_text(m.data.path.as_ref().map(|p| p.display().to_string()).unwrap_or_default());
            }
            // model info can be selected and copied (author, notes, counts)
            if !m.data.comment.is_empty() {
                ui.add(egui::Label::new(RichText::new(m.data.comment.lines().next().unwrap_or("")).size(theme::TEXT_SM).color(theme::TEXT_DIM)).selectable(true));
            }
            ui.add(egui::Label::new(RichText::new(format!(
                "{} vertices · {} materials · {} bones · {} morphs · {} physics parts",
                m.data.vertices.len(),
                m.data.materials.len(),
                m.data.bones.len(),
                m.data.morphs.len(),
                m.data.rigid_bodies.len()
            )).size(theme::TEXT_SM).color(theme::TEXT_DIM)).selectable(true));
            if m.visible && !m.shown() {
                ui.label(RichText::new("Hidden by its group").size(theme::TEXT_SM).color(theme::KEY)).on_hover_text("Show the group (its eye in the Scene list) to see this object");
            }
            if !repairs.is_empty() {
                ui.label(RichText::new("⚠ Repaired when loading").size(theme::TEXT_SM).color(theme::KEY)).on_hover_text(format!("{repairs}\nThe model file had broken links; they were repaired automatically, so it may move a little differently from the original. The file itself isn't changed."));
            }
        });
        if let Some(anim) = &sum.anim {
            theme::section(ui, "Animation");
            theme::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        load_anim = crate::ui::icons::icon_text_button(ui, crate::ui::icons::FOLDER_OPEN, "Load motion…", "Load animation file: a dance (.vmd / .hmo) or pose (.vpd) for this object").clicked();
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(egui::Label::new(RichText::new(anim).size(theme::TEXT_SM).color(theme::TEXT_DIM)).truncate()).on_hover_text(anim);
                        });
                    });
                });
            });
        }
        theme::section(ui, "Model settings");
        theme::card(ui, |ui| {
            ui.set_width(ui.available_width());
            let m = &mut self.scene.models[mi];
            let mid = m.id;
            ui.horizontal(|ui| {
                ui.checkbox(&mut m.visible, "Visible");
                ui.checkbox(&mut casts, "Casts shadows").on_hover_text("Throws shadows on the floor, itself and other objects (off: still lit and shadowed, just casts none)");
                ui.checkbox(&mut m.physics_enabled, "Physics");
            });
            if !m.is_accessory() {
                ui.horizontal(|ui| {
                    ui.add(crate::ui::theme::slider(&mut m.edge_width, 0.0..=3.0));
                    vlabel!(ui, fixes, "Outline width", 0.0, m.edge_width, 1.0, [id = mid] |a| a.scene.models.iter_mut().find(|m| m.id == id).map(|m| &mut m.edge_width));
                });
            }
        });
        self.apply_value_fixes(fixes);
        self.set_casts_shadow(self.scene.models[mi].id, casts);
        if load_anim {
            self.load_dialog("animation");
        }
    }

    /// Attach (models follow other models too: a mic in a hand, a rider, holding hands): at
    /// the end of the Pose tab, after the bone's values and Interpolation.
    fn attach_section(&mut self, ui: &mut egui::Ui, mi: usize) {
        if self.scene.models[mi].is_accessory() {
            return;
        }
        let n = self.scene.models[mi].attach_tracks.iter().filter(|t| !t.keys.is_empty()).count();
        let title = if n > 0 { format!("Attach ({n})") } else { "Attach".to_string() };
        if self.fold(ui, "model.attach", &title, None, n > 0) {
            theme::card(ui, |ui| {
                ui.set_width(ui.available_width());
                self.attach_row(ui, mi);
            });
        }
    }

    pub fn pose_tab(&mut self, ui: &mut egui::Ui, mi: usize) {
        let frame = self.key_frame(); // key state: frozen while playing
        let selected = self.selected_bones();
        // the actions have their own header, always first, so they never read as part of
        // the section above them
        theme::section(ui, "Pose");
        self.pose_actions(ui, mi, &selected, frame);
        let Some(bi) = self.sel_bone.filter(|&b| b < self.scene.models[mi].data.bones.len()) else {
            theme::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("No bone selected").strong()).on_hover_text("Click a bone in the view or list · Ctrl/Shift+click: several · A: all");
                theme::hint(ui, "Click a bone in the view or in the list. Ctrl+click or Shift+click to pick several; A selects all.");
            });
            self.attach_section(ui, mi);
            return;
        };
        let mut changed = None;
        let mut pose_reset: Option<String> = None;
        // the first change of a drag / typed value / key press (one undo step with Auto key)
        let mut begin = false;
        // a number confirmed with Enter this frame ("Rotation Z −30")
        let mut typed: Option<String> = None;
        theme::card(ui, |ui| {
            ui.set_width(ui.available_width());
            let m = &self.scene.models[mi];
            let b = &m.data.bones[bi];
            ui.horizontal(|ui| {
                ui.label(RichText::new(&b.name).strong().size(theme::TEXT_LG).color(theme::ACCENT));
                if !b.name_en.is_empty() && b.name_en != b.name {
                    ui.label(RichText::new(&b.name_en).size(theme::TEXT_SM).color(theme::TEXT_DIM));
                }
            });
            if selected.len() > 1 {
                ui.label(RichText::new(format!("+ {} more selected", selected.len() - 1)).size(theme::TEXT_XS).color(theme::KEY)).on_hover_text("Keys and resets apply to all selected bones");
            }
            let (p, r) = m.bone_pose(bi);
            let mut e = euler_deg(r);
            let mut pp = p;
            egui::Grid::new(("bone_vals", bi)).num_columns(4).spacing(vec2(6.0, 4.0)).show(ui, |ui| {
                if b.rotatable {
                    if let Some(v) = theme::value_label(ui, "Rotation °", theme::LABEL_COL, e, Vec3::ZERO) {
                        changed = Some((pp, quat_from_euler_deg(v)));
                        pose_reset = Some(format!("{} rotation", b.name));
                    }
                    let mut ch = false;
                    for (k, c) in [theme::AXIS_X, theme::AXIS_Y, theme::AXIS_Z].into_iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(["X", "Y", "Z"][k]).color(c).strong());
                            let r = theme::num(ui, egui::DragValue::new(&mut e[k]).speed(0.5).fixed_decimals(1));
                            begin |= theme::edit_begins(ui, &r);
                            ch |= r.changed();
                            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                typed = Some(format!("Rotation {} {}", ["X", "Y", "Z"][k], short_num(e[k])));
                            }
                        });
                    }
                    if ch {
                        changed = Some((pp, quat_from_euler_deg(e)));
                    }
                    ui.end_row();
                }
                if b.movable {
                    if let Some(v) = theme::value_label(ui, "Position", theme::LABEL_COL, pp, Vec3::ZERO) {
                        changed = Some((v, r));
                        pose_reset = Some(format!("{} position", b.name));
                    }
                    let mut ch = false;
                    for (k, c) in [theme::AXIS_X, theme::AXIS_Y, theme::AXIS_Z].into_iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(["X", "Y", "Z"][k]).color(c).strong());
                            let r = theme::num(ui, egui::DragValue::new(&mut pp[k]).speed(0.02).fixed_decimals(2));
                            begin |= theme::edit_begins(ui, &r);
                            ch |= r.changed();
                            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                typed = Some(format!("Position {} {}", ["X", "Y", "Z"][k], short_num(pp[k])));
                            }
                        });
                    }
                    if ch {
                        changed = Some((pp, r));
                    }
                    ui.end_row();
                }
            });
            theme::hint(ui, "Double-click a row's name to reset it to 0 (right-click: copy / paste).");
            if b.ik.is_some() {
                let mut on = m.skel.ik_enabled[bi];
                if ui.checkbox(&mut on, "IK enabled").changed() {
                    changed = None;
                    self.scene.models[mi].skel.ik_enabled[bi] = on;
                }
            }
        });
        let was_reset = pose_reset.is_some();
        if let Some(what) = pose_reset {
            // undo step first (auto-key may write a key), holding the pose from before
            let m = &self.scene.models[mi];
            let (id, mut held) = (m.id, m.bone_pose(bi));
            let status = format!("Reset {what}");
            self.apply_value_fixes(vec![crate::app::ValueFix {
                status,
                swap: Box::new(move |a: &mut crate::app::App| {
                    if let Some(m) = a.scene.models.iter_mut().find(|m| m.id == id) {
                        let now = m.bone_pose(bi);
                        m.pose_edit.insert(bi, held);
                        m.skel.states[bi].anim_pos = held.0;
                        m.skel.states[bi].anim_rot = held.1;
                        held = now;
                    }
                }),
            }]);
        }
        if let Some((p, r)) = changed {
            // a reset made its own step above
            if begin && !was_reset {
                self.checkpoint();
            }
            self.edit_bone(mi, bi, p, r);
        }
        // the Enter that confirms a number doesn't key too: say so (Auto key keyed it already)
        if let Some(what) = typed.filter(|_| self.scene.models[mi].pose_edit.contains_key(&bi)) {
            self.set_status(format!("{what} · press Enter to key it"));
        }
        self.curve_editor(ui, mi, bi);
        self.attach_section(ui, mi);
    }

    /// The pose actions (once, at the top of the Pose tab): Key selected, then the others two
    /// per row.
    fn pose_actions(&mut self, ui: &mut egui::Ui, mi: usize, selected: &[usize], frame: u32) {
        use crate::ui::icons as ic;
        let n = selected.len();
        let keyed_here = {
            let m = &self.scene.models[mi];
            selected.iter().any(|&b| m.data.bones.get(b).is_some_and(|x| m.motion.bone_key_at(&x.name, frame)))
        };
        let can_paste = self.pose_clip.is_some();
        let copy_label = match n {
            0 => "Copy pose".to_string(),
            1 => "Copy 1 bone".to_string(),
            n => format!("Copy {n} bones"),
        };
        let mut act = 0u8;
        theme::card(ui, |ui| {
            ui.set_width(ui.available_width());
            theme::action_grid(ui, 2, |g| {
            let label = if n > 1 { format!("Key {n} bones") } else { "Key selected".to_string() };
            if g.key(&label, Some("Enter"), "Register a key for the selected bones at this frame · Enter").clicked() {
                act = 1;
            }
            let rows: [(bool, egui::ImageSource<'static>, &str, &str); 10] = [
                (true, ic::KEY_ADD, "Key all bones", "A key for every bone you can pose, at this frame"),
                (keyed_here, ic::TRASH, "Delete keys here", "Delete the selected bones' keys at this frame"),
                (n > 0, ic::RESET, "Reset rotation", "Selected bones back to no rotation · Alt+R"),
                (n > 0, ic::RESET, "Reset position", "Selected bones back to their rest place · Alt+G"),
                (true, ic::RESET, "Reset whole pose", "Every bone back to the rest pose"),
                (true, ic::MIRROR, "Mirror pose", "Swap left and right of the whole pose"),
                (true, ic::COPY, &copy_label, "Copy the selected bones' pose (none selected: the whole pose) · Ctrl+C with no keys selected"),
                (true, ic::COPY, "Copy whole pose", "Copy every bone's pose, whatever is selected"),
                (can_paste, ic::PASTE, "Paste pose", "Paste the copied pose · Ctrl+V"),
                (can_paste, ic::PASTE_MIRROR, "Paste mirrored", "Paste the copied bones onto the other side · Ctrl+Shift+V"),
            ];
            for (k, (on, icon, label, tip)) in rows.into_iter().enumerate() {
                if g.button(on, icon, label, tip).clicked() {
                    act = 2 + k as u8;
                }
            }
            });
        });
        match act {
            1 => self.register_selected(),
            2 => self.key_all_bones(),
            3 => self.delete_selected_bone_keys(),
            4 => self.reset_selected(false, true),
            5 => self.reset_selected(true, false),
            6 => self.reset_pose(false),
            7 => self.mirror_current_pose(),
            8 | 9 => {
                self.sel_keys.clear();
                self.copy_keys_or(act == 9);
            }
            10 => self.paste_keys_or_pose(false),
            11 => self.paste_keys_or_pose(true),
            _ => {}
        }
    }

    pub fn morph_tab(&mut self, ui: &mut egui::Ui, mi: usize) {
        // one frame for the key icons and the key clicks: the playhead (held at the start frame
        // while playing, like the Pose tab's key state)
        let frame = self.key_frame();
        crate::ui::icons::search_field(ui, &mut self.morph_search, "Find expression", f32::INFINITY);
        let q = self.morph_search.trim().to_lowercase();
        // an Arc: shares the model's data, copies nothing
        let data = self.scene.models[mi].data.clone();
        if data.morphs.is_empty() {
            ui.label(RichText::new("This model has no expressions").color(theme::TEXT_DIM));
        }
        // keys are stored by name: expressions sharing one share their keys (VMD can't tell them apart)
        if self.morph_dupes_warned.insert(self.scene.models[mi].id) {
            let dupes = shared_morph_names(&data);
            if let Some((name, n)) = dupes.first() {
                let more = if dupes.len() > 1 { format!(" (and {} more names)", dupes.len() - 1) } else { String::new() };
                self.set_warning(format!("{n} expressions share the name {name}; their keys are shared{more}"));
            }
        }
        theme::hint(ui, "Click the key icon to key · double-click a name to reset it to 0");
        // just opened (or another model): the timeline shows the expression tracks
        let (id, pass) = (self.scene.models[mi].id, ui.ctx().cumulative_pass_nr());
        if self.morph_tab_pass != (id, pass) && self.morph_tab_pass != (id, pass.wrapping_sub(1)) {
            self.reveal_morph_rows(mi, self.sel_morph.filter(|&i| i < data.morphs.len()));
        }
        self.morph_tab_pass = (id, pass);
        for (panel, title) in MORPH_PANELS {
            let list: Vec<usize> = (0..data.morphs.len()).filter(|&i| data.morphs[i].panel == panel && (q.is_empty() || data.morphs[i].name.to_lowercase().contains(&q) || data.morphs[i].name_en.to_lowercase().contains(&q))).collect();
            if list.is_empty() {
                continue;
            }
            egui::CollapsingHeader::new(RichText::new(format!("{title} ({})", list.len())).size(theme::TEXT_SM)).id_salt(("morphs", panel)).default_open(true).show(ui, |ui| {
                // rows scrolled out of sight only take their room (a model can have hundreds)
                let mut row_h = 0.0f32;
                for i in list {
                    if row_h > 0.0 && !ui.is_rect_visible(egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), row_h))) {
                        ui.allocate_space(egui::vec2(0.0, row_h));
                        continue;
                    }
                    let name = data.morphs[i].name.clone();
                    row_h = ui.horizontal(|ui| {
                        let keyed = self.scene.models[mi].motion.morph_key_at(&name, frame);
                        let (src, tip) = if keyed { (crate::ui::icons::KEY, "Keyed at this frame: click to key again") } else { (crate::ui::icons::KEY_OUTLINE, "Register a key for this expression") };
                        let r = crate::ui::icons::icon_button(ui, src, tip, false);
                        if keyed {
                            crate::ui::icons::paint(ui, crate::ui::icons::KEY, r.rect, 13.0, theme::KEY);
                        }
                        if r.clicked() {
                            self.checkpoint();
                            self.scene.models[mi].register_morph_key(i, frame);
                            if self.sel_morph != Some(i) {
                                self.sel_morph = Some(i);
                                self.reveal_morph_rows(mi, Some(i));
                            }
                        }
                        let mut w = self.scene.models[mi].morph_weights[i];
                        let old = w;
                        let resp = ui.add(crate::ui::theme::slider(&mut w, 0.0..=1.0).fixed_decimals(2));
                        let mut ch = resp.changed();
                        // one undo step per press of the slider (a whole drag); a reset makes its own
                        if theme::edit_begins(ui, &resp) {
                            self.checkpoint();
                        }
                        if let Some(v) = theme::value_label(ui, &name, 0.0, w, 0.0) {
                            w = v;
                            ch = true;
                            let id = self.scene.models[mi].id;
                            let mut held = old;
                            self.apply_value_fixes(vec![crate::app::ValueFix {
                                status: format!("Reset {name} to 0"),
                                swap: Box::new(move |a: &mut crate::app::App| {
                                    if let Some(m) = a.scene.models.iter_mut().find(|m| m.id == id) {
                                        let now = m.morph_weights.get(i).copied().unwrap_or(0.0);
                                        m.morph_edit.insert(i, held);
                                        if let Some(x) = m.morph_weights.get_mut(i) {
                                            *x = held;
                                        }
                                        held = now;
                                    }
                                }),
                            }]);
                        }
                        if ch {
                            if self.sel_morph != Some(i) {
                                self.reveal_morph_rows(mi, Some(i));
                            }
                            self.sel_morph = Some(i);
                            self.scene.models[mi].morph_edit.insert(i, w);
                            if self.auto_key {
                                self.scene.models[mi].morph_weights[i] = w;
                                self.scene.models[mi].register_morph_key(i, frame);
                            }
                        }
                    })
                    .response
                    .rect
                    .height();
                }
            });
        }
    }

    /// Unfold model `mi`'s expression groups in the timeline (all of them, or expression `i`'s)
    /// and scroll to them once.
    pub fn reveal_morph_rows(&mut self, mi: usize, i: Option<usize>) {
        let m = &self.scene.models[mi];
        let panel = i.and_then(|i| m.data.morphs.get(i)).map(|x| x.panel);
        for (p, _) in MORPH_PANELS {
            if panel.is_none_or(|q| q == p) {
                self.tl.collapsed.remove(&format!("{}/morphs/{p}", m.id));
            }
        }
        self.tl.reveal_morph = Some((m.id, i));
    }

    pub fn generate_motion(&mut self, g: tools::Generator, start: u32, len: u32, bpm: f32) -> usize {
        let Some(mi) = self.scene.selected else { return 0 };
        self.checkpoint();
        let data = self.scene.models[mi].data.clone();
        let fps = self.scene.fps;
        let n = tools::generate(g, &data, &mut self.scene.models[mi].motion, start, len, bpm, fps);
        let mut end = self.scene.play_end;
        self.scene.play_end = end.max(start + len);
        // the play range isn't in a snapshot: this step swaps it, as value resets do
        if let Some(s) = self.undo.last_mut() {
            s.value = Some(Box::new(move |a| std::mem::swap(&mut a.scene.play_end, &mut end)));
        }
        if n == 0 {
            self.set_error("Could not find matching bones on this model for that motion");
        } else {
            self.set_status(format!("{}: created {n} keys", g.label()));
        }
        n
    }

    pub fn accessory_inspector(&mut self, ui: &mut egui::Ui, mi: usize) {
        if !self.fold(ui, "placement", "Placement", None, true) {
            return;
        }
        let mut fixes: Vec<crate::app::ValueFix> = Vec::new();
        let before = {
            let m = &self.scene.models[mi];
            (m.acc_pos, m.acc_rot, m.acc_scale, m.acc_opacity, m.visible)
        };
        let mut key_it = false;
        let mut del_key = false;
        let mut casts = self.scene.models[mi].casts_shadow;
        theme::card(ui, |ui| {
            // keys: placement, opacity and visibility (like the camera's)
            {
                let m = &self.scene.models[mi];
                let frame = self.scene.frame.round().max(0.0) as u32;
                let here = m.prop_keys.iter().any(|k| k.frame == frame);
                ui.horizontal(|ui| {
                    let r = crate::ui::icons::key_button(ui, "Key prop", Some("Enter"), "Key the prop's position, rotation, scale, opacity and visibility at the playhead · Enter");
                    key_it = r.clicked();
                    if here && crate::ui::icons::icon_button(ui, crate::ui::icons::TRASH, "Delete the prop key at this frame", false).clicked() {
                        del_key = true;
                    }
                    let state = if m.prop_edited {
                        ("changed · press Enter to key".to_string(), theme::KEY)
                    } else if here {
                        (format!("keyed at {frame}"), theme::TEXT_DIM)
                    } else if m.prop_keys.is_empty() {
                        ("no prop keys yet".to_string(), theme::TEXT_DIM)
                    } else {
                        (format!("{} keys", m.prop_keys.len()), theme::TEXT_DIM)
                    };
                    ui.label(RichText::new(state.0).size(theme::TEXT_SM).color(state.1));
                });
            }
            self.attach_row(ui, mi);
            let m = &mut self.scene.models[mi];
            let mid = m.id;
            ui.horizontal(|ui| {
                vlabel!(ui, fixes, "Position", theme::LABEL_COL, m.acc_pos, Vec3::ZERO, [id = mid] |a| a.scene.models.iter_mut().find(|m| m.id == id).map(|m| &mut m.acc_pos));
                theme::num(ui, egui::DragValue::new(&mut m.acc_pos.x).speed(0.05));
                theme::num(ui, egui::DragValue::new(&mut m.acc_pos.y).speed(0.05));
                theme::num(ui, egui::DragValue::new(&mut m.acc_pos.z).speed(0.05));
            });
            ui.horizontal(|ui| {
                vlabel!(ui, fixes, "Rotation", theme::LABEL_COL, m.acc_rot, Vec3::ZERO, [id = mid] |a| a.scene.models.iter_mut().find(|m| m.id == id).map(|m| &mut m.acc_rot));
                theme::num(ui, egui::DragValue::new(&mut m.acc_rot.x).speed(0.5).suffix("°"));
                theme::num(ui, egui::DragValue::new(&mut m.acc_rot.y).speed(0.5).suffix("°"));
                theme::num(ui, egui::DragValue::new(&mut m.acc_rot.z).speed(0.5).suffix("°"));
            });
            ui.horizontal(|ui| {
                ui.add(crate::ui::theme::slider(&mut m.acc_scale, 0.01..=50.0).logarithmic(true));
                vlabel!(ui, fixes, "Scale", 0.0, m.acc_scale, 10.0, [id = mid] |a| a.scene.models.iter_mut().find(|m| m.id == id).map(|m| &mut m.acc_scale));
            });
            ui.horizontal(|ui| {
                ui.add(crate::ui::theme::slider(&mut m.acc_opacity, 0.0..=1.0));
                vlabel!(ui, fixes, "Opacity", 0.0, m.acc_opacity, 1.0, [id = mid] |a| a.scene.models.iter_mut().find(|m| m.id == id).map(|m| &mut m.acc_opacity));
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut m.visible, "Visible").on_hover_text("Shown or hidden (keyed with the prop)");
                ui.checkbox(&mut casts, "Casts shadows").on_hover_text("Throws shadows on the floor and on other objects (off for a sky dome or a roof: still lit and shadowed, just casts none)");
            });
        });
        {
            // a hand edit of a keyed prop holds until it's keyed or the playhead moves
            let m = &mut self.scene.models[mi];
            if (m.acc_pos, m.acc_rot, m.acc_scale, m.acc_opacity, m.visible) != before && !m.prop_keys.is_empty() {
                m.prop_edited = true;
            }
        }
        self.apply_value_fixes(fixes);
        if key_it {
            self.key_prop(mi);
        }
        if del_key {
            self.checkpoint();
            let f = self.scene.frame.round().max(0.0) as u32;
            let id = self.scene.models[mi].id;
            self.scene.obj_key_op(&TrackId::Prop(id), f, None, false);
            self.set_status(format!("Deleted the prop key at frame {f}"));
        }
        self.set_casts_shadow(self.scene.models[mi].id, casts);
    }

    /// Key a prop's placement, opacity and visibility at the playhead (Enter / "Key prop").
    pub fn key_prop(&mut self, mi: usize) {
        let frame = self.scene.frame.round().max(0.0) as u32;
        self.checkpoint();
        let m = &mut self.scene.models[mi];
        let k = crate::attach::PropKey { frame, pos: m.acc_pos, rot: m.acc_rot, scale: m.acc_scale, opacity: m.acc_opacity, visible: m.visible };
        match m.prop_keys.binary_search_by_key(&frame, |k| k.frame) {
            Ok(i) => m.prop_keys[i] = k,
            Err(i) => m.prop_keys.insert(i, k),
        }
        m.prop_edited = false;
        let name = m.name().to_string();
        self.set_status(format!("Prop key for {name} at frame {frame}"));
    }

    /// Auto key for the camera, the light and props, once they have keys: an edit becomes a
    /// key when its gesture ends (mouse up, 0.3 s after the last wheel tick, typing done), at
    /// the frame it was made on, in one undo step. The camera only while it is selected and
    /// the view isn't free (moving the view with a bone selected never keys it). Runs at the
    /// start of each frame.
    /// Undo steps for edits that don't make their own: the camera, the light, a prop, the
    /// extra lights and the look (effects, Color page, materials, Shadow quality). A change
    /// starts one step holding them as they were; while `busy` (a drag, typing) the rest of the
    /// gesture joins it. Edits that made their own step (edit_rev moved) get none.
    pub fn watch_edits(&mut self, busy: bool) {
        // effect settings presets or older files bring in the old way (done every frame anyway)
        self.graph.upgrade();
        if crate::lightobj::take_old_lights(&mut self.scene, &mut self.graph) > 0 {
            self.scene.sync_groups();
        }
        let objs = self.scene.unkeyed();
        // the keys move values when the frame does: a look edit not recorded yet gets its step
        // before they do (in apply_param_keys); extra lights: any change on the same frame
        self.apply_param_keys(false);
        let lights_changed = self.scene.lights != self.lights_seen;
        let look_changed = !self.look_seen.matches(self);
        let fresh = objs.camera.as_ref().is_some_and(|c| self.obj_seen.camera.as_ref() != Some(c))
            || objs.light.as_ref().is_some_and(|l| self.obj_seen.light.as_ref() != Some(l))
            || objs.props.iter().any(|p| !self.obj_seen.props.contains(p))
            || (lights_changed && objs.frame == self.obj_seen.frame && !self.scene.playing);
        if (fresh || look_changed) && !self.obj_open {
            self.obj_open = true;
            let objs_own = fresh && self.edit_rev == self.obj_rev;
            let look_own = look_changed && self.edit_rev == self.look_rev;
            // one step for all of it (a preset that also brings extra lights)
            if objs_own || look_own {
                self.push_step();
                if let Some(s) = self.undo.last_mut().filter(|_| objs_own) {
                    (s.unkeyed.camera, s.unkeyed.light, s.unkeyed.props) = (self.obj_seen.camera.clone(), self.obj_seen.light.clone(), self.obj_seen.props.clone());
                    s.lights = self.lights_seen.clone();
                }
                if look_own {
                    self.look_step = self.edit_rev;
                }
            }
        }
        if look_changed {
            self.look_seen_now();
        }
        if !busy {
            self.obj_open = false;
        }
        self.obj_seen = objs;
        if lights_changed {
            self.lights_seen = self.scene.lights.clone();
        }
        self.obj_rev = self.edit_rev;
        self.look_rev = self.edit_rev;
    }

    pub fn auto_key_objects(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        if ctx.input(|i| i.smooth_scroll_delta != egui::Vec2::ZERO || i.events.iter().any(|e| matches!(e, egui::Event::MouseWheel { .. }))) {
            self.last_wheel = now;
        }
        let busy = ctx.input(|i| i.pointer.any_down()) || ctx.egui_wants_keyboard_input() || now - self.last_wheel < 0.3;
        self.watch_edits(busy);
        let frame = self.scene.frame.round().max(0.0) as u32;
        if self.auto_key && !self.scene.playing {
            let cm = &self.scene.camera_motion;
            let mut held = Vec::new();
            if self.scene.camera_edited && self.camera_auto_keys() {
                let curves = cm.camera.iter().find(|k| k.frame == frame).map(|k| k.curves).unwrap_or(self.default_camera_curves);
                held.push(PendingKey::Camera(self.scene.camera.to_key(frame, curves)));
            }
            if self.scene.light_edited && !cm.light.is_empty() {
                held.push(PendingKey::Light(LightKey { frame, color: self.scene.light.color, direction: self.scene.light.direction }));
            }
            for m in self.scene.models.iter().filter(|m| m.is_accessory() && m.prop_edited && !m.prop_keys.is_empty()) {
                held.push(PendingKey::Prop(m.id, crate::attach::PropKey { frame, pos: m.acc_pos, rot: m.acc_rot, scale: m.acc_scale, opacity: m.acc_opacity, visible: m.visible }));
            }
            for k in held {
                self.auto_key_pending.retain(|p| !p.same_target(&k));
                self.auto_key_pending.push(k);
            }
        }
        if self.auto_key_pending.is_empty() {
            return;
        }
        let moved = self.scene.playing || self.auto_key_pending.iter().any(|p| p.frame() != frame);
        if !busy || moved {
            self.flush_auto_keys();
        }
    }

    /// Key the auto-key edits still waiting, at the frames they were made on (into the undo
    /// step their gesture made when it began).
    pub fn flush_auto_keys(&mut self) {
        let pending = std::mem::take(&mut self.auto_key_pending);
        let Some(first) = pending.first() else { return };
        let at = first.frame();
        let now = self.scene.frame.round().max(0.0) as u32;
        let mut what = Vec::new();
        for p in pending {
            let here = p.frame() == now;
            match p {
                PendingKey::Camera(k) => {
                    self.scene.camera_motion.set_camera_key(k);
                    self.scene.camera_edited &= !here;
                    what.push("camera".to_string());
                }
                PendingKey::Light(k) => {
                    self.scene.camera_motion.set_light_key(k);
                    self.scene.light_edited &= !here;
                    what.push("light".to_string());
                }
                PendingKey::Prop(id, k) => {
                    if let Some(m) = self.scene.models.iter_mut().find(|m| m.id == id) {
                        match m.prop_keys.binary_search_by_key(&k.frame, |x| x.frame) {
                            Ok(i) => m.prop_keys[i] = k,
                            Err(i) => m.prop_keys.insert(i, k),
                        }
                        m.prop_edited &= !here;
                        what.push(m.name().to_string());
                    }
                }
            }
        }
        self.set_status(format!("Keyed {} at frame {at}", what.join(", ")));
    }

    pub fn key_camera(&mut self) {
        let frame = self.scene.frame.round() as u32;
        self.checkpoint();
        // re-keying a frame keeps that key's curves (only the values change); a new key gets
        // the curve chosen for new keys on all 6 channels
        let curves = self.scene.camera_motion.camera.iter().find(|k| k.frame == frame).map(|k| k.curves).unwrap_or(self.default_camera_curves);
        let k = self.scene.camera.to_key(frame, curves);
        self.scene.camera_motion.set_camera_key(k);
        self.scene.camera_edited = false;
        self.set_status(format!("Camera key at frame {frame}"));
    }

    pub fn key_light(&mut self) {
        let frame = self.scene.frame.round() as u32;
        self.checkpoint();
        let lk = LightKey { frame, color: self.scene.light.color, direction: self.scene.light.direction };
        self.scene.camera_motion.set_light_key(lk);
        self.scene.light_edited = false;
        self.set_status(format!("Light key at frame {frame}"));
    }

    /// Self shadow and its range changed by hand since the self-shadow keys last set them?
    pub fn shadow_changed(&self) -> bool {
        let st = &self.scene.stage;
        match self.scene.camera_motion.eval_shadow(self.scene.frame) {
            Some(k) => (k.mode != 0) != st.self_shadow || (st.self_shadow && (crate::motion::shadow_range(k.distance) - st.shadow_distance).abs() > 0.05),
            None => false,
        }
    }

    /// Register a self-shadow key (on/off and the shadow range) at this frame.
    pub fn key_shadow(&mut self) {
        let frame = self.scene.frame.round() as u32;
        self.checkpoint();
        let st = &self.scene.stage;
        // MMD's two shadow modes: keep mode 2 when the key before used it
        let was2 = self.scene.camera_motion.eval_shadow(frame as f32).is_some_and(|k| k.mode == 2);
        let mode = if !st.self_shadow { 0 } else if was2 { 2 } else { 1 };
        let k = crate::motion::ShadowKey { frame, mode, distance: crate::motion::shadow_distance(st.shadow_distance) };
        self.scene.camera_motion.set_shadow_key(k);
        self.set_status(format!("Self-shadow key at frame {frame} ({})", if mode == 0 { "off" } else { "on" }));
    }

    /// Everything for the camera on one page (the project graph's camera node).
    pub fn camera_inspector(&mut self, ui: &mut egui::Ui) {
        self.camera_header(ui);
        self.camera_tab(ui);
        self.modifiers_section(ui, crate::ui::modifiers_ui::ModOwner::Camera);
        self.operations_card(ui, crate::ui::modifiers_ui::ModOwner::Camera);
        self.light_tab(ui);
        self.stage_section(ui);
    }

    /// Above the camera's tabs (it doesn't scroll away): which frame, whether the camera is keyed
    /// there, and the Key camera / Delete camera key buttons.
    pub fn camera_header(&mut self, ui: &mut egui::Ui) {
        let frame = self.scene.frame.round() as u32;
        let kf = self.key_frame();
        let playing = self.scene.playing;
        let cam_keyed = self.scene.camera_motion.camera.iter().any(|k| k.frame == kf);
        let (ncam, nlight) = (self.scene.camera_motion.camera.len(), self.scene.camera_motion.light.len());
        let last = self.scene.camera_motion.camera.last().map(|k| k.frame).unwrap_or(0);
        let mut key = false;
        let mut delete = false;
        let mut load = false;
        theme::card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Camera · frame {frame}")).strong().size(theme::TEXT_LG));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if playing {
                        // no key state while playing (it would blink on every key); the
                        // label keeps its height so nothing below moves
                        ui.label(RichText::new(" ").size(theme::TEXT_SM));
                    } else if cam_keyed {
                        ui.label(RichText::new("● keyed").size(theme::TEXT_SM).color(theme::KEY)).on_hover_text("The camera has a key at this frame");
                    } else if self.scene.camera_edited {
                        ui.label(RichText::new("● moved, not keyed").size(theme::TEXT_SM).color(theme::KEY)).on_hover_text("Press Enter or Key camera to keep this view");
                    } else {
                        ui.label(RichText::new("not keyed").size(theme::TEXT_SM).color(theme::TEXT_DIM)).on_hover_text("No camera key at this frame");
                    }
                });
            });
            ui.horizontal(|ui| {
                key = crate::ui::icons::key_button(ui, "Key camera", Some("Enter"), "Register a camera key at this frame · Enter").clicked();
                let tip = if cam_keyed { "Delete the camera key at this frame" } else { "No camera key at this frame" };
                delete = ui.add_enabled_ui(cam_keyed, |ui| crate::ui::icons::icon_text_button(ui, crate::ui::icons::TRASH, "Delete camera key", tip)).inner.clicked();
            });
            // (was on the Scene list's Camera & Light card)
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    load = crate::ui::icons::icon_text_button(ui, crate::ui::icons::FOLDER_OPEN, "Load…", "Load camera motion: a camera / light motion file (.vmd)").clicked();
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let t = if ncam + nlight == 0 { "No camera keys yet".to_string() } else { format!("{ncam} camera keys (to frame {last}) · {nlight} light keys") };
                        ui.add(egui::Label::new(RichText::new(t).size(theme::TEXT_SM).color(theme::TEXT_DIM)).truncate());
                    });
                });
            });
        });
        if load {
            self.load_dialog("motion");
        }
        if key {
            self.key_camera();
        }
        if delete {
            self.checkpoint();
            self.scene.camera_motion.delete_key(&TrackId::Camera, frame);
        }
    }

    /// The camera's values and interpolation.
    pub fn camera_tab(&mut self, ui: &mut egui::Ui) {
        let d = crate::scene::CameraState::default();
        // ── Camera
        if self.fold(ui, "camera", "Camera", (self.scene.camera_edited && !self.scene.playing).then_some(("● moved, not keyed", theme::KEY)), true) {
        let mut edited = false;
        let mut fixes: Vec<crate::app::ValueFix> = Vec::new();
        theme::card(ui, |ui| {
            ui.set_width(ui.available_width());
            let c = &mut self.scene.camera;
            let mut rot = c.rot * (180.0 / std::f32::consts::PI);
            egui::Grid::new("cam").num_columns(4).spacing(vec2(6.0, 4.0)).show(ui, |ui| {
                edited |= vlabel!(ui, fixes, "Target", theme::LABEL_COL, c.target, d.target, [] |a| Some(&mut a.scene.camera.target));
                for k in 0..3 {
                    edited |= theme::num(ui, egui::DragValue::new(&mut c.target[k]).speed(0.1).max_decimals(2)).changed();
                }
                ui.end_row();
                // shown in degrees, kept in radians: its undo step swaps the radians
                let drot = d.rot * (180.0 / std::f32::consts::PI);
                if let Some(v) = theme::value_label(ui, "Angle °", theme::LABEL_COL, rot, drot) {
                    let mut held = c.rot;
                    let status = if crate::ui::theme::Val::same(&v, &drot) { format!("Reset Angle ° to {}", crate::ui::theme::Val::text(&drot)) } else { format!("Pasted Angle ° = {}", crate::ui::theme::Val::text(&v)) };
                    fixes.push(crate::app::ValueFix { status, swap: Box::new(move |a: &mut crate::app::App| std::mem::swap(&mut a.scene.camera.rot, &mut held)) });
                    rot = v;
                    edited = true;
                }
                for k in 0..3 {
                    edited |= theme::num(ui, egui::DragValue::new(&mut rot[k]).speed(0.5).max_decimals(1)).changed();
                }
                ui.end_row();
            });
            c.rot = rot * (std::f32::consts::PI / 180.0);
            edited |= ui
                .horizontal(|ui| {
                    let a = ui.add(crate::ui::theme::slider(&mut c.distance, -400.0..=-1.0)).changed();
                    a | vlabel!(ui, fixes, "Distance", 0.0, c.distance, d.distance, [] |a| Some(&mut a.scene.camera.distance))
                })
                .inner;
            edited |= ui
                .horizontal(|ui| {
                    let a = ui.add(crate::ui::theme::slider(&mut c.fov, 5.0..=120.0)).changed();
                    a | vlabel!(ui, fixes, "Field of view", 0.0, c.fov, d.fov, [] |a| Some(&mut a.scene.camera.fov))
                })
                .inner;
            edited |= ui.checkbox(&mut c.ortho, "Orthographic").changed();
            theme::hint(ui, "Double-click a value's name to reset it (right-click: copy / paste).");
        });
        self.apply_value_fixes(fixes);
        if edited {
            self.scene.camera_edited = true;
        }
        }
        self.camera_curve_editor(ui);
        theme::hint(ui, "Enter keys the camera (and the light too if you changed it). Keys are saved with the camera motion.");
    }

    /// The light's colour, direction and key buttons.
    pub fn light_tab(&mut self, ui: &mut egui::Ui) {
        let frame = self.scene.frame.round() as u32;
        let light_keyed = self.scene.camera_motion.light.iter().any(|k| k.frame == self.key_frame());
        let ld = crate::scene::LightState::default();
        if !self.fold(ui, "light", "Light", (self.scene.light_edited && !self.scene.playing).then_some(("● changed, not keyed", theme::KEY)), true) {
            return;
        }
        let mut fixes: Vec<crate::app::ValueFix> = Vec::new();
        theme::card(ui, |ui| {
            ui.set_width(ui.available_width());
            let l = &mut self.scene.light;
            let mut ch = false;
            ui.horizontal(|ui| {
                ch |= vlabel!(ui, fixes, "Colour", theme::LABEL_COL, l.color, ld.color, [] |a| Some(&mut a.scene.light.color));
                let mut col = l.color.to_array();
                if crate::ui::theme::color_button(ui, &mut col).changed() {
                    l.color = Vec3::from(col);
                    ch = true;
                }
            });
            ui.horizontal(|ui| {
                ch |= vlabel!(ui, fixes, "Direction", theme::LABEL_COL, l.direction, ld.direction, [] |a| Some(&mut a.scene.light.direction));
                for k in 0..3 {
                    ch |= theme::num(ui, egui::DragValue::new(&mut l.direction[k]).speed(0.01).range(-1.0..=1.0)).changed();
                }
            });
            if ch {
                self.scene.light_edited = true;
            }
        });
        self.apply_value_fixes(fixes);
        ui.horizontal(|ui| {
            if crate::ui::icons::key_button(ui, "Key light", Some("Enter"), "Register a light key at this frame (Enter keys it too when you changed the light)").clicked() {
                self.key_light();
            }
            let tip = if light_keyed { "Delete the light key at this frame" } else { "No light key at this frame" };
            if ui.add_enabled_ui(light_keyed, |ui| crate::ui::icons::icon_text_button(ui, crate::ui::icons::TRASH, "Delete light key", tip)).inner.clicked() {
                self.checkpoint();
                self.scene.camera_motion.delete_key(&TrackId::Light, frame);
            }
        });
    }

    /// Background colour and shadow range (camera's Stage tab, and the Scene tab).
    pub fn stage_section(&mut self, ui: &mut egui::Ui) {
        if !self.fold(ui, "stage", "Stage", None, true) {
            return;
        }
        let mut fixes: Vec<crate::app::ValueFix> = Vec::new();
        theme::card(ui, |ui| {
            ui.set_width(ui.available_width());
            self.backdrop_rows(ui, &mut fixes);
            let st = &mut self.scene.stage;
            ui.checkbox(&mut st.self_shadow, "Self shadow").on_hover_text("Shadows models cast on themselves and each other (the ground shadow is separate). Self-shadow keys switch it during playback.");
        });
        self.shadow_quality_box(ui, "stage_cam");
        self.apply_value_fixes(fixes);
        // self-shadow keys, like the light's
        let kf = self.key_frame();
        let keyed = self.scene.camera_motion.shadow.iter().any(|k| k.frame == kf);
        let changed = self.shadow_changed();
        let nkeys = self.scene.camera_motion.shadow.len();
        ui.horizontal(|ui| {
            if crate::ui::icons::key_button(ui, "Key shadow", Some("Enter"), "Register a self-shadow key at this frame: on/off and the shadow range (Enter with the camera selected keys it too when you changed it)").clicked() {
                self.key_shadow();
            }
            let tip = if keyed { "Delete the self-shadow key at this frame" } else { "No self-shadow key at this frame" };
            if ui.add_enabled_ui(keyed, |ui| crate::ui::icons::icon_text_button(ui, crate::ui::icons::TRASH, "Delete", tip)).inner.clicked() {
                self.checkpoint();
                self.scene.camera_motion.delete_key(&TrackId::Shadow, kf);
            }
            if !self.scene.playing {
                if keyed {
                    ui.label(RichText::new("● keyed").size(theme::TEXT_SM).color(theme::KEY)).on_hover_text("Self shadow has a key at this frame");
                } else if changed {
                    ui.label(RichText::new("● changed, not keyed").size(theme::TEXT_SM).color(theme::KEY)).on_hover_text("Changed by hand: the self-shadow keys set it back when the playhead moves");
                } else if nkeys > 0 {
                    ui.label(RichText::new(format!("{nkeys} keys")).size(theme::TEXT_SM).color(theme::TEXT_DIM));
                }
            }
        });
    }

    /// Stage → Background: Colour / Picture / Video, and the chosen one's settings.
    fn backdrop_rows(&mut self, ui: &mut egui::Ui, fixes: &mut Vec<crate::app::ValueFix>) {
        use crate::backdrop::BgKind;
        let d = crate::backdrop::Backdrop::default();
        let sdef = crate::scene::StageSettings::default();
        let kinds = BACKDROP_KINDS;
        let mut pick: Option<std::path::PathBuf> = None;
        {
            let b = &mut self.scene.stage.backdrop;
            ui.horizontal(|ui| {
                if theme::reset_name(ui, "Background", theme::LABEL_COL, b.kind != d.kind, "Colour") {
                    b.kind = d.kind;
                }
                let items: Vec<(&str, &str, bool)> = kinds
                    .iter()
                    .map(|k| {
                        let tip = match k {
                            BgKind::Colour => "A plain colour behind the stage",
                            BgKind::Picture => "A picture (PNG / JPG) behind the stage",
                            BgKind::Video => "A video behind the stage (or over it, as a reference)",
                        };
                        (k.name(), tip, b.kind == *k)
                    })
                    .collect();
                if let Some(i) = theme::chips(ui, &items) {
                    b.kind = kinds[i];
                }
            });
        }
        let st = &mut self.scene.stage;
        ui.horizontal(|ui| {
            vlabel!(ui, fixes, "Colour", theme::LABEL_COL, st.background, sdef.background, [] |a| Some(&mut a.scene.stage.background));
            crate::ui::theme::color_button(ui, &mut st.background).on_hover_text(if st.backdrop.kind == BgKind::Colour { "Background colour" } else { "Shows where the picture doesn't reach (Fit)" });
        });
        let b = &mut self.scene.stage.backdrop;
        if b.kind == BgKind::Picture {
            let err = b.picture.as_ref().and_then(|p| self.backdrop_rt.picture(p).err());
            ui.horizontal(|ui| {
                if theme::reset_name(ui, "Picture", theme::LABEL_COL, b.picture.is_some(), "none") {
                    b.picture = None;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::action_button(ui, crate::ui::icons::FOLDER_OPEN, "Choose…", "A PNG or JPG picture").clicked() {
                        pick = rfd::FileDialog::new().add_filter("Picture", &["png", "jpg", "jpeg", "PNG", "JPG", "JPEG"]).pick_file();
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        match &b.picture {
                            Some(p) => {
                                let name = crate::findfile::display_name(p.file_name().unwrap_or_default());
                                let col = if err.is_some() { theme::ERROR } else { theme::TEXT_HI };
                                ui.add(egui::Label::new(RichText::new(name).color(col)).truncate()).on_hover_text(err.clone().unwrap_or_else(|| p.display().to_string()));
                            }
                            None => {
                                ui.label(RichText::new("none").color(theme::TEXT_DIM));
                            }
                        }
                    });
                });
            });
            if let Some(e) = &err {
                ui.label(RichText::new(if b.picture.as_ref().is_some_and(|p| !p.exists()) { "File not found · choose it again".to_string() } else { e.clone() }).size(theme::TEXT_SM).color(theme::ERROR));
            }
            fit_row(ui, &mut b.picture_fit, d.picture_fit);
            ui.checkbox(&mut b.picture_in_render, "Show in render").on_hover_text("Off: the picture is only a guide in the view; renders show the colour");
        }
        let mut pick_video: Option<std::path::PathBuf> = None;
        if b.kind == BgKind::Video {
            let (err, info) = match b.video.as_ref().map(|p| self.backdrop_rt.video(p).map(|v| (v.info, v.frames(), v.error()))) {
                Some(Ok((i, n, e))) => (e, Some((i, n))),
                Some(Err(e)) => (Some(e), None),
                None => (None, None),
            };
            ui.horizontal(|ui| {
                if theme::reset_name(ui, "Video", theme::LABEL_COL, b.video.is_some(), "none") {
                    b.video = None;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::action_button(ui, crate::ui::icons::FOLDER_OPEN, "Choose…", "An MP4, AVI, WebM, MOV or MKV video (read with ffmpeg)").clicked() {
                        pick_video = rfd::FileDialog::new().add_filter("Video", &["mp4", "avi", "webm", "mov", "mkv", "MP4", "AVI", "WEBM", "MOV", "MKV"]).pick_file();
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| match &b.video {
                        Some(p) => {
                            let name = crate::findfile::display_name(p.file_name().unwrap_or_default());
                            let col = if err.is_some() { theme::ERROR } else { theme::TEXT_HI };
                            ui.add(egui::Label::new(RichText::new(name).color(col)).truncate()).on_hover_text(err.clone().unwrap_or_else(|| p.display().to_string()));
                        }
                        None => {
                            ui.label(RichText::new("none").color(theme::TEXT_DIM));
                        }
                    });
                });
            });
            if let Some(e) = &err {
                ui.label(RichText::new(if b.video.as_ref().is_some_and(|p| !p.exists()) { "File not found · choose it again".to_string() } else { e.clone() }).size(theme::TEXT_SM).color(theme::ERROR));
            }
            if let Some((i, n)) = info {
                let secs = n as f32 / i.fps.max(1.0);
                ui.label(RichText::new(format!("{}×{} · {:.3} fps · {:.1} s ({} frames)", i.w, i.h, i.fps, secs, n).replace(".000 fps", " fps")).size(theme::TEXT_SM).color(theme::TEXT_DIM));
            }
            fit_row(ui, &mut b.video_fit, d.video_fit);
            let playhead = self.scene.frame.round() as i32;
            ui.horizontal(|ui| {
                if theme::reset_name(ui, "Starts at frame", theme::LABEL_COL, b.video_offset != d.video_offset, "0") {
                    b.video_offset = d.video_offset;
                }
                ui.add(egui::DragValue::new(&mut b.video_offset).range(-1_000_000..=1_000_000).speed(0.25)).on_hover_text("The timeline frame where the video's first frame shows");
                if theme::action_button(ui, crate::ui::icons::MARKER, "At playhead", "Start the video at the current frame").clicked() {
                    b.video_offset = playhead;
                }
            });
            ui.checkbox(&mut b.video_overlay, "Reference overlay (on top)").on_hover_text("Draw the video over the models, see-through, to match poses to it");
            ui.horizontal(|ui| {
                if b.video_overlay {
                    if theme::reset_name(ui, "Opacity", theme::LABEL_COL, b.overlay_opacity != d.overlay_opacity, "40%") {
                        b.overlay_opacity = d.overlay_opacity;
                    }
                    let r = crate::backdrop::OVERLAY_MIN..=crate::backdrop::OVERLAY_MAX;
                    ui.add(crate::ui::theme::slider(&mut b.overlay_opacity, r).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
                } else {
                    if theme::reset_name(ui, "Opacity", theme::LABEL_COL, b.video_opacity != d.video_opacity, "100%") {
                        b.video_opacity = d.video_opacity;
                    }
                    ui.add(crate::ui::theme::slider(&mut b.video_opacity, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
                }
            });
            ui.checkbox(&mut b.video_in_render, "Show in render").on_hover_text("Off (the default): the video is only a guide in the view");
        }
        if let Some(p) = pick {
            self.backdrop_rt.forget();
            self.scene.stage.backdrop.picture = Some(p);
        }
        if let Some(p) = pick_video {
            self.backdrop_rt.forget();
            self.scene.stage.backdrop.video = Some(p);
        }
    }

    /// Bezier interpolation editor for the key at the playhead (or the curve for new keys).
    /// The bone key the Interpolation editor works on: (bone name, frame). With "Selected key"
    /// (the default): the active key, else the first selected key on the inspector's bone, else
    /// the key at the playhead. With "Key at playhead": only the key at the playhead.
    pub fn curve_bone_key(&self, mi: usize, bi: usize) -> Option<(String, u32)> {
        let m = self.scene.models.get(mi)?;
        let has = |n: &str, f: u32| m.motion.bones.get(n).is_some_and(|v| v.binary_search_by_key(&f, |k| k.frame).is_ok());
        let bone = m.data.bones.get(bi)?.name.clone();
        if self.prefs.curve_editor_follows == crate::prefs::CurveFollow::SelectedKey {
            if let Some((TrackId::Bone(n), f)) = &self.active_key {
                if has(n, *f) {
                    return Some((n.clone(), *f));
                }
            }
            if let Some(f) = self.sel_keys.iter().filter(|k| k.0 == TrackId::Bone(bone.clone())).map(|k| k.1).filter(|&f| has(&bone, f)).min() {
                return Some((bone, f));
            }
        }
        // the key at the playhead (frozen at the start frame while playing, so the editor
        // doesn't switch on every key)
        let f = self.key_frame();
        has(&bone, f).then_some((bone, f))
    }

    /// The camera key the Interpolation editor works on (same rules as for bones).
    pub fn curve_camera_key(&self) -> Option<u32> {
        let cam = &self.scene.camera_motion.camera;
        let has = |f: u32| cam.iter().any(|k| k.frame == f);
        if self.prefs.curve_editor_follows == crate::prefs::CurveFollow::SelectedKey {
            if let Some((TrackId::Camera, f)) = &self.active_key {
                if has(*f) {
                    return Some(*f);
                }
            }
            if let Some(f) = self.sel_keys.iter().filter(|k| k.0 == TrackId::Camera).map(|k| k.1).filter(|&f| has(f)).min() {
                return Some(f);
            }
        }
        let f = self.key_frame();
        has(f).then_some(f)
    }

    /// The header extras of the Interpolation editor: which key it follows, and Go to key.
    fn curve_header_extras(&mut self, ui: &mut egui::Ui, frame: Option<u32>, go: &mut Option<u32>) {
        use crate::prefs::CurveFollow;
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let sel = self.prefs.curve_editor_follows == CurveFollow::SelectedKey;
            let tip = if sel {
                "Curve editor follows the selected key · click: follow the playhead instead"
            } else {
                "Curve editor follows the playhead · click: follow the selected key instead"
            };
            if crate::ui::icons::icon_button(ui, crate::ui::icons::KEY_OUTLINE, tip, sel).clicked() {
                self.prefs.curve_editor_follows = if sel { CurveFollow::Playhead } else { CurveFollow::SelectedKey };
            }
            if let Some(f) = frame {
                let here = self.key_frame() == f;
                let tip = if here { "The playhead is already on this key".to_string() } else { format!("Move the playhead to frame {f}") };
                if ui.add_enabled_ui(!here, |ui| theme::action_button(ui, crate::ui::icons::NEXT_KEY, "Go to key", &tip)).inner.clicked() {
                    *go = Some(f);
                }
            }
        });
    }

    fn curve_editor(&mut self, ui: &mut egui::Ui, mi: usize, bi: usize) {
        if !self.fold(ui, "interp", "Interpolation", None, true) {
            return;
        }
        let target = self.curve_bone_key(mi, bi);
        let mut curves = match &target {
            Some((n, f)) => self.scene.models[mi].motion.bones.get(n).and_then(|v| v.iter().find(|k| k.frame == *f)).map(|k| k.curves).unwrap_or([self.default_curve; 4]),
            None => [self.default_curve; 4],
        };
        let what = match &target {
            Some((n, f)) => format!("Curve into {n} · frame {f}"),
            None => "Curve used for new keys".to_string(),
        };
        let mut link = self.prefs.same_curve_move_rotate;
        let mut ch = self.bone_curve_ch.min(3);
        let mut go = None;
        let key_frame = target.as_ref().map(|t| t.1);
        let mut apply_all = false;
        let n_sel = self.sel_keys.len();
        let out = theme::card(ui, |ui| {
            ui.horizontal(|ui| self.curve_header_extras(ui, key_frame, &mut go));
            let out = curve_edit(ui, "bone_curve", &what, &mut curves, &["X move", "Y move", "Z move", "Rotation"], &mut ch, &mut link, "Same curve for move & rotate", "Also in Preferences → Animation");
            if n_sel > 1 && theme::action_button(ui, crate::ui::icons::CURVE_EASE, &format!("Apply this curve to all {n_sel} selected keys"), "Give every selected key this curve (bone and camera keys only)").clicked() {
                apply_all = true;
            }
            out
        });
        self.prefs.same_curve_move_rotate = link;
        self.bone_curve_ch = ch;
        if out.changed {
            match &target {
                Some((n, f)) => {
                    if out.begin {
                        self.checkpoint();
                    }
                    if let Some(k) = self.scene.models[mi].motion.bones.get_mut(n).and_then(|v| v.iter_mut().find(|k| k.frame == *f)) {
                        k.curves = curves;
                    }
                }
                // a curve that isn't one of the presets stays for this session only
                None => self.default_curve = curves[3],
            }
        }
        if apply_all {
            self.apply_curves_to_selected([curves[0], curves[1], curves[2], curves[3]], [curves[0], curves[1], curves[2], curves[3], curves[3], curves[3]]);
        }
        if let Some(f) = go {
            self.scene.user_set_frame(f as f32);
        }
    }

    /// Interpolation of a camera key (the selected one, or the one at the playhead), or of new
    /// camera keys.
    fn camera_curve_editor(&mut self, ui: &mut egui::Ui) {
        if !self.fold_tip(ui, "cam_interp", "Camera interpolation", None, true, Some("How the camera eases into its keys · light keys are always linear")) {
            return;
        }
        let target = self.curve_camera_key();
        let mut curves = match target {
            Some(f) => self.scene.camera_motion.camera.iter().find(|k| k.frame == f).map(|k| k.curves).unwrap_or(self.default_camera_curves),
            None => self.default_camera_curves,
        };
        let what = match target {
            Some(f) => format!("Curve into Camera · frame {f}"),
            None => "Curve used for new camera keys".to_string(),
        };
        let mut link = self.camera_curves_linked;
        let mut ch = self.camera_curve_ch.min(5);
        let mut go = None;
        let mut apply_all = false;
        let n_sel = self.sel_keys.len();
        let out = theme::card(ui, |ui| {
            ui.horizontal(|ui| self.curve_header_extras(ui, target, &mut go));
            let out = curve_edit(ui, "camera_curve", &what, &mut curves, &CAMERA_CHANNELS, &mut ch, &mut link, "Same curve for all", "Edit all six channels together (like MMD's link button)");
            if n_sel > 1 && theme::action_button(ui, crate::ui::icons::CURVE_EASE, &format!("Apply this curve to all {n_sel} selected keys"), "Give every selected key this curve (camera and bone keys only)").clicked() {
                apply_all = true;
            }
            out
        });
        self.camera_curves_linked = link;
        self.camera_curve_ch = ch;
        if out.changed {
            match target {
                Some(f) => {
                    if out.begin {
                        self.checkpoint();
                    }
                    if let Some(k) = self.scene.camera_motion.camera.iter_mut().find(|k| k.frame == f) {
                        k.curves = curves;
                    }
                }
                None => self.default_camera_curves = curves,
            }
        }
        if apply_all {
            self.apply_curves_to_selected([curves[0], curves[1], curves[2], curves[3]], curves);
        }
        if let Some(f) = go {
            self.scene.user_set_frame(f as f32);
        }
    }

    /// Give every selected bone key `bone` and every selected camera key `camera` (one undo step).
    pub fn apply_curves_to_selected(&mut self, bone: [Curve; 4], camera: [Curve; 6]) {
        let keys = self.sel_keys.clone();
        if keys.is_empty() {
            return;
        }
        self.checkpoint();
        let mut n = 0;
        for (t, f) in keys {
            match &t {
                TrackId::Bone(b) => {
                    if let Some(k) = self.scene.selected.and_then(|mi| self.scene.models[mi].motion.bones.get_mut(b)).and_then(|v| v.iter_mut().find(|k| k.frame == f)) {
                        k.curves = bone;
                        n += 1;
                    }
                }
                TrackId::Camera => {
                    if let Some(k) = self.scene.camera_motion.camera.iter_mut().find(|k| k.frame == f) {
                        k.curves = camera;
                        n += 1;
                    }
                }
                _ => {}
            }
        }
        self.set_status(format!("Applied the curve to {n} key(s) (expression and light keys have no curves)"));
    }
}

/// The camera's curve channels, in VMD order.
pub const CAMERA_CHANNELS: [&str; 6] = ["X", "Y", "Z", "Rotation", "Distance", "FOV"];

/// What a curve editor did this frame.
pub struct CurveEditOut {
    /// The curves changed.
    pub changed: bool,
    /// An edit started (a click, the start of a drag): make an undo step before writing.
    pub begin: bool,
}

/// The shared interpolation editor (bones and camera): presets, a channel picker, the curve
/// with two draggable handles, and the link toggle. `link` on edits every channel together;
/// off edits only channel `sel`. Double-click "Interpolation" resets to Smooth.
#[allow(clippy::too_many_arguments)]
/// The curve channels as one segmented bar (X move | Y move | … ), the same width as the curve.
fn channel_bar(ui: &mut egui::Ui, names: &[&str], sel: usize, enabled: bool, link_label: &str) -> Option<usize> {
    let w = ui.available_width().min(270.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, 22.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, theme::RADIUS, theme::BG0);
    let seg = rect.width() / names.len() as f32;
    let mut out = None;
    for (i, nm) in names.iter().enumerate() {
        let r = Rect::from_min_size(pos2(rect.left() + seg * i as f32, rect.top()), vec2(seg, rect.height()));
        let resp = ui.interact(r, ui.scope_id().with(("curve_ch", i)), if enabled { Sense::click() } else { Sense::hover() });
        let on = enabled && i == sel;
        if on {
            p.rect_filled(r.shrink(1.0), theme::RADIUS, theme::ACCENT.linear_multiply(0.35));
        } else if enabled && resp.hovered() {
            p.rect_filled(r.shrink(1.0), theme::RADIUS, theme::BG3);
        }
        if i > 0 {
            p.line_segment([pos2(r.left(), r.top() + 5.0), pos2(r.left(), r.bottom() - 5.0)], Stroke::new(1.0, theme::BG3));
        }
        let col = if !enabled {
            theme::TEXT_DIM.linear_multiply(0.6)
        } else if on {
            theme::TEXT_HI
        } else {
            theme::TEXT_DIM
        };
        p.text(r.center(), egui::Align2::CENTER_CENTER, *nm, egui::FontId::proportional(theme::TEXT_SM), col);
        let tip = if enabled { format!("Edit the {nm} curve") } else { format!("Linked: turn off “{link_label}” to edit one channel") };
        if resp.on_hover_text(tip).clicked() {
            out = Some(i);
        }
    }
    out
}

pub fn curve_edit(ui: &mut egui::Ui, id: &str, what: &str, curves: &mut [Curve], names: &[&str], sel: &mut usize, link: &mut bool, link_label: &str, link_tip: &str) -> CurveEditOut {
    let n = curves.len();
    if n == 0 {
        return CurveEditOut { changed: false, begin: false };
    }
    *sel = (*sel).min(n - 1);
    let before = curves.to_vec();
    let mut begin = false;
    let set = |curves: &mut [Curve], sel: usize, link: bool, c: Curve| {
        if link {
            curves.iter_mut().for_each(|x| *x = c);
        } else {
            curves[sel] = c;
        }
    };
    ui.set_width(ui.available_width());
    ui.horizontal(|ui| {
        let target = if *link { "all channels" } else { names[*sel] };
        let changed = curves.iter().any(|c| *c != Curve::EASE_IN_OUT);
        if theme::reset_name(ui, "Interpolation", 0.0, changed, &format!("Smooth ({target})")) {
            set(curves, *sel, *link, Curve::EASE_IN_OUT);
            begin = true;
        }
        ui.label(RichText::new(what).size(theme::TEXT_SM).color(theme::TEXT_DIM));
    });
    // which channel: one segmented bar above the curve (off while the channels are linked)
    if n > 1 {
        ui.add_space(theme::SP_1);
        if let Some(i) = channel_bar(ui, names, *sel, !*link, link_label) {
            *sel = i;
        }
        ui.add_space(theme::SP_2);
    }
    // the curve
    let size = vec2(ui.available_width().min(270.0), 150.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, theme::R_SM, theme::BG0);
    for k in 1..4 {
        let x = rect.left() + rect.width() * k as f32 / 4.0;
        let y = rect.top() + rect.height() * k as f32 / 4.0;
        p.line_segment([pos2(x, rect.top()), pos2(x, rect.bottom())], Stroke::new(1.0, theme::BG2));
        p.line_segment([pos2(rect.left(), y), pos2(rect.right(), y)], Stroke::new(1.0, theme::BG2));
    }
    let to_s = |x: f32, y: f32| pos2(rect.left() + x * rect.width(), rect.bottom() - y * rect.height());
    let line = |c: Curve, col: Color32, w: f32| {
        let pts: Vec<egui::Pos2> = (0..=40)
            .map(|i| {
                let x = i as f32 / 40.0;
                to_s(x, c.eval(x))
            })
            .collect();
        p.add(egui::Shape::line(pts, Stroke::new(w, col)));
    };
    if !*link {
        // the other channels faintly, the edited one on top
        for (i, c) in curves.iter().enumerate() {
            if i != *sel {
                line(*c, theme::TEXT_DIM.linear_multiply(0.45), 1.2);
            }
        }
    }
    let c = curves[*sel];
    line(c, theme::KEY, 2.0);
    let h1 = to_s(c.x1 as f32 / 127.0, c.y1 as f32 / 127.0);
    let h2 = to_s(c.x2 as f32 / 127.0, c.y2 as f32 / 127.0);
    p.line_segment([to_s(0.0, 0.0), h1], Stroke::new(1.0, theme::TEXT_DIM));
    p.line_segment([to_s(1.0, 1.0), h2], Stroke::new(1.0, theme::TEXT_DIM));
    p.circle_filled(h1, 5.0, theme::ACCENT);
    p.circle_filled(h2, 5.0, theme::ACCENT2);
    let resp = resp.on_hover_text(if *link { "Drag a handle to shape the curve (all channels) · right-click: copy / paste".to_string() } else { format!("Drag a handle to shape the {} curve · right-click: copy / paste", names[*sel]) });
    // the handle nearest the press, kept until release (nearest each frame swapped handles
    // when one crossed the other)
    let handle_id = ui.scope_id().with(id).with("curve_handle");
    if resp.drag_started() {
        begin = true;
        let o = ui.input(|i| i.pointer.press_origin()).unwrap_or(h1);
        ui.data_mut(|d| d.insert_temp(handle_id, (o - h1).length() < (o - h2).length()));
    }
    if resp.dragged() {
        if let Some(mp) = resp.interact_pointer_pos() {
            let x = ((mp.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
            let y = ((rect.bottom() - mp.y) / rect.height()).clamp(0.0, 1.0);
            let first = ui.data(|d| d.get_temp::<bool>(handle_id)).unwrap_or((mp - h1).length() < (mp - h2).length());
            let (xv, yv) = ((x * 127.0).round() as u8, (y * 127.0).round() as u8);
            let mut cc = curves[*sel];
            if first {
                cc.x1 = xv;
                cc.y1 = yv;
            } else {
                cc.x2 = xv;
                cc.y2 = yv;
            }
            set(curves, *sel, *link, cc);
        }
    }
    // right-click: copy / paste a curve (shared between the bone and camera editors)
    let clip_id = egui::Id::NULL.with("hanabi_curve_clip");
    resp.context_menu(|ui| {
        let src = curves[*sel];
        if ui.button("Copy curve").on_hover_text(if *link { "The curve shown (all channels share it)".to_string() } else { format!("The {} curve", names[*sel]) }).clicked() {
            ui.ctx().data_mut(|d| d.insert_temp(clip_id, [src.x1, src.y1, src.x2, src.y2]));
            ui.close();
        }
        let clip: Option<[u8; 4]> = ui.ctx().data(|d| d.get_temp(clip_id));
        let target = if *link { "all channels (they're linked)".to_string() } else { format!("the {} curve", names[*sel]) };
        if ui.add_enabled(clip.is_some(), egui::Button::new("Paste curve")).on_hover_text(format!("Into {target}")).on_disabled_hover_text("Copy a curve first").clicked() {
            if let Some([x1, y1, x2, y2]) = clip {
                set(curves, *sel, *link, Curve { x1, y1, x2, y2 });
                begin = true;
            }
            ui.close();
        }
        if ui.add_enabled(clip.is_some() && curves.len() > 1, egui::Button::new("Paste to all channels")).on_hover_text("Every channel of this key gets the copied curve").on_disabled_hover_text(if clip.is_some() { "This key has only one channel" } else { "Copy a curve first" }).clicked() {
            if let Some([x1, y1, x2, y2]) = clip {
                curves.iter_mut().for_each(|c| *c = Curve { x1, y1, x2, y2 });
                begin = true;
            }
            ui.close();
        }
    });
    // presets: their own row under the curve
    ui.add_space(theme::SP_2);
    ui.horizontal(|ui| {
        let current = curves[*sel];
        for (pn, c) in Curve::presets() {
            if curve_icon(ui, c, current == c, pn).clicked() {
                set(curves, *sel, *link, c);
                begin = true;
            }
        }
    });
    ui.checkbox(link, link_label).on_hover_text(link_tip);
    let changed = curves != before.as_slice();
    CurveEditOut { changed, begin: begin && changed }
}

/// A small button showing the shape of an easing curve (name in the tooltip).
pub fn curve_icon(ui: &mut egui::Ui, curve: Curve, selected: bool, name: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(30.0, 22.0), Sense::click());
    let p = ui.painter_at(rect);
    let hot = resp.hovered();
    let fill = if selected { theme::ACCENT.linear_multiply(0.45) } else if hot { theme::BG3 } else { theme::BG2 };
    p.rect_filled(rect, theme::R_SM, fill);
    p.rect_stroke(rect, theme::R_SM, Stroke::new(1.0, if selected { theme::ACCENT } else { theme::BG3 }), egui::StrokeKind::Inside);
    let r = rect.shrink2(vec2(6.0, 4.0));
    let pts: Vec<egui::Pos2> = (0..=16)
        .map(|i| {
            let x = i as f32 / 16.0;
            let y = curve.eval(x).clamp(-0.1, 1.1);
            pos2(r.left() + x * r.width(), r.bottom() - y * r.height())
        })
        .collect();
    p.add(egui::Shape::line(pts, Stroke::new(1.8, if selected { theme::TEXT_HI } else { theme::KEY })));
    resp.on_hover_text(name)
}

/// One menu option for a curve: its shape and its name together in a single button.
pub fn curve_choice(ui: &mut egui::Ui, curve: Curve, selected: bool, name: &str) -> egui::Response {
    let w = ui.available_width().max(130.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 26.0), Sense::click());
    let p = ui.painter_at(rect);
    let hot = resp.hovered();
    let fill = if selected { theme::ACCENT.linear_multiply(0.55) } else if hot { theme::BG3 } else { Color32::TRANSPARENT };
    p.rect_filled(rect, theme::R_MD, fill);
    if selected || hot {
        p.rect_stroke(rect, theme::R_MD, Stroke::new(1.0, if selected { theme::ACCENT } else { theme::BG3 }), egui::StrokeKind::Inside);
    }
    // the curve's shape on the left
    let icon = Rect::from_min_size(rect.min + vec2(6.0, 4.0), vec2(26.0, 18.0));
    let r = icon.shrink2(vec2(3.0, 3.0));
    let pts: Vec<egui::Pos2> = (0..=16)
        .map(|i| {
            let x = i as f32 / 16.0;
            let y = curve.eval(x).clamp(-0.1, 1.1);
            pos2(r.left() + x * r.width(), r.bottom() - y * r.height())
        })
        .collect();
    p.add(egui::Shape::line(pts, Stroke::new(1.8, if selected { theme::TEXT_HI } else { theme::KEY })));
    p.text(pos2(icon.right() + 8.0, rect.center().y), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(theme::TEXT_MD), if selected { theme::TEXT_HI } else { theme::TEXT });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn clone_clip(k: &KeyClip) -> KeyClip {
    match k {
        KeyClip::Bone(b) => KeyClip::Bone(b.clone()),
        KeyClip::Morph(b) => KeyClip::Morph(b.clone()),
        KeyClip::Camera(b) => KeyClip::Camera(b.clone()),
        KeyClip::Light(b) => KeyClip::Light(b.clone()),
    }
}

/// The key that switches the right panel to full height and back (Animation page).
pub const FULL_HEIGHT_KEY: &str = "F";

/// Whether `p` is on the line between the timeline and the right panel: the panel's left edge
/// beside the timeline when it's full height, else the timeline's top edge under the panel.
pub fn on_timeline_panel_line(full: bool, p: egui::Pos2, timeline: Rect, panel: Rect) -> bool {
    const NEAR: f32 = 8.0;
    if full {
        p.y >= timeline.top() && p.y <= timeline.bottom() && (p.x - panel.left()).abs() <= NEAR
    } else {
        p.x >= panel.left() && p.x <= panel.right() && (p.y - timeline.top()).abs() <= NEAR
    }
}

/// The background kinds offered in Stage → Background.
const BACKDROP_KINDS: [crate::backdrop::BgKind; 3] = [crate::backdrop::BgKind::Colour, crate::backdrop::BgKind::Picture, crate::backdrop::BgKind::Video];

/// "Fit: Fill / Fit / Stretch" for a background picture or video.
fn fit_row(ui: &mut egui::Ui, fit: &mut crate::backdrop::BgFit, default: crate::backdrop::BgFit) {
    use crate::backdrop::BgFit;
    ui.horizontal(|ui| {
        if theme::reset_name(ui, "Fit", theme::LABEL_COL, *fit != default, default.name()) {
            *fit = default;
        }
        let items: Vec<(&str, &str, bool)> = BgFit::ALL.iter().map(|f| (f.name(), f.tip(), *fit == *f)).collect();
        if let Some(i) = theme::chips(ui, &items) {
            *fit = BgFit::ALL[i];
        }
    });
}

#[cfg(test)]
mod pose_tab_tests {
    #[test]
    fn every_former_display_item_is_in_the_view_menu_and_the_toolbar_keeps_three_toggles() {
        // If this fails, something the old Display… menu showed can't be reached any more
        // (it moved to View), the Display… button came back, or a toolbar toggle and its View
        // item / shortcut went out of step.
        let app = include_str!("../app.rs");
        let view = &app[app.find("ui.menu_button(\"View\"").unwrap()..app.find("ui.menu_button(\"Help\"").unwrap()];
        for (field, what) in [
            ("show_physics_bones", "physics bones"),
            ("show_bones", "bones"),
            ("show_rigid", "physics shapes"),
            ("self_shadow", "self shadow"),
            ("ground_shadow", "ground shadow"),
            ("edges", "outlines"),
            ("show_floor", "floor"),
            ("show_grid", "grid"),
            ("msaa", "anti-aliasing"),
        ] {
            assert!(view.contains(&format!("st.{field}")), "View menu lacks {what}");
        }
        assert!(view.contains("self.physics_choice(ui)"), "View menu lacks the Physics choice");
        for item in ["Bones  (H)", "Floor & grid  (Shift+G)", "(Shift+P)", "Effects in viewport  (E)"] {
            assert!(view.contains(item), "View menu item {item}");
        }
        let me = include_str!("anim.rs");
        assert!(!me.contains("\"Display…\""), "the Display… button is back");
        assert!(me.contains("icons::BONE, \"Bones: show/hide the bone dots in the view · H\""));
        assert!(me.contains("Shift+G\", self.floor_grid_on())") && me.contains("Shift+P\", self.phys_overlay_on())"));
        for k in ["H", "Shift+G", "Shift+P", "E"] {
            assert!(crate::app::SHORTCUTS.iter().any(|(s, _)| *s == k), "shortcut {k} not listed");
        }
    }

    #[test]
    fn the_pose_tab_starts_with_its_own_header_and_attach_comes_after_the_values() {
        // If this fails, the Key / Reset / Copy grid sits under the ATTACH header again (it
        // looked like part of Attach): Pose header first, Attach after values + Interpolation.
        let me = include_str!("anim.rs");
        let header = &me[me.find("pub fn model_header").unwrap()..me.find("fn attach_section").unwrap()];
        assert!(!header.contains("model.attach"), "Attach is back in the header above every tab");
        let pose = &me[me.find("pub fn pose_tab").unwrap()..me.find("fn pose_actions").unwrap()];
        let (h, a, c, at) = (pose.find("theme::section(ui, \"Pose\")").unwrap(), pose.find("self.pose_actions(").unwrap(), pose.find("self.curve_editor(").unwrap(), pose.rfind("self.attach_section(").unwrap());
        assert!(h < a && a < c && c < at);
    }

    /// The viewport toolbar drawn alone `width` points wide: the clickable rects on it, and
    /// (when there is a ⋯ button) the ones in its menu once opened.
    fn toolbar_widgets(width: f32) -> (Vec<egui::Rect>, Vec<egui::Rect>) {
        let ctx = egui::Context::default();
        let mut app = crate::selftest_tlperf::headless_app(&ctx);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 400.0));
        let mut run = |app: &mut crate::app::App, events: Vec<egui::Event>, t: f64| {
            let raw = egui::RawInput { screen_rect: Some(screen), events, time: Some(t), ..Default::default() };
            let _ = ctx.run_ui(raw, |ui| {
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| app.viewport_toolbar(ui, screen));
            });
            ctx.viewport(|v| v.prev_pass.widgets.layers().map(|(l, w)| (l.order, w.iter().filter(|x| x.sense.senses_click()).map(|x| x.rect).collect::<Vec<_>>())).collect::<Vec<_>>())
        };
        run(&mut app, vec![], 0.0);
        let layers = run(&mut app, vec![], 0.1);
        let bar: Vec<egui::Rect> = layers.iter().filter(|(o, _)| *o == egui::Order::Background).flat_map(|(_, w)| w.clone()).filter(|r| r.top() < super::TOOLBAR_H).collect();
        // the ⋯ button: the right-most of the left part, if the bar is narrow
        let more = bar.iter().filter(|r| r.width() <= super::TB_BUTTON + 0.5).copied().collect::<Vec<_>>();
        let menu = if width < 1000.0 {
            let m = more.iter().copied().filter(|r| r.center().x < width * 0.6).max_by(|a, b| a.left().total_cmp(&b.left())).unwrap();
            let p = m.center();
            run(&mut app, vec![egui::Event::PointerMoved(p)], 0.2);
            run(&mut app, vec![egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() }], 0.3);
            run(&mut app, vec![egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() }], 0.4);
            let l = run(&mut app, vec![], 0.5);
            // the buttons in it (not the menu's own area)
            l.iter().filter(|(o, _)| *o != egui::Order::Background).flat_map(|(_, w)| w.clone()).filter(|r| r.height() <= super::TB_BUTTON + 0.5).collect()
        } else {
            Vec::new()
        };
        (bar, menu)
    }

    #[test]
    fn the_viewport_toolbar_has_30px_buttons_and_loses_nothing_when_narrow() {
        // If this fails, the bar above the view went back to small buttons, or a narrow bar
        // (a 1280 px window) hides a tool instead of putting it in its ⋯ menu.
        // 14 tools on the left (gizmo 3, selection 3, onion + path 2, physics 3, effects /
        // bones / floor 3) and 8 on the right (4 view controls, 3 frame modes, Reset view)
        let (wide, menu) = toolbar_widgets(1500.0);
        assert!(menu.is_empty());
        assert_eq!(wide.len(), 22, "every tool on a wide bar: {wide:?}");
        for r in &wide {
            assert!(r.height() >= super::TB_BUTTON - 2.0, "a {}-px target", r.height());
            assert!(r.right() <= 1500.0 && r.bottom() <= super::TOOLBAR_H, "inside the bar: {r:?}");
        }
        let (narrow, menu) = toolbar_widgets(700.0);
        assert!(!menu.is_empty(), "a 700 px bar has a ⋯ menu");
        assert_eq!(narrow.len() - 1 + menu.len(), 22, "what doesn't fit is in the ⋯ menu ({} on the bar + ⋯, {} in the menu)", narrow.len() - 1, menu.len());
        assert!(narrow.iter().all(|r| r.right() <= 700.0), "nothing runs off the bar");
    }
}

/// An auto-key edit of the camera, the light or a prop (by id), waiting for its gesture to end.
#[derive(Clone, Debug)]
pub enum PendingKey {
    Camera(CameraKey),
    Light(LightKey),
    Prop(u64, crate::attach::PropKey),
}

impl PendingKey {
    fn frame(&self) -> u32 {
        match self {
            PendingKey::Camera(k) => k.frame,
            PendingKey::Light(k) => k.frame,
            PendingKey::Prop(_, k) => k.frame,
        }
    }

    fn same_target(&self, o: &PendingKey) -> bool {
        match (self, o) {
            (PendingKey::Prop(a, _), PendingKey::Prop(b, _)) => a == b,
            _ => std::mem::discriminant(self) == std::mem::discriminant(o),
        }
    }
}

/// The expression groups (PMX panel, title), in the order the tab and the timeline list them.
pub const MORPH_PANELS: [(u8, &str); 5] = [(1, "Eyebrows"), (2, "Eyes"), (3, "Mouth"), (4, "Other"), (0, "System")];

/// Expression names used more than once, with how many share each (in model order).
fn shared_morph_names(data: &crate::model::ModelData) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for (i, m) in data.morphs.iter().enumerate() {
        let n = data.morphs.iter().filter(|o| o.name == m.name).count();
        if n > 1 && !data.morphs[..i].iter().any(|o| o.name == m.name) {
            out.push((m.name.clone(), n));
        }
    }
    out
}

#[cfg(test)]
mod morph_tab_tests {
    use crate::app::App;
    use crate::motion::{MorphKey, TrackId};
    use egui::{Event, Modifiers, PointerButton, Pos2, Rect};

    /// The Expressions tab drawn on its own, with no window.
    struct Tab {
        ctx: egui::Context,
        time: f64,
    }

    impl Tab {
        fn frame(&mut self, app: &mut App, events: Vec<Event>) {
            self.time += 1.0 / 60.0;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(360.0, 600.0))), events, time: Some(self.time), ..Default::default() };
            let _ = self.ctx.run_ui(raw, |ui| {
                egui::CentralPanel::default().show(ui, |ui| app.morph_tab(ui, 0));
            });
        }
        fn button(&mut self, app: &mut App, p: Pos2, down: bool) {
            self.frame(app, vec![Event::PointerMoved(p), Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: down, modifiers: Modifiers::NONE }]);
        }
        fn click(&mut self, app: &mut App, p: Pos2) {
            self.button(app, p, true);
            self.button(app, p, false);
            self.time += 1.0;
            self.frame(app, Vec::new());
        }
        /// The one listed expression's row: key icon, slider, name (the slider's number sits between).
        fn row(&self) -> [Rect; 3] {
            let r: Vec<Rect> = self.ctx.viewport(|v| v.prev_pass.widgets.layers().flat_map(|(_, w)| w.iter()).filter(|w| w.sense.senses_click() || w.sense.senses_drag()).map(|w| w.rect).collect());
            let n = r.len();
            [r[n - 4], r[n - 3], r[n - 1]]
        }
    }

    /// An app with one model of 10 expressions; the tab lists only "morph03".
    fn setup() -> (App, Tab) {
        let ctx = egui::Context::default();
        let mut app = crate::selftest_tlperf::headless_app(&ctx);
        app.scene.add_model(crate::selftest_tlperf::model(5, 10));
        app.scene.selected = Some(0);
        app.morph_search = "morph03".into();
        let mut t = Tab { ctx, time: 0.0 };
        t.frame(&mut app, Vec::new());
        t.frame(&mut app, Vec::new());
        (app, t)
    }

    fn keys(app: &App) -> Vec<(u32, f32)> {
        app.scene.models[0].motion.morphs.get("morph03").map(|v| v.iter().map(|k| (k.frame, k.weight)).collect()).unwrap_or_default()
    }

    #[test]
    fn the_expression_key_icon_and_its_click_use_the_same_frame() {
        // If this fails, the key icon shows one frame's state but a click keys another (the
        // icon followed the key-state frame, the click the moving playhead).
        let (mut app, mut t) = setup();
        app.scene.models[0].motion.set_morph_key("morph03", MorphKey { frame: 50, weight: 0.3 });
        app.sel_keys = vec![(TrackId::Morph("morph03".into()), 50)];
        app.scene.frame = 100.0;
        t.frame(&mut app, Vec::new());
        let [key, _, _] = t.row();
        t.click(&mut app, key.center());
        assert_eq!(keys(&app).iter().map(|k| k.0).collect::<Vec<_>>(), vec![50, 100], "a selected key at 50 pulled the click away from the playhead");
        // playing: the icon holds the frame playback started at, and so does the click
        app.key_ui_frame = 50;
        app.scene.playing = true;
        app.scene.frame = 130.0;
        t.click(&mut app, key.center());
        assert_eq!(keys(&app).iter().map(|k| k.0).collect::<Vec<_>>(), vec![50, 100], "the click keyed a frame the icon wasn't showing");
    }

    #[test]
    fn an_auto_key_slider_drag_is_one_undo_step_and_keys_the_dragged_value() {
        // If this fails, an auto-key drag of an expression slider makes no undo step (or one
        // per mouse move), or keys a stale value instead of the one just set.
        let (mut app, mut t) = setup();
        app.auto_key = true;
        app.scene.frame = 20.0;
        let before = app.undo.len();
        let [_, slider, _] = t.row();
        let (a, b) = (slider.left_center() + egui::vec2(2.0, 0.0), slider.center());
        t.button(&mut app, a, true);
        for i in 1..=8 {
            t.frame(&mut app, vec![Event::PointerMoved(a + (b - a) * (i as f32 / 8.0))]);
        }
        t.button(&mut app, b, false);
        t.frame(&mut app, Vec::new());
        let k = keys(&app);
        assert_eq!(k.len(), 1, "keys: {k:?}");
        assert!(k[0].0 == 20 && (k[0].1 - app.scene.models[0].morph_weights[3]).abs() < 1e-6 && k[0].1 > 0.2, "keyed {k:?}, slider at {}", app.scene.models[0].morph_weights[3]);
        assert_eq!(app.undo.len(), before + 1, "a drag made {} undo steps", app.undo.len() - before);
        app.do_undo();
        assert!(keys(&app).is_empty(), "one Ctrl+Z left {:?}", keys(&app));
    }

    #[test]
    fn double_clicking_an_expression_name_with_auto_key_resets_and_keys_it_in_one_undo_step() {
        // If this fails, resetting an expression with auto key on doesn't key the 0 (or takes
        // two Ctrl+Z to undo).
        let (mut app, mut t) = setup();
        app.auto_key = true;
        app.scene.frame = 30.0;
        app.scene.models[0].motion.set_morph_key("morph03", MorphKey { frame: 30, weight: 0.8 });
        app.scene.models[0].morph_weights[3] = 0.8;
        t.frame(&mut app, Vec::new());
        let before = app.undo.len();
        let [_, _, name] = t.row();
        t.button(&mut app, name.center(), true);
        t.button(&mut app, name.center(), false);
        t.button(&mut app, name.center(), true);
        t.button(&mut app, name.center(), false);
        t.frame(&mut app, Vec::new());
        assert_eq!(keys(&app), vec![(30, 0.0)], "the reset wasn't keyed");
        assert_eq!(app.undo.len(), before + 1);
        app.do_undo();
        assert_eq!(keys(&app), vec![(30, 0.8)], "one Ctrl+Z didn't bring the key back");
    }

    #[test]
    fn a_long_expression_list_draws_only_the_rows_in_sight() {
        // If this fails, the Expressions tab lays out every expression each frame again (a
        // model with hundreds made it several times slower to draw than the Pose tab).
        let ctx = egui::Context::default();
        let mut app = crate::selftest_tlperf::headless_app(&ctx);
        app.scene.add_model(crate::selftest_tlperf::model(5, 300));
        app.scene.selected = Some(0);
        let mut content = 0.0;
        for i in 0..3 {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(360.0, 600.0))), time: Some(i as f64), ..Default::default() };
            let _ = ctx.run_ui(raw, |ui| {
                egui::CentralPanel::default().show(ui, |ui| content = egui::ScrollArea::vertical().show(ui, |ui| app.morph_tab(ui, 0)).content_size.y);
            });
        }
        let drawn = ctx.viewport(|v| v.prev_pass.widgets.layers().flat_map(|(_, w)| w.iter()).filter(|w| w.sense.senses_drag()).count());
        assert!(drawn < 40, "{drawn} sliders drawn for a 600 px tall panel");
        assert!(content > 300.0 * 26.0, "the list is {content} px tall: the scrollbar no longer covers all 300");
    }

    #[test]
    fn expressions_sharing_a_name_are_warned_about_once_per_model() {
        // If this fails, a model with two expressions of the same name (whose keys are shared,
        // since keys are stored by name) says nothing, or says it every frame.
        let (mut app, mut t) = setup();
        assert!(!app.status.contains("share the name"), "warned for a model with no shared names: {}", app.status);
        let mut d = crate::selftest_tlperf::model(5, 4);
        for i in [1, 3] {
            d.morphs[i].name = "あ".into();
        }
        assert_eq!(super::shared_morph_names(&d), vec![("あ".to_string(), 2)]);
        app.scene.models.clear();
        app.scene.add_model(d);
        app.morph_search.clear();
        t.frame(&mut app, Vec::new());
        assert_eq!(app.status, "2 expressions share the name あ; their keys are shared");
        app.set_status("something else");
        t.frame(&mut app, Vec::new());
        assert_eq!(app.status, "something else", "warned twice for one model");
    }
}

/// A typed number as people write it: no trailing zeros, a real minus sign ("−30", "12.5").
fn short_num(v: f32) -> String {
    let s = format!("{:.2}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.replace('-', "−") }
}
