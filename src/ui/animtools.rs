//! Professional animation tools: multi-bone selection, pose resets, multiplying and offsetting
//! the pose or keys of the selected bones, and timing tools (insert / delete frames, stretch,
//! reverse). The Tools tab of the Animation workspace is drawn here too.

use crate::app::App;
use crate::motion::*;
use crate::ui::theme;
use egui::vec2;
use glam::{Quat, Vec3};
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SelOp {
    All,
    None,
    Invert,
    Mirror,
    Children,
    Parent,
    Group,
    Keyed,
}

/// Which keys a transform tool changes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// The pose at the playhead (as an unregistered edit, like posing by hand).
    Pose,
    /// Keys in the timeline's play range.
    Range,
    /// Every key of the bone.
    All,
}

/// What Multiply & offset changes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum XTarget {
    Bones,
    Camera,
    Expressions,
}

/// Settings of the Tools tab (kept between frames).
pub struct ToolParams {
    pub scope: Scope,
    /// Multiply & offset: bones, the camera or expressions.
    pub target: XTarget,
    pub dist_mul: f32,
    pub fov_mul: f32,
    pub weight_mul: f32,
    /// Expressions: every one (else only the selected one).
    pub all_morphs: bool,
    pub pos_mul: Vec3,
    pub rot_mul: f32,
    pub pos_add: Vec3,
    pub rot_add: Vec3,
    pub frames: u32,
    pub stretch: f32,
    pub with_camera: bool,
    pub only_selected: bool,
}

impl Default for ToolParams {
    fn default() -> Self {
        Self { scope: Scope::Pose, target: XTarget::Bones, dist_mul: 1.0, fov_mul: 1.0, weight_mul: 1.0, all_morphs: false, pos_mul: Vec3::ONE, rot_mul: 1.0, pos_add: Vec3::ZERO, rot_add: Vec3::ZERO, frames: 10, stretch: 1.0, with_camera: false, only_selected: false }
    }
}

/// Change the frame of every key in a track with `f` (None removes the key), keeping it sorted.
/// Before reversing frames a..=b of a track (sorted by frame): a key's curve shapes the move
/// into it, so key i takes old key i+1's curves played backwards, and the key that becomes
/// first takes the old first key's.
fn reverse_curves<T, const N: usize>(v: &mut [T], a: u32, b: u32, frame: impl Fn(&T) -> u32, curves: impl Fn(&mut T) -> &mut [Curve; N]) {
    let idx: Vec<usize> = (0..v.len()).filter(|&i| (a..=b).contains(&frame(&v[i]))).collect();
    let old: Vec<[Curve; N]> = idx.iter().map(|&i| *curves(&mut v[i])).collect();
    for (j, &i) in idx.iter().enumerate() {
        *curves(&mut v[i]) = old.get(j + 1).map_or(old[0], |c| c.map(Curve::reversed));
    }
}

fn remap<T>(v: &mut Vec<T>, get: impl Fn(&T) -> u32, set: impl Fn(&mut T, u32), f: &impl Fn(u32) -> Option<u32>) {
    let mut out: Vec<T> = Vec::with_capacity(v.len());
    for mut k in v.drain(..) {
        if let Some(nf) = f(get(&k)) {
            set(&mut k, nf);
            out.push(k);
        }
    }
    out.sort_by_key(|k| get(k));
    // Two keys landing on one frame: keep the later one.
    let mut dedup: Vec<T> = Vec::with_capacity(out.len());
    for k in out {
        if dedup.last().map(|l| get(l) == get(&k)).unwrap_or(false) {
            dedup.pop();
        }
        dedup.push(k);
    }
    *v = dedup;
}

impl App {
    /// The model whose bones are being edited.
    pub fn anim_model(&self) -> Option<usize> {
        self.scene.selected.filter(|&i| i < self.scene.models.len() && !self.scene.models[i].is_accessory())
    }

    /// Every selected bone (the active one first).
    pub fn selected_bones(&self) -> Vec<usize> {
        let Some(mi) = self.anim_model() else { return Vec::new() };
        let m = &self.scene.models[mi];
        let n = m.data.bones.len();
        let mut v: Vec<usize> = self.sel_bone.into_iter().filter(|&b| b < n).collect();
        if self.sel_bones.0 == m.id {
            for &b in &self.sel_bones.1 {
                if b < n && !v.contains(&b) {
                    v.push(b);
                }
            }
        }
        v
    }

    pub fn is_bone_selected(&self, mi: usize, b: usize) -> bool {
        self.sel_bone == Some(b) || (self.scene.models.get(mi).map(|m| m.id) == Some(self.sel_bones.0) && self.sel_bones.1.contains(&b))
    }

