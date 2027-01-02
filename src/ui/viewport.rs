//! The 3D viewport: image, camera navigation, bone overlay, picking and the transform gizmo.

use crate::app::{App, GizmoDrag, GizmoMode};
use crate::ui::theme;
use egui::{pos2, vec2, Pos2, Rect, RichText, Sense, Stroke};
use glam::{Mat4, Quat, Vec3};

pub struct Projector {
    pub vp: Mat4,
    pub rect: Rect,
}

impl Projector {
    pub fn project(&self, p: Vec3) -> Option<(Pos2, f32)> {
        let c = self.vp * p.extend(1.0);
        if c.w <= 0.05 {
            return None;
        }
        let n = c.truncate() / c.w;
        Some((pos2(self.rect.left() + (n.x * 0.5 + 0.5) * self.rect.width(), self.rect.top() + (0.5 - n.y * 0.5) * self.rect.height()), c.w))
    }
}

fn dist_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
    (a + ab * t - p).length()
}

/// Gizmo handles past the three axes (0, 1, 2): the view ring and the free-rotate ball
/// (rotate), the plane squares facing X, Y, Z (5, 6, 7) and the screen-plane dot (move).
const G_VIEW: usize = 3;
const G_BALL: usize = 4;
const G_PLANE: usize = 5;
const G_SCREEN: usize = 8;
/// How far from a gizmo line the mouse still grabs it (the line itself stays thin).
const HIT_PX: f32 = 10.0;
/// A click this close to a handle line is a slip on the gizmo, not a click on the surface.
const SLIP_PX: f32 = 4.0;
/// The move gizmo's centre dot (radius, points).
const CENTRE_DOT: f32 = 6.0;
/// Free rotate: radians per point dragged.
const BALL_RAD_PER_PX: f32 = 0.01;

/// A gizmo handle on screen: line pieces (each marked front-facing or not) and/or a filled area.
pub(crate) struct Handle {
    pub id: usize,
    pub segs: Vec<(Pos2, Pos2, bool)>,
    pub area: Vec<Pos2>,
}

/// The handle under `mp`: a filled area holding it (the centre dot, a plane square), else
/// the nearest front-facing line within `tol`, else the nearest back-facing one, else (with
/// `ball`: centre and radius) the inside of the rings.
pub(crate) fn pick_handle(handles: &[Handle], mp: Pos2, tol: f32, ball: Option<(Pos2, f32)>) -> Option<usize> {
    let inside = |poly: &[Pos2]| {
        let n = poly.len();
        n >= 3 && {
            let side = |i: usize| {
                let (e, d) = (poly[(i + 1) % n] - poly[i], mp - poly[i]);
                e.x * d.y - e.y * d.x
            };
            (0..n).all(|i| side(i) >= 0.0) || (0..n).all(|i| side(i) <= 0.0)
        }
    };
    if let Some(h) = handles.iter().rev().find(|h| inside(&h.area)) {
        return Some(h.id);
    }
    for front in [true, false] {
        let mut best = tol;
        let mut hit = None;
        for h in handles {
            for &(a, b, f) in &h.segs {
                let d = dist_to_segment(mp, a, b);
                if f == front && d <= best {
                    best = d;
                    hit = Some(h.id);
                }
            }
        }
        if hit.is_some() {
            return hit;
        }
    }
    ball.filter(|(c, r)| (mp - *c).length() < *r).map(|_| G_BALL)
}

/// The text by the cursor while dragging the gizmo: "X +12.5°", "Y −0.350", "XY +0.20, −0.10"…
pub(crate) fn drag_readout(mode: GizmoMode, axis: usize, total: Vec3) -> String {
    let n = ["X", "Y", "Z"];
    let sign = |v: f32| if v < 0.0 { format!("−{:.2}", -v) } else { format!("+{v:.2}") };
    let deg = |v: f32| if v < 0.0 { format!("−{:.1}°", -v) } else { format!("+{v:.1}°") };
    match (mode, axis) {
        (GizmoMode::Rotate, G_BALL) => format!("Free {:.1}°", total.x),
        (GizmoMode::Rotate, G_VIEW) => format!("View {}", deg(total.x)),
        (GizmoMode::Rotate, a) => format!("{} {}", n[a.min(2)], deg(total.x)),
        (GizmoMode::Move, G_SCREEN) => format!("Move {}, {}, {}", sign(total.x), sign(total.y), sign(total.z)),
        (GizmoMode::Move, p) if p >= G_PLANE => {
            let (a, b) = [(1, 2), (0, 2), (0, 1)][(p - G_PLANE).min(2)];
            format!("{}{} {}, {}", n[a], n[b], sign(total[a]), sign(total[b]))
        }
        (GizmoMode::Move, a) => format!("{} {}", n[a.min(2)], sign(total[a.min(2)])),
    }
}

impl App {
    /// Motion path: the active bone's world position over the play range, from the keys alone
    /// (no physics), with a dot on each key and a ring at the playhead. Cached until the keys,
    /// bone or range change.
    fn draw_motion_path(&mut self, proj: &Projector, painter: &egui::Painter) {
        let Some(mi) = self.anim_model() else { return };
        let Some(b) = self.sel_bone.filter(|&b| b < self.scene.models[mi].data.bones.len()) else {
            painter.text(proj.rect.left_top() + vec2(10.0, 40.0), egui::Align2::LEFT_TOP, "Motion path: select a bone", egui::FontId::proportional(theme::TEXT_SM), theme::TEXT_DIM);
            return;
        };
        let m = &self.scene.models[mi];
        let (a, z) = (self.scene.play_start, self.scene.play_end.max(self.scene.play_start));
        let key = (m.id, b, a, z, self.edit_rev, m.motion.key_count());
        if self.path_cache.as_ref().map(|c| c.0 != key).unwrap_or(true) {
            let name = &m.data.bones[b].name;
            let keyed: Vec<u32> = m.motion.bones.get(name).map(|v| v.iter().map(|k| k.frame).filter(|f| (a..=z).contains(f)).collect()).unwrap_or_default();
            let step = ((z - a) / 600).max(1);
            let mut frames: Vec<u32> = (a..=z).step_by(step as usize).collect();
            frames.push(z);
            // keys are exact points on the path (up to a few hundred)
            frames.extend(keyed.iter().copied().take(400));
            frames.sort_unstable();
            frames.dedup();
            let mut skel = m.skel.clone();
            let pts: Vec<(u32, Vec3)> = frames
                .iter()
                .map(|&f| {
                    m.skeleton_at(f as f32, &mut skel);
                    (f, m.world.transform_point3(skel.global_pos(b)))
                })
                .collect();
            self.path_cache = Some((key, pts, keyed));
        }
        let Some((_, pts, keyed)) = &self.path_cache else { return };
        let cur = self.scene.frame;
        let mut prev: Option<(Pos2, u32)> = None;
        for &(f, p) in pts {
            let s = proj.project(p).map(|x| x.0);
            if let (Some(s), Some((ps, pf))) = (s, prev) {
                // the part already played is dimmer
                let past = (pf as f32) < cur;
                painter.line_segment([ps, s], Stroke::new(if past { 1.5 } else { 2.0 }, if past { theme::ACCENT2.linear_multiply(0.45) } else { theme::ACCENT2 }));
            }
            prev = s.map(|s| (s, f));
        }
        let keyset: std::collections::HashSet<u32> = keyed.iter().copied().collect();
        for &(f, p) in pts {
            if keyset.contains(&f) {
                if let Some((s, _)) = proj.project(p) {
                    painter.circle(s, 3.5, theme::KEY, Stroke::new(1.0, theme::DOT_EDGE));
                }
            }
        }
        // the playhead's spot on the path
        if let Some((s, _)) = proj.project(self.scene.models[mi].bone_world(b).w_axis.truncate()) {
            painter.circle_stroke(s, 6.0, Stroke::new(2.0, theme::TEXT_HI));
        }
    }

