//! The Hands tab: a Fist slider and per-finger Curl / Spread (and the thumb's Across palm)
//! for one or both hands, ready-made hand shapes, mirror to the other hand, and Key hands.
//! Sliders show the current pose when scrubbing, and edit the finger bones at the playhead
//! (on the active layer, with auto key or Key hands · Enter).

use crate::app::App;
use crate::hands::{presets, HandEdit, HandPose, HandRig, FINGERS};
use crate::ui::{icons, theme};
use egui::RichText;

impl App {
    /// The selected model's two hand rigs (worked out once per model).
    fn hand_rigs(&mut self, mi: usize) -> (Option<HandRig>, Option<HandRig>) {
        let id = self.scene.models[mi].id;
        if self.hand_rigs.as_ref().map(|r| r.0 != id).unwrap_or(true) {
            let d = &self.scene.models[mi].data;
            self.hand_rigs = Some((id, HandRig::find(d, true), HandRig::find(d, false)));
        }
        let r = self.hand_rigs.as_ref().unwrap();
        (r.1.clone(), r.2.clone())
    }

    fn read_hand(&self, mi: usize, rig: &HandRig) -> HandPose {
        let m = &self.scene.models[mi];
        HandPose::read(rig, |b| m.bone_pose(b).1)
    }

    /// Pose the finger bones `edit` touches, going from the amounts the hand shows now to
    /// `pose` (keyed at the playhead when auto key is on). Other finger bones keep their exact
    /// rotation.
    fn apply_hand(&mut self, mi: usize, rig: &HandRig, edit: HandEdit, pose: &HandPose) {
        let old = self.read_hand(mi, rig);
        let m = &self.scene.models[mi];
        for (bi, q) in edit.rotations(rig, &old, pose, |b| m.bone_pose(b).1) {
            let p = self.scene.models[mi].bone_pose(bi).0;
            self.edit_bone(mi, bi, p, q);
        }
    }

    /// Key the finger bones (both hands, or the side shown) at the playhead, and every other
    /// unkeyed change on the model (bones, expressions) like Enter elsewhere.
    pub fn key_hands(&mut self) {
        let Some(mi) = self.scene.selected.filter(|&i| i < self.scene.models.len()) else { return };
        let (l, r) = self.hand_rigs(mi);
        let sides: Vec<HandRig> = [l, r].into_iter().flatten().filter(|h| self.hands_both || h.left == self.hands_left).collect();
        if sides.is_empty() {
            return;
        }
        let frame = self.scene.frame.round() as u32;
        let curves = [self.default_curve; 4];
        self.checkpoint();
        let mut n = 0;
        let m = &mut self.scene.models[mi];
        for h in &sides {
            for b in h.all_bones() {
                m.register_bone_key(b, frame, curves);
                n += 1;
            }
        }
        // what's left unkeyed: other bones (the other hand too) and expressions
        let bones: Vec<usize> = m.pose_edit.keys().copied().filter(|&b| b < m.data.bones.len()).collect();
        let morphs: Vec<usize> = m.morph_edit.keys().copied().filter(|&i| i < m.data.morphs.len()).collect();
        for &b in &bones {
            m.register_bone_key(b, frame, curves);
        }
        for &i in &morphs {
            m.register_morph_key(i, frame);
        }
        let more = bones.len() + morphs.len();
        self.set_status(if more > 0 { format!("Keyed {n} finger bones and {more} other change(s) at frame {frame}") } else { format!("Keyed {n} finger bones at frame {frame}") });
    }