    fn set_selection(&mut self, mi: usize, bones: BTreeSet<usize>, active: Option<usize>) {
        let id = self.scene.models[mi].id;
        let active = active.filter(|b| bones.contains(b)).or_else(|| bones.iter().next().copied());
        self.sel_bone = active;
        self.sel_bones = (id, bones);
        self.sel_camera = false;
        self.sel_audio = false;
        if active.is_some() {
            self.sel_morph = None;
        }
    }

    /// Click on a bone: plain click selects only it, Ctrl toggles it, Shift adds it.
    pub fn click_bone(&mut self, bi: usize, mods: egui::Modifiers) {
        let Some(mi) = self.anim_model() else { return };
        let mut set: BTreeSet<usize> = if mods.command || mods.shift { self.selected_bones().into_iter().collect() } else { BTreeSet::new() };
        if mods.command && set.contains(&bi) {
            set.remove(&bi);
            let active = if self.sel_bone == Some(bi) { set.iter().next().copied() } else { self.sel_bone };
            self.set_selection(mi, set, active);
        } else {
            set.insert(bi);
            self.set_selection(mi, set, Some(bi));
        }
    }

    /// Bones a person would normally pose (shown, operable, not moved by physics).
    fn posable(&self, mi: usize) -> Vec<usize> {
        let m = &self.scene.models[mi];
        (0..m.data.bones.len())
            .filter(|&i| {
                let b = &m.data.bones[i];
                b.visible && b.operable && (b.rotatable || b.movable) && (self.scene.stage.show_physics_bones || !m.physics_bones.get(i).copied().unwrap_or(false))
            })
            .collect()
    }

    pub fn select_op(&mut self, op: SelOp) {
        let Some(mi) = self.anim_model() else { return };
        let cur: BTreeSet<usize> = self.selected_bones().into_iter().collect();
        let d = self.scene.models[mi].data.clone();
        let frame = self.scene.frame.round() as u32;
        let new: BTreeSet<usize> = match op {
            SelOp::All => self.posable(mi).into_iter().collect(),
            SelOp::None => BTreeSet::new(),
            SelOp::Invert => self.posable(mi).into_iter().filter(|b| !cur.contains(b)).collect(),
            SelOp::Mirror => {
                let mut s = cur.clone();
                for &b in &cur {
                    if let Some(i) = crate::model::mirror_name(&d.bones[b].name).and_then(|n| d.bone_index(&n)) {
                        s.insert(i);
                    }
                }
                s
            }
            SelOp::Children => {
                let mut s = cur.clone();
                let mut grew = true;
                while grew {
                    grew = false;
                    for (i, b) in d.bones.iter().enumerate() {
                        if b.parent >= 0 && s.contains(&(b.parent as usize)) && !s.contains(&i) && b.operable {
                            s.insert(i);
                            grew = true;
                        }
                    }
                }
                s
            }
            SelOp::Parent => {
                let mut s = cur.clone();
                for &b in &cur {
                    let p = d.bones[b].parent;
                    if p >= 0 {
                        s.insert(p as usize);
                    }
                }
                s
            }
            SelOp::Group => {
                let mut s = cur.clone();
                if let Some(a) = self.sel_bone {
                    for fr in &d.frames {
                        if fr.items.iter().any(|&(m, i)| !m && i == a as i32) {
                            s.extend(fr.items.iter().filter(|(m, i)| !*m && *i >= 0).map(|(_, i)| *i as usize));
                        }
                    }
                }
                s
            }
            SelOp::Keyed => {
                let m = &self.scene.models[mi];
                (0..d.bones.len()).filter(|&i| m.motion.bone_key_at(&d.bones[i].name, frame)).collect()
            }
        };
        let active = self.sel_bone.filter(|b| new.contains(b));
        let n = new.len();
        self.set_selection(mi, new, active);
        self.set_status(format!("{n} bone(s) selected"));
    }

    /// Reset the position and/or rotation of the selected bones (as an unregistered edit).
    pub fn reset_selected(&mut self, pos: bool, rot: bool) {
        let Some(mi) = self.anim_model() else { return };
        let bones = self.selected_bones();
        if bones.is_empty() {
            return;
        }
        let frame = self.scene.frame.round() as u32;
        let curves = [self.default_curve; 4];
        let auto = self.auto_key;
        self.checkpoint();
        let m = &mut self.scene.models[mi];
        for &b in &bones {
            let (p, r) = m.bone_pose(b);
            let np = if pos { Vec3::ZERO } else { p };
            let nr = if rot { Quat::IDENTITY } else { r };
            m.pose_edit.insert(b, (np, nr));
            m.skel.states[b].anim_pos = np;
            m.skel.states[b].anim_rot = nr;
            if auto {
                m.register_bone_key(b, frame, curves);
            }
        }
        let what = match (pos, rot) {
            (true, true) => "position and rotation",
            (true, false) => "position",
            _ => "rotation",
        };
        let note = self.keyed_note(bones.len());
        self.set_status(format!("Reset the {what} of {} bone(s){note}", bones.len()));
    }