    /// Draw the 3D view in `rect`. `tools` enables bone picking and gizmos.
    pub fn viewport(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame, full_rect: Rect, tools: bool) {
        // Output framing: where the final render's picture sits inside the viewport.
        let out_aspect = self.render_settings.width as f32 / self.render_settings.height.max(1) as f32;
        let frame_rect = {
            let (mut w, mut h) = (full_rect.width(), full_rect.width() / out_aspect);
            if h > full_rect.height() {
                h = full_rect.height();
                w = h * out_aspect;
            }
            Rect::from_center_size(full_rect.center(), vec2(w.max(8.0), h.max(8.0)))
        };
        let in_render_ws = self.output_preview();
        let mode = if in_render_ws { crate::app::FrameMode::Only } else { self.frame_mode };
        let mut rect = if mode == crate::app::FrameMode::Only { frame_rect } else { full_rect };
        let ppp = ui.ctx().pixels_per_point();
        if in_render_ws && self.render_100 {
            // 100 %: one picture pixel per screen pixel, dragged with the left button
            let size = vec2(self.render_settings.width as f32, self.render_settings.height as f32) / ppp;
            let room = ((size - full_rect.size()) * 0.5).max(egui::Vec2::ZERO);
            self.render_pan = self.render_pan.clamp(-room, room);
            rect = Rect::from_center_size(full_rect.center() + self.render_pan, size);
        }
        self.view_area = glam::Vec2::ONE;
        self.view_scale = if mode == crate::app::FrameMode::Guide {
            // The output camera maps the frame rect to the full picture; scale it into the viewport.
            let fx = frame_rect.width() / full_rect.width().max(1.0);
            let fy = frame_rect.height() / full_rect.height().max(1.0);
            self.view_area = glam::Vec2::new(fx, fy);
            Some(glam::Vec2::new(fx, fy))
        } else {
            None
        };
        if mode == crate::app::FrameMode::Only && !in_render_ws {
            ui.painter().rect_filled(full_rect, 0.0, theme::VIEW_EMPTY);
        }
        self.viewport_rect = rect;
        let (w, h) = ((rect.width() * ppp).round() as i32, (rect.height() * ppp).round() as i32);
        let painter = ui.painter_at(rect.intersect(full_rect));
        let shown = self.render_viewport(frame, w.max(16), h.max(16));
        if self.refine.progress().is_some() {
            ui.ctx().request_repaint();
        }
        if self.backdrop_rt.waiting {
            // a background video frame is still decoding: draw again when it's there
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(15));
        }
        match shown {
            Some(tex) => {
                painter.image(tex, rect, Rect::from_min_max(pos2(0.0, 1.0), pos2(1.0, 0.0)), theme::TEXT_HI);
            }
            None => {
                painter.rect_filled(rect, 0.0, theme::BG0);
                painter.text(rect.center(), egui::Align2::CENTER_CENTER, "3D view unavailable", egui::FontId::proportional(theme::TEXT_LG), theme::TEXT_DIM);
            }
        }
        let resp = ui.interact(rect.intersect(full_rect), ui.scope_id().with("viewport"), Sense::click_and_drag());
        if in_render_ws && self.render_100 && resp.dragged_by(egui::PointerButton::Primary) && !ui.input(|i| i.modifiers.alt) {
            self.render_pan += resp.drag_delta();
        }
        // the hover tint drawn in this picture; set again below while the cursor stays on it
        let old_tint = self.mesh_tint.take();
        // In-between: hold B and drag left / right (the selected bones, keyed at the playhead)
        let b_down = tools && ui.input(|i| i.key_down(egui::Key::B)) && !ui.ctx().egui_wants_keyboard_input();
        match (b_down, self.tween_drag) {
            (true, None) if resp.hovered() => {
                if let Some(p) = ui.input(|i| i.pointer.hover_pos()) {
                    self.tween_drag = Some((p.x, 0.5));
                    self.tween_amount = 0.5;
                    self.tween_selected(0.5, true);
                }
            }
            (true, Some((x0, t0))) => {
                if let Some(p) = ui.input(|i| i.pointer.hover_pos()) {
                    let t = (t0 + (p.x - x0) / rect.width().max(1.0) * 2.0).clamp(-0.5, 1.5);
                    if (t - self.tween_amount).abs() > 0.004 {
                        self.tween_amount = t;
                        self.tween_selected(t, false);
                    }
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    let fp = ui.painter_at(full_rect);
                    let g = fp.layout_no_wrap(format!("In-between {:.0}%", t * 100.0), egui::FontId::proportional(theme::TEXT_MD), theme::TEXT_HI);
                    let r = Rect::from_min_size(p + vec2(14.0, -24.0), g.size()).expand(4.0);
                    fp.rect_filled(r, theme::RADIUS, theme::OVERLAY_BG);
                    fp.galley(r.min + vec2(4.0, 4.0), g, theme::TEXT_HI);
                }
            }
            (false, Some(_)) => self.tween_drag = None,
            _ => {}
        }
        // Depth of Field eyedropper: a click sets a fixed focus distance there
        let mut picking = false;
        if let Some(nid) = self.dof_pick {
            picking = true;
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.dof_pick = None;
                self.set_status("Focus pick cancelled");
            } else if resp.clicked() {
                self.dof_pick = None;
                let at = resp.interact_pointer_pos().map(|p| ((p.x - rect.left()) / rect.width(), (p.y - rect.top()) / rect.height()));
                let depth = match (at, frame.gl().cloned(), self.renderer.as_ref()) {
                    (Some((u, v)), Some(gl), Some(r)) => r.depth_at(&gl, u, v),
                    _ => None,
                };
                match depth {
                    Some(d) => {
                        if let Some(n) = self.graph.node_mut(nid) {
                            n.set("Focus on", crate::effects::PVal::I(2));
                            n.set("Focus distance", crate::effects::PVal::F(d.clamp(1.0, 300.0)));
                        }
                        self.set_status(format!("Focus set to {d:.1} (fixed distance)"));
                    }
                    None => self.set_status("Nothing there to focus on (sky) · pick again"),
                }
            }
        }

        // --- camera navigation (the navigation gizmo uses the same moves)
        let shift = ui.input(|i| i.modifiers.shift);
        let alt = ui.input(|i| i.modifiers.alt);
        let mut cam_changed = false;
        if resp.dragged_by(egui::PointerButton::Middle) || (resp.dragged_by(egui::PointerButton::Secondary) && shift) {
            self.pan_view(resp.drag_delta(), rect.height());
            cam_changed = true;
        } else if resp.dragged_by(egui::PointerButton::Secondary) || (resp.dragged_by(egui::PointerButton::Primary) && alt) {
            crate::ui::navgizmo::orbit(&mut self.scene, resp.drag_delta(), self.prefs.orbit_speed, self.prefs.limit_vertical_orbit);
            cam_changed = true;
        }
        if resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.0 {
                self.zoom_view(scroll);
                cam_changed = true;
            }
        }
        if cam_changed && !self.scene.camera_motion.camera.is_empty() {
            // turning the output preview: the keyed camera on screen becomes the free view, so
            // the picture doesn't jump and the turn isn't lost
            if self.output_preview() && self.job.is_none() && self.still_job.is_none() {
                self.render_free = true;
                self.free_view = None;
            }
            self.scene.camera_edited = true;
        }

        // the picture on screen as it was drawn (its planes and camera), so clicks and overlays
        // match it even if the camera has moved since
        let vp = self.renderer.as_ref().and_then(|r| r.shown_view_proj(0)).unwrap_or_else(|| {
            let squeeze = Mat4::from_scale(self.view_scale.unwrap_or(glam::Vec2::ONE).extend(1.0));
            let cam_aspect = crate::render::camera_aspect(rect.width(), rect.height().max(1.0), self.view_scale);
            squeeze * self.scene.camera.proj(cam_aspect) * self.scene.camera.view()
        });
        let proj = Projector { vp, rect };
        // Bone picker eyedropper: the next click on a bone of that model picks it (its bones
        // show as dots; on the posed model the mesh under the cursor works too)
        if let Some((pid, model_id)) = self.bone_pick.request {
            picking = true;
            match self.scene.model_by_id(model_id) {
                None => self.bone_pick.request = None,
                Some(ti) => {
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                    }
                    let pointer = crate::ui::shell::view_pointer(ui).filter(|p| rect.contains(*p));
                    let mut pts: Vec<(usize, Pos2)> = Vec::new();
                    let mut best: Option<(usize, f32)> = None;
                    {
                        let m = &self.scene.models[ti];
                        for (i, b) in m.data.bones.iter().enumerate() {
                            if !b.visible {
                                continue;
                            }
                            let Some((sp, _)) = proj.project(m.bone_world(i).w_axis.truncate()) else { continue };
                            pts.push((i, sp));
                            if let Some(p) = pointer {
                                let d = (sp - p).length();
                                if d < 14.0 && best.is_none_or(|b| d < b.1) {
                                    best = Some((i, d));
                                }
                            }
                        }
                    }
                    let mut hit = best.map(|b| b.0);
                    if hit.is_none() && Some(ti) == self.anim_model() && pointer.is_some() {
                        hit = self.mesh_pick_frame(frame, rect, ui.ctx().pixels_per_point(), proj.vp, pointer, resp.clicked());
                    }
                    let m = &self.scene.models[ti];
                    for (i, sp) in &pts {
                        let col = if Some(*i) == hit { theme::TEXT_HI } else { theme::MESH_PICK_DOT };
                        painter.circle_filled(*sp, if Some(*i) == hit { 5.5 } else { 3.5 }, col);
                    }
                    let name = m.name().to_string();
                    let label = hit.map(|h| crate::ui::bonepick::bone_label(&m.data, h));
                    if let (Some(l), Some(p)) = (&label, pointer) {
                        painter.text(p + vec2(14.0, -14.0), egui::Align2::LEFT_BOTTOM, l, egui::FontId::proportional(theme::TEXT_MD), theme::TEXT_HI);
                    }
                    painter.text(rect.left_top() + vec2(10.0, 40.0), egui::Align2::LEFT_TOP, format!("Click a bone of {name} · Esc cancels"), egui::FontId::proportional(theme::TEXT_MD), theme::ACCENT);
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        self.bone_pick.request = None;
                        self.set_status("Bone pick cancelled");
                    } else if resp.clicked() {
                        match (hit, label) {
                            (Some(h), Some(l)) => {
                                self.bone_pick.request = None;
                                self.bone_pick.done = Some((pid, h));
                                self.set_status(format!("Picked {l}"));
                            }
                            _ => self.set_status("No bone there · click on a dot (Esc cancels)"),
                        }
                    }
                }
            }
        }
        // Render-area guide
        if mode == crate::app::FrameMode::Guide {
            let dim = theme::VIEW_OUTSIDE;
            for r in [
                Rect::from_min_max(full_rect.min, pos2(full_rect.right(), frame_rect.top())),
                Rect::from_min_max(pos2(full_rect.left(), frame_rect.bottom()), full_rect.max),
                Rect::from_min_max(pos2(full_rect.left(), frame_rect.top()), pos2(frame_rect.left(), frame_rect.bottom())),
                Rect::from_min_max(pos2(frame_rect.right(), frame_rect.top()), pos2(full_rect.right(), frame_rect.bottom())),
            ] {
                if r.width() > 0.5 && r.height() > 0.5 {
                    painter.rect_filled(r, 0.0, dim);
                }
            }
            painter.rect_stroke(frame_rect, 0.0, Stroke::new(1.0, theme::VIEW_FRAME), egui::StrokeKind::Inside);
            // title-safe guide (90%)
            painter.rect_stroke(frame_rect.shrink2(frame_rect.size() * 0.05), 0.0, Stroke::new(1.0, theme::VIEW_SAFE), egui::StrokeKind::Inside);
        }
        let corners = crate::ui::navgizmo::corners(full_rect, self.prefs.nav_gizmo, crate::ui::navgizmo::scale(self.prefs.nav_gizmo_size));
        if !in_render_ws {
            // on the Animation page the frame-mode buttons are on the bar above the view, so
            // "Output" takes their corner
            let end = if tools { egui::pos2(corners.frame_mode.right(), corners.output_at.y) } else { corners.output_at };
            self.output_size_button(ui, end, corners.frame_mode, full_rect);
        }
        if !in_render_ws && !tools {
            // one segmented control of three icons, bottom right
            let modes = FRAME_MODES;
            let r = corners.frame_mode;
            ui.painter().rect_filled(r, theme::RADIUS, theme::OVERLAY_BG);
            let picked = ui.scope_builder(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| self.frame_mode_buttons(ui)).inner;
            if let Some(i) = picked {
                self.frame_mode = modes[i];
            }
        }
        if !in_render_ws {
            // navigation gizmo, bottom left
            self.nav_gizmo(ui, full_rect, rect.height());
        }

        // --- overlays
        // Materials page: the part under the cursor, named and chosen with a click
        if !tools && self.ws == crate::app::Workspace::Effects && self.fx_tab == crate::app::FxTab::Materials {
            self.material_pick_view(ui, frame, &resp, rect, ppp, proj.vp, &painter);
        }
        if tools && self.motion_path {
            self.draw_motion_path(&proj, &painter);
        }
        // with the Physics tool open, clicks pick physics parts instead of bones
        let phys_tool = tools && !picking && self.physics_tool_open();
        if phys_tool {
            self.phys_view(ui, &resp, &proj, &painter);
            if self.scene.stage.show_physics_bones {
                self.phys_bones_overlay(&proj, &painter);
            }
        }
        self.end_gizmo_drag(ui, &resp);
        if tools && !phys_tool {
            // extra lights: their handles, and the gizmo of the selected one
            if !picking && !self.light_handles(ui, &resp, &proj, &painter) {
                // On-mesh picking: what's under the cursor (not while orbiting, dragging the
                // gizmo, in-betweening, or with the camera selected)
                // (with Alt the gizmo is inert: Alt+click picks the parent bone even over a handle)
                let busy = b_down || self.gizmo_drag.is_some() || (self.gizmo_hover.is_some_and(|h| h != G_BALL) && !alt) || resp.dragged() || self.sel_camera || self.nav_hovered;
                let mesh = if self.select_method.mesh() && !busy && (resp.hovered() || resp.clicked()) {
                    let p = if resp.clicked() { resp.interact_pointer_pos() } else { crate::ui::shell::view_pointer(ui) };
                    self.mesh_pick_frame(frame, rect, ppp, proj.vp, p, resp.clicked())
                } else {
                    None
                };
                self.gizmo_and_bones(ui, &resp, &proj, &painter, rect, mesh, old_tint);
            }
        }
        // Physics wireframes: rigid bodies (orange = simulated, blue = following a bone,
        // green = simulated with the bone's position) and joints, with the part selected in the
        // physics panel highlighted.
        let sel = self.phys_sel;
        let tool = tools && self.physics_tool_open();
        let pick = &self.phys_pick;
        if self.scene.stage.show_rigid || self.scene.stage.show_joints || sel.is_some() || tool {
            for m in &self.scene.models {
                let Some(ph) = &m.physics else { continue };
                if !m.shown() {
                    continue;
                }
                let picked = sel.filter(|s| s.0 == m.id);
                // the Physics tool's picks: bright accent; the rest dims to 30 % while
                // something is picked; the part under the cursor in white
                let mine = tool && pick.model == m.id;
                let dim = mine && !pick.is_empty();
                let line = |a: Vec3, b: Vec3, st: Stroke| {
                    if let (Some((pa, _)), Some((pb, _))) = (proj.project(m.world.transform_point3(a)), proj.project(m.world.transform_point3(b))) {
                        painter.line_segment([pa, pb], st);
                    }
                };
                for (i, t, shape, size, mode) in ph.debug_shapes(&m.data) {
                    let hov = mine && pick.hover == Some((false, i));
                    let is_pick = mine && pick.bodies.contains(&i);
                    let is_sel = (picked.map(|s| !s.1 && s.2 == i).unwrap_or(false) && !tool) || is_pick || hov;
                    // in the Physics tool its own Shapes chip decides; elsewhere the display
                    // setting. The hovered, picked and selected parts always show.
                    if !phys_part_shown(mine, self.phys_tool_shapes, self.scene.stage.show_rigid, is_sel) {
                        continue;
                    }
                    let col = if hov {
                        theme::TEXT_HI
                    } else if is_pick {
                        theme::ACCENT
                    } else if is_sel {
                        theme::TEXT_HI
                    } else {
                        let c = if self.phys_tint_groups {
                            crate::ui::physcoll_ui::group_color(m.data.rigid_bodies.get(i).map(|r| r.group).unwrap_or(0))
                        } else {
                            match mode {
                                crate::model::RigidMode::FollowBone => theme::PHYS_FOLLOW_SHAPE,
                                crate::model::RigidMode::Physics => theme::PHYS_SIM_SHAPE,
                                crate::model::RigidMode::PhysicsWithBonePosition => theme::PHYS_SIM_BONE_SHAPE,
                            }
                        };
                        if dim { c.linear_multiply(0.3) } else { c }
                    };
                    let st = Stroke::new(if hov || is_pick { 2.2 } else if is_sel { 2.0 } else { 1.0 }, col);
                    let ring = |center: Vec3, ax: Vec3, ay: Vec3, r: f32, from: f32, to: f32| {
                        let n = 16;
                        let mut prev = None;
                        for k in 0..=n {
                            let a = from + (to - from) * k as f32 / n as f32;
                            let p = t.transform_point3(center + (ax * a.cos() + ay * a.sin()) * r);
                            if let Some(q) = prev {
                                line(q, p, st);
                            }
                            prev = Some(p);
                        }
                    };
                    let tau = std::f32::consts::TAU;
                    let pi = std::f32::consts::PI;
                    match shape {
                        crate::model::Shape::Box => {
                            let c: Vec<Vec3> = (0..8).map(|k| t.transform_point3(Vec3::new(if k & 1 == 0 { -size.x } else { size.x }, if k & 2 == 0 { -size.y } else { size.y }, if k & 4 == 0 { -size.z } else { size.z }))).collect();
                            for (a, b) in [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)] {
                                line(c[a], c[b], st);
                            }
                        }
                        crate::model::Shape::Sphere => {
                            ring(Vec3::ZERO, Vec3::X, Vec3::Y, size.x, 0.0, tau);
                            ring(Vec3::ZERO, Vec3::X, Vec3::Z, size.x, 0.0, tau);
                            ring(Vec3::ZERO, Vec3::Y, Vec3::Z, size.x, 0.0, tau);
                        }
                        crate::model::Shape::Capsule => {
                            let (r, h) = (size.x, size.y * 0.5);
                            ring(Vec3::Y * h, Vec3::X, Vec3::Z, r, 0.0, tau);
                            ring(-Vec3::Y * h, Vec3::X, Vec3::Z, r, 0.0, tau);
                            ring(Vec3::Y * h, Vec3::X, Vec3::Y, r, 0.0, pi);
                            ring(Vec3::Y * h, Vec3::Z, Vec3::Y, r, 0.0, pi);
                            ring(-Vec3::Y * h, Vec3::X, Vec3::Y, r, pi, tau);
                            ring(-Vec3::Y * h, Vec3::Z, Vec3::Y, r, pi, tau);
                            for d in [Vec3::X, -Vec3::X, Vec3::Z, -Vec3::Z] {
                                line(t.transform_point3(d * r + Vec3::Y * h), t.transform_point3(d * r - Vec3::Y * h), st);
                            }
                        }
                    }
                }
                for (ji, at, ca, cb) in ph.debug_joints() {
                    let hov = mine && pick.hover == Some((true, ji));
                    let is_pick = mine && pick.joints.contains(&ji);
                    let is_sel = (picked.map(|s| s.1 && s.2 == ji).unwrap_or(false) && !tool) || is_pick || hov;
                    if !phys_part_shown(mine, self.phys_tool_joints, self.scene.stage.show_joints, is_sel) {
                        continue;
                    }
                    let col = if hov {
                        theme::TEXT_HI
                    } else if is_pick {
                        theme::ACCENT
                    } else if is_sel {
                        theme::TEXT_HI
                    } else if dim {
                        theme::PHYS_JOINT.linear_multiply(0.3)
                    } else {
                        theme::PHYS_JOINT
                    };
                    let st = Stroke::new(if is_sel { 2.0 } else { 1.0 }, col);
                    line(ca, at, st);
                    line(at, cb, st);
                    if let Some((p, _)) = proj.project(m.world.transform_point3(at)) {
                        painter.circle_filled(p, if is_sel { 4.0 } else { 2.5 }, col);
                    }
                }
            }
        }
        // HUD
        let hud = format!("Frame {:.0}", self.scene.frame);
        // the shown part of the picture (at 100 % on the Render page it may be bigger than the view)
        let seen = rect.intersect(full_rect);
        let hr = painter.text(seen.left_top() + vec2(10.0, 8.0), egui::Align2::LEFT_TOP, hud, egui::FontId::proportional(theme::TEXT_MD), theme::HUD_TEXT);
        let mut x = hr.right() + 6.0;
        if self.scene.playing {
            let ir = Rect::from_min_size(pos2(x, hr.top()), vec2(14.0, hr.height()));
            crate::ui::icons::paint(ui, crate::ui::icons::PLAY, ir, 12.0, theme::HUD_TEXT);
            x = ir.right() + 6.0;
        }
        // parts hidden on the Materials page: say so on every page, with a way back
        if !in_render_ws {
            let mut at = rect.left_top() + vec2(10.0, 30.0);
            if !self.mat_hidden.is_empty() {
                let n = self.mat_hidden.len();
                let r = ui.put(Rect::from_min_size(at, vec2(240.0, 20.0)), egui::Button::new(RichText::new(format!("{n} parts hidden in the view · Show all")).size(theme::TEXT_SM)).min_size(theme::BUTTON_MIN).small());
                if r.on_hover_text("Hidden in the view only, to see what's what: renders keep them · parts hidden everywhere stay hidden").clicked() {
                    self.mat_hidden.clear();
                }
                at.y += 24.0;
            }
            let everywhere = self.hidden_everywhere();
            if !everywhere.is_empty() {
                let r = ui.put(Rect::from_min_size(at, vec2(280.0, 20.0)), egui::Button::new(RichText::new(format!("{} parts hidden everywhere · Show in renders again", everywhere.len())).size(theme::TEXT_SM)).min_size(theme::BUTTON_MIN).small());
                if r.on_hover_text("Hidden in the view and in renders (saved with the project) · click to show them again (one undo step)").clicked() {
                    self.change_parts(&everywhere, "shown again", |f| f.hidden = false);
                }
            }
        }
        // the view refining a still picture (gone when done)
        // (not while a render runs: its own progress is under the picture)
        // Same as Render says so, with the render's size (and the count while refining)
        let busy = self.job.is_some() || self.still_job.is_some();
        let count = self.refine.progress().filter(|p| p.0 > 1 && !busy);
        let corner = if self.same_as_render() && !busy {
            let r = &self.render_settings;
            let mut t = format!("Same as Render · {}×{}", r.width, r.height);
            if self.sar_shown < 1.0 {
                t += &format!(" · shown at {:.0} %", self.sar_shown * 100.0);
            }
            if let Some((n, of)) = count {
                t += &format!(" · {n} / {of}");
            }
            if self.effects_plain() {
                t += " · effects off (E)";
            }
            Some(t)
        } else {
            count.map(|(n, of)| format!("Refining {n} / {of}"))
        };
        if let Some(t) = corner {
            // just above the navigation gizmo (bottom left), never over it; the Render page has none
            let at = if in_render_ws { seen.left_bottom() + vec2(10.0, -8.0) } else { pos2(corners.gizmo.left() + 2.0, corners.gizmo.top() - 6.0) };
            ui.painter_at(full_rect).text(at, egui::Align2::LEFT_BOTTOM, t, egui::FontId::proportional(theme::TEXT_SM), theme::HUD_TEXT);
        }
        if self.scene.models.iter().any(|m| !m.pose_edit.is_empty() || !m.morph_edit.is_empty()) {
            painter.text(pos2(x + 6.0, hr.top()), egui::Align2::LEFT_TOP, "● unregistered pose — press Enter to key", egui::FontId::proportional(theme::TEXT_MD), theme::HUD_TEXT);
        }
        if self.scene.camera_edited {
            // measured and kept inside the view, top right (the picture may be clipped to the
            // render area, so this uses the whole view)
            let fp = ui.painter_at(full_rect);
            let g = fp.layout_no_wrap("camera moved (not keyed)".to_string(), egui::FontId::proportional(theme::TEXT_SM), theme::KEY);
            let top = corners.note_top;
            let x = (full_rect.right() - 10.0 - g.size().x).max(full_rect.left() + 10.0);
            let tr = Rect::from_min_size(pos2(x, top), g.size());
            fp.rect_filled(tr.expand2(vec2(theme::SP_2, theme::SP_1)), theme::RADIUS, theme::OVERLAY_BG);
            fp.galley(tr.min, g, theme::KEY);
        }
        if self.scene.models.is_empty() {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Drop a model (.pmx / .pmd) here, or use File → Open",
                egui::FontId::proportional(theme::TEXT_LG),
                theme::HUD_TEXT_DIM,
            );
        }
    }

    /// The Physics tool's bone overlay (Physics bones chip on): the bones physics moves and
    /// the bones the rigid bodies follow, as thin dim lines and dots, for the tool's model.
    /// View only: no gizmo, no hover, no picking (clicks keep picking physics parts). The bone
    /// of a hovered or picked part lights up in ACCENT.
    fn phys_bones_overlay(&self, proj: &Projector, painter: &egui::Painter) {
        let Some(mi) = self.phys_model() else { return };
        let model = &self.scene.models[mi];
        if !model.shown() {
            return;
        }
        let nb = model.data.bones.len();
        let pick = &self.phys_pick;
        let mine = pick.model == model.id;
        let followed: Vec<i32> = model.data.rigid_bodies.iter().map(|r| r.bone).collect();
        let (show, lit) = phys_overlay_bones(nb, &model.physics_bones, &followed, |k| mine && (pick.bodies.contains(&k) || pick.hover == Some((false, k))));
        let screen = bone_screen(model, proj);
        bone_links(painter, model, &screen, |i| show[i], |i| if lit[i] { Stroke::new(2.0, theme::ACCENT) } else { Stroke::new(1.0, theme::TEXT_DIM) });
        for i in 0..nb {
            if !show[i] {
                continue;
            }
            if let Some(sp) = screen[i] {
                if lit[i] {
                    painter.circle_filled(sp, 4.0, theme::ACCENT);
                } else {
                    painter.circle_filled(sp, 2.5, theme::TEXT_DIM);
                }
            }
        }
    }

    /// A gizmo drag ends when the mouse button is let go, even if its bone or light was
    /// deselected meanwhile (the gizmo code below then returns early and never saw the
    /// release, which left Auto key off for number fields). With Auto key on, a bone drag's
    /// edit is keyed; its undo step was made when it began.
    pub(crate) fn end_gizmo_drag(&mut self, ui: &egui::Ui, resp: &egui::Response) {
        if self.gizmo_drag.is_none() || !(resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down())) {
            return;
        }
        let Some((id, b)) = self.gizmo_drag.take().and_then(|d| d.bone) else { return };
        let Some(mi) = self.scene.model_by_id(id).filter(|_| self.auto_key) else { return };
        let frame = self.scene.frame.round().max(0.0) as u32;
        let n = if self.anim_model() == Some(mi) && self.is_bone_selected(mi, b) {
            self.key_selected_now(mi)
        } else {
            let curves = [self.default_curve; 4];
            let m = &mut self.scene.models[mi];
            let edited = m.pose_edit.contains_key(&b);
            if edited {
                m.register_bone_key(b, frame, curves);
            }
            edited as usize
        };
        self.set_status(format!("Keyed {n} bone(s) at frame {frame}"));
    }

    pub(crate) fn gizmo_and_bones(&mut self, ui: &mut egui::Ui, resp: &egui::Response, proj: &Projector, painter: &egui::Painter, rect: Rect, mesh: Option<usize>, old_tint: Option<(u64, usize, Vec<u32>)>) {
        // Working on the camera: the model's bones stay out of the way.
        if self.sel_camera {
            return;
        }
        let Some(mi) = self.scene.selected else { return };
        if mi >= self.scene.models.len() || self.scene.models[mi].is_accessory() {
            return;
        }
        let pointer = crate::ui::shell::view_pointer(ui);
        let model = &self.scene.models[mi];
        let nb = model.data.bones.len();
        let show_phys = self.scene.stage.show_physics_bones;
        let grouped = model.data.bones_in_groups();
        // "Bones not in the timeline" off: those are hidden unless selected or keyed
        let show_other = self.scene.stage.show_other_bones;
        let hidden = |i: usize| {
            (!show_phys && model.physics_bones.get(i).copied().unwrap_or(false))
                || (!show_other && !grouped[i] && !self.is_bone_selected(mi, i) && !model.bone_keyed_any(&model.data.bones[i].name))
        };
        let screen = bone_screen(model, proj);
        // Bones
        let mut hover_bone = None;
        // a click picks the dot under it: this one of `n` there (clicking the spot again steps on)
        let mut cycle: Option<PickCycle> = None;
        // the hovered dot's ring and name, drawn last so they show over the gizmo
        let mut hover_mark: Option<(String, Pos2, f32)> = None;
        if self.scene.stage.show_bones {
            // the symbol plus a few points round it; the nearest bone wins where they overlap
            let size = self.prefs.bone_size.clamp(0.5, 2.0);
            let full_r = BONE_R * size;
            let pick_r = bone_pick_radius(size);
            // every dot in reach: bones with a timeline group first, then the rest, nearest first
            let mut under: Vec<(bool, f32, usize)> = Vec::new();
            // the "keyed here" marks (if wanted) only when the playhead is still, unless asked
            // for while playing too (no flicker)
            let rings = keyed_marks_shown(self.prefs.mark_keyed_bones, self.scene.playing, self.prefs.key_rings_while_playing);
            for (i, b) in model.data.bones.iter().enumerate() {
                if !b.visible || !b.operable || hidden(i) {
                    continue;
                }
                if let (Some(sp), Some(mp)) = (screen[i], pointer.filter(|_| self.select_method.dots())) {
                    let d = (sp - mp).length();
                    if d < pick_r && rect.contains(mp) {
                        under.push((!grouped[i], d, i));
                    }
                }
            }
            under.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
            let mods = ui.input(|i| i.modifiers);
            // Ctrl / Shift / Alt+click keep their meaning on the nearest and don't step
            let stepping = !mods.command && !mods.shift && !mods.alt;
            let view = self.scene.camera.view();
            let n = under.len();
            let next = match (&self.pick_cycle, pointer) {
                (Some(c), Some(mp)) if stepping && (mp - c.at).length() <= 4.0 && c.model == model.id && c.frame == self.scene.frame && c.view == view && c.n == n && self.sel_bone == Some(c.bone) && under.get(c.idx).map(|u| u.2) == Some(c.bone) => (c.idx + 1) % n,
                _ => 0,
            };
            hover_bone = under.get(next).map(|u| u.2);
            if let (Some(bone), Some(at), true) = (hover_bone, pointer, stepping) {
                cycle = Some(PickCycle { at, model: model.id, frame: self.scene.frame, view, bone, idx: next, n });
            }
            // the symbols to draw, then each one's size where they crowd
            let marks: Vec<(usize, Pos2)> = model.data.bones.iter().enumerate().filter(|(i, b)| b.visible && b.operable && !hidden(*i)).filter_map(|(i, _)| Some((i, screen[i]?))).collect();
            let pts: Vec<Pos2> = marks.iter().map(|m| m.1).collect();
            let crowd = crowd_scale(&pts, full_r);
            // drawn by rank so the ones that matter sit on top: plain, moved, selected, hovered
            let mut order: Vec<(u8, usize, Pos2, BoneShape, BoneState, f32, bool, f32)> = Vec::with_capacity(marks.len());
            for (k, &(i, sp)) in marks.iter().enumerate() {
                let b = &model.data.bones[i];
                let shape = bone_shape(b, model.physics_bones.get(i).copied().unwrap_or(false));
                let state = bone_state(shape, self.is_bone_selected(mi, i), self.sel_bone == Some(i), model.pose_edit.contains_key(&i));
                let hov = hover_bone == Some(i);
                // selected and hovered bones always at full size
                let r = if hov || matches!(state, BoneState::Selected | BoneState::Active) { full_r } else { full_r * crowd[k] };
                let rank = if hov { 3 } else { match state { BoneState::Selected | BoneState::Active => 2, BoneState::Moved => 1, _ => 0 } };
                // a plain bone with no timeline group: smaller and dimmer, under the others
                let (r, fade) = if rank == 0 && !grouped[i] { (r * 0.7, 0.5) } else { (r, 1.0) };
                order.push((rank, i, sp, shape, state, r, hov, fade));
            }
            order.sort_by_key(|o| (o.0, grouped[o.1]));
            let frame = self.scene.frame.round() as u32;
            let mut bm = BoneMesh::new(ui.ctx().pixels_per_point());
            bm.mesh.reserve_vertices(order.len() * 130);
            bm.mesh.reserve_triangles(order.len() * 170);
            // links first (under the symbols), like MMD: each bone one wedge from itself to its
            // tail, in the bone's own colour (faded for physics bones)
            for &(_, i, sp, shape, state, r, _, fade) in &order {
                let b = &model.data.bones[i];
                let tail = match bone_tail(b, model.data.bones.len()) {
                    Tail::Bone(t) => screen[t],
                    Tail::Offset(o) => {
                        let w = model.bone_world(i);
                        proj.project(w.w_axis.truncate() + w.transform_vector3(o)).map(|x| x.0)
                    }
                    Tail::None => None,
                };
                if let Some(tp) = tail {
                    let col = bone_colour(state);
                    let k = if shape == BoneShape::Physics { 0.45 } else { fade };
                    bm.wedge(sp, symbol_outline(shape, r), tp, col.gamma_multiply(0.12 * k), col.gamma_multiply(0.8 * k));
                }
            }
            // thin orange lines from each IK bone to the bones its chain turns
            for &(i, sp) in &marks {
                if let Some(ik) = model.data.bones[i].ik.as_ref() {
                    for l in &ik.links {
                        if let Some(lp) = usize::try_from(l.bone).ok().and_then(|b| screen.get(b).copied().flatten()) {
                            bm.line(sp, lp, 1.0, theme::BONE_IK.gamma_multiply(0.7));
                        }
                    }
                }
            }
            let mut label = None;
            for &(_, i, sp, shape, state, r, hov, fade) in &order {
                paint_bone(&mut bm, sp, r, shape, state, fade);
                if rings && model.motion.bone_key_at(&model.data.bones[i].name, frame) {
                    // keyed here: a yellow dot in the middle (not a ring: that looked like IK)
                    bm.disc(sp, r * 0.28 + 0.8, theme::KEY);
                }
                if hov {
                    label = Some((i, sp, r));
                }
            }
            painter.add(egui::Shape::mesh(bm.mesh));
            hover_mark = label.map(|(i, sp, r)| {
                let name = &model.data.bones[i].name;
                (if n > 1 { format!("{name} · {}/{n}", next + 1) } else { name.clone() }, sp, r)
            });
        }
        self.bone_hover_label = hover_mark.as_ref().map(|h| h.0.clone());
        let paint_hover = || {
            if let Some((name, sp, r)) = &hover_mark {
                painter.circle_stroke(*sp, r + 3.0, Stroke::new(1.6, theme::BONE_HOVER));
                let g = painter.layout_no_wrap(name.clone(), egui::FontId::proportional(theme::TEXT_SM), theme::TEXT_HI);
                let at = *sp + vec2(r + 7.0, -r - 4.0 - g.size().y);
                painter.rect_filled(Rect::from_min_size(at - vec2(4.0, 2.0), g.size() + vec2(8.0, 4.0)), theme::R_SM, theme::OVERLAY_BG);
                painter.galley(at, g, theme::TEXT_HI);
            }
        };

        // Gizmo
        // a dot under the cursor wins over the surface
        let mesh = mesh.filter(|_| hover_bone.is_none());
        // no gizmo to draw: a click (or hover) just picks
        let plain = |a: &mut App, old_tint| {
            if resp.clicked() {
                if let Some(h) = hover_bone.or(mesh) {
                    let mods = ui.input(|i| i.modifiers);
                    a.pick_click(h, mods);
                    a.stepped_pick(cycle.clone().filter(|_| hover_bone.is_some()));
                }
            } else if !resp.dragged() {
                a.mesh_hover_feedback(painter, mesh, pointer, old_tint);
            }
        };
        let Some(bi) = self.sel_bone.filter(|&b| b < nb) else {
            plain(self, old_tint);
            paint_hover();
            return;
        };
        let b = &model.data.bones[bi];
        let world = model.bone_world(bi);
        let center = world.w_axis.truncate();
        let Some((cs, depth)) = proj.project(center) else {
            plain(self, old_tint);
            paint_hover();
            return;
        };
        // World units per screen pixel at the bone, measured through the actual projection.
        let cam_right = self.scene.camera.view().inverse().transform_vector3(Vec3::X).normalize_or(Vec3::X);
        let units_px = match proj.project(center + cam_right) {
            Some((p1, _)) => 1.0 / (p1 - cs).length().max(1e-3),
            None => depth * 2.0 * (self.scene.camera.fov.to_radians() * 0.5).tan() / rect.height(),
        };
        let (_, grot, _) = world.to_scale_rotation_translation();
        let axes = if self.gizmo_local {
            [grot * Vec3::X, grot * Vec3::Y, grot * Vec3::Z]
        } else {
            [Vec3::X, Vec3::Y, Vec3::Z]
        };
        let eye = self.scene.camera.eye();
        let view_axis = (eye - center).normalize_or(Vec3::Z);
        let mode = if self.gizmo == GizmoMode::Move && b.movable {
            GizmoMode::Move
        } else if b.rotatable {
            GizmoMode::Rotate
        } else if b.movable {
            GizmoMode::Move
        } else {
            plain(self, old_tint);
            paint_hover();
            return;
        };
        let radius_px = crate::prefs::gizmo_radius(self.prefs.gizmo_size);
        let r_world = radius_px * units_px;
        let view_inv = self.scene.camera.view().inverse();
        let cam_up = view_inv.transform_vector3(Vec3::Y).normalize_or(Vec3::Y);
        // the handles: lines (each piece marked front or back), filled areas, and for rotate
        // the inside of the rings (free rotate)
        let mut handles: Vec<Handle> = Vec::new();
        match mode {
            GizmoMode::Rotate => {
                for (ai, axis) in axes.iter().chain(std::iter::once(&view_axis)).enumerate() {
                    let rr = if ai == G_VIEW { r_world * 1.22 } else { r_world };
                    let u = axis.any_orthonormal_vector();
                    let v = axis.cross(u);
                    let pts: Vec<(Pos2, bool)> = (0..=64)
                        .filter_map(|k| {
                            let a = k as f32 / 64.0 * std::f32::consts::TAU;
                            let off = u * a.cos() + v * a.sin();
                            // the half facing the camera is the front (the view ring is all front)
                            proj.project(center + off * rr).map(|x| (x.0, ai == G_VIEW || off.dot(view_axis) >= -1e-4))
                        })
                        .collect();
                    let segs = pts.windows(2).map(|w| (w[0].0, w[1].0, w[0].1 && w[1].1)).collect();
                    handles.push(Handle { id: ai, segs, area: Vec::new() });
                }
            }
            GizmoMode::Move => {
                let tip = |a: Vec3, k: f32| proj.project(center + a * r_world * k).map(|x| x.0);
                for (ai, axis) in axes.iter().enumerate() {
                    if let Some(e) = tip(*axis, 1.0) {
                        handles.push(Handle { id: ai, segs: vec![(cs, e, true)], area: Vec::new() });
                    }
                }
                // plane squares between two arrows (coloured like the axis they don't move along)
                for (pi, (a, b)) in [(1, 2), (0, 2), (0, 1)].into_iter().enumerate() {
                    let corner = |s: f32, t: f32| proj.project(center + (axes[a] * s + axes[b] * t) * r_world).map(|x| x.0);
                    if let (Some(p0), Some(p1), Some(p2), Some(p3)) = (corner(0.25, 0.25), corner(0.45, 0.25), corner(0.45, 0.45), corner(0.25, 0.45)) {
                        handles.push(Handle { id: G_PLANE + pi, segs: Vec::new(), area: vec![p0, p1, p2, p3] });
                    }
                }
                // the centre dot: move in the screen's plane
                let dot: Vec<Pos2> = (0..12).map(|k| cs + egui::Vec2::angled(k as f32 / 12.0 * std::f32::consts::TAU) * CENTRE_DOT).collect();
                handles.push(Handle { id: G_SCREEN, segs: Vec::new(), area: dot });
            }
        }
        let ball = (mode == GizmoMode::Rotate).then_some((cs, radius_px));
        let hover_axis = pointer.and_then(|mp| pick_handle(&handles, mp, HIT_PX, ball));
        if self.gizmo_drag.is_none() {
            self.gizmo_hover = hover_axis;
        }
        let active = self.gizmo_drag.as_ref().map(|d| d.axis).or(hover_axis);
        painter.circle_filled(cs, radius_px + 2.0, theme::SHADOW);
        if mode == GizmoMode::Rotate && active == Some(G_BALL) {
            painter.circle_filled(cs, radius_px, theme::GIZMO_HOVER.linear_multiply(0.12));
        }
        let color = |id: usize| match id {
            0..=2 => [theme::AXIS_X, theme::AXIS_Y, theme::AXIS_Z][id],
            G_PLANE..=7 => [theme::AXIS_X, theme::AXIS_Y, theme::AXIS_Z][id - G_PLANE],
            _ => theme::GIZMO_VIEW_RING,
        };
        // back pieces first (dimmed), so the front of every ring is drawn over them
        for front in [false, true] {
            for h in &handles {
                let hl = active == Some(h.id);
                let col = if hl { theme::GIZMO_HOVER } else { color(h.id) };
                let (col, width) = if front { (col, if hl { 3.4 } else { 2.0 }) } else { (col.linear_multiply(0.3), if hl { 2.2 } else { 1.4 }) };
                for &(a, b, f) in &h.segs {
                    if f != front {
                        continue;
                    }
                    if mode == GizmoMode::Move {
                        painter.arrow(a, b - a, Stroke::new(width + 0.6, col));
                    } else {
                        painter.line_segment([a, b], Stroke::new(width, col));
                    }
                }
                if front && !h.area.is_empty() {
                    let fill = if hl { theme::GIZMO_HOVER.linear_multiply(0.7) } else if h.id == G_SCREEN { theme::GIZMO_VIEW_RING.linear_multiply(0.85) } else { col.linear_multiply(0.35) };
                    painter.add(egui::Shape::convex_polygon(h.area.clone(), fill, Stroke::new(if hl { 1.6 } else { 1.0 }, col)));
                }
            }
        }
        painter.text(cs + vec2(0.0, -radius_px - 16.0), egui::Align2::CENTER_CENTER, &b.name, egui::FontId::proportional(theme::TEXT_SM), theme::TEXT_HI);
        paint_hover();

        let parent_rot = if b.parent >= 0 {
            let (_, r, _) = model.bone_world(b.parent as usize).to_scale_rotation_translation();
            r
        } else {
            let (_, r, _) = model.world.to_scale_rotation_translation();
            r
        };
        let (p0, r0) = model.bone_pose(bi);
        // Interaction
        if resp.drag_started_by(egui::PointerButton::Primary) && !ui.input(|i| i.modifiers.alt) {
            if let (Some(ax), Some(mp)) = (hover_axis, pointer) {
                self.checkpoint();
                self.gizmo_drag = Some(GizmoDrag { axis: ax, last: mp, total: Vec3::ZERO, bone: Some((self.scene.models[mi].id, bi)) });
            }
        }
        if let (Some(drag), Some(mp)) = (self.gizmo_drag.clone(), pointer) {
            if resp.dragged_by(egui::PointerButton::Primary) {
                let mut total = drag.total;
                let rotate = |app: &mut App, delta: Quat| {
                    let local = (parent_rot.inverse() * delta * parent_rot) * r0;
                    app.edit_bone(mi, bi, p0, local.normalize());
                };
                let shift = |app: &mut App, world: Vec3| {
                    app.edit_bone(mi, bi, p0 + parent_rot.inverse() * world, r0);
                };
                match (mode, drag.axis) {
                    (GizmoMode::Rotate, G_BALL) => {
                        // free rotate: like turning a ball under the mouse
                        let d = mp - drag.last;
                        let turn = cam_up * d.x + cam_right * d.y;
                        if turn.length() > 1e-6 {
                            let angle = d.length() * BALL_RAD_PER_PX;
                            rotate(self, Quat::from_axis_angle(turn.normalize(), angle));
                            total.x += angle.to_degrees();
                        }
                    }
                    (GizmoMode::Rotate, _) => {
                        let axis = if drag.axis == G_VIEW { view_axis } else { axes[drag.axis] };
                        let a0 = (drag.last - cs).angle();
                        let a1 = (mp - cs).angle();
                        let mut da = a1 - a0;
                        if da > std::f32::consts::PI {
                            da -= std::f32::consts::TAU;
                        }
                        if da < -std::f32::consts::PI {
                            da += std::f32::consts::TAU;
                        }
                        // Which way does +rotation move on screen around this axis?
                        let u = axis.any_orthonormal_vector() * r_world;
                        let q = Quat::from_axis_angle(axis, 0.2);
                        let sign = match (proj.project(center + u), proj.project(center + q * u)) {
                            (Some((s0, _)), Some((s1, _))) => {
                                let mut d = (s1 - cs).angle() - (s0 - cs).angle();
                                if d > std::f32::consts::PI {
                                    d -= std::f32::consts::TAU;
                                }
                                if d < -std::f32::consts::PI {
                                    d += std::f32::consts::TAU;
                                }
                                d.signum()
                            }
                            _ => 1.0,
                        };
                        rotate(self, Quat::from_axis_angle(axis, da * sign));
                        total.x += (da * sign).to_degrees();
                    }
                    (GizmoMode::Move, G_SCREEN) => {
                        let d = mp - drag.last;
                        let world = (cam_right * d.x - cam_up * d.y) * units_px;
                        shift(self, world);
                        total += Vec3::new(world.dot(axes[0]), world.dot(axes[1]), world.dot(axes[2]));
                    }
                    (GizmoMode::Move, id) if id >= G_PLANE => {
                        // the mouse's move split along the plane's two arrows as seen on screen
                        let (a, b) = [(1, 2), (0, 2), (0, 1)][id - G_PLANE];
                        let dir = |v: Vec3| proj.project(center + v * r_world).map(|x| x.0 - cs);
                        if let (Some(da), Some(db)) = (dir(axes[a]), dir(axes[b])) {
                            let det = da.x * db.y - da.y * db.x;
                            if det.abs() > 4.0 {
                                let d = mp - drag.last;
                                let (s, t) = ((d.x * db.y - d.y * db.x) / det, (da.x * d.y - da.y * d.x) / det);
                                let world = (axes[a] * s + axes[b] * t) * r_world;
                                shift(self, world);
                                total[a] += s * r_world;
                                total[b] += t * r_world;
                            }
                        }
                    }
                    (GizmoMode::Move, _) => {
                        let axis = axes[drag.axis];
                        if let Some((e, _)) = proj.project(center + axis * r_world) {
                            let dir = e - cs;
                            let len = dir.length().max(1.0);
                            let px = (mp - drag.last).dot(dir / len);
                            shift(self, axis * (px / len) * r_world);
                            total[drag.axis] += (px / len) * r_world;
                        }
                    }
                }
                self.gizmo_drag = Some(GizmoDrag { last: mp, total, ..drag });
                // what the drag has done so far, by the cursor
                let text = drag_readout(mode, drag.axis, total);
                let g = painter.layout_no_wrap(text, egui::FontId::proportional(theme::TEXT_SM), theme::TEXT_HI);
                let at = mp + vec2(18.0, 14.0);
                painter.rect_filled(Rect::from_min_size(at, g.size()).expand2(vec2(6.0, 3.0)), theme::RADIUS, theme::OVERLAY_BG);
                painter.galley(at, g, theme::TEXT_HI);
            }
        }
        let alt_click = ui.input(|i| i.modifiers.alt);
        // a click selects, a drag uses the gizmo: a click on a dot always picks it, even under a
        // handle; on the surface only when it isn't right on a handle line (a slip on a ring)
        let on_handle = hover_axis.is_some_and(|h| h != G_BALL);
        let near_line = pointer.and_then(|mp| pick_handle(&handles, mp, SLIP_PX, None)).is_some();
        if resp.clicked() && (!on_handle || alt_click || hover_bone.is_some() || (mesh.is_some() && !near_line)) {
            if let Some(h) = hover_bone.or(mesh) {
                let mods = ui.input(|i| i.modifiers);
                self.pick_click(h, mods);
                self.stepped_pick(cycle.clone().filter(|_| hover_bone.is_some()));
            }
        } else if !on_handle && self.gizmo_drag.is_none() && !resp.dragged() {
            self.mesh_hover_feedback(painter, mesh, pointer, old_tint);
        }
        let _ = RichText::new("");
    }
}

