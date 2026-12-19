//! Materials page: which part of which model is under the cursor. The GPU pick pass draws every
//! shown model and prop with each material's code (render/pick.rs) round the cursor, only when
//! the cursor, the camera, the pose or the hidden parts changed, and the answer is read a frame
//! later so the interface never waits (a click waits for a fresh one). The hovered part is
//! tinted with its name by the cursor; a click chooses it in the list (Ctrl adds or removes,
//! Shift adds the run of parts up to it).

use crate::app::App;
use crate::meshpick::PickAsk;
use crate::ui::theme;
use egui::{vec2, Pos2, Rect};
use glam::{Mat4, Vec2};
use std::hash::{Hash, Hasher};

/// Material picks carry this bit in their tag, apart from the bone picks' tags.
const MAT_TAG: u64 = 1 << 63;

impl App {
    /// Hover and click on the view while the Materials page shows: tint and name the part under
    /// the cursor, and choose it on a click.
    #[allow(clippy::too_many_arguments)]
    pub fn material_pick_view(&mut self, ui: &egui::Ui, frame: &mut eframe::Frame, resp: &egui::Response, rect: Rect, ppp: f32, vp: Mat4, painter: &egui::Painter) {
        let clicked = resp.clicked();
        self.mat_surface = None;
        // not while orbiting or dragging
        if !clicked && (resp.dragged() || ui.input(|i| i.pointer.any_down())) {
            return;
        }
        let pointer = if clicked { resp.interact_pointer_pos() } else { ui.input(|i| i.pointer.hover_pos()) };
        let Some(p) = pointer.filter(|p| rect.contains(*p) && resp.hovered() || clicked) else { return };
        let Some(gl) = frame.gl().cloned() else { return };
        let ppp = ppp.max(0.1);
        let px = Vec2::new((rect.width() * ppp).round().max(16.0), (rect.height() * ppp).round().max(16.0));
        let (u, v) = ((p.x - rect.left()) / rect.width().max(1.0), (p.y - rect.top()) / rect.height().max(1.0));
        let ndc = Vec2::new(u * 2.0 - 1.0, 1.0 - v * 2.0);
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for x in vp.to_cols_array().iter().chain([px.x, px.y].iter()) {
            x.to_bits().hash(&mut h);
        }
        let view = h.finish();
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (self.scene.frame.to_bits(), self.edit_rev, self.scene.models.len()).hash(&mut h);
        let mut hidden: Vec<_> = self.mat_hidden.iter().collect();
        hidden.sort();
        hidden.hash(&mut h);
        let ask = PickAsk { model: 0, at: ((u * px.x) as i32, (v * px.y) as i32), view, pose: h.finish() };
        let Some(r) = self.renderer.as_mut() else { return };
        let st = &mut self.mat_pick;
        if let Some((tag, id)) = r.pick_poll(&gl, false) {
            if let Some((t, a)) = st.sent.take() {
                if t == tag {
                    st.last = Some((a, Some(id as usize)));
                }
            }
        }
        let fresh = |a: &PickAsk| *a == ask;
        if clicked {
            if !st.last.is_some_and(|(a, _)| fresh(&a)) {
                let tag = MAT_TAG | st.next_tag;
                st.next_tag += 1;
                if r.pick_start_materials(&gl, &self.scene.models, vp, ndc, px, tag) {
                    if let Some((t, id)) = r.pick_poll(&gl, true) {
                        if t == tag {
                            st.last = Some((ask, Some(id as usize)));
                        }
                    }
                }
                st.sent = None;
            }
        } else if !st.last.is_some_and(|(a, _)| fresh(&a)) && !st.sent.is_some_and(|(_, a)| fresh(&a)) {
            let tag = MAT_TAG | st.next_tag;
            st.next_tag += 1;
            if r.pick_start_materials(&gl, &self.scene.models, vp, ndc, px, tag) {
                st.sent = Some((tag, ask));
            }
        }
        // the latest answer for hovering (it may trail the cursor by a frame), a fresh one for a click
        let Some((a, Some(code))) = st.last else { return };
        if clicked && a != ask {
            return;
        }
        let Some((slot, mi)) = crate::render::pick::mat_of_code(code as u32) else { return };
        let Some(m) = self.scene.models.get(slot) else { return };
        let Some(mat) = m.data.materials.get(mi) else { return };
        self.mat_surface = Some((m.id, mi));
        let label = format!("{} · {}", mat.name, m.name());
        let g = painter.layout_no_wrap(label, egui::FontId::proportional(theme::TEXT_SM), theme::TEXT_HI);
        let lr = Rect::from_min_size(p + vec2(14.0, 10.0), g.size()).expand2(vec2(5.0, 3.0));
        painter.rect_filled(lr, theme::RADIUS, theme::OVERLAY_BG);
        painter.rect_stroke(lr, theme::RADIUS, egui::Stroke::new(1.0, theme::ACCENT.linear_multiply(0.7)), egui::StrokeKind::Inside);
        painter.galley(lr.min + vec2(5.0, 3.0), g, theme::TEXT_HI);
        if clicked {
            let mods = ui.input(|i| i.modifiers);
            self.choose_material(slot, mi, mods);
            self.mat_reveal = Some((slot, mi));
        }
    }

    /// The part under a point of the view (for checks over the AI connection): waits for the
    /// GPU's answer. `at`: 0–1 across and down the view's picture.
    pub fn material_at(&mut self, frame: &mut eframe::Frame, at: Pos2) -> Option<(usize, usize)> {
        let gl = frame.gl()?.clone();
        let r = self.renderer.as_mut()?;
        let vp = r.shown_view_proj(0)?;
        let [w, h] = r.shown_size(0)?;
        let ndc = Vec2::new(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0);
        let tag = MAT_TAG | self.mat_pick.next_tag;
        self.mat_pick.next_tag += 1;
        self.mat_pick.sent = None;
        if !r.pick_start_materials(&gl, &self.scene.models, vp, ndc, Vec2::new(w as f32, h as f32), tag) {
            return None;
        }
        let (t, id) = r.pick_poll(&gl, true)?;
        (t == tag).then_some(()).and_then(|_| crate::render::pick::mat_of_code(id))
    }
}