    /// Multiply and offset the position/rotation of the selected bones, on the pose or on keys.
    pub fn transform_selected(&mut self) {
        let Some(mi) = self.anim_model() else { return };
        let bones = self.selected_bones();
        if bones.is_empty() {
            self.set_error("Select one or more bones first");
            return;
        }
        let t = &self.tool;
        let (pm, rm, pa, ra, scope) = (t.pos_mul, t.rot_mul, t.pos_add, t.rot_add, t.scope);
        let f = |p: Vec3, r: Quat| -> (Vec3, Quat) {
            // the same turn written the short way (w < 0 would scale the long way round)
            let r = if r.w < 0.0 { -r } else { r };
            let (axis, angle) = r.normalize().to_axis_angle();
            let r2 = if axis.is_finite() && angle.abs() > 1e-6 { Quat::from_axis_angle(axis, angle * rm) } else { r };
            (p * pm + pa, (r2 * quat_from_euler_deg(ra)).normalize())
        };
        let (a, b) = (self.scene.play_start, self.scene.play_end);
        let frame = self.scene.frame.round() as u32;
        self.checkpoint();
        let m = &mut self.scene.models[mi];
        let mut n = 0;
        match scope {
            Scope::Pose => {
                for &bi in &bones {
                    let (p, r) = m.bone_pose(bi);
                    let (np, nr) = f(p, r);
                    m.pose_edit.insert(bi, (np, nr));
                    n += 1;
                }
                if self.auto_key {
                    let curves = [self.default_curve; 4];
                    let m = &mut self.scene.models[mi];
                    for &bi in &bones {
                        m.register_bone_key(bi, frame, curves);
                    }
                }
            }
            Scope::Range | Scope::All => {
                for &bi in &bones {
                    let name = m.data.bones[bi].name.clone();
                    if let Some(v) = m.motion.bones.get_mut(&name) {
                        for k in v.iter_mut().filter(|k| scope == Scope::All || (k.frame >= a && k.frame <= b)) {
                            let (np, nr) = f(k.pos, k.rot);
                            k.pos = np;
                            k.rot = nr;
                            n += 1;
                        }
                    }
                }
            }
        }
        self.set_status(match scope {
            Scope::Pose => format!("Changed the pose of {n} bone(s){}", self.keyed_note(n)),
            _ => format!("Changed {n} key(s) on {} bone(s)", bones.len()),
        });
    }

    /// The camera's Multiply & offset values.
    fn cam_xform(&self) -> crate::tools::CamXform {
        let t = &self.tool;
        crate::tools::CamXform { pos_mul: t.pos_mul, pos_add: t.pos_add, rot_mul: t.rot_mul, rot_add_deg: t.rot_add, dist_mul: t.dist_mul, fov_mul: t.fov_mul }
    }

    /// The expressions Multiply & offset changes: the selected one, or all (indices).
    fn xform_morphs(&self, mi: usize) -> Vec<usize> {
        let n = self.scene.models.get(mi).map_or(0, |m| m.data.morphs.len());
        match self.sel_morph.filter(|&k| k < n && !self.tool.all_morphs) {
            Some(k) => vec![k],
            None => (0..n).collect(),
        }
    }

    /// Multiply & offset the camera (MMD's multiply camera frame): the view now, the keys in
    /// the play range, or every key.
    pub fn transform_camera(&mut self) {
        let x = self.cam_xform();
        let (a, b) = (self.scene.play_start, self.scene.play_end);
        // the view now: its undo step comes with the edit (auto_key_objects), keyed there with
        // Auto key
        let auto = self.tool.scope == Scope::Pose && self.camera_auto_keys();
        if self.tool.scope != Scope::Pose {
            self.checkpoint();
        }
        match self.tool.scope {
            Scope::Pose => {
                let c = &mut self.scene.camera;
                x.apply(&mut c.target, &mut c.rot, &mut c.distance, &mut c.fov);
                self.scene.camera_edited = true;
                self.set_status(if auto { format!("Changed the camera view{}", self.keyed_note(1)) } else { "Changed the camera view — press Enter on the camera to key it".into() });
            }
            s => {
                let range = (s == Scope::Range).then_some((a, b));
                let n = crate::tools::multiply_camera_keys(&mut self.scene.camera_motion.camera, &x, range);
                self.scene.mods_check = true;
                self.set_status(format!("Changed {n} camera key(s)"));
            }
        }
    }