    pub fn hands_tab(&mut self, ui: &mut egui::Ui, mi: usize) {
        let (l, r) = self.hand_rigs(mi);
        if l.is_none() && r.is_none() {
            theme::empty_state(ui, icons::HAND, "No finger bones found on this model", None);
            return;
        }
        // which hand
        let both_ok = l.is_some() && r.is_some();
        let left_tip = if l.is_some() { "Edit the model's left hand (左)" } else { "This model has no left hand" };
        let right_tip = if r.is_some() { "Edit the model's right hand (右)" } else { "This model has no right hand" };
        let both_tip = if both_ok { "Both hands at once (the same shape, mirrored)" } else { "Needs both hands on the model" };
        let picked = ui.horizontal(|ui| {
            theme::chips(ui, &[
                ("Left hand", left_tip, !self.hands_both && self.hands_left),
                ("Right hand", right_tip, !self.hands_both && !self.hands_left),
                ("Both", both_tip, self.hands_both),
            ])
        });
        if let Some(i) = picked.inner {
            (self.hands_left, self.hands_both) = pick_hand(i, l.is_some(), r.is_some(), (self.hands_left, self.hands_both));
        }
        let main = if self.hands_both || self.hands_left { l.clone().or(r.clone()) } else { r.clone().or(l.clone()) };
        let Some(main) = main else { return };
        let other = if main.left { r.clone() } else { l.clone() };
        let cur = self.read_hand(mi, &main);
        let mut pose = cur;
        let mut changed = false;
        let mut begin = false;
        // which value moved: only its finger joints are written
        let mut edit = HandEdit::Whole;
        let mut track = |resp: egui::Response, changed: &mut bool, begin: &mut bool| {
            if resp.drag_started() || (resp.changed() && !resp.dragged()) {
                *begin = true;
            }
            *changed |= resp.changed();
        };
        // presets
        if self.fold(ui, "hands.presets", "Hand shapes", None, true) {
            theme::action_grid(ui, 3, |g| {
                for (name, tip, p) in presets() {
                    let resp = g.button(true, icons::HAND, name, tip);
                    if resp.clicked() {
                        pose = p;
                        edit = HandEdit::Whole;
                        changed = true;
                        begin = true;
                    }
                }
            });
            ui.horizontal(|ui| {
                let tip = if other.is_some() { "Give the other hand this hand's shape" } else { "This model has no other hand to mirror to" };
                if ui.add_enabled_ui(other.is_some(), |ui| theme::action_button(ui, icons::MIRROR, "Mirror to other hand", tip)).inner.clicked() {
                    if let Some(o) = &other {
                        self.checkpoint_if_auto_key();
                        let p = cur;
                        self.apply_hand(mi, o, HandEdit::Whole, &p);
                        self.set_status(format!("Mirrored the {} hand to the {}", if main.left { "left" } else { "right" }, if main.left { "right" } else { "left" }));
                    }
                }
                if crate::ui::icons::key_button(ui, "Key hands", Some("Enter"), "Key the finger bones at this frame, and any other unkeyed changes · Enter (in this tab)").clicked() {
                    self.key_hands();
                }
            });
        }
        // the sliders
        if self.fold(ui, "hands.fingers", "Fingers", None, true) {
            theme::card(ui, |ui| {
                ui.set_width(ui.available_width());
                let fist_now = (1..5).filter(|&f| main.has(f)).map(|f| cur.curl[f]).sum::<f32>() / (1..5).filter(|&f| main.has(f)).count().max(1) as f32;
                let mut fist = fist_now * 100.0;
                // names on the left like the other tabs, never "changed" pink (finger values
                // are hardly ever 0); a double-click still resets
                ui.horizontal(|ui| {
                    if theme::reset_name(ui, "Fist", theme::LABEL_COL, false, "0 % curl on the four fingers (the thumb and spread stay)") {
                        pose = pose.with_fist(0.0);
                        edit = HandEdit::Fist;
                        changed = true;
                        begin = true;
                    }
                    let resp = ui.add(crate::ui::theme::slider(&mut fist, 0.0..=100.0).suffix(" %").fixed_decimals(0)).on_hover_text("Curl the four fingers together (the thumb stays)");
                    track(resp.clone(), &mut changed, &mut begin);
                    if resp.changed() {
                        pose = pose.with_fist(fist / 100.0);
                        edit = HandEdit::Fist;
                    }
                });
                ui.add_space(theme::SP_3);
                for f in 0..5 {
                    if !main.has(f) {
                        continue;
                    }
                    ui.label(RichText::new(FINGERS[f]).size(theme::TEXT_SM).strong());
                    ui.horizontal(|ui| {
                        let mut c = pose.curl[f] * 100.0;
                        if theme::reset_name(ui, "Curl", theme::LABEL_COL, false, "0 %") {
                            pose.curl[f] = 0.0;
                            edit = HandEdit::Finger(f);
                            changed = true;
                            begin = true;
                        }
                        // −20 %: the tool bends fingers a little backwards too (a range that starts at 0 snapped
                        // such a value on the first touch)
                        let resp = ui.add(crate::ui::theme::slider(&mut c, -20.0..=100.0).suffix(" %").fixed_decimals(0)).on_hover_text("Bend the finger (spread over its three joints) · below 0 bends it back");
                        track(resp.clone(), &mut changed, &mut begin);
                        if resp.changed() {
                            edit = HandEdit::Finger(f);
                            pose.curl[f] = c / 100.0;
                        }
                    });
                    ui.horizontal(|ui| {
                        if f == 0 {
                            let mut a = pose.across * 100.0;
                            if theme::reset_name(ui, "Across palm", theme::LABEL_COL, false, "0 %") {
                                pose.across = 0.0;
                                changed = true;
                                begin = true;
                            }
                            let resp = ui.add(crate::ui::theme::slider(&mut a, 0.0..=100.0).suffix(" %").fixed_decimals(0)).on_hover_text("Bring the thumb over the palm");
                            track(resp.clone(), &mut changed, &mut begin);
                            if resp.changed() {
                                edit = HandEdit::Finger(f);
                                pose.across = a / 100.0;
                            }
                        } else {
                            let mut s = pose.spread[f] * 100.0;
                            if theme::reset_name(ui, "Spread", theme::LABEL_COL, false, "0 %") {
                                pose.spread[f] = 0.0;
                                changed = true;
                                begin = true;
                            }
                            let resp = ui.add(crate::ui::theme::slider(&mut s, -100.0..=100.0).suffix(" %").fixed_decimals(0)).on_hover_text("Fan the finger away from (+) or toward (−) the middle finger");
                            track(resp.clone(), &mut changed, &mut begin);
                            if resp.changed() {
                                edit = HandEdit::Finger(f);
                                pose.spread[f] = s / 100.0;
                            }
                        }
                    });
                }
            });
        }
        if changed {
            if begin {
                self.checkpoint_if_auto_key();
            }
            self.apply_hand(mi, &main, edit, &pose);
            if self.hands_both {
                if let Some(o) = &other {
                    // the other hand keeps its own values for everything this edit doesn't touch
                    let theirs = edit.carry(self.read_hand(mi, o), &pose);
                    self.apply_hand(mi, o, edit, &theirs);
                }
            }
        }
    }