/// The last plain click on a bone dot: where, on what, and which of the `n` dots there it took.
/// Clicking the same spot again (same model, view and frame, the bone still selected) takes the
/// next one.
#[derive(Clone, Debug)]
pub struct PickCycle {
    at: Pos2,
    model: u64,
    frame: f32,
    view: glam::Mat4,
    bone: usize,
    idx: usize,
    n: usize,
}

impl App {
    /// After a click picked a dot: remember it for the next click, and say which of how many.
    fn stepped_pick(&mut self, c: Option<PickCycle>) {
        if let Some(c) = c.as_ref().filter(|c| c.n > 1) {
            let name = self.scene.models.iter().find(|m| m.id == c.model).and_then(|m| m.data.bones.get(c.bone)).map(|b| b.name.clone()).unwrap_or_default();
            self.set_status(format!("Selected {name} · {} of {} here · click the same spot for the next", c.idx + 1, c.n));
        }
        self.pick_cycle = c;
    }
}

/// What a bone's symbol in the view looks like (MMD-style).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum BoneShape {
    /// Rotate only: a ring with a dot.
    Rotate,
    /// Can be moved too: a square with a dot.
    Move,
    /// Turns about one fixed axis (a twist bone): a ring with ⊗, a little smaller.
    Twist,
    /// An IK bone: an orange square with a dot.
    Ik,
    /// A bone physics moves (only when Physics bones are shown): a small faded ring.
    Physics,
}