    /// Multiply the weight of the selected expression (or all of them), within 0..1 (MMD's
    /// multiply of facial expression).
    pub fn transform_morphs(&mut self) {
        let Some(mi) = self.anim_model() else { return };
        let idx = self.xform_morphs(mi);
        if idx.is_empty() {
            self.set_error("This model has no expressions");
            return;
        }
        let mul = self.tool.weight_mul;
        let (a, b) = (self.scene.play_start, self.scene.play_end);
        let frame = self.scene.frame.round().max(0.0) as u32;
        self.checkpoint();
        let m = &mut self.scene.models[mi];
        match self.tool.scope {
            Scope::Pose => {
                for &k in &idx {
                    let w = (m.morph_weights.get(k).copied().unwrap_or(0.0) * mul).clamp(0.0, 1.0);
                    m.morph_edit.insert(k, w);
                    if let Some(x) = m.morph_weights.get_mut(k) {
                        *x = w;
                    }
                }
                if self.auto_key {
                    for &k in &idx {
                        m.register_morph_key(k, frame);
                    }
                }
                let note = self.keyed_note(idx.len());
                self.set_status(format!("Changed {} expression(s) ×{mul}{note}", idx.len()));
            }
            s => {
                let names: Vec<String> = idx.iter().map(|&k| m.data.morphs[k].name.clone()).collect();
                let n = crate::tools::multiply_morph_keys(&mut m.motion, &names, mul, (s == Scope::Range).then_some((a, b)));
                self.scene.mods_check = true;
                self.set_status(format!("Changed {n} expression key(s) ×{mul}"));
            }
        }
    }

