//! Tuning several physics parts together (a chain, or any parts picked together): the Feel
//! sliders (stiffness, bounce, weight, drag, with a root → tip fade) worked out from the
//! model's own values, ready-made feels, and the raw values under Advanced, where a value
//! that differs between the parts shows "—" and a typed value goes to all of them.

use crate::app::App;
use crate::model::{Joint, RigidBody, RigidMode, Shape};
use crate::physparts::{apply_feel, feel_key, Fade, Feel, FEEL_PRESETS};
use crate::ui::{icons, theme};
use egui::RichText;
use glam::Vec3;
use std::collections::BTreeSet;

/// A number box for one value of several parts: "—" when they differ; a change gives the new
/// value for all of them.
fn mixed(ui: &mut egui::Ui, vals: &[f32], speed: f64, min: f32, max: f32, decimals: usize, tip: &str) -> Option<f32> {
    let first = *vals.first()?;
    let same = vals.iter().all(|v| (v - first).abs() < 1e-6);
    let mut x = first;
    let mut dv = egui::DragValue::new(&mut x).speed(speed).range(min..=max).clamp_existing_to_range(false).max_decimals(decimals);
    if !same {
        dv = dv.custom_formatter(|_, _| "—".to_string());
    }
    let r = theme::num(ui, dv).on_hover_text(if same { tip.to_string() } else { format!("{tip} · the parts differ; a value typed or dragged here goes to all of them") });
    r.changed().then_some(x)
}

impl App {
    /// Store changed parts (several at once), like `commit_part`.
    pub fn commit_parts(&mut self, mi: usize, bodies: Vec<(usize, RigidBody)>, joints: Vec<(usize, Joint)>) {
        let m = &mut self.scene.models[mi];
        for (i, rb) in bodies {
            if m.phys_base.0.get(i) == Some(&rb) {
                m.phys_tweaks.bodies.remove(&i);
            } else {
                m.phys_tweaks.bodies.insert(i, rb);
            }
        }
        for (i, j) in joints {
            if m.phys_base.1.get(i) == Some(&j) {
                m.phys_tweaks.joints.remove(&i);
            } else {
                m.phys_tweaks.joints.insert(i, j);
            }
        }
        m.phys_tweaks.model_name = m.data.name.clone();
        m.apply_tweaks_to_data();
        m.physics_frozen = true;
        self.phys_pending = Some(m.id);
    }

    /// Apply a feel to the picked parts (from the model's own values) and remember it.
    fn set_feel(&mut self, mi: usize, parts: &BTreeSet<usize>, feel: Feel) {
        let chains = self.chains_of(mi);
        let m = &self.scene.models[mi];
        let base = m.phys_base.clone();
        let (b, j) = apply_feel((&base.0, &base.1), &chains, parts, &feel);
        let key = feel_key(parts);
        let m = &mut self.scene.models[mi];
        if feel.is_zero() {
            m.phys_tweaks.feel.remove(&key);
        } else {
            m.phys_tweaks.feel.insert(key, feel);
        }
        self.commit_parts(mi, b, j);
    }