pub(crate) fn bone_shape(b: &crate::model::Bone, physics: bool) -> BoneShape {
    if physics {
        BoneShape::Physics
    } else if b.ik.is_some() {
        BoneShape::Ik
    } else if b.fixed_axis.is_some() {
        BoneShape::Twist
    } else if b.movable {
        BoneShape::Move
    } else {
        BoneShape::Rotate
    }
}

/// A bone symbol's colour: selected (red, the active one filled) wins over moved but not keyed
/// (green), which wins over IK (orange) or the usual blue.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum BoneState {
    Normal,
    Ik,
    Moved,
    Selected,
    Active,
}

pub(crate) fn bone_state(shape: BoneShape, selected: bool, active: bool, moved: bool) -> BoneState {
    if active {
        BoneState::Active
    } else if selected {
        BoneState::Selected
    } else if moved {
        BoneState::Moved
    } else if shape == BoneShape::Ik {
        BoneState::Ik
    } else {
        BoneState::Normal
    }
}

pub(crate) fn bone_colour(state: BoneState) -> egui::Color32 {
    match state {
        BoneState::Normal => theme::BONE_NORMAL,
        BoneState::Ik => theme::BONE_IK,
        BoneState::Moved => theme::BONE_MOVED,
        BoneState::Selected | BoneState::Active => theme::BONE_SELECTED,
    }
}