    /// The Multiply & offset card: bones (the selected ones), the camera or expressions.
    /// `camera_only`: in the camera's Tools tab.
    pub fn multiply_card(&mut self, ui: &mut egui::Ui, camera_only: bool) {
        use crate::ui::icons as ic;
        if !self.fold(ui, "tools.xform", "Multiply & offset", None, false) {
            return;
        }
        let mi = self.anim_model();
        let camera_only = camera_only || mi.is_none();
        let nsel = self.selected_bones().len();
        let sel_morph = mi.and_then(|mi| self.sel_morph.and_then(|k| self.scene.models[mi].data.morphs.get(k)).map(|m| m.name.clone()));
        let n_morphs = mi.map_or(0, |mi| self.scene.models[mi].data.morphs.len());
        theme::card(ui, |ui| {
            ui.set_width(ui.available_width());
            let (pa, pb) = (self.scene.play_start, self.scene.play_end);
            if !camera_only {
                // what it applies to: the whole width, so the names fit
                let t = &mut self.tool;
                ui.horizontal(|ui| {
                    if let Some(i) = theme::chips(ui, &[
                        ("Bones", "Applies to the selected bones", t.target == XTarget::Bones),
                        ("Camera", "Applies to the camera (MMD's multiply camera frame)", t.target == XTarget::Camera),
                        ("Expressions", "Applies to expression weights (MMD's multiply of facial expression)", t.target == XTarget::Expressions),
                    ]) {
                        t.target = [XTarget::Bones, XTarget::Camera, XTarget::Expressions][i];
                    }
                });
            }
            let target = if camera_only { XTarget::Camera } else { self.tool.target };
            let what = match target {
                XTarget::Bones => "the selected bones",
                XTarget::Camera => "the camera",
                XTarget::Expressions => "the expressions",
            };
            theme::labelled_row(ui, "Keys", &format!("What of {what} changes"), |ui| {
                let t = &mut self.tool;
                if let Some(i) = theme::chips(ui, &[
                    ("Pose", "The pose here, at the playhead (press Enter to key it)", t.scope == Scope::Pose),
                    ("Range", &format!("The keys in the play range, frame {pa} to {pb}"), t.scope == Scope::Range),
                    ("All keys", "Every key", t.scope == Scope::All),
                ]) {
                    t.scope = [Scope::Pose, Scope::Range, Scope::All][i];
                }
            });
            if target == XTarget::Expressions {
                theme::labelled_row(ui, "Expressions", "Which expressions change (pick one in the Expressions tab)", |ui| {
                    let t = &mut self.tool;
                    let one = sel_morph.clone().map(|n| format!("Selected: {n}"));
                    let mut items: Vec<(&str, &str, bool)> = Vec::new();
                    if let Some(o) = one.as_deref() {
                        items.push((o, "Only the expression selected in the Expressions tab", !t.all_morphs));
                    }
                    items.push(("All", "Every expression of the model", t.all_morphs || one.is_none()));
                    if let Some(i) = theme::chips(ui, &items) {
                        t.all_morphs = one.is_none() || i == 1;
                    }
                });
            }
            let mut fixes: Vec<crate::app::ValueFix> = Vec::new();
            let t = &mut self.tool;
            // the row names reset their row (double-click) and copy / paste it (right-click)
            egui::Grid::new("xform").num_columns(2).spacing(vec2(8.0, 4.0)).show(ui, |ui| {
                if target == XTarget::Expressions {
                    vlabel!(ui, fixes, "Weight ×", theme::LABEL_COL, t.weight_mul, 1.0, [] |a| Some(&mut a.tool.weight_mul));
                    theme::num(ui, egui::DragValue::new(&mut t.weight_mul).speed(0.01).range(0.0..=5.0).max_decimals(3)).on_hover_text("Scale the weights (e.g. 0.8 = the mouth opens 80 %); kept within 0–1");
                    ui.end_row();
                    return;
                }
                let moves = if target == XTarget::Camera { "the camera's look-at point moves" } else { "bones move" };
                vlabel!(ui, fixes, "Position ×", theme::LABEL_COL, t.pos_mul, Vec3::ONE, [] |a| Some(&mut a.tool.pos_mul));
                ui.horizontal(|ui| {
                    for k in 0..3 {
                        theme::num(ui, egui::DragValue::new(&mut t.pos_mul[k]).speed(0.01).range(-10.0..=10.0).max_decimals(3)).on_hover_text(format!("{}: scale how far {moves} (e.g. 0.5 = half the travel)", ["X", "Y", "Z"][k]));
                    }
                });
                ui.end_row();
                vlabel!(ui, fixes, "Rotation ×", theme::LABEL_COL, t.rot_mul, 1.0, [] |a| Some(&mut a.tool.rot_mul));
                theme::num(ui, egui::DragValue::new(&mut t.rot_mul).speed(0.01).range(-5.0..=5.0).max_decimals(3)).on_hover_text(if target == XTarget::Camera { "Scale the camera's angles" } else { "Scale how far bones turn (e.g. 1.2 = 20% bigger moves)" });
                ui.end_row();
                vlabel!(ui, fixes, "Position +", theme::LABEL_COL, t.pos_add, Vec3::ZERO, [] |a| Some(&mut a.tool.pos_add));
                ui.horizontal(|ui| {
                    for k in 0..3 {
                        theme::num(ui, egui::DragValue::new(&mut t.pos_add[k]).speed(0.02).max_decimals(3));
                    }
                });
                ui.end_row();
                vlabel!(ui, fixes, "Rotation + °", theme::LABEL_COL, t.rot_add, Vec3::ZERO, [] |a| Some(&mut a.tool.rot_add));
                ui.horizontal(|ui| {
                    for k in 0..3 {
                        theme::num(ui, egui::DragValue::new(&mut t.rot_add[k]).speed(0.5).max_decimals(2));
                    }
                });
                ui.end_row();
                if target == XTarget::Camera {
                    vlabel!(ui, fixes, "Distance ×", theme::LABEL_COL, t.dist_mul, 1.0, [] |a| Some(&mut a.tool.dist_mul));
                    theme::num(ui, egui::DragValue::new(&mut t.dist_mul).speed(0.01).range(0.01..=10.0).max_decimals(3)).on_hover_text("Scale the distance (e.g. 1.2 to fit a taller model)");
                    ui.end_row();
                    vlabel!(ui, fixes, "FOV ×", theme::LABEL_COL, t.fov_mul, 1.0, [] |a| Some(&mut a.tool.fov_mul));
                    theme::num(ui, egui::DragValue::new(&mut t.fov_mul).speed(0.01).range(0.05..=6.0).max_decimals(3)).on_hover_text("Scale the field of view (kept within 1–175°)");
                    ui.end_row();
                }
            });
            self.apply_value_fixes(fixes);
            let mut op = 0u8;
            let (can, tip) = match target {
                XTarget::Bones => (nsel > 0, "Apply to the selected bones"),
                XTarget::Camera => (true, "Apply to the camera"),
                XTarget::Expressions => (n_morphs > 0, "Apply to the expressions"),
            };
            theme::action_grid(ui, 2, |g| {
                if g.button(can, ic::CHECK, "Apply", tip).clicked() {
                    op = 1;
                }
                if g.button(true, ic::CLOSE, "Clear", "Back to ×1 and +0").clicked() {
                    op = 2;
                }
            });
            match op {
                1 => match target {
                    XTarget::Bones => self.transform_selected(),
                    XTarget::Camera => self.transform_camera(),
                    XTarget::Expressions => self.transform_morphs(),
                },
                2 => {
                    let (s, tg, all) = (self.tool.scope, self.tool.target, self.tool.all_morphs);
                    let (frames, stretch, wc, os) = (self.tool.frames, self.tool.stretch, self.tool.with_camera, self.tool.only_selected);
                    self.tool = Default::default();
                    (self.tool.scope, self.tool.target, self.tool.all_morphs) = (s, tg, all);
                    (self.tool.frames, self.tool.stretch, self.tool.with_camera, self.tool.only_selected) = (frames, stretch, wc, os);
                }
                _ => {}
            }
        });
    }

    /// Delete the keys of the selected bones at the playhead.
    pub fn delete_selected_bone_keys(&mut self) {
        let Some(mi) = self.anim_model() else { return };
        let bones = self.selected_bones();
        let frame = self.scene.frame.round() as u32;
        self.checkpoint();
        let m = &mut self.scene.models[mi];
        let mut n = 0;
        for bi in bones {
            let name = m.data.bones[bi].name.clone();
            n += m.motion.delete_key(&TrackId::Bone(name), frame) as usize;
        }
        self.set_status(format!("Deleted {n} key(s) at frame {frame}"));
    }