    /// With auto key on, an edit writes keys: one undo step for it.
    fn checkpoint_if_auto_key(&mut self) {
        if self.auto_key {
            self.checkpoint();
        }
    }
}

/// The hand picker is one choice of three (Left / Right / Both): clicking a choice picks it,
/// clicking it again keeps it, and a hand the model lacks can't be picked. (left, both) out.
fn pick_hand(clicked: usize, has_left: bool, has_right: bool, now: (bool, bool)) -> (bool, bool) {
    match clicked {
        0 if has_left => (true, false),
        1 if has_right => (false, false),
        2 if has_left && has_right => (now.0, true),
        _ => now,
    }
}

#[cfg(test)]
mod tests {
    use super::pick_hand;
    use glam::{Quat, Vec3};

    #[test]
    fn key_hands_also_keys_other_unkeyed_changes() {
        // If this fails, Enter in the Hands tab leaves other edits unkeyed (and they vanish on
        // the next frame change) without saying so.
        let ctx = egui::Context::default();
        let mut app = crate::selftest_tlperf::headless_app(&ctx);
        let mut d = crate::hands::test_hand_data();
        d.bones.push(crate::model::Bone::new("頭", Vec3::new(0.0, 15.0, 0.0), -1));
        let head = d.bones.len() - 1;
        let mi = app.scene.add_model(d);
        app.scene.selected = Some(mi);
        (app.hands_left, app.hands_both) = (true, false);
        app.auto_key = false;
        app.edit_bone(mi, head, Vec3::ZERO, Quat::from_rotation_y(0.3));
        app.key_hands();
        let m = &app.scene.models[mi];
        assert!(m.pose_edit.is_empty(), "nothing is left unkeyed");
        assert!(m.motion.bone_key_at("頭", app.scene.frame.round() as u32), "the head got a key");
        assert!(m.motion.bone_key_at("左人指１", app.scene.frame.round() as u32), "the fingers got keys");
        assert!(app.status.contains("15 finger bones and 1 other"), "status: {}", app.status);
    }

    #[test]
    fn the_hand_picker_is_one_choice_of_three() {
        // If this fails, clicking "Both" twice turns it off again (a toggle, not a choice).
        let both = pick_hand(2, true, true, (true, false));
        assert_eq!(both, (true, true));
        assert_eq!(pick_hand(2, true, true, both), (true, true), "clicking Both again keeps Both");
        assert_eq!(pick_hand(1, true, true, both), (false, false), "Right replaces Both");
        assert_eq!(pick_hand(0, true, true, (false, true)), (true, false), "Left replaces Both");
        assert_eq!(pick_hand(2, true, false, (true, false)), (true, false), "no Both without two hands");
        assert_eq!(pick_hand(1, true, false, (true, false)), (true, false), "no Right without a right hand");
    }
}