/// Are the yellow "keyed on this frame" marks drawn? Only with the preference on, and while
/// playing only if asked for.
pub(crate) fn keyed_marks_shown(mark_keyed: bool, playing: bool, while_playing: bool) -> bool {
    mark_keyed && (!playing || while_playing)
}

/// The outline of a bone's symbol (its outer edge), where its link starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Outline {
    /// A ring of this radius.
    Ring(f32),
    /// A square of this half-size.
    Square(f32),
}

/// The outer edge of the symbol `paint_bone` draws for `shape` at radius `r` (its line is about
/// 1.6 points wide: half of it lies outside).
pub(crate) fn symbol_outline(shape: BoneShape, r: f32) -> Outline {
    match shape {
        BoneShape::Physics => Outline::Ring(r * 0.6 + 0.6),
        BoneShape::Move | BoneShape::Ik => Outline::Square(r * 0.85 + 0.8),
        BoneShape::Twist => Outline::Ring(r * 0.85 + 0.8),
        BoneShape::Rotate => Outline::Ring(r + 0.8),
    }
}

/// Where a link's base runs along the symbol's outline, from one side of the wedge to the
/// other, as seen from the tail `t`: for a ring, the arc between the two tangent points (the
/// sides touch the circle, like a cone); for a square, its corners facing the tail. None when
/// the tail is inside or right at the symbol.
pub(crate) fn wedge_base(c: Pos2, o: Outline, t: Pos2) -> Option<Vec<Pos2>> {
    let d = t - c;
    let len = d.length();
    match o {
        Outline::Ring(r) => {
            if len <= r * 1.05 {
                return None;
            }
            let u = d / len;
            let n = u.rot90();
            let a = (r / len).acos();
            let steps = 8;
            Some((0..=steps).map(|k| a - 2.0 * a * k as f32 / steps as f32).map(|th| c + (u * th.cos() + n * th.sin()) * r).collect())
        }
        Outline::Square(h) => {
            if d.x.abs() <= h * 1.05 && d.y.abs() <= h * 1.05 {
                return None;
            }
            let corners = [c + vec2(-h, -h), c + vec2(h, -h), c + vec2(h, h), c + vec2(-h, h)];
            // each corner's angle as seen from the tail, against the direction to the centre
            let to_c = c - t;
            let ang = |p: Pos2| {
                let v = p - t;
                (to_c.x * v.y - to_c.y * v.x).atan2(to_c.dot(v))
            };
            let mut order: Vec<Pos2> = corners.to_vec();
            order.sort_by(|a, b| ang(*a).total_cmp(&ang(*b)));
            let (lo, hi) = (order[0], order[3]);
            // the corners between them that face the tail (on its side of the line lo → hi)
            let side = |p: Pos2| {
                let e = hi - lo;
                e.x * (p.y - lo.y) - e.y * (p.x - lo.x)
            };
            let st = side(t);
            let mut base = vec![lo];
            base.extend(order[1..3].iter().copied().filter(|p| side(*p) * st > 1e-4));
            base.push(hi);
            Some(base)
        }
    }
}