    /// Scale the timing of the selected timeline keys by `s` around frame `pivot` (the playhead):
    /// 2.0 spreads them twice as far apart, 0.5 squeezes them together. Uses the same remapping as
    /// the Stretch tool; a scaled key that lands on an unselected key replaces it.
    pub fn scale_selected_keys(&mut self, pivot: u32, s: f32) {
        if self.sel_keys.is_empty() || !s.is_finite() || s <= 0.0 || (s - 1.0).abs() < 1e-4 {
            return;
        }
        let p = pivot as f32;
        let map = move |f: u32| (p + (f as f32 - p) * s).round().max(0.0) as u32;
        let mut per: std::collections::HashMap<TrackId, std::collections::HashSet<u32>> = Default::default();
        for (t, f) in &self.sel_keys {
            per.entry(t.clone()).or_default().insert(*f);
        }
        self.checkpoint();
        let mi = self.scene.selected.filter(|&i| i < self.scene.models.len());
        for (t, frames) in &per {
            let targets: std::collections::HashSet<u32> = frames.iter().map(|&f| map(f)).collect();
            let f = |fr: u32| {
                if frames.contains(&fr) {
                    Some(map(fr))
                } else if targets.contains(&fr) {
                    None
                } else {
                    Some(fr)
                }
            };
            match t {
                TrackId::Bone(n) => {
                    if let Some(v) = mi.and_then(|mi| self.scene.models[mi].motion.bones.get_mut(n)) {
                        remap(v, |k| k.frame, |k, x| k.frame = x, &f);
                    }
                }
                TrackId::Morph(n) => {
                    if let Some(v) = mi.and_then(|mi| self.scene.models[mi].motion.morphs.get_mut(n)) {
                        remap(v, |k| k.frame, |k, x| k.frame = x, &f);
                    }
                }
                TrackId::Camera => remap(&mut self.scene.camera_motion.camera, |k| k.frame, |k, x| k.frame = x, &f),
                TrackId::Light => remap(&mut self.scene.camera_motion.light, |k| k.frame, |k, x| k.frame = x, &f),
                TrackId::Shadow => remap(&mut self.scene.camera_motion.shadow, |k| k.frame, |k, x| k.frame = x, &f),
                TrackId::Attach(id, b) => {
                    if let Some(tr) = self.scene.model_by_id(*id).and_then(|i| self.scene.models[i].attach_tracks.iter_mut().find(|t| t.bone == *b)) {
                        remap(&mut tr.keys, |k| k.frame, |k, x| k.frame = x, &f);
                    }
                }
                TrackId::Prop(id) => {
                    if let Some(i) = self.scene.model_by_id(*id) {
                        remap(&mut self.scene.models[i].prop_keys, |k| k.frame, |k, x| k.frame = x, &f);
                    }
                }
                TrackId::FxParam(..) | TrackId::LightParam(..) => self.param_keys_mut_each(t, |v| remap(v, |k| k.frame, |k, x| k.frame = x, &f)),
            }
        }
        let mut seen = std::collections::HashSet::new();
        let keys: Vec<(TrackId, u32)> = self.sel_keys.iter().map(|(t, f)| (t.clone(), map(*f))).filter(|k| seen.insert(k.clone())).collect();
        let merged = self.sel_keys.len() - keys.len();
        if let Some((at, af)) = self.active_key.clone() {
            self.active_key = Some((at, map(af)));
        }
        self.sel_keys = keys;
        self.scene.force_reset_physics();
        let extra = if merged > 0 { format!(" ({merged} landed on the same frame and merged)") } else { String::new() };
        self.set_status(format!("Scaled {} key(s) to {:.0} % around frame {pivot}{extra}", self.sel_keys.len(), s * 100.0));
    }

    /// Apply a frame remapping to the tracks the timing tools work on.
    pub fn retime(&mut self, label: &str, f: impl Fn(u32) -> Option<u32>) {
        self.retime_keys(label, f, None);
    }

    /// Play the keys in frames a..=b backwards, easing included.
    pub fn reverse_frames(&mut self, a: u32, b: u32, label: &str) {
        self.retime_keys(label, move |f| Some(if f >= a && f <= b { a + b - f } else { f }), Some((a, b)));
    }

