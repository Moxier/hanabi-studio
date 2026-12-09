//! Picking physics parts in the view while the Physics tool is open: a ray from the cursor
//! against every rigid body's live shape (and the joints, as small spheres, when they're
//! shown). Hover outlines the part with its name by the cursor; click selects, Shift adds,
//! Ctrl toggles, Alt takes the whole chain.

use crate::app::App;
use crate::physparts::{ray_shape, Chains};
use crate::ui::theme;
use crate::ui::viewport::Projector;
use egui::{vec2, Pos2, Rect};
use glam::{Vec3, Vec4};
use std::collections::BTreeSet;
use std::sync::Arc;

/// Radius of a joint's pick sphere.
const JOINT_R: f32 = 0.3;

impl App {
    /// The Physics tool is showing (its tab, or its own window): clicks in the view pick
    /// physics parts.
    pub fn physics_tool_open(&self) -> bool {
        use crate::ui::inspector::{InspCtx, InspTab};
        self.show_physics || (!self.home && self.ws == crate::app::Workspace::Animation && self.insp_ctx() == InspCtx::Bone && self.insp_tab(InspCtx::Bone) == InspTab::Physics)
    }

    /// The model the Physics tool works on: the selected one if it has physics parts, else the
    /// first that does.
    pub fn phys_model(&self) -> Option<usize> {
        let has = |i: usize| self.scene.models.get(i).is_some_and(|m| !m.data.rigid_bodies.is_empty());
        let by_pick = self.scene.model_by_id(self.phys_pick.model).filter(|&i| has(i));
        self.scene.selected.filter(|&i| has(i)).or(by_pick).or_else(|| (0..self.scene.models.len()).find(|&i| has(i)))
    }

    /// The chains of a model (worked out again when its parts change type or joints).
    pub fn chains_of(&mut self, mi: usize) -> Arc<Chains> {
        let m = &self.scene.models[mi];
        let key = crate::physparts::chains_key(&m.data);
        match &self.phys_chains {
            Some((id, k, c)) if *id == m.id && *k == key => c.clone(),
            _ => {
                let c = Arc::new(Chains::build(&m.data));
                self.phys_chains = Some((m.id, key, c.clone()));
                c
            }
        }
    }

    /// The physics overlay (shapes and joints in the view, the toolbar toggle and Shift+P):
    /// the Physics tool's own Shapes / Joints toggles while it is open, the Display settings
    /// otherwise, so it always changes what the view shows.
    pub fn phys_overlay_on(&self) -> bool {
        if self.physics_tool_open() {
            self.phys_tool_shapes || self.phys_tool_joints
        } else {
            self.scene.stage.show_rigid || self.scene.stage.show_joints
        }
    }

    pub fn toggle_phys_overlay(&mut self) {
        let on = !self.phys_overlay_on();
        if self.physics_tool_open() {
            self.phys_tool_shapes = on;
            self.phys_tool_joints = on;
        } else {
            self.scene.stage.show_rigid = on;
            self.scene.stage.show_joints = on;
        }
        self.set_status(if on { "Physics overlay on: rigid-body shapes and joints in the view · Shift+P" } else { "Physics overlay off · Shift+P" });
    }

    /// The part under a point of the view: (is joint, index).
    fn phys_hit(&self, mi: usize, proj: &Projector, p: Pos2) -> Option<(bool, usize)> {
        let m = &self.scene.models[mi];
        let ph = m.physics.as_ref()?;
        let inv = proj.vp.inverse();
        let ndc = vec2((p.x - proj.rect.left()) / proj.rect.width() * 2.0 - 1.0, 1.0 - (p.y - proj.rect.top()) / proj.rect.height() * 2.0);
        let un = |z: f32| {
            let v = inv * Vec4::new(ndc.x, ndc.y, z, 1.0);
            v.truncate() / v.w
        };
        // into the model's own space (the shapes are there)
        let to_model = m.world.inverse();
        // (the far plane may be at infinity: take the second point halfway in)
        let (a, b) = (to_model.transform_point3(un(-1.0)), to_model.transform_point3(un(0.0)));
        if !a.is_finite() || !b.is_finite() {
            return None;
        }
        let d = (b - a).normalize_or_zero();
        if d == Vec3::ZERO {
            return None;
        }
        if self.phys_tool_joints {
            let best = ph
                .debug_joints()
                .into_iter()
                .filter_map(|(ji, at, ..)| ray_shape(a, d, &glam::Mat4::from_translation(at), crate::model::Shape::Sphere, Vec3::splat(JOINT_R)).map(|t| (t, ji)))
                .min_by(|x, y| x.0.total_cmp(&y.0));
            if let Some((_, ji)) = best {
                return Some((true, ji));
            }
        }
        let shapes = ph.debug_shapes(&m.data);
        let first = |pad: f32| {
            shapes
                .iter()
                .filter_map(|(i, t, shape, size, _)| ray_shape(a, d, t, *shape, *size + Vec3::splat(pad)).map(|x| (x, *i)))
                .min_by(|x, y| x.0.total_cmp(&y.0))
                .map(|(_, i)| (false, i))
        };
        // thin parts (hair) sit inside the visible mesh: a near miss of a few pixels counts
        let c = &self.scene.camera;
        let px = c.distance.abs().max(1.0) * 2.0 * (c.fov.to_radians() * 0.5).tan() / proj.rect.height().max(1.0);
        first(0.0).or_else(|| first(6.0 * px))
    }