/// Where a bone's link points (its tail), as MMD draws it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Tail {
    /// At another bone (wherever it is now, even when that bone isn't drawn).
    Bone(usize),
    /// At this offset from the bone, turned with the bone.
    Offset(Vec3),
    /// No tail: no link.
    None,
}

pub(crate) fn bone_tail(b: &crate::model::Bone, bones: usize) -> Tail {
    match usize::try_from(b.tail_bone) {
        Ok(t) if t < bones => Tail::Bone(t),
        Ok(_) => Tail::None,
        Err(_) if b.tail_offset.length_squared() > 1e-10 => Tail::Offset(b.tail_offset),
        Err(_) => Tail::None,
    }
}

/// A bone symbol's radius at 100 % Bone size, in points.
pub(crate) const BONE_R: f32 = 7.0;
/// How far from a bone's centre a click still picks it, in points, at `size` (Bone size, 1 =
/// 100 %): the symbol and a few points round it.
pub(crate) fn bone_pick_radius(size: f32) -> f32 {
    (BONE_R + 5.0) * size
}


/// How much each symbol shrinks where bones crowd (fingers, hair): from full size when the
/// nearest other drawn bone is a symbol's width away or more, down to 60 % when they touch.
/// `pts` are the drawn bones' screen places; `r` the full radius.
pub(crate) fn crowd_scale(pts: &[Pos2], r: f32) -> Vec<f32> {
    let room = 2.0 * r + 2.0;
    let mut order: Vec<usize> = (0..pts.len()).collect();
    order.sort_unstable_by(|&a, &b| pts[a].x.total_cmp(&pts[b].x));
    let mut nearest = vec![f32::INFINITY; pts.len()];
    for (k, &a) in order.iter().enumerate() {
        for &b in &order[k + 1..] {
            if pts[b].x - pts[a].x >= room {
                break;
            }
            let d = (pts[b] - pts[a]).length();
            nearest[a] = nearest[a].min(d);
            nearest[b] = nearest[b].min(d);
        }
    }
    nearest.iter().map(|d| (d / room).clamp(0.6, 1.0)).collect()
}

/// All the bone symbols of a frame as one triangle mesh (one shape instead of several per bone:
/// a 600-bone model stays cheap to draw). Edges get a one-pixel soft rim, like egui's own.
pub(crate) struct BoneMesh {
    pub mesh: egui::Mesh,
    /// one pixel, in points
    feather: f32,
    /// unit circles of 8, 12 and 16 points (small circles need fewer)
    circles: [Vec<egui::Vec2>; 3],
}

impl BoneMesh {
    pub fn new(pixels_per_point: f32) -> Self {
        let unit = |n: usize| (0..n).map(|i| egui::Vec2::angled(i as f32 / n as f32 * std::f32::consts::TAU)).collect();
        Self { mesh: egui::Mesh::default(), feather: 1.0 / pixels_per_point.max(0.1), circles: [unit(8), unit(12), unit(16)] }
    }

    /// The unit circle with enough points for radius `r`.
    fn circle(&self, r: f32) -> &[egui::Vec2] {
        &self.circles[if r < 4.0 { 0 } else if r < 10.0 { 1 } else { 2 }]
    }

    /// Rows of points round `c` at these radii and colours, joined into one band each between
    /// neighbouring rows.
    fn bands(&mut self, c: Pos2, rows: &[(f32, egui::Color32)], r: f32) {
        let k = if r < 4.0 { 0 } else if r < 10.0 { 1 } else { 2 };
        let n = self.circles[k].len() as u32;
        let start = self.mesh.vertices.len() as u32;
        for &(rr, col) in rows {
            for j in 0..n as usize {
                let p = c + self.circles[k][j] * rr.max(0.0);
                self.mesh.colored_vertex(p, col);
            }
        }
        for row in 0..rows.len() as u32 - 1 {
            let (a, b) = (start + row * n, start + (row + 1) * n);
            for j in 0..n {
                let j1 = (j + 1) % n;
                self.mesh.add_triangle(a + j, a + j1, b + j);
                self.mesh.add_triangle(a + j1, b + j1, b + j);
            }
        }
    }

    /// A ring of width `w` round `c`, soft on its outer edge.
    pub fn ring(&mut self, c: Pos2, r: f32, w: f32, col: egui::Color32) {
        let f = self.feather;
        let t = egui::Color32::TRANSPARENT;
        self.bands(c, &[(r - w * 0.5 - f, t), (r - w * 0.5, col), (r + w * 0.5, col), (r + w * 0.5 + f, t)], r);
    }

    /// A filled disc, soft-edged.
    pub fn disc(&mut self, c: Pos2, r: f32, col: egui::Color32) {
        let f = self.feather;
        self.disc_hard(c, r, col);
        self.bands(c, &[(r, col), (r + f, egui::Color32::TRANSPARENT)], r);
    }

    /// A disc with a hard edge (drawn over a soft-edged one).
    pub fn disc_hard(&mut self, c: Pos2, r: f32, col: egui::Color32) {
        let n = self.circle(r).len() as u32;
        let mid = self.mesh.vertices.len() as u32;
        self.mesh.colored_vertex(c, col);
        for j in 0..n as usize {
            let p = c + self.circle(r)[j] * r;
            self.mesh.colored_vertex(p, col);
        }
        for k in 0..n {
            self.mesh.add_triangle(mid, mid + 1 + k, mid + 1 + (k + 1) % n);
        }
    }