    /// `rev`: the frames being reversed, whose keys' curves move to the reversed moves.
    fn retime_keys(&mut self, label: &str, f: impl Fn(u32) -> Option<u32>, rev: Option<(u32, u32)>) {
        let Some(mi) = self.anim_model() else { return };
        // a locked active layer stops it at once: moving only the other layers would pull them apart
        if self.layer_locked(mi, &[self.scene.models[mi].active_layer]) {
            return;
        }
        let only: Option<Vec<String>> = self.tool.only_selected.then(|| self.selected_bones().iter().map(|&b| self.scene.models[mi].data.bones[b].name.clone()).collect());
        let m = &self.scene.models[mi];
        // "Selected bones" off: every unlocked layer, so they stay in step with each other
        let layers: Vec<usize> = match only {
            Some(_) => vec![m.active_layer],
            None => (0..m.layers.len().max(1)).filter(|&li| li == m.active_layer || !m.layers.get(li).is_some_and(|l| l.lock)).collect(),
        };
        // look first: a change that moves no key makes no undo step
        let moves = |k: u32| f(k) != Some(k);
        let cam = &self.scene.camera_motion;
        let any = layers.iter().any(|&li| {
            let mo = m.layer_motion(li);
            mo.bones.iter().filter(|(n, _)| only.as_ref().is_none_or(|o| o.contains(n))).any(|(_, v)| v.iter().any(|k| moves(k.frame)))
                || only.is_none() && (mo.morphs.values().flatten().any(|k| moves(k.frame)) || mo.show_ik.iter().any(|k| moves(k.frame)))
        }) || self.tool.with_camera && (cam.camera.iter().any(|k| moves(k.frame)) || cam.light.iter().any(|k| moves(k.frame)) || cam.shadow.iter().any(|k| moves(k.frame)));
        if !any {
            self.set_status("No keys to move there");
            return;
        }
        self.checkpoint();
        let m = &mut self.scene.models[mi];
        for &li in &layers {
            let mo = m.layer_motion_mut(li);
            for (name, v) in mo.bones.iter_mut() {
                if only.as_ref().map(|o| o.contains(name)).unwrap_or(true) {
                    if let Some((a, b)) = rev {
                        reverse_curves(v, a, b, |k| k.frame, |k| &mut k.curves);
                    }
                    remap(v, |k| k.frame, |k, x| k.frame = x, &f);
                }
            }
            if only.is_none() {
                for v in mo.morphs.values_mut() {
                    remap(v, |k| k.frame, |k, x| k.frame = x, &f);
                }
                remap(&mut mo.show_ik, |k| k.frame, |k, x| k.frame = x, &f);
            }
        }
        if self.tool.with_camera {
            let c = &mut self.scene.camera_motion;
            if let Some((a, b)) = rev {
                reverse_curves(&mut c.camera, a, b, |k| k.frame, |k| &mut k.curves);
            }
            remap(&mut c.camera, |k| k.frame, |k, x| k.frame = x, &f);
            remap(&mut c.light, |k| k.frame, |k, x| k.frame = x, &f);
            remap(&mut c.shadow, |k| k.frame, |k, x| k.frame = x, &f);
        }
        self.scene.force_reset_physics();
        self.set_status(if layers.len() > 1 { format!("{label} · {} layers", layers.len()) } else { label.to_string() });
    }