    /// The Feel card for several picked parts.
    pub fn feel_card(&mut self, ui: &mut egui::Ui, mi: usize) {
        let parts: BTreeSet<usize> = self.phys_pick.bodies.iter().copied().filter(|&i| i < self.scene.models[mi].data.rigid_bodies.len()).collect();
        if parts.len() < 2 {
            return;
        }
        let chains = self.chains_of(mi);
        let key = feel_key(&parts);
        let cur = self.scene.models[mi].phys_tweaks.feel.get(&key).copied().unwrap_or_default();
        // what the picked parts are: a whole chain gets its name
        let title = chains
            .chains
            .iter()
            .find(|c| {
                let p: BTreeSet<usize> = c.parts().into_iter().collect();
                p == parts
            })
            .map(|c| format!("{} · {} parts", c.name, parts.len()))
            .unwrap_or_else(|| format!("{} parts", parts.len()));
        let moving = parts.iter().filter(|&&i| self.scene.models[mi].data.rigid_bodies[i].mode != RigidMode::FollowBone).count();
        let mut feel = cur;
        let mut changed = false;
        if !self.fold(ui, "phys.feel", "Feel", None, true) {
            return;
        }
        theme::card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(&title).strong());
                if moving == 0 {
                    ui.label(RichText::new("(these follow bones: only Weight matters)").size(10.5).color(theme::TEXT_DIM));
                }
            });
            // a representative part for the "original → new" tooltips
            let rep = *parts.iter().find(|&&i| self.scene.models[mi].data.rigid_bodies[i].mode != RigidMode::FollowBone).unwrap_or(parts.iter().next().unwrap());
            let (b0, j0) = {
                let m = &self.scene.models[mi];
                (m.phys_base.0[rep].clone(), m.phys_base.1.iter().find(|j| j.b == rep as i32).cloned())
            };
            let w = feel.weight_at(chains.root_to_tip(rep));
            let after = crate::physparts::feel_body(&b0, &feel, w);
            let jafter = j0.as_ref().map(|j| crate::physparts::feel_joint(j, &feel, w));
            let rows: [(&str, &str, f32, String); 4] = [
                ("Stiffness", "Soft ↔ stiff: joint springs and how far parts may turn", feel.stiffness, match (&j0, &jafter) {
                    (Some(a), Some(b)) => format!("Turn spring {:.1} → {:.1} (first part)", a.spring_ang.length(), b.spring_ang.length()),
                    _ => "No joint on the first part".into(),
                }),
                ("Bounce", "Calm ↔ bouncy: less turn damping swings more", feel.bounce, format!("Turn damping {:.3} → {:.3} (first part)", b0.angular_damping, after.angular_damping)),
                ("Weight", "Light ↔ heavy", feel.weight, format!("Mass {:.3} → {:.3} (first part)", b0.mass, after.mass)),
                ("Drag", "Free ↔ floaty: move damping", feel.drag, format!("Move damping {:.3} → {:.3} (first part)", b0.linear_damping, after.linear_damping)),
            ];
            for (k, (name, tip, val, detail)) in rows.into_iter().enumerate() {
                ui.horizontal(|ui| {
                    let mut pct = val * 100.0;
                    if let Some(v) = theme::value_label(ui, name, theme::LABEL_COL, pct, 0.0) {
                        pct = v;
                        changed = true;
                    }
                    let r = ui.add(egui::Slider::new(&mut pct, -100.0..=100.0).suffix(" %").fixed_decimals(0)).on_hover_text(format!("{tip} · 0 = as the model made it\n{detail}"));
                    changed |= r.changed();
                    let v = pct / 100.0;
                    match k {
                        0 => feel.stiffness = v,
                        1 => feel.bounce = v,
                        2 => feel.weight = v,
                        _ => feel.drag = v,
                    }
                });
            }
            theme::labelled_row(ui, "Strongest", "Where along the chain the change is strongest (hair is usually tuned root → tip)", |ui| {
                if let Some(i) = theme::chips(ui, &[
                    ("Everywhere", "The same along the whole chain", feel.fade == Fade::Even),
                    ("Root → tip", "Strongest at the root, fading to the tip", feel.fade == Fade::RootToTip),
                    ("Tip → root", "Strongest at the tip, fading to the root", feel.fade == Fade::TipToRoot),
                ]) {
                    feel.fade = [Fade::Even, Fade::RootToTip, Fade::TipToRoot][i];
                    changed = true;
                }
            });
            ui.label(RichText::new("Ready-made").size(11.0).color(theme::TEXT_DIM));
            let mut preset = None;
            let mut back = false;
            theme::action_grid(ui, 2, |g| {
                for (k, (name, tip, _)) in FEEL_PRESETS.iter().enumerate() {
                    if g.button(true, icons::PHYSICS, name, tip).clicked() {
                        preset = Some(k);
                    }
                }
                back = g.wide(!cur.is_zero(), icons::RESET, "Back to the model's feel", "Every slider to 0: exactly the model's own values").clicked();
            });
            if let Some(k) = preset {
                feel = FEEL_PRESETS[k].2;
                changed = true;
                self.set_status(format!("{} on {title}", FEEL_PRESETS[k].0));
            }
            if back {
                feel = Feel::default();
                changed = true;
            }
        });
        if changed && feel != cur {
            self.set_feel(mi, &parts, feel);
        }
    }

    /// The raw values of several picked parts (folded): shape, size, mass, damping, bounce,
    /// friction, and their joints' limits and springs.
    pub fn multi_advanced(&mut self, ui: &mut egui::Ui, mi: usize) {
        let parts: Vec<usize> = self.phys_pick.bodies.iter().copied().filter(|&i| i < self.scene.models[mi].data.rigid_bodies.len()).collect();
        if parts.len() < 2 || !self.fold(ui, "phys.advanced", "Advanced (raw values)", None, false) {
            return;
        }
        let d = self.scene.models[mi].data.clone();
        let mut bodies: Vec<RigidBody> = parts.iter().map(|&i| d.rigid_bodies[i].clone()).collect();
        let jidx: Vec<usize> = (0..d.joints.len()).filter(|&k| d.joints[k].b >= 0 && parts.contains(&(d.joints[k].b as usize))).collect();
        let mut joints: Vec<Joint> = jidx.iter().map(|&k| d.joints[k].clone()).collect();
        let (mut bch, mut jch) = (false, false);
        theme::card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(format!("{} parts · {} joints · “—”: the parts differ", parts.len(), joints.len())).size(10.5).color(theme::TEXT_DIM));
            // type and shape
            let modes = [RigidMode::Physics, RigidMode::PhysicsWithBonePosition, RigidMode::FollowBone];
            let cur_mode = bodies.iter().all(|b| b.mode == bodies[0].mode).then_some(bodies[0].mode);
            theme::labelled_row(ui, "Type", "How the parts move", |ui| {
                if let Some(k) = theme::chips(ui, &[
                    ("Physics", "Moved by physics", cur_mode == Some(modes[0])),
                    ("+ bone pos.", "Physics, kept at the bone's position", cur_mode == Some(modes[1])),
                    ("Follow bone", "Moves with its bone (a collision shape)", cur_mode == Some(modes[2])),
                ]) {
                    for b in &mut bodies {
                        b.mode = modes[k];
                    }
                    bch = true;
                }
            });
            let shapes = [Shape::Sphere, Shape::Box, Shape::Capsule];
            let cur_shape = bodies.iter().all(|b| b.shape == bodies[0].shape).then_some(bodies[0].shape);
            theme::labelled_row(ui, "Shape", "The collision shape", |ui| {
                if let Some(k) = theme::chips(ui, &[("Sphere", "Ball", cur_shape == Some(shapes[0])), ("Box", "Box", cur_shape == Some(shapes[1])), ("Capsule", "Rounded rod", cur_shape == Some(shapes[2]))]) {
                    for b in &mut bodies {
                        b.shape = shapes[k];
                    }
                    bch = true;
                }
            });
            theme::labelled_row(ui, "Size", "Radius / half sizes (x, y, z)", |ui| {
                for a in 0..3 {
                    let vals: Vec<f32> = bodies.iter().map(|b| b.size[a]).collect();
                    if let Some(v) = mixed(ui, &vals, 0.01, 0.01, 100.0, 3, ["x", "y", "z"][a]) {
                        for b in &mut bodies {
                            b.size[a] = v.max(0.01);
                        }
                        bch = true;
                    }
                }
            });
            type Get = fn(&RigidBody) -> f32;
            type Set = fn(&mut RigidBody, f32);
            let fields: [(&str, &str, Get, Set, f32, f32); 5] = [
                ("Mass", "Heavier parts push lighter ones and swing more slowly", |b| b.mass, |b, v| b.mass = v, 0.001, 100.0),
                ("Move damp.", "Move damping: 0 = moves freely, 1 = stops almost at once", |b| b.linear_damping, |b, v| b.linear_damping = v, 0.0, 0.999),
                ("Turn damp.", "Turn damping: 0 = swings freely, 1 = barely swings", |b| b.angular_damping, |b, v| b.angular_damping = v, 0.0, 0.999),
                ("Bounce", "How much it bounces off other parts", |b| b.restitution, |b, v| b.restitution = v, 0.0, 1.0),
                ("Friction", "How much it grips when sliding against other parts", |b| b.friction, |b, v| b.friction = v, 0.0, 2.0),
            ];
            for (name, tip, get, set, min, max) in fields {
                theme::labelled_row(ui, name, tip, |ui| {
                    let vals: Vec<f32> = bodies.iter().map(get).collect();
                    if let Some(v) = mixed(ui, &vals, 0.005, min, max, 3, tip) {
                        for b in &mut bodies {
                            set(b, v);
                        }
                        bch = true;
                    }
                });
            }
            if !joints.is_empty() {
                ui.separator();
                type JGet = fn(&Joint) -> Vec3;
                type JSet = fn(&mut Joint, Vec3);
                let jf: [(&str, &str, JGet, JSet, bool); 6] = [
                    ("Move min", "Lowest move along each axis", |j| j.lin_min, |j, v| j.lin_min = v, false),
                    ("Move max", "Highest move along each axis", |j| j.lin_max, |j, v| j.lin_max = v, false),
                    ("Turn min °", "Lowest turn around each axis", |j| j.ang_min, |j, v| j.ang_min = v, true),
                    ("Turn max °", "Highest turn around each axis", |j| j.ang_max, |j, v| j.ang_max = v, true),
                    ("Move spring", "How strongly it springs back into place", |j| j.spring_lin, |j, v| j.spring_lin = v, false),
                    ("Turn spring", "How strongly it springs back to its angle", |j| j.spring_ang, |j, v| j.spring_ang = v, false),
                ];
                for (name, tip, get, set, deg) in jf {
                    theme::labelled_row(ui, name, tip, |ui| {
                        for a in 0..3 {
                            let vals: Vec<f32> = joints.iter().map(|j| if deg { get(j)[a].to_degrees() } else { get(j)[a] }).collect();
                            if let Some(v) = mixed(ui, &vals, if deg { 0.5 } else { 0.01 }, -10000.0, 10000.0, 3, &format!("{tip} ({})", ["x", "y", "z"][a])) {
                                for j in &mut joints {
                                    let mut x = get(j);
                                    x[a] = if deg { v.to_radians() } else { v };
                                    set(j, x);
                                }
                                jch = true;
                            }
                        }
                    });
                }
            }
        });
        if bch || jch {
            let b = if bch { parts.iter().copied().zip(bodies).collect() } else { Vec::new() };
            let j = if jch { jidx.into_iter().zip(joints).collect() } else { Vec::new() };
            self.commit_parts(mi, b, j);
        }
    }
}