    /// A line of width `w` from `a` to `b` (square ends, soft sides).
    pub fn line(&mut self, a: Pos2, b: Pos2, w: f32, col: egui::Color32) {
        let d = b - a;
        let len = d.length();
        if len < 1e-3 {
            return;
        }
        let t = d / len;
        let nrm = t.rot90();
        let f = self.feather;
        let (a, b) = (a - t * (w * 0.5), b + t * (w * 0.5));
        let start = self.mesh.vertices.len() as u32;
        for (o, cc) in [(-w * 0.5 - f, egui::Color32::TRANSPARENT), (-w * 0.5, col), (w * 0.5, col), (w * 0.5 + f, egui::Color32::TRANSPARENT)] {
            self.mesh.colored_vertex(a + nrm * o, cc);
            self.mesh.colored_vertex(b + nrm * o, cc);
        }
        for k in 0..3 {
            let (p, q) = (start + k * 2, start + (k + 1) * 2);
            self.mesh.add_triangle(p, p + 1, q);
            self.mesh.add_triangle(p + 1, q + 1, q);
        }
    }

    /// A bone's link to its tail: from the outline `o` of its symbol round `c` to a point at
    /// `t` (nothing inside the symbol), filled with `fill` and edged with `edge`.
    pub fn wedge(&mut self, c: Pos2, o: Outline, t: Pos2, fill: egui::Color32, edge: egui::Color32) {
        let Some(base) = wedge_base(c, o, t) else { return };
        let tip = self.mesh.vertices.len() as u32;
        self.mesh.colored_vertex(t, fill);
        for p in &base {
            self.mesh.colored_vertex(*p, fill);
        }
        for k in 0..base.len() as u32 - 1 {
            self.mesh.add_triangle(tip, tip + 1 + k, tip + 2 + k);
        }
        self.line(base[0], t, 1.0, edge);
        self.line(base[base.len() - 1], t, 1.0, edge);
    }

    /// The outline of a square of half-size `h` round `c`.
    pub fn square(&mut self, c: Pos2, h: f32, w: f32, col: egui::Color32) {
        let p = [c + vec2(-h, -h), c + vec2(h, -h), c + vec2(h, h), c + vec2(-h, h)];
        for k in 0..4 {
            // shortened so the corners don't overlap (they would show darker where see-through)
            let (a, b) = (p[k], p[(k + 1) % 4]);
            let t = (b - a).normalized() * (w * 0.5);
            self.line(a + t, b - t, w, col);
        }
    }

    /// A filled square of half-size `h`.
    pub fn square_fill(&mut self, c: Pos2, h: f32, col: egui::Color32) {
        let r = Rect::from_center_size(c, vec2(h * 2.0, h * 2.0));
        self.mesh.add_colored_rect(r, col);
    }
}

/// Add one bone symbol at `c` with radius `r` to the mesh.
fn paint_bone(m: &mut BoneMesh, c: Pos2, r: f32, shape: BoneShape, state: BoneState, fade: f32) {
    // flat, like MMD: a thin coloured ring (or square) and a small dot, nothing under them; the
    // bone the gizmo works on gets a slightly thicker line
    let col = bone_colour(state).gamma_multiply(fade);
    let w = if state == BoneState::Active { 2.4 } else { 1.6 };
    match shape {
        BoneShape::Physics => {
            m.ring(c, r * 0.6, 1.2, col.gamma_multiply(0.55));
            return;
        }
        BoneShape::Move | BoneShape::Ik => m.square(c, r * 0.85, w, col),
        BoneShape::Rotate => m.ring(c, r, w, col),
        BoneShape::Twist => {
            // ⊗: a cross inside the ring instead of the dot
            let r = r * 0.85;
            m.ring(c, r, w, col);
            let k = r * 0.55;
            for (a, b) in [(vec2(-k, -k), vec2(k, k)), (vec2(-k, k), vec2(k, -k))] {
                m.line(c + a, c + b, 1.4, col);
            }
            return;
        }
    }
    m.disc(c, r * 0.28, col);
}

/// Where every bone of a model is on screen (None: behind the camera).
fn bone_screen(model: &crate::scene::ModelInstance, proj: &Projector) -> Vec<Option<Pos2>> {
    (0..model.data.bones.len()).map(|i| proj.project(model.bone_world(i).w_axis.truncate()).map(|x| x.0)).collect()
}

/// Each shown, visible bone with a (visible) parent: (bone, its place, its parent's place).
fn link_pairs<'a>(model: &'a crate::scene::ModelInstance, screen: &'a [Option<Pos2>], show: impl Fn(usize) -> bool + 'a) -> impl Iterator<Item = (usize, Pos2, Pos2)> + 'a {
    let nb = model.data.bones.len();
    model.data.bones.iter().enumerate().filter_map(move |(i, b)| {
        if !b.visible || !show(i) || b.parent < 0 {
            return None;
        }
        let pi = b.parent as usize;
        if pi >= nb || !model.data.bones[pi].visible {
            return None;
        }
        Some((i, screen[i]?, screen[pi]?))
    })
}

/// The line from each shown, visible bone to its (visible) parent, with its stroke.
fn bone_links(painter: &egui::Painter, model: &crate::scene::ModelInstance, screen: &[Option<Pos2>], show: impl Fn(usize) -> bool, stroke: impl Fn(usize) -> Stroke) {
    for (i, sp, pp) in link_pairs(model, screen, show) {
        painter.line_segment([pp, sp], stroke(i));
    }
}

/// Which bones the Physics tool's bone overlay draws (the physics bones and every bone a rigid
/// body follows) and which of them light up (the bones of the hovered or picked parts).
fn phys_overlay_bones(nb: usize, physics_bones: &[bool], followed: &[i32], hot: impl Fn(usize) -> bool) -> (Vec<bool>, Vec<bool>) {
    let mut show: Vec<bool> = (0..nb).map(|i| physics_bones.get(i).copied().unwrap_or(false)).collect();
    let mut lit = vec![false; nb];
    for (k, &b) in followed.iter().enumerate() {
        let Ok(b) = usize::try_from(b) else { continue };
        if b < nb {
            show[b] = true;
            lit[b] |= hot(k);
        }
    }
    (show, lit)
}

/// Is a physics shape or joint drawn? On the model the Physics tool is open on, the tool's own
/// chip (`tool_on`) decides; elsewhere the display setting (`stage_on`). The hovered, picked
/// and selected part (`is_sel`) always shows, so picking still works with everything hidden.
fn phys_part_shown(mine: bool, tool_on: bool, stage_on: bool, is_sel: bool) -> bool {
    is_sel || if mine { tool_on } else { stage_on }
}

impl App {
    /// "Output W×H" at the bottom right of the view, beside the frame-mode buttons and in their
    /// HUD style (`end` is where it ends on their line). A click opens the same size controls as
    /// the Render page's Picture card, upward and right-aligned so it stays inside the view.
    /// Full view / show render area / render area only, as one segmented control; the index
    /// clicked (in `FRAME_MODES` order).
    pub fn frame_mode_buttons(&self, ui: &mut egui::Ui) -> Option<usize> {
        use crate::ui::icons;
        let cur = FRAME_MODES.iter().position(|m| *m == self.frame_mode).unwrap_or(0);
        icons::segmented(
            ui,
            &[
                (icons::FRAME_FULL, "Full view · the render size is set on the Render page"),
                (icons::FRAME_GUIDE, "Show render area"),
                (icons::FRAME_ONLY, "Render area only"),
            ],
            cur,
        )
    }