    /// Hover and clicks in the view while the Physics tool is open (instead of bone picking).
    pub fn phys_view(&mut self, ui: &mut egui::Ui, resp: &egui::Response, proj: &Projector, painter: &egui::Painter) {
        let Some(mi) = self.phys_model() else { return };
        let id = self.scene.models[mi].id;
        if self.phys_pick.model != id {
            self.phys_pick = crate::physparts::PhysPick { model: id, ..Default::default() };
        }
        let pointer = ui.input(|i| i.pointer.hover_pos()).filter(|p| proj.rect.contains(*p) && resp.hovered());
        let busy = resp.dragged() || ui.input(|i| i.pointer.any_down() && !resp.clicked());
        let hit = if busy { None } else { pointer.and_then(|p| self.phys_hit(mi, proj, p)) };
        self.phys_pick.hover = hit;
        if resp.clicked() {
            let mods = ui.input(|i| i.modifiers);
            let at = resp.interact_pointer_pos().and_then(|p| self.phys_hit(mi, proj, p));
            self.phys_click(mi, at, mods);
        }
        // the name by the cursor
        if let (Some((joint, i)), Some(p)) = (hit, pointer) {
            let chains = self.chains_of(mi);
            let d = &self.scene.models[mi].data;
            let text = if joint {
                let j = &d.joints[i];
                let side = |k: i32| if k >= 0 { chains.part_label(d, k as usize) } else { "-".into() };
                format!("Joint {} → {}", side(j.a), side(j.b))
            } else {
                chains.part_label(d, i)
            };
            let g = painter.layout_no_wrap(text, egui::FontId::proportional(theme::TEXT_SM), theme::TEXT_HI);
            let r = Rect::from_min_size(p + vec2(14.0, 10.0), g.size()).expand2(vec2(5.0, 3.0));
            painter.rect_filled(r, theme::RADIUS, theme::OVERLAY_BG);
            painter.rect_stroke(r, theme::RADIUS, egui::Stroke::new(1.0, theme::OVERLAY_EDGE), egui::StrokeKind::Inside);
            painter.galley(r.min + vec2(5.0, 3.0), g, theme::TEXT_HI);
        }
    }

    /// Select from a click: plain = only this, Shift adds, Ctrl toggles, Alt takes the whole
    /// chain; a click on nothing clears.
    pub fn phys_click(&mut self, mi: usize, hit: Option<(bool, usize)>, mods: egui::Modifiers) {
        let id = self.scene.models[mi].id;
        let keep = mods.shift || mods.command;
        let Some((joint, i)) = hit else {
            if !keep {
                self.phys_pick.bodies.clear();
                self.phys_pick.joints.clear();
                self.phys_sel = None;
            }
            return;
        };
        let mut parts: BTreeSet<usize> = [i].into();
        if mods.alt && !joint {
            let chains = self.chains_of(mi);
            if let Some((c, ..)) = chains.place.get(i).copied().flatten() {
                parts = chains.chains[c].parts().into_iter().collect();
                let name = chains.chains[c].name.clone();
                self.set_status(format!("{name}: {} parts selected", parts.len()));
            }
        }
        let p = &mut self.phys_pick;
        if !keep {
            p.bodies.clear();
            p.joints.clear();
        }
        let set = if joint { &mut p.joints } else { &mut p.bodies };
        if mods.command && !mods.alt && set.contains(&i) {
            set.remove(&i);
        } else {
            set.extend(parts);
        }
        p.scroll = true;
        self.phys_sel = if self.phys_pick.has(joint, i) { Some((id, joint, i)) } else { self.phys_pick.bodies.iter().next().map(|&b| (id, false, b)) };
    }

    /// Pick several parts at once (a chain from the list): plain = only these, Shift adds,
    /// Ctrl toggles them.
    pub fn phys_select_parts(&mut self, model: u64, parts: &[usize], mods: egui::Modifiers) {
        let p = &mut self.phys_pick;
        p.model = model;
        if mods.command && parts.iter().all(|i| p.bodies.contains(i)) {
            for i in parts {
                p.bodies.remove(i);
            }
        } else {
            if !(mods.shift || mods.command) {
                p.bodies.clear();
                p.joints.clear();
            }
            p.bodies.extend(parts.iter().copied());
        }
        self.phys_sel = parts.first().filter(|i| self.phys_pick.bodies.contains(i)).map(|&i| (model, false, i)).or_else(|| self.phys_pick.bodies.iter().next().map(|&i| (model, false, i)));
    }
}
