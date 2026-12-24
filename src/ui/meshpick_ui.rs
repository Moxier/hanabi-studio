//! On-mesh bone selection in the view: asks the GPU pick pass what's under the cursor (only
//! when the cursor, the camera or the pose changed), tints the hovered bone's region with a
//! name label, and turns clicks into bone selection (Ctrl toggles, Shift adds, Alt steps up
//! to the parent bone, again and again).

use crate::app::App;
use crate::meshpick::{PickAsk, PickRig};
use crate::ui::theme;
use egui::{vec2, Pos2, Rect};
use glam::{Mat4, Vec2};
use std::hash::{Hash, Hasher};

fn hash_of(v: &[f32]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for x in v {
        x.to_bits().hash(&mut h);
    }
    h.finish()
}

impl App {
    /// The posable bone on the selected model's surface under the cursor: for hovering the
    /// latest answer (it may trail the cursor by a frame), for a click a fresh one.
    pub fn mesh_pick_frame(&mut self, frame: &mut eframe::Frame, rect: Rect, ppp: f32, vp: Mat4, pointer: Option<Pos2>, clicked: bool) -> Option<usize> {
        let mi = self.anim_model()?;
        let gl = frame.gl()?.clone();
        let m = &self.scene.models[mi];
        if !m.shown() {
            return None;
        }
        let p = pointer.filter(|p| rect.contains(*p))?;
        let ppp = ppp.max(0.1);
        let px = Vec2::new((rect.width() * ppp).round().max(16.0), (rect.height() * ppp).round().max(16.0));
        let (u, v) = ((p.x - rect.left()) / rect.width().max(1.0), (p.y - rect.top()) / rect.height().max(1.0));
        let ndc = Vec2::new(u * 2.0 - 1.0, 1.0 - v * 2.0);
        let mut vpk = vp.to_cols_array().to_vec();
        vpk.extend([px.x, px.y]);
        let ask = PickAsk {
            model: m.id,
            at: ((u * px.x) as i32, (v * px.y) as i32),
            view: hash_of(&vpk),
            pose: {
                let mut h = std::collections::hash_map::DefaultHasher::new();
                self.scene.frame.to_bits().hash(&mut h);
                self.edit_rev.hash(&mut h);
                h.finish()
            },
        };
        let r = self.renderer.as_mut()?;
        // a finished answer
        if let Some((tag, id)) = r.pick_poll(&gl, false) {
            if let Some((t, a)) = self.mesh_pick.sent.take() {
                if t == tag {
                    self.mesh_pick.last = Some((a, id.checked_sub(1).map(|b| b as usize)));
                }
            }
        }
        let same_place = |a: &PickAsk| a.model == ask.model && a.at == ask.at && a.view == ask.view;
        // while playing the pose changes every frame: hovering keeps the last answer (the tint
        // follows the surface anyway) and only a click asks again
        let fresh_enough = |a: &PickAsk| same_place(a) && (self.scene.playing || a.pose == ask.pose);
        if clicked {
            if !self.mesh_pick.last.is_some_and(|(a, _)| a == ask) {
                let tag = self.mesh_pick.next_tag;
                self.mesh_pick.next_tag += 1;
                if r.pick_start(&gl, &self.scene.models[mi], vp, ndc, px, tag) {
                    if let Some((t, id)) = r.pick_poll(&gl, true) {
                        if t == tag {
                            self.mesh_pick.last = Some((ask, id.checked_sub(1).map(|b| b as usize)));
                        }
                    }
                }
                self.mesh_pick.sent = None;
            }
        } else if !self.mesh_pick.last.is_some_and(|(a, _)| fresh_enough(&a)) && !self.mesh_pick.sent.is_some_and(|(_, a)| fresh_enough(&a)) {
            let tag = self.mesh_pick.next_tag;
            self.mesh_pick.next_tag += 1;
            if r.pick_start(&gl, &self.scene.models[mi], vp, ndc, px, tag) {
                self.mesh_pick.sent = Some((tag, ask));
            }
        }
        let (a, raw) = self.mesh_pick.last?;
        if a.model != ask.model || (clicked && a != ask) {
            return None;
        }
        let m = &self.scene.models[mi];
        let rig = PickRig::new(&m.data, &m.physics_bones, &m.skel.ik_enabled);
        raw.and_then(|b| rig.target(b, self.prefs.feet_pick_ik))
    }