    fn output_size_button(&mut self, ui: &mut egui::Ui, end: egui::Pos2, line: egui::Rect, view: egui::Rect) {
        let text = format!("Output {}×{}", self.render_settings.width, self.render_settings.height);
        let font = egui::FontId::proportional(theme::TEXT_SM);
        let galley = ui.painter().layout_no_wrap(text, font, theme::HUD_TEXT_DIM);
        let r = egui::Rect::from_min_max(egui::pos2(end.x - galley.size().x - 16.0, line.top()), egui::pos2(end.x, line.bottom()));
        let resp = ui.interact(r, ui.id().with("output_size"), egui::Sense::click()).on_hover_text("Output picture size · click to change");
        let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
        let p = ui.painter_at(view);
        p.rect_filled(r, theme::RADIUS, if resp.hovered() || open { theme::OVERLAY_BG.gamma_multiply(1.25) } else { theme::OVERLAY_BG });
        let col = if resp.hovered() || open { theme::HUD_TEXT } else { theme::HUD_TEXT_DIM };
        p.galley_with_override_text_color(egui::pos2(r.left() + 8.0, r.center().y - galley.size().y / 2.0), galley, col);
        let width = (view.width() - 16.0).clamp(160.0, 300.0);
        let mut changed = false;
        egui::Popup::menu(&resp)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .align(egui::RectAlign::TOP_END)
            .align_alternatives(&[])
            .gap(4.0)
            .width(width)
            .show(|ui| {
                ui.label(RichText::new("Output size").size(theme::TEXT_SM).color(theme::TEXT_DIM));
                changed = crate::ui::render_ws::size_controls(ui, &mut self.render_settings);
                ui.separator();
                if ui.button("More output settings…").on_hover_text("Frame rate, length, file type: the Render page").clicked() {
                    self.go_mode(crate::app::Workspace::Render);
                    ui.close();
                }
            });
        if changed {
            // the unsaved-changes dot at once (it is otherwise checked about once a second)
            self.refresh_dirty(true);
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gizmo_grabs_within_10px_prefers_the_front_of_a_ring_and_free_rotates_inside() {
        // If this fails, the gizmo got harder to hit (a 10 px miss no longer grabs), the back of
        // a ring steals the click from its front, a plane square or the centre dot can't be
        // grabbed, or a drag inside the rings no longer turns freely.
        let line = |id, y: f32, front| Handle { id, segs: vec![(pos2(0.0, y), pos2(100.0, y), front)], area: Vec::new() };
        let h = [line(0, 0.0, true)];
        assert_eq!(pick_handle(&h, pos2(50.0, 9.5), HIT_PX, None), Some(0), "a 9.5 px miss still grabs");
        assert_eq!(pick_handle(&h, pos2(50.0, 11.0), HIT_PX, None), None, "11 px is a miss");
        let h = [line(1, 2.0, false), line(2, 8.0, true)];
        assert_eq!(pick_handle(&h, pos2(50.0, 0.0), HIT_PX, None), Some(2), "the front wins over a nearer back piece");
        assert_eq!(pick_handle(&h[..1], pos2(50.0, 0.0), HIT_PX, None), Some(1), "the back still grabs when nothing is in front");
        let square = Handle { id: G_PLANE + 2, segs: Vec::new(), area: vec![pos2(10.0, -5.0), pos2(20.0, -5.0), pos2(20.0, 5.0), pos2(10.0, 5.0)] };
        let h = [line(0, 0.0, true), square];
        assert_eq!(pick_handle(&h, pos2(15.0, 1.0), HIT_PX, None), Some(G_PLANE + 2), "a plane square over an arrow wins");
        assert_eq!(pick_handle(&[], pos2(10.0, 10.0), HIT_PX, Some((pos2(0.0, 0.0), 64.0))), Some(G_BALL), "inside the rings: free rotate");
        assert_eq!(pick_handle(&[], pos2(70.0, 0.0), HIT_PX, Some((pos2(0.0, 0.0), 64.0))), None);
    }

    #[test]
    fn the_gizmo_size_setting_and_the_drag_readout() {
        // If this fails, Transform gizmo size S / M / L stopped changing the gizmo, M is no longer
        // today's size, or the value shown while dragging lost its axis or sign.
        let (s, m, l) = (crate::prefs::gizmo_radius(0), crate::prefs::gizmo_radius(1), crate::prefs::gizmo_radius(2));
        assert!(s < m && m < l && m == 64.0, "{s} {m} {l}");
        assert_eq!(crate::prefs::Preferences::default().gizmo_size, 1, "M by default");
        assert_eq!(drag_readout(GizmoMode::Rotate, 0, Vec3::new(12.5, 0.0, 0.0)), "X +12.5°");
        assert_eq!(drag_readout(GizmoMode::Rotate, 1, Vec3::new(-3.0, 0.0, 0.0)), "Y −3.0°");
        assert_eq!(drag_readout(GizmoMode::Move, 2, Vec3::new(0.0, 0.0, 0.35)), "Z +0.35");
        assert_eq!(drag_readout(GizmoMode::Move, G_PLANE + 2, Vec3::new(0.2, -0.1, 0.0)), "XY +0.20, −0.10");
    }

    #[test]
    fn each_bone_gets_the_symbol_of_what_it_can_do() {
        // If this fails, a bone shows the wrong symbol (ring = rotate, square = move, ⊗ = twist,
        // orange square = IK, small faded ring = physics).
        use crate::model::{Bone, Ik};
        let rot = Bone::new("r", Vec3::ZERO, -1);
        assert_eq!(bone_shape(&rot, false), BoneShape::Rotate);
        let mv = Bone { movable: true, ..rot.clone() };
        assert_eq!(bone_shape(&mv, false), BoneShape::Move);
        let twist = Bone { fixed_axis: Some(Vec3::X), ..mv.clone() };
        assert_eq!(bone_shape(&twist, false), BoneShape::Twist, "a twist bone shows ⊗ even when it can move");
        let ik = Bone { ik: Some(Ik { target: 1, iterations: 40, limit_angle: 1.0, links: Vec::new() }), ..twist.clone() };
        assert_eq!(bone_shape(&ik, false), BoneShape::Ik);
        assert_eq!(bone_shape(&ik, true), BoneShape::Physics, "a bone physics moves is drawn as one");
    }

    #[test]
    fn selected_beats_moved_beats_ik_and_plain_in_a_bones_colour() {
        // If this fails, a selected bone isn't red, a moved but not keyed one isn't green, or
        // IK bones lose their orange.
        use BoneShape::*;
        assert_eq!(bone_state(Rotate, false, false, false), BoneState::Normal);
        assert_eq!(bone_state(Ik, false, false, false), BoneState::Ik);
        assert_eq!(bone_state(Ik, false, false, true), BoneState::Moved, "moved wins over IK");
        assert_eq!(bone_state(Move, true, false, true), BoneState::Selected, "selected wins over moved");
        assert_eq!(bone_state(Move, true, true, true), BoneState::Active);
        assert_eq!(bone_colour(BoneState::Normal), theme::BONE_NORMAL);
        assert_eq!(bone_colour(BoneState::Selected), theme::BONE_SELECTED);
        assert_eq!(bone_colour(BoneState::Active), theme::BONE_SELECTED);
        assert_eq!(bone_colour(BoneState::Moved), theme::BONE_MOVED);
        assert_eq!(bone_colour(BoneState::Ik), theme::BONE_IK);
        assert_ne!(theme::BONE_NORMAL, theme::KEY, "the keyed mark mustn't look like a bone");
    }

    #[test]
    fn a_bones_link_points_at_its_tail_bone_or_offset_or_nowhere() {
        // If this fails, bone links go back to parent → child, or a bone with no tail draws one.
        use crate::model::Bone;
        let b = Bone::new("b", Vec3::ZERO, -1);
        assert_eq!(bone_tail(&Bone { tail_bone: 3, ..b.clone() }, 10), Tail::Bone(3), "at a tail bone");
        assert_eq!(bone_tail(&Bone { tail_bone: 30, ..b.clone() }, 10), Tail::None, "a broken tail index: none");
        assert_eq!(bone_tail(&Bone { tail_offset: Vec3::Y, ..b.clone() }, 10), Tail::Offset(Vec3::Y), "an offset");
        assert_eq!(bone_tail(&b, 10), Tail::None, "no tail bone, zero offset: no link");
    }

    #[test]
    fn a_rings_link_starts_tangent_to_the_ring_like_a_cone() {
        // If this fails, a link starts at the bone's centre (MMD starts it at the ring's edge),
        // its sides don't touch the circle, or it draws inside the symbol.
        let (c, r, t) = (pos2(0.0, 0.0), 10.0, pos2(100.0, 0.0));
        let base = wedge_base(c, Outline::Ring(r), t).unwrap();
        for p in &base {
            assert!(((*p - c).length() - r).abs() < 1e-3, "on the ring, never inside: {p:?}");
        }
        for p in [base[0], base[base.len() - 1]] {
            assert!((p - c).dot(t - p).abs() < 1e-2, "the side is tangent at {p:?}");
        }
        assert!((base[0].y + base[base.len() - 1].y).abs() < 1e-3, "symmetric");
        assert!(base.iter().all(|p| p.x > 0.0), "only the half facing the tail");
        assert!(wedge_base(c, Outline::Ring(r), pos2(9.0, 0.0)).is_none(), "tail inside the ring: no link");
    }

    #[test]
    fn a_squares_link_starts_at_its_sides_facing_the_tail() {
        // If this fails, a movable bone's link starts at its centre or cuts through its square.
        let (c, h) = (pos2(0.0, 0.0), 10.0);
        let straight = wedge_base(c, Outline::Square(h), pos2(0.0, 100.0)).unwrap();
        let mut s = straight.clone();
        s.sort_by(|a, b| a.x.total_cmp(&b.x));
        assert_eq!(s, vec![pos2(-h, h), pos2(h, h)], "straight out from a side: that side's corners");
        let diag = wedge_base(c, Outline::Square(h), pos2(100.0, 80.0)).unwrap();
        assert_eq!(diag.len(), 3, "from a corner's direction: two sides, three corners: {diag:?}");
        assert!(diag.contains(&pos2(h, h)), "through the near corner");
        assert!(!diag.contains(&pos2(-h, -h)), "never the far corner");
        assert!(wedge_base(c, Outline::Square(h), pos2(5.0, 5.0)).is_none());
    }

    #[test]
    fn a_links_base_is_as_wide_as_the_symbol_at_any_size() {
        // If this fails, the link's base doesn't follow the symbol's size (Bone size, crowding).
        for r in [3.5, 7.0, 14.0] {
            let base = wedge_base(pos2(0.0, 0.0), symbol_outline(BoneShape::Rotate, r), pos2(0.0, 300.0)).unwrap();
            let w = (base[0] - base[base.len() - 1]).length();
            assert!(w > 2.0 * r * 0.95 && w < 2.0 * (r + 0.8) + 1e-3, "r {r}: base {w}");
        }
    }

    #[test]
    fn keyed_marks_follow_their_preference_and_the_playing_rule() {
        // If this fails, the yellow "keyed on this frame" dots show with the preference off, or
        // flicker during playback though "Key rings while playing" is off.
        assert!(keyed_marks_shown(true, false, false), "on, still: shown");
        assert!(!keyed_marks_shown(true, true, false), "playing: hidden by default");
        assert!(keyed_marks_shown(true, true, true), "playing, asked for: shown");
        assert!(!keyed_marks_shown(false, false, true), "the preference off: never");
        assert!(crate::prefs::Preferences::default().mark_keyed_bones, "on by default");
    }

    #[test]
    fn a_click_picks_a_bone_from_a_little_outside_its_symbol() {
        // If this fails, the bigger bone symbols can't be clicked near their edge.
        assert_eq!(bone_pick_radius(1.0), 12.0, "about 12 points at 100 %");
        assert!(bone_pick_radius(1.0) > BONE_R + 2.0);
    }

    #[test]
    fn bone_size_scales_the_click_area_with_the_symbols() {
        // If this fails, a bigger or smaller Bone size leaves the click area at the old size, or
        // the preference can be set outside 50-200 %.
        assert_eq!(bone_pick_radius(2.0), 2.0 * bone_pick_radius(1.0));
        assert_eq!(bone_pick_radius(0.5), 0.5 * bone_pick_radius(1.0));
        let mut p: crate::prefs::Preferences = serde_json::from_str(r#"{"bone_size": 7.0}"#).unwrap();
        p.sanitize();
        assert_eq!(p.bone_size, 2.0);
        assert_eq!(crate::prefs::Preferences::default().bone_size, 1.0);
        // crowding works from the scaled size: two bones 20 points apart fit at 50 %, not at 200 %
        let pts = [pos2(0.0, 0.0), pos2(20.0, 0.0)];
        assert_eq!(crowd_scale(&pts, BONE_R * 0.5)[0], 1.0);
        assert!(crowd_scale(&pts, BONE_R * 2.0)[0] < 1.0);
    }

    #[test]
    fn crowded_bones_shrink_by_their_nearest_neighbour_not_their_parent() {
        // If this fails, finger roots side by side (whose parent, the wrist, is far away) draw
        // over each other at full size, or lone bones shrink.
        let r = BONE_R;
        let pts = [pos2(0.0, 0.0), pos2(5.0, 0.0), pos2(200.0, 0.0), pos2(200.0, 100.0)];
        let k = crowd_scale(&pts, r);
        assert_eq!(k[0], 0.6, "touching: down to 60 %");
        assert_eq!(k[1], 0.6);
        assert_eq!(k[2], 1.0, "far from the rest: full size");
        assert_eq!(k[3], 1.0);
        let half = crowd_scale(&[pos2(0.0, 0.0), pos2(0.0, 0.8 * (2.0 * r + 2.0))], r);
        assert!((half[0] - 0.8).abs() < 1e-4, "in between: in proportion ({})", half[0]);
    }

    #[test]
    fn the_physics_bones_overlay_shows_the_followed_bones_and_lights_the_picked_parts_bone() {
        // If this fails, the Physics bones chip in the Physics tab shows the wrong bones, or a
        // picked hair part no longer lights up its bone in the view (phys_overlay_bones).
        // bones 0..4: bone 2 is a physics bone; bodies follow bone 1, bone 3 and none (-1)
        let (show, lit) = phys_overlay_bones(4, &[false, false, true, false], &[1, 3, -1], |k| k == 1);
        assert_eq!(show, vec![false, true, true, true]);
        assert_eq!(lit, vec![false, false, false, true], "only the picked body's bone lights up");
        // a body pointing past the bone list is ignored, not a crash
        let (show, _) = phys_overlay_bones(2, &[], &[7], |_| true);
        assert_eq!(show, vec![false, false]);
    }

    #[test]
    fn the_physics_tools_shapes_chip_hides_the_shapes_but_never_the_hovered_or_picked_part() {
        // If this fails, the Shapes / Joints chips in the Physics tab do nothing again (or hide
        // the part under the cursor, so picking in the view can't be seen): see phys_part_shown.
        assert!(phys_part_shown(true, true, false, false), "tool open, Shapes on: shown even with the display setting off");
        assert!(!phys_part_shown(true, false, true, false), "tool open, Shapes off: hidden even with the display setting on");
        assert!(phys_part_shown(true, false, false, true), "the hovered / picked part always shows");
        assert!(!phys_part_shown(false, true, false, false), "other models follow the display setting, not the tool's chip");
        assert!(phys_part_shown(false, false, true, false));
    }
}

/// The frame modes in the order of their buttons.
pub const FRAME_MODES: [crate::app::FrameMode; 3] = [crate::app::FrameMode::Full, crate::app::FrameMode::Guide, crate::app::FrameMode::Only];
