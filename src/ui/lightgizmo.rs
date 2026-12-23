//! Extra lights in the Animation view: a handle for each (click to select it) and, for the
//! selected light, the same Move / Rotate gizmo bones use. A point light only moves, a
//! directional light only turns, a spotlight does both (the toolbar's Move / Rotate picks).

use crate::app::{App, GizmoDrag, GizmoMode};
use crate::material::LightKind;
use crate::ui::theme;
use crate::ui::viewport::Projector;
use egui::{vec2, Color32, Pos2, Stroke};
use glam::{Quat, Vec3};

/// How far (in pixels) a click may be from a light's handle and still pick it.
pub const HANDLE_PICK: f32 = 12.0;

/// The gizmo a light gets: its kind decides when only one fits.
pub fn light_gizmo_mode(kind: LightKind, wanted: GizmoMode) -> GizmoMode {
    match kind {
        LightKind::Point => GizmoMode::Move,
        LightKind::Directional => GizmoMode::Rotate,
        LightKind::Spot => wanted,
    }
}

fn seg_dist(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
    (a + ab * t - p).length()
}

impl App {
    /// Draw the lights' handles and the selected light's gizmo, and handle their clicks and
    /// drags. Returns true when the lights took the pointer this frame (the bones then don't).
    pub(crate) fn light_handles(&mut self, ui: &mut egui::Ui, resp: &egui::Response, proj: &Projector, painter: &egui::Painter) -> bool {
        if self.scene.lights.is_empty() || self.sel_camera {
            return false;
        }
        let pointer = ui.input(|i| i.pointer.hover_pos()).filter(|p| proj.rect.contains(*p));
        // handles
        let mut hovered: Option<(u64, f32)> = None;
        let mut screen: Vec<(u64, Pos2)> = Vec::new();
        for o in &self.scene.lights {
            let (pos, dir) = o.world(&self.scene);
            let Some((sp, _)) = proj.project(pos) else { continue };
            screen.push((o.id, sp));
            let l = &o.light;
            let c = Color32::from_rgb((l.color[0].min(1.0) * 255.0) as u8, (l.color[1].min(1.0) * 255.0) as u8, (l.color[2].min(1.0) * 255.0) as u8);
            let col = if o.shown() { c } else { c.linear_multiply(0.35) };
            let sel = self.sel_light == Some(o.id);
            painter.circle_filled(sp, if sel { 7.0 } else { 5.5 }, col);
            painter.circle_stroke(sp, if sel { 10.0 } else { 8.0 }, Stroke::new(if sel { 2.0 } else { 1.0 }, if sel { theme::KIND_LIGHT } else { Color32::from_white_alpha(170) }));
            for k in 0..8 {
                let a = k as f32 / 8.0 * std::f32::consts::TAU;
                let d = vec2(a.cos(), a.sin());
                painter.line_segment([sp + d * 12.0, sp + d * 15.0], Stroke::new(1.0, col));
            }
            if l.kind != LightKind::Point {
                if let Some((ep, _)) = proj.project(pos + dir * 6.0) {
                    let v = ep - sp;
                    if v.length() > 1.0 {
                        painter.arrow(sp, v.normalized() * 30.0, Stroke::new(1.4, col));
                    }
                }
            }
            if let Some(mp) = pointer {
                let d = (mp - sp).length();
                if d < HANDLE_PICK && hovered.is_none_or(|h| d < h.1) {
                    hovered = Some((o.id, d));
                }
            }
        }
        if let Some((id, _)) = hovered {
            if let Some(&(_, sp)) = screen.iter().find(|s| s.0 == id) {
                let name = self.scene.light_by_id(id).map(|k| self.scene.lights[k].light.name.clone()).unwrap_or_default();
                painter.text(sp + vec2(0.0, 18.0), egui::Align2::CENTER_TOP, name, egui::FontId::proportional(theme::TEXT_SM), theme::TEXT_HI);
            }
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        // the selected light's gizmo
        let Some(k) = self.sel_light.and_then(|id| self.scene.light_by_id(id)) else {
            if resp.clicked() {
                if let Some((id, _)) = hovered {
                    self.select_light(id);
                    return true;
                }
            }
            return false;
        };
        let (pos, dir) = self.scene.lights[k].world(&self.scene);
        let bone = self.scene.lights[k].bone_matrix(&self.scene);
        let mode = light_gizmo_mode(self.scene.lights[k].light.kind, self.gizmo);
        let Some((cs, depth)) = proj.project(pos) else { return true };
        let cam_right = self.scene.camera.view().inverse().transform_vector3(Vec3::X).normalize_or(Vec3::X);
        let units_px = match proj.project(pos + cam_right) {
            Some((p1, _)) => 1.0 / (p1 - cs).length().max(1e-3),
            None => depth * 2.0 * (self.scene.camera.fov.to_radians() * 0.5).tan() / proj.rect.height(),
        };
        // the light gizmo is a little smaller than the bones' one, at every size
        let radius_px = 56.0 / 64.0 * crate::prefs::gizmo_radius(self.prefs.gizmo_size);
        let r_world = radius_px * units_px;
        let axes = [Vec3::X, Vec3::Y, Vec3::Z];
        let view_axis = (self.scene.camera.eye() - pos).normalize_or(Vec3::Z);
        let mut shapes: Vec<(usize, Vec<Pos2>)> = Vec::new();
        match mode {
            GizmoMode::Rotate => {
                for (ai, axis) in axes.iter().chain(std::iter::once(&view_axis)).enumerate() {
                    let rr = if ai == 3 { r_world * 1.22 } else { r_world };
                    let u = axis.any_orthonormal_vector();
                    let v = axis.cross(u);
                    let pts: Vec<Pos2> = (0..=64).filter_map(|s| proj.project(pos + (u * (s as f32 / 64.0 * std::f32::consts::TAU).cos() + v * (s as f32 / 64.0 * std::f32::consts::TAU).sin()) * rr).map(|x| x.0)).collect();
                    shapes.push((ai, pts));
                }
            }
            GizmoMode::Move => {
                for (ai, axis) in axes.iter().enumerate() {
                    if let Some((e, _)) = proj.project(pos + *axis * r_world) {
                        shapes.push((ai, vec![cs, e]));
                    }
                }
            }
        }
        let mut hover_axis = None;
        if let Some(mp) = pointer {
            let mut best = 7.0f32;
            for (ai, pts) in &shapes {
                for w in pts.windows(2) {
                    let d = seg_dist(mp, w[0], w[1]);
                    if d < best {
                        best = d;
                        hover_axis = Some(*ai);
                    }
                }
            }
        }
        if self.gizmo_drag.is_none() {
            self.gizmo_hover = hover_axis;
        }
        let active = self.gizmo_drag.as_ref().map(|d| d.axis).or(hover_axis);
        let colors = [theme::AXIS_X, theme::AXIS_Y, theme::AXIS_Z, theme::GIZMO_VIEW_RING];
        for (ai, pts) in &shapes {
            let hl = active == Some(*ai);
            let col = if hl { theme::GIZMO_HOVER } else { colors[*ai] };
            let width = if hl { 3.2 } else { 2.0 };
            if mode == GizmoMode::Move {
                painter.arrow(pts[0], pts[1] - pts[0], Stroke::new(width + 0.6, col));
            } else {
                painter.add(egui::Shape::line(pts.clone(), Stroke::new(width, col)));
            }
        }
        if resp.drag_started_by(egui::PointerButton::Primary) && !ui.input(|i| i.modifiers.alt) {
            if let (Some(ax), Some(mp)) = (hover_axis, pointer) {
                self.checkpoint();
                self.gizmo_drag = Some(GizmoDrag { axis: ax, last: mp, total: glam::Vec3::ZERO });
            }
        }
        if let (Some(drag), Some(mp)) = (self.gizmo_drag.clone(), pointer) {
            if resp.dragged_by(egui::PointerButton::Primary) {
                let axis = if drag.axis == 3 { view_axis } else { axes[drag.axis.min(2)] };
                match mode {
                    GizmoMode::Rotate => {
                        let wrap = |mut d: f32| {
                            if d > std::f32::consts::PI {
                                d -= std::f32::consts::TAU;
                            }
                            if d < -std::f32::consts::PI {
                                d += std::f32::consts::TAU;
                            }
                            d
                        };
                        let da = wrap((mp - cs).angle() - (drag.last - cs).angle());
                        let u = axis.any_orthonormal_vector() * r_world;
                        let sign = match (proj.project(pos + u), proj.project(pos + Quat::from_axis_angle(axis, 0.2) * u)) {
                            (Some((s0, _)), Some((s1, _))) => wrap((s1 - cs).angle() - (s0 - cs).angle()).signum(),
                            _ => 1.0,
                        };
                        let nd = Quat::from_axis_angle(axis, da * sign) * dir;
                        self.scene.lights[k].set_world_in(bone, pos, nd);
                    }
                    GizmoMode::Move => {
                        if let Some((e, _)) = proj.project(pos + axis * r_world) {
                            let d = e - cs;
                            let len = d.length().max(1.0);
                            let px = (mp - drag.last).dot(d / len);
                            self.scene.lights[k].set_world_in(bone, pos + axis * (px / len) * r_world, dir);
                        }
                    }
                }
                self.gizmo_drag = Some(GizmoDrag { axis: drag.axis, last: mp, total: drag.total });
            }
        }
        if resp.drag_stopped() {
            self.gizmo_drag = None;
        }
        if resp.clicked() && hover_axis.is_none() {
            match hovered {
                Some((id, _)) => self.select_light(id),
                // a click elsewhere leaves the light (and picks what's there, like before)
                None => {
                    self.sel_light = None;
                    return false;
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_of_light_gets_the_gizmo_that_fits_it() {
        // If this fails, a point light offers a rotate ring (it has no direction) or a
        // directional light a move arrow (its place doesn't matter), or a spotlight ignores
        // the toolbar's Move / Rotate.
        for want in [GizmoMode::Move, GizmoMode::Rotate] {
            assert_eq!(light_gizmo_mode(LightKind::Point, want), GizmoMode::Move);
            assert_eq!(light_gizmo_mode(LightKind::Directional, want), GizmoMode::Rotate);
            assert_eq!(light_gizmo_mode(LightKind::Spot, want), want);
        }
    }
}