    /// A click on a bone (dot or surface): Ctrl toggles, Shift adds, Alt selects the parent
    /// (and the next Alt+click there one more step up).
    /// After a pick in the view: the timeline shows the active bone's row (its group
    /// unfolded) and scrolls to it.
    fn reveal_in_timeline(&mut self, mi: usize) {
        let Some(b) = self.sel_bone else { return };
        let m = &self.scene.models[mi];
        // its display group, or the timeline's "Other bones"
        let g = m.data.frames.iter().position(|f| f.items.iter().any(|&(is_morph, i)| !is_morph && i == b as i32)).map_or("other".to_string(), |fi| fi.to_string());
        self.tl.collapsed.remove(&format!("{}/{g}", m.id));
        self.tl.reveal = Some((m.id, b, true));
    }

    pub fn pick_click(&mut self, bone: usize, mods: egui::Modifiers) {
        let Some(mi) = self.anim_model() else { return };
        if !mods.alt {
            self.mesh_pick.alt_chain = None;
            self.click_bone(bone, mods);
            self.reveal_in_timeline(mi);
            return;
        }
        let m = &self.scene.models[mi];
        let id = m.id;
        let from = match self.mesh_pick.alt_chain {
            Some((mid, base, cur)) if mid == id && base == bone && self.sel_bone == Some(cur) => cur,
            _ => bone,
        };
        let rig = PickRig::new(&m.data, &m.physics_bones, &m.skel.ik_enabled);
        match rig.parent_of(from) {
            Some(p) => {
                let name = m.data.bones[p].name.clone();
                self.click_bone(p, egui::Modifiers::NONE);
                self.mesh_pick.alt_chain = Some((id, bone, p));
                self.reveal_in_timeline(mi);
                self.set_status(format!("Parent bone: {name} · Alt+click again to go one more step up"));
            }
            None => {
                let name = m.data.bones[from].name.clone();
                self.set_status(format!("{name} has no parent bone to select"));
            }
        }
    }

    /// The hovered bone's region tint (for the next picture) and its name by the cursor.
    pub fn mesh_hover_feedback(&mut self, painter: &egui::Painter, target: Option<usize>, pointer: Option<Pos2>, old_tint: Option<(u64, usize, Vec<u32>)>) {
        let Some(mi) = self.anim_model() else { return };
        let (Some(t), Some(p)) = (target, pointer) else { return };
        let m = &self.scene.models[mi];
        let Some(b) = m.data.bones.get(t) else { return };
        self.mesh_tint = match old_tint {
            Some(o) if o.0 == m.id && o.1 == t => Some(o),
            _ => {
                let rig = PickRig::new(&m.data, &m.physics_bones, &m.skel.ik_enabled);
                Some((m.id, t, rig.region_mask(t, self.prefs.feet_pick_ik)))
            }
        };
        let g = painter.layout_no_wrap(b.name.clone(), egui::FontId::proportional(theme::TEXT_SM), theme::TEXT_HI);
        let r = Rect::from_min_size(p + vec2(14.0, 10.0), g.size()).expand2(vec2(5.0, 3.0));
        painter.rect_filled(r, theme::RADIUS, theme::OVERLAY_BG);
        painter.rect_stroke(r, theme::RADIUS, egui::Stroke::new(1.0, theme::ACCENT.linear_multiply(0.7)), egui::StrokeKind::Inside);
        painter.galley(r.min + vec2(5.0, 3.0), g, theme::TEXT_HI);
    }
}