    pub fn tools_panel(&mut self, ui: &mut egui::Ui) {
        let Some(mi) = self.anim_model() else {
            if theme::empty_state(ui, crate::ui::icons::MODEL, "No model selected · pick one in the Scene list", Some((crate::ui::icons::PLUS, "Add", "Add models, stages, props, dances, poses, cameras and songs · or drop files"))) {
                self.open_dialog();
            }
            return;
        };
        use crate::ui::icons as ic;
        // ── Timing (labelled rows; buttons in equal cells, so nothing wraps)
        if self.fold(ui, "tools.timing", "Timing", None, true) {
            theme::card(ui, |ui| {
                ui.set_width(ui.available_width());
                let ph = self.scene.frame.round() as u32;
                let (a, b) = (self.scene.play_start, self.scene.play_end);
                theme::labelled_row(ui, "Applies to", "Which keys the timing changes move (all bones when Selected bones is off)", |ui| {
                    match theme::chips(ui, &[
                        ("Selected bones", "Only the selected bones' keys (off: every bone)", self.tool.only_selected),
                        ("Camera & light", "Move the camera and light keys too", self.tool.with_camera),
                    ]) {
                        Some(0) => self.tool.only_selected = !self.tool.only_selected,
                        Some(1) => self.tool.with_camera = !self.tool.with_camera,
                        _ => {}
                    }
                });
                let n = self.tool.frames;
                let mut op = 0u8;
                theme::labelled_row(ui, "Frames", "How many frames to insert or delete at the playhead", |ui| {
                    theme::num(ui, egui::DragValue::new(&mut self.tool.frames).range(1..=10000)).on_hover_text("Frames to insert or delete");
                    theme::action_grid(ui, 2, |g| {
                        if g.button(true, ic::PLUS, "Insert", &format!("Insert {n} frames at the playhead (frame {ph}): every key at or after it moves later")).clicked() {
                            op = 1;
                        }
                        if g.button(true, ic::TRASH, "Delete", &format!("Delete {n} frames at the playhead (frame {ph}): their keys go and later keys move earlier")).clicked() {
                            op = 2;
                        }
                    });
                });
                match op {
                    1 => self.retime(&format!("Inserted {n} frames at {ph}"), move |f| Some(if f >= ph { f + n } else { f })),
                    2 => self.retime(&format!("Deleted {n} frames at {ph}"), move |f| if f < ph { Some(f) } else if f < ph + n { None } else { Some(f - n) }),
                    _ => {}
                }
                let mut fixes: Vec<crate::app::ValueFix> = Vec::new();
                let mut stretch = false;
                ui.horizontal(|ui| {
                    vlabel!(ui, fixes, "Stretch", theme::LABEL_COL, self.tool.stretch, 1.0, [] |a| Some(&mut a.tool.stretch));
                    theme::num(ui, egui::DragValue::new(&mut self.tool.stretch).speed(0.01).range(0.05..=20.0).prefix("× ").max_decimals(2)).on_hover_text("Slower (above 1) or faster (below 1)");
                    theme::action_grid(ui, 1, |g| {
                        stretch = g.button(b > a, ic::SCALE_TIME, &format!("Apply to {a}–{b}"), "Make the play range slower (×1 and up) or faster; later keys move to follow").clicked();
                    });
                });
                self.apply_value_fixes(fixes);
                if stretch {
                    let s = self.tool.stretch;
                    let shift = ((b - a) as f32 * (s - 1.0)).round() as i64;
                    self.retime(&format!("Stretched frames {a}–{b} ×{s}"), move |f| {
                        let nf = if f < a {
                            f as i64
                        } else if f <= b {
                            a as i64 + ((f - a) as f32 * s).round() as i64
                        } else {
                            f as i64 + shift
                        };
                        Some(nf.max(0) as u32)
                    });
                }
                let mut reverse = false;
                theme::labelled_row(ui, "Reverse", "Play the keys in the play range backwards", |ui| {
                    theme::action_grid(ui, 1, |g| {
                        reverse = g.button(b > a, ic::REVERSE, &format!("Reverse {a}–{b}"), "Play the keys in the play range backwards").clicked();
                    });
                });
                if reverse {
                    self.reverse_frames(a, b, &format!("Reversed frames {a}–{b}"));
                }
            });
        }
        // ── Multiply / offset
        self.multiply_card(ui, false);
        // ── In-between
        if self.fold(ui, "tools.tween", "In-between", None, false) {
            theme::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let mut t = self.tween_amount * 100.0;
                    if let Some(v) = theme::value_label(ui, "Breakdown", theme::LABEL_COL, t, 50.0) {
                        self.tween_amount = v / 100.0;
                        self.tween_selected(self.tween_amount, true);
                    }
                    let r = ui.add(crate::ui::theme::slider(&mut t, -50.0..=150.0).suffix(" %").fixed_decimals(0)).on_hover_text("0 % = the previous key's pose, 100 % = the next key's; outside overshoots or anticipates · keys at the playhead on release · hold B and drag in the view");
                    let begin = theme::edit_begins(ui, &r);
                    if r.changed() {
                        self.tween_amount = t / 100.0;
                        self.tween_selected(self.tween_amount, begin);
                    }
                });
            });
        }
        self.operations_card(ui, crate::ui::modifiers_ui::ModOwner::Model(mi));
    }

    /// In-between of the selected bones at the playhead (see Motion::tween_bone), keyed on the
    /// active layer. `begin` makes the undo step (a drag is one step).
    pub fn tween_selected(&mut self, t: f32, begin: bool) {
        let Some(mi) = self.anim_model() else { return };
        let frame = self.scene.frame.round().max(0.0) as u32;
        let bones = self.selected_bones();
        let names: Vec<String> = bones.iter().filter_map(|&b| self.scene.models[mi].data.bones.get(b).map(|b| b.name.clone())).collect();
        let poses: Vec<(String, (Vec3, Quat))> = names.iter().filter_map(|n| self.scene.models[mi].motion.tween_bone(n, frame, t).map(|p| (n.clone(), p))).collect();
        if poses.is_empty() {
            if begin {
                self.set_error("No key before and after the playhead on the selected bones (on this layer)");
            }
            return;
        }
        if begin {
            self.checkpoint();
        }
        let curves = [self.default_curve; 4];
        let m = &mut self.scene.models[mi];
        for (n, (p, r)) in &poses {
            m.motion.set_bone_key(n, crate::motion::BoneKey { frame, pos: *p, rot: *r, curves });
            if let Some(b) = m.data.bone_index(n) {
                m.pose_edit.remove(&b);
            }
        }
        self.scene.mods_check = true;
        self.set_status(format!("In-between {:.0}% on {} bone(s) at frame {frame}", t * 100.0, poses.len()));
    }
}
