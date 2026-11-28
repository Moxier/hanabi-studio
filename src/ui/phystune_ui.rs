//! Physics panel. "Global": live settings for the whole scene (gravity, time step, sub-steps,
//! damping and spring multipliers, wind, stability) and display switches. "Parts": every rigid
//! body and joint of a model, each editable; changes rebuild that model's simulation, reset it
//! to the animation pose, and are saved to the model's preset file (the model file is never
//! changed).

use crate::app::App;
use crate::model::{RigidMode, Shape};
use crate::physics::BigMove;
use crate::ui::theme;
use egui::{vec2, Color32, RichText};
use glam::Vec3;

fn vec3_edit(ui: &mut egui::Ui, v: &mut Vec3, speed: f64, deg: bool) -> bool {
    let mut changed = false;
    for (k, label) in ["x", "y", "z"].iter().enumerate() {
        let mut x = if deg { v[k].to_degrees() } else { v[k] };
        let r = ui.add(egui::DragValue::new(&mut x).speed(speed).prefix(format!("{label} ")).max_decimals(3));
        if r.changed() {
            v[k] = if deg { x.to_radians() } else { x };
            changed = true;
        }
    }
    changed
}

fn mode_name(m: RigidMode) -> &'static str {
    match m {
        RigidMode::FollowBone => "Follow bone",
        RigidMode::Physics => "Physics",
        RigidMode::PhysicsWithBonePosition => "Physics + bone position",
    }
}

fn mode_color(m: RigidMode) -> Color32 {
    match m {
        RigidMode::FollowBone => Color32::from_rgb(90, 200, 255),
        RigidMode::Physics => Color32::from_rgb(255, 170, 60),
        RigidMode::PhysicsWithBonePosition => Color32::from_rgb(140, 230, 120),
    }
}

/// Everything the Physics window can change, for undo / redo.
#[derive(Clone, PartialEq)]
pub struct PhysState {
    pub label: String,
    cfg: crate::physics::PhysicsCfg,
    substeps: u32,
    physics_on: bool,
    models: Vec<(u64, bool, crate::phystune::PhysicsTweaks)>,
}

impl PhysState {
    fn same(&self, o: &PhysState) -> bool {
        self.cfg == o.cfg && self.substeps == o.substeps && self.physics_on == o.physics_on && self.models == o.models
    }
}

impl App {
    pub fn phys_snapshot(&self, label: &str) -> PhysState {
        PhysState {
            label: label.to_string(),
            cfg: self.scene.physics_cfg.clone(),
            substeps: self.scene.stage.physics_substeps,
            physics_on: self.scene.stage.physics,
            models: self.scene.models.iter().map(|m| (m.id, m.physics_enabled, m.phys_tweaks.clone())).collect(),
        }
    }

    /// Put a saved physics state back: settings, per-model on/off and part tweaks (models whose
    /// tweaks changed are rebuilt and their presets saved), then reset to the animation pose.
    fn phys_restore(&mut self, st: &PhysState) {
        self.scene.physics_cfg = st.cfg.clone();
        self.scene.stage.physics_substeps = st.substeps;
        self.scene.stage.physics = st.physics_on;
        for (id, on, tw) in &st.models {
            if let Some(i) = self.scene.model_by_id(*id) {
                let m = &mut self.scene.models[i];
                m.physics_enabled = *on;
                if &m.phys_tweaks != tw {
                    m.phys_tweaks = tw.clone();
                    m.rebuild_physics();
                }
                m.physics_frozen = false;
            }
        }
        self.phys_pending = None;
        self.phys_warning = None;
        self.scene.force_reset_physics();
    }

    /// Record an undo step (for changes made outside the Physics window, e.g. by the AI).
    pub fn phys_push_undo(&mut self, label: &str) {
        let st = self.phys_snapshot(label);
        self.phys_undo.push(st);
        if self.phys_undo.len() > 100 {
            self.phys_undo.remove(0);
        }
        self.phys_redo.clear();
    }

    pub fn phys_undo(&mut self) {
        let Some(prev) = self.phys_undo.pop() else {
            self.set_status("Nothing to undo in physics");
            return;
        };
        let cur = self.phys_snapshot(&prev.label);
        self.phys_redo.push(cur);
        self.phys_restore(&prev);
        self.set_status(format!("Undid: {}", prev.label));
    }

    pub fn phys_redo(&mut self) {
        let Some(next) = self.phys_redo.pop() else { return };
        let cur = self.phys_snapshot(&next.label);
        self.phys_undo.push(cur);
        self.phys_restore(&next);
        self.set_status(format!("Redid: {}", next.label));
    }

    /// Whether the mouse is over the Physics window (Ctrl+Z then undoes physics edits).
    pub fn phys_hovered(&self, ctx: &egui::Context) -> bool {
        self.show_physics && ctx.pointer_hover_pos().map(|p| self.phys_win_rect.contains(p)).unwrap_or(false)
    }

    pub fn physics_window(&mut self, ctx: &egui::Context) {
        self.physics_apply_pending(ctx);
        if !self.show_physics {
            return;
        }
        let before = self.phys_snapshot("");
        let mut action: Option<bool> = None; // Some(true) undo, Some(false) redo
        let mut open = true;
        let resp = egui::Window::new("Physics").open(&mut open).default_width(440.0).default_height(620.0).resizable(true).show(ctx, |ui| {
            // Undo / redo for everything in this window
            ui.horizontal(|ui| {
                let ul = self.phys_undo.last().map(|s| format!("Undo: {} · Ctrl+Z", s.label)).unwrap_or_else(|| "Nothing to undo".into());
                if ui.add_enabled(!self.phys_undo.is_empty(), egui::Button::new("⟲ Undo")).on_hover_text(ul).clicked() {
                    action = Some(true);
                }
                let rl = self.phys_redo.last().map(|s| format!("Redo: {} · Ctrl+Y", s.label)).unwrap_or_else(|| "Nothing to redo".into());
                if ui.add_enabled(!self.phys_redo.is_empty(), egui::Button::new("⟳ Redo")).on_hover_text(rl).clicked() {
                    action = Some(false);
                }
                ui.label(RichText::new(format!("{} step(s)", self.phys_undo.len())).size(10.5).color(theme::TEXT_DIM));
            });
            // Flips: a skirt or hair chain stayed turned over (left as it is, but worth a look).
            let flips: u32 = self.scene.models.iter().filter_map(|m| m.physics.as_ref().map(|p| p.flip_events)).sum();
            if flips > self.phys_flips_seen {
                let parts: Vec<String> = self
                    .scene
                    .models
                    .iter()
                    .filter_map(|m| m.physics.as_ref().filter(|p| p.flip_events > 0).map(|p| p.last_flip.iter().take(6).filter_map(|&b| m.data.bones.get(b).map(|x| x.name.clone())).collect::<Vec<_>>()))
                    .flatten()
                    .collect();
                egui::Frame::new().fill(Color32::from_rgb(55, 45, 25)).stroke(egui::Stroke::new(1.0, theme::KEY)).corner_radius(egui::CornerRadius::same(6)).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(egui::Label::new(RichText::new(format!("⚠ Part of a skirt or hair turned over and stayed there (frame {:.0}): {}", self.scene.frame, parts.join(", "))).color(Color32::from_rgb(255, 225, 160))).selectable(true));
                    ui.horizontal(|ui| {
                        if ui.button("⟲ Reset to animation pose").clicked() {
                            self.scene.force_reset_physics();
                        }
                        if ui.button("Dismiss").clicked() {
                            self.phys_flips_seen = flips;
                        }
                    });
                });
            }
            // Warnings with a way back
            let blown: u32 = self.scene.models.iter().filter_map(|m| m.physics.as_ref().map(|p| p.blowups)).sum();
            if blown > self.phys_blowups_seen || self.phys_warning.is_some() {
                egui::Frame::new().fill(Color32::from_rgb(70, 40, 30)).stroke(egui::Stroke::new(1.0, Color32::from_rgb(255, 150, 90))).corner_radius(egui::CornerRadius::same(6)).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let text = match &self.phys_warning {
                        Some((_, w)) => w.clone(),
                        None => format!("Parts flew off and were put back on their bones ({} time(s)). If this started after a change, undo it.", blown - self.phys_blowups_seen),
                    };
                    ui.add(egui::Label::new(RichText::new(format!("⚠ {text}")).color(Color32::from_rgb(255, 210, 170))).selectable(true));
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!self.phys_undo.is_empty(), egui::Button::new("⟲ Undo last change")).clicked() {
                            action = Some(true);
                        }
                        if ui.button("⟲ Reset to animation pose").clicked() {
                            self.scene.force_reset_physics();
                        }
                        if ui.button("Dismiss").clicked() {
                            self.phys_warning = None;
                            self.phys_blowups_seen = blown;
                        }
                    });
                });
            }
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.scene.stage.physics, "Simulate physics");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("⟲ Reset to animation pose").on_hover_text("Put every physics part back on its bone at this frame, then let it settle").clicked() {
                        self.scene.force_reset_physics();
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.scene.stage.show_rigid, "Show rigid bodies");
                ui.checkbox(&mut self.scene.stage.show_joints, "Show joints");
                ui.checkbox(&mut self.scene.stage.show_physics_bones, "Physics bones");
            });
            ui.horizontal(|ui| {
                for (t, label) in [(0u8, "Global"), (1u8, "Parts")] {
                    if ui.selectable_label(self.phys_tab == t, RichText::new(label).size(13.0)).clicked() {
                        self.phys_tab = t;
                    }
                }
            });
            ui.separator();
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                if self.phys_tab == 0 {
                    self.physics_global_ui(ui);
                } else {
                    self.physics_parts_ui(ui);
                }
            });
        });
        if let Some(r) = resp {
            self.phys_win_rect = r.response.rect;
        }
        self.show_physics = open;
        let after = self.phys_snapshot("");
        if !after.same(&before) {
            if !self.phys_edit_open {
                let label = if after.cfg != before.cfg || after.substeps != before.substeps || after.physics_on != before.physics_on {
                    "global physics setting".to_string()
                } else {
                    let changed: Vec<String> = after
                        .models
                        .iter()
                        .zip(&before.models)
                        .filter(|(a, b)| a != b)
                        .filter_map(|(a, _)| self.scene.model_by_id(a.0).map(|i| self.scene.models[i].data.name.clone()))
                        .collect();
                    format!("physics of {}", changed.join(", "))
                };
                let mut b = before;
                b.label = label;
                self.phys_undo.push(b);
                if self.phys_undo.len() > 100 {
                    self.phys_undo.remove(0);
                }
                self.phys_redo.clear();
            }
            self.phys_edit_open = true;
        }
        if !ctx.input(|i| i.pointer.any_down()) {
            self.phys_edit_open = false;
        }
        match action {
            Some(true) => self.phys_undo(),
            Some(false) => self.phys_redo(),
            None => {}
        }
    }

    fn physics_global_ui(&mut self, ui: &mut egui::Ui) {
        let dflt = crate::physics::PhysicsCfg::default();
        let mut fixes: Vec<crate::app::ValueFix> = Vec::new();
        let c = &mut self.scene.physics_cfg;
        theme::section(ui, "Simulation (live)");
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut c.gravity, 0.0..=300.0));
            vlabel!(ui, fixes, "Gravity", 0.0, c.gravity, dflt.gravity, [] |a| Some(&mut a.scene.physics_cfg.gravity));
        });
        ui.horizontal(|ui| {
            vlabel!(ui, fixes, "Gravity direction", 0.0, c.gravity_dir, dflt.gravity_dir, [] |a| Some(&mut a.scene.physics_cfg.gravity_dir));
            for v in c.gravity_dir.iter_mut() {
                ui.add(egui::DragValue::new(v).speed(0.02).range(-1.0..=1.0));
            }
            if ui.small_button("Down").clicked() {
                c.gravity_dir = [0.0, -1.0, 0.0];
            }
        });
        ui.horizontal(|ui| {
            ui.label("Time step");
            let label = |v: f32| if v <= 0.0 { "Follow frame rate".to_string() } else { format!("Fixed 1/{:.0} s", 1.0 / v) };
            egui::ComboBox::from_id_salt("phys_step").selected_text(label(c.fixed_step)).show_ui(ui, |ui| {
                for v in [0.0, 1.0 / 60.0, 1.0 / 120.0, 1.0 / 240.0] {
                    ui.selectable_value(&mut c.fixed_step, v, label(v));
                }
            })
            .response
            .on_hover_text("Follow frame rate: sub-steps per frame · Fixed: equal steps at any frame rate");
        });
        let follow = c.fixed_step <= 0.0;
        ui.horizontal(|ui| {
            ui.add_enabled(follow, egui::Slider::new(&mut self.scene.stage.physics_substeps, 1..=8)).on_disabled_hover_text("Used with “Follow frame rate”");
            vlabel!(ui, fixes, "Sub-steps per frame", 0.0, self.scene.stage.physics_substeps, crate::scene::StageSettings::default().physics_substeps, [] |a| Some(&mut a.scene.stage.physics_substeps));
        });
        let c = &mut self.scene.physics_cfg;
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut c.damping_mul, 0.0..=3.0).step_by(0.05)).on_hover_text("Multiplies every part's damping: higher = calmer, less swinging");
            vlabel!(ui, fixes, "Damping ×", 0.0, c.damping_mul, dflt.damping_mul, [] |a| Some(&mut a.scene.physics_cfg.damping_mul));
        });
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut c.spring_mul, 0.0..=4.0).step_by(0.05)).on_hover_text("Multiplies every joint spring: higher = parts spring back to shape faster");
            vlabel!(ui, fixes, "Spring stiffness ×", 0.0, c.spring_mul, dflt.spring_mul, [] |a| Some(&mut a.scene.physics_cfg.spring_mul));
        });
        theme::section(ui, "Wind");
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut c.wind_strength, 0.0..=200.0));
            vlabel!(ui, fixes, "Strength", 0.0, c.wind_strength, dflt.wind_strength, [] |a| Some(&mut a.scene.physics_cfg.wind_strength));
        });
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut c.wind_dir, -180.0..=180.0));
            vlabel!(ui, fixes, "Direction (°)", 0.0, c.wind_dir, dflt.wind_dir, [] |a| Some(&mut a.scene.physics_cfg.wind_dir));
        });
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut c.wind_gusts, 0.0..=1.0));
            vlabel!(ui, fixes, "Gusts (noise)", 0.0, c.wind_gusts, dflt.wind_gusts, [] |a| Some(&mut a.scene.physics_cfg.wind_gusts));
        });
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut c.air_drag, 0.0..=1.0));
            vlabel!(ui, fixes, "Air drag", 0.0, c.air_drag, dflt.air_drag, [] |a| Some(&mut a.scene.physics_cfg.air_drag));
        });
        theme::section(ui, "Stability");
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut c.max_speed, 20.0..=1000.0).logarithmic(true));
            vlabel!(ui, fixes, "Speed limit", 0.0, c.max_speed, dflt.max_speed, [] |a| Some(&mut a.scene.physics_cfg.max_speed));
        });
        ui.horizontal(|ui| {
            ui.label("After a sudden big move");
            egui::ComboBox::from_id_salt("bigmove")
                .selected_text(match c.big_move {
                    BigMove::Snap => "Snap back",
                    BigMove::Soften => "Carry along",
                    BigMove::Off => "Do nothing",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut c.big_move, BigMove::Snap, "Snap back").on_hover_text("Put hair and cloth straight back on their bones");
                    ui.selectable_value(&mut c.big_move, BigMove::Soften, "Carry along").on_hover_text("Move them with the character, keeping a little swing");
                    ui.selectable_value(&mut c.big_move, BigMove::Off, "Do nothing");
                });
        });
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut c.big_move_dist, 0.5..=30.0));
            vlabel!(ui, fixes, "Big move = more than (units/frame)", 0.0, c.big_move_dist, dflt.big_move_dist, [] |a| Some(&mut a.scene.physics_cfg.big_move_dist));
        });
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut c.settle_steps, 0..=200));
            vlabel!(ui, fixes, "Settle steps after a jump", 0.0, c.settle_steps, dflt.settle_steps, [] |a| Some(&mut a.scene.physics_cfg.settle_steps));
        });
        self.apply_value_fixes(fixes);
        ui.horizontal(|ui| {
            if ui.button("Defaults").on_hover_text("Scene physics settings back to their defaults (part tweaks stay)").clicked() {
                self.scene.physics_cfg = Default::default();
                self.scene.stage.physics_substeps = 2;
            }
        });
        let snaps: u32 = self.scene.models.iter().filter_map(|m| m.physics.as_ref().map(|p| p.snaps)).sum();
        ui.label(RichText::new(format!("Sudden moves caught so far: {snaps}")).size(10.5).color(theme::TEXT_DIM));
        theme::section(ui, "Per model");
        for m in &mut self.scene.models {
            if m.physics.is_some() {
                let failed = m.physics.as_ref().map(|p| p.failed).unwrap_or(false);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut m.physics_enabled, m.data.name.clone());
                    if !m.phys_tweaks.is_empty() {
                        ui.label(RichText::new(format!("{} tweaked parts", m.phys_tweaks.bodies.len() + m.phys_tweaks.joints.len())).size(10.5).color(theme::KEY));
                    }
                    if failed {
                        ui.label(RichText::new("physics stopped (bad data)").size(10.5).color(Color32::from_rgb(255, 130, 120)));
                    }
                });
            }
        }
    }

    fn physics_parts_ui(&mut self, ui: &mut egui::Ui) {
        let with_phys: Vec<(u64, String)> = self.scene.models.iter().filter(|m| m.physics.is_some() || !m.data.rigid_bodies.is_empty()).map(|m| (m.id, m.data.name.clone())).collect();
        if with_phys.is_empty() {
            ui.label(RichText::new("No model with physics in the scene.").color(theme::TEXT_DIM));
            return;
        }
        // Which model
        let cur_id = self.phys_model().map(|i| self.scene.models[i].id).unwrap_or(with_phys[0].0);
        let Some(mi) = self.scene.model_by_id(cur_id) else { return };
        ui.horizontal(|ui| {
            ui.label("Model");
            egui::ComboBox::from_id_salt("phys_model").selected_text(self.scene.models[mi].data.name.clone()).show_ui(ui, |ui| {
                for (id, name) in &with_phys {
                    if ui.selectable_label(*id == cur_id, name).clicked() {
                        self.phys_sel = Some((*id, false, usize::MAX));
                        if let Some(i) = self.scene.model_by_id(*id) {
                            self.scene.selected = Some(i);
                        }
                    }
                }
            });
        });
        // Preset status
        let (n_tweaks, key) = {
            let m = &self.scene.models[mi];
            (m.phys_tweaks.bodies.len() + m.phys_tweaks.joints.len(), m.file_key.clone())
        };
        theme::card(ui, |ui| {
            ui.set_width(ui.available_width());
            if n_tweaks == 0 {
                ui.label(RichText::new("Using the model's own physics").size(11.0).color(theme::TEXT_DIM)).on_hover_text("Changes are saved with the project; the model file is never changed");
            } else {
                ui.label(RichText::new(format!("{n_tweaks} part(s) changed · saved with the project")).size(11.5).color(theme::KEY));
            }
            ui.horizontal_wrapped(|ui| {
                if n_tweaks > 0 && ui.button("Revert all to the model's values").on_hover_text("Undo every part change for this model").clicked() {
                    let m = &mut self.scene.models[mi];
                    m.phys_tweaks = Default::default();
                    m.rebuild_physics();
                    self.scene.force_reset_physics();
                    self.set_status("Physics back to the model's own values");
                }
                // the reusable library (physics-presets/): matched to the model file's contents
                if ui
                    .add_enabled(key.is_some() && n_tweaks > 0, egui::Button::new("Save as preset…"))
                    .on_hover_text("Save these tweaks to your library; they apply when this model is loaded again")
                    .clicked()
                {
                    if let Some(k) = &key {
                        match crate::phystune::save(k, &self.scene.models[mi].phys_tweaks) {
                            Ok(()) => self.set_status("Saved this model's physics tweaks as a preset"),
                            Err(e) => self.set_error(format!("Couldn't save the preset: {e}")),
                        }
                    }
                }
                let has_preset = key.as_ref().map(|k| crate::phystune::preset_path(k).is_file()).unwrap_or(false);
                if ui
                    .button("Load preset…")
                    .on_hover_text(if has_preset { "Use this model's preset from your library, or pick another preset file" } else { "Pick a preset file (this model has none in your library yet)" })
                    .clicked()
                {
                    let picked = if has_preset {
                        key.as_ref().and_then(|k| crate::phystune::load(k)).map(|t| (t, "your library".to_string()))
                    } else {
                        rfd::FileDialog::new()
                            .set_directory(crate::phystune::preset_dir())
                            .add_filter("Physics preset", &["json"])
                            .pick_file()
                            .and_then(|p| std::fs::read_to_string(&p).ok().and_then(|t| serde_json::from_str::<crate::phystune::PhysicsTweaks>(&t).ok()).map(|t| (t, p.display().to_string())))
                    };
                    match picked {
                        Some((t, from)) => {
                            self.phys_push_undo("Load physics preset");
                            let m = &mut self.scene.models[mi];
                            m.phys_tweaks = t;
                            m.rebuild_physics();
                            self.scene.force_reset_physics();
                            self.set_status(format!("Loaded physics tweaks from {from} (Undo in this window takes them back)"));
                        }
                        None => {
                            if has_preset {
                                self.set_error("That preset couldn't be read");
                            }
                        }
                    }
                }
                if ui.button("Open preset folder").on_hover_text("The library of saved physics presets").clicked() {
                    let d = crate::phystune::preset_dir();
                    let _ = std::fs::create_dir_all(&d);
                    crate::ui::links::open_external(d.as_os_str());
                }
            });
            if key.is_none() {
                ui.label(RichText::new("No library preset (not loaded from a file)").size(10.5).color(theme::TEXT_DIM)).on_hover_text("Its tweaks are still saved with the project");
            }
        });
        // List
        ui.horizontal(|ui| {
            if ui.selectable_label(!self.phys_list_joints, format!("Rigid bodies ({})", self.scene.models[mi].data.rigid_bodies.len())).clicked() {
                self.phys_list_joints = false;
            }
            if ui.selectable_label(self.phys_list_joints, format!("Joints ({})", self.scene.models[mi].data.joints.len())).clicked() {
                self.phys_list_joints = true;
            }
            crate::ui::icons::search_field(ui, &mut self.phys_search, "Find", 120.0);
        });
        let q = self.phys_search.trim().to_lowercase();
        let joints = self.phys_list_joints;
        let mut pick = None;
        let mut pick_set: Option<(Vec<usize>, Option<String>)> = None;
        let chains = self.chains_of(mi);
        let scroll = std::mem::take(&mut self.phys_pick.scroll);
        let mods = ui.input(|i| i.modifiers);
        egui::ScrollArea::vertical().id_salt("phys_parts").max_height(320.0).auto_shrink([false, true]).show(ui, |ui| {
            let m = &self.scene.models[mi];
            let d = &m.data;
            if !joints {
                pick_set = phys_tree(ui, d, &m.phys_tweaks, &chains, &self.phys_pick, cur_id, &q, scroll, self.phys_sel);
            } else {
                for (i, j) in d.joints.iter().enumerate() {
                    if !q.is_empty() && !j.name.to_lowercase().contains(&q) {
                        continue;
                    }
                    let sel = self.phys_pick.model == cur_id && self.phys_pick.joints.contains(&i);
                    let tweaked = m.phys_tweaks.joints.contains_key(&i);
                    let r = ui.selectable_label(sel, format!("{}{}", j.name, if tweaked { "  •" } else { "" }));
                    if scroll && self.phys_sel == Some((cur_id, true, i)) {
                        r.scroll_to_me(Some(egui::Align::Center));
                    }
                    if r.clicked() {
                        pick = Some((cur_id, true, i));
                    }
                }
            }
        });
        if let Some((parts, chain)) = pick_set {
            if self.phys_pick.model != cur_id {
                self.phys_pick = crate::physparts::PhysPick { model: cur_id, ..Default::default() };
            }
            self.phys_select_parts(cur_id, &parts, mods);
            if let Some(c) = chain {
                self.set_status(format!("{c}: {} parts selected", parts.len()));
            }
        }
        if let Some((_, joint, i)) = pick {
            if self.phys_pick.model != cur_id {
                self.phys_pick = crate::physparts::PhysPick { model: cur_id, ..Default::default() };
            }
            self.phys_click(mi, Some((joint, i)), mods);
            self.phys_pick.scroll = false;
            // a joint picked in the list shows in the view even when joints are hidden
        }
        theme::hint(ui, "Click a chain to pick all its parts · Shift adds, Ctrl toggles · in the view: click a part, Alt+click its chain · • changed");
        ui.separator();
        match self.phys_sel {
            Some((id, false, i)) if id == cur_id && i < self.scene.models[mi].data.rigid_bodies.len() => self.body_editor(ui, mi, i),
            Some((id, true, i)) if id == cur_id && i < self.scene.models[mi].data.joints.len() => self.joint_editor(ui, mi, i),
            _ => {
                ui.label(RichText::new("No part selected · pick one above").color(theme::TEXT_DIM));
            }
        }
    }

    /// Store a changed part, rebuild the model's simulation, reset to the animation pose and
    /// save the preset.
    pub fn commit_part(&mut self, mi: usize, body: Option<(usize, crate::model::RigidBody)>, joint: Option<(usize, crate::model::Joint)>) {
        let m = &mut self.scene.models[mi];
        if let Some((i, rb)) = body {
            if m.phys_base.0.get(i) == Some(&rb) {
                m.phys_tweaks.bodies.remove(&i);
            } else {
                m.phys_tweaks.bodies.insert(i, rb);
            }
        }
        if let Some((i, j)) = joint {
            if m.phys_base.1.get(i) == Some(&j) {
                m.phys_tweaks.joints.remove(&i);
            } else {
                m.phys_tweaks.joints.insert(i, j);
            }
        }
        m.phys_tweaks.model_name = m.data.name.clone();
        // While a value is being dragged only the numbers change; the simulation is rebuilt,
        // reset to the animation pose and saved once the mouse button is released.
        m.apply_tweaks_to_data();
        // Hold this model's physics while values are dragged, so it can't fly apart mid-edit.
        m.physics_frozen = true;
        self.phys_pending = Some(m.id);
    }

    /// Finish a part change: rebuild, reset to the animation pose, save the preset.
    pub fn physics_apply_pending(&mut self, ctx: &egui::Context) {
        if self.phys_pending.is_none() || ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        self.physics_finish();
    }

    /// Apply a pending part change now: rebuild, stability check, reset, save the preset.
    /// Returns the warning if the change looks unstable.
    pub fn physics_finish(&mut self) -> Option<String> {
        let Some(id) = self.phys_pending else { return None };
        self.phys_pending = None;
        let Some(mi) = self.scene.model_by_id(id) else { return None };
        let cfg = self.scene.physics_cfg.clone();
        let substeps = self.scene.stage.physics_substeps;
        let m = &mut self.scene.models[mi];
        m.rebuild_physics();
        m.physics_frozen = false;
        // Stability check: simulate the edited physics for a moment and compare with the
        // model's own values. A change that makes parts fly off gets a warning with Undo.
        let (score, broke) = crate::physics::stability_test(&m.data, &m.skel, &cfg, substeps);
        // Compare with the model's own values in the same pose: some poses strain the physics
        // whatever the settings, and that isn't the edit's fault.
        let (base, base_broke) = {
            let mut orig = (*m.data).clone();
            orig.rigid_bodies = m.phys_base.0.clone();
            orig.joints = m.phys_base.1.clone();
            crate::physics::stability_test(&orig, &m.skel, &cfg, substeps)
        };
        m.phys_base_score = Some(base);
        let unstable = if base_broke { false } else { broke || score > (base * 3.0).max(0.35) };
        // kept with the project (Save as preset… puts them in the reusable library)
        let saved: Result<(), String> = Ok(());
        let id = m.id;
        self.scene.force_reset_physics();
        if unstable {
            self.phys_warning = Some((id, if broke {
                "This change makes the physics blow up (parts fly off). Undo it, or adjust the value again.".to_string()
            } else {
                format!("This change makes the physics unstable (parts drift {:.0}% of the way to flying off, vs {:.0}% before). Undo it if it looks wrong.", score * 100.0, base * 100.0)
            }));
        } else if self.phys_warning.as_ref().map(|w| w.0 == id).unwrap_or(false) {
            self.phys_warning = None;
        }
        match saved {
            Ok(_) if !unstable => self.set_status("Physics updated, checked, reset to the animation pose, and saved for this model"),
            Ok(_) => self.set_error("This physics change looks unstable: see the Physics window"),
            Err(e) => self.set_error(format!("Couldn't save the physics preset: {e}")),
        }
        self.phys_warning.as_ref().filter(|w| w.0 == id).map(|w| w.1.clone())
    }

    fn body_editor(&mut self, ui: &mut egui::Ui, mi: usize, i: usize) {
        let (orig, base, bone_name) = {
            let m = &self.scene.models[mi];
            let rb = m.data.rigid_bodies[i].clone();
            let bone = m.data.bones.get(rb.bone.max(0) as usize).filter(|_| rb.bone >= 0).map(|b| b.name.clone()).unwrap_or_else(|| "no bone".into());
            (rb, m.phys_base.0.get(i).cloned(), bone)
        };
        let mut rb = orig.clone();
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new(&rb.name).strong().size(14.0));
            ui.label(RichText::new(format!("on bone {bone_name}")).size(10.5).color(theme::TEXT_DIM));
        });
        ui.horizontal(|ui| {
            for mode in [RigidMode::Physics, RigidMode::PhysicsWithBonePosition, RigidMode::FollowBone] {
                if ui.selectable_label(rb.mode == mode, RichText::new(mode_name(mode)).color(mode_color(mode))).clicked() && rb.mode != mode {
                    rb.mode = mode;
                    changed = true;
                }
            }
        });
        theme::section(ui, "Collisions");
        ui.horizontal(|ui| {
            ui.label("Own group");
            let mut g = rb.group as u32 + 1;
            if ui.add(egui::DragValue::new(&mut g).range(1..=16).clamp_existing_to_range(false)).changed() {
                rb.group = (g - 1) as u8;
                changed = true;
            }
            if ui.small_button("Collide with all").clicked() {
                rb.mask = 0xFFFF;
                changed = true;
            }
            if ui.small_button("No collision").on_hover_text("This part goes through everything").clicked() {
                rb.mask = 0;
                changed = true;
            }
        });
        ui.label(RichText::new("Collides with groups").size(10.5).color(theme::TEXT_DIM)).on_hover_text("Click a group to switch it off (“no collision with X”)");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for g in 0..16u16 {
                let on = rb.mask & (1 << g) != 0;
                let b = egui::Button::new(RichText::new(format!("{}", g + 1)).size(11.0).color(if on { Color32::WHITE } else { theme::TEXT_DIM }))
                    .fill(if on { theme::ACCENT2.linear_multiply(0.45) } else { theme::BG1 })
                    .min_size(vec2(24.0, 20.0));
                if ui.add(b).on_hover_text(if on { format!("Collides with group {}", g + 1) } else { format!("No collision with group {}", g + 1) }).clicked() {
                    rb.mask ^= 1 << g;
                    changed = true;
                }
            }
        });
        theme::section(ui, "Shape and weight");
        // value names reset to the model's own value (through the physics undo, like any edit)
        let b0 = base.clone().unwrap_or_else(|| orig.clone());
        egui::Grid::new(("body_grid", i)).num_columns(2).spacing(vec2(8.0, 4.0)).show(ui, |ui| {
            ui.label("Shape");
            egui::ComboBox::from_id_salt(("shape", i))
                .selected_text(match rb.shape {
                    Shape::Sphere => "Sphere",
                    Shape::Box => "Box",
                    Shape::Capsule => "Capsule",
                })
                .show_ui(ui, |ui| {
                    for (s, n) in [(Shape::Sphere, "Sphere"), (Shape::Box, "Box"), (Shape::Capsule, "Capsule")] {
                        if ui.selectable_label(rb.shape == s, n).clicked() && rb.shape != s {
                            rb.shape = s;
                            changed = true;
                        }
                    }
                });
            ui.end_row();
            if let Some(v) = theme::value_label(ui, "Size", 0.0, rb.size, b0.size) {
                rb.size = v.max(Vec3::splat(0.01));
                changed = true;
            }
            ui.horizontal(|ui| {
                if vec3_edit(ui, &mut rb.size, 0.01, false) {
                    // A zero or negative size breaks the engine (only checked when edited, so
                    // just looking at a part never changes it).
                    rb.size = rb.size.max(Vec3::splat(0.01));
                    changed = true;
                }
            });
            ui.end_row();
            for (label, v, d, min, max, tip) in [
                ("Mass", &mut rb.mass, b0.mass, 0.001, 100.0, "Heavier parts push lighter ones and swing more slowly"),
                ("Move damping", &mut rb.linear_damping, b0.linear_damping, 0.0, 0.999, "0 = moves freely, 1 = stops almost at once"),
                ("Turn damping", &mut rb.angular_damping, b0.angular_damping, 0.0, 0.999, "0 = swings freely, 1 = barely swings"),
                ("Bounce", &mut rb.restitution, b0.restitution, 0.0, 1.0, "How much it bounces off other parts"),
                ("Friction", &mut rb.friction, b0.friction, 0.0, 2.0, "How much it grips when sliding against other parts"),
            ] {
                if let Some(x) = theme::value_label(ui, label, 0.0, *v, d) {
                    *v = x;
                    changed = true;
                }
                if ui.add(egui::DragValue::new(v).speed(0.005).range(min..=max).clamp_existing_to_range(false).max_decimals(3)).on_hover_text(tip).changed() {
                    changed = true;
                }
                ui.end_row();
            }
        });
        ui.horizontal(|ui| {
            let tweaked = base.as_ref() != Some(&orig);
            if ui.add_enabled(tweaked, egui::Button::new("Revert this part")).clicked() {
                if let Some(b) = base.clone() {
                    rb = b;
                    changed = true;
                }
            }
            if let Some(b) = &base {
                if tweaked {
                    ui.label(RichText::new(format!("model's value: {} · mass {:.2}", mode_name(b.mode), b.mass)).size(10.5).color(theme::TEXT_DIM));
                }
            }
        });
        if changed {
            self.commit_part(mi, Some((i, rb)), None);
        }
    }

    fn joint_editor(&mut self, ui: &mut egui::Ui, mi: usize, i: usize) {
        let (orig, base, a_name, b_name) = {
            let m = &self.scene.models[mi];
            let j = m.data.joints[i].clone();
            let name = |k: i32| m.data.rigid_bodies.get(k.max(0) as usize).filter(|_| k >= 0).map(|r| r.name.clone()).unwrap_or_else(|| "-".into());
            (j.clone(), m.phys_base.1.get(i).cloned(), name(j.a), name(j.b))
        };
        let mut j = orig.clone();
        let mut changed = false;
        ui.label(RichText::new(&j.name).strong().size(14.0));
        ui.label(RichText::new(format!("joins {a_name} ↔ {b_name}")).size(10.5).color(theme::TEXT_DIM));
        theme::hint(ui, "Same min and max locks an axis; min bigger than max leaves it free.");
        // value names reset to the model's own value (turn limits shown in degrees)
        let j0 = base.clone().unwrap_or_else(|| orig.clone());
        let deg = |v: Vec3| Vec3::new(v.x.to_degrees(), v.y.to_degrees(), v.z.to_degrees());
        let rad = |v: Vec3| Vec3::new(v.x.to_radians(), v.y.to_radians(), v.z.to_radians());
        egui::Grid::new(("joint_grid", i)).num_columns(2).spacing(vec2(8.0, 4.0)).show(ui, |ui| {
            for (label, v, d, speed, is_deg) in [
                ("Move min", &mut j.lin_min, j0.lin_min, 0.01, false),
                ("Move max", &mut j.lin_max, j0.lin_max, 0.01, false),
                ("Turn min (°)", &mut j.ang_min, j0.ang_min, 0.5, true),
                ("Turn max (°)", &mut j.ang_max, j0.ang_max, 0.5, true),
                ("Move spring", &mut j.spring_lin, j0.spring_lin, 0.5, false),
                ("Turn spring", &mut j.spring_ang, j0.spring_ang, 0.5, false),
            ] {
                let (shown, dshown) = if is_deg { (deg(*v), deg(d)) } else { (*v, d) };
                if let Some(x) = theme::value_label(ui, label, 0.0, shown, dshown) {
                    *v = if is_deg { rad(x) } else { x };
                    changed = true;
                }
                ui.horizontal(|ui| changed |= vec3_edit(ui, v, speed, is_deg));
                ui.end_row();
            }
        });
        let tweaked = base.as_ref() != Some(&orig);
        if ui.add_enabled(tweaked, egui::Button::new("Revert this joint")).clicked() {
            if let Some(b) = base {
                j = b;
                changed = true;
            }
        }
        if changed {
            self.commit_part(mi, None, Some((i, j)));
        }
    }
}

/// The rigid bodies as a tree: Body (the shapes that follow bones), then the chains by kind
/// (Hair, Skirt…), each chain's parts "1, 2, 3…" from root to tip (the original name in the
/// tooltip). Returns the parts clicked (and the chain's name when a chain was clicked).
#[allow(clippy::too_many_arguments)]
fn phys_tree(
    ui: &mut egui::Ui,
    d: &crate::model::ModelData,
    tweaks: &crate::phystune::PhysicsTweaks,
    chains: &crate::physparts::Chains,
    pick: &crate::physparts::PhysPick,
    model: u64,
    q: &str,
    scroll: bool,
    active: Option<(u64, bool, usize)>,
) -> Option<(Vec<usize>, Option<String>)> {
    use crate::physparts::{friendly, stem, Category};
    let mut out = None;
    let mine = pick.model == model;
    let picked = |i: usize| mine && pick.bodies.contains(&i);
    let active_part = active.filter(|a| a.0 == model && !a.1).map(|a| a.2);
    let matches = |s: &str| q.is_empty() || s.to_lowercase().contains(q);
    let part_row = |ui: &mut egui::Ui, i: usize, label: String, out: &mut Option<(Vec<usize>, Option<String>)>| {
        let rb = &d.rigid_bodies[i];
        ui.horizontal(|ui| {
            ui.label(RichText::new("●").color(mode_color(rb.mode)).size(9.0)).on_hover_text(mode_name(rb.mode));
            let tw = if tweaks.bodies.contains_key(&i) { "  •" } else { "" };
            let r = ui.selectable_label(picked(i), format!("{label}{tw}")).on_hover_text(format!("{} · {}", rb.name, mode_name(rb.mode)));
            if scroll && active_part == Some(i) {
                r.scroll_to_me(Some(egui::Align::Center));
            }
            if r.clicked() {
                *out = Some((vec![i], None));
            }
        });
    };
    for cat in Category::ALL {
        if cat == Category::Body {
            let list: Vec<usize> = chains.body.iter().copied().filter(|&i| matches(&d.rigid_bodies[i].name) || matches(&friendly(&stem(&d.rigid_bodies[i].name))) || matches("body")).collect();
            if list.is_empty() {
                continue;
            }
            let id = ui.make_persistent_id(("phys_cat", model, "body"));
            let mut st = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
            if (scroll && active_part.is_some_and(|a| list.contains(&a))) || !q.is_empty() {
                st.set_open(true);
            }
            st.show_header(ui, |ui| {
                ui.label(RichText::new(format!("Body · {} shapes", list.len())).strong()).on_hover_text("Collision shapes that follow the bones (the body the hair and skirt bump into)");
            })
            .body(|ui| {
                for i in list {
                    let n = &d.rigid_bodies[i].name;
                    part_row(ui, i, format!("{} ({n})", friendly(&stem(n))), &mut out);
                }
            });
            continue;
        }
        let list: Vec<usize> = (0..chains.chains.len())
            .filter(|&c| chains.chains[c].category == cat)
            .filter(|&c| {
                let ch = &chains.chains[c];
                matches(&ch.name) || matches(&ch.original) || matches(cat.label()) || ch.parts().iter().any(|&i| matches(&d.rigid_bodies[i].name))
            })
            .collect();
        if list.is_empty() {
            continue;
        }
        let id = ui.make_persistent_id(("phys_cat", model, cat.label()));
        let mut st = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true);
        if !q.is_empty() || (scroll && active_part.is_some_and(|a| chains.place[a].is_some_and(|p| list.contains(&p.0)))) {
            st.set_open(true);
        }
        st.show_header(ui, |ui| {
            ui.label(RichText::new(cat.label()).strong());
        })
        .body(|ui| {
            for c in list {
                let ch = &chains.chains[c];
                let parts = ch.parts();
                let all = !parts.is_empty() && parts.iter().all(|&i| picked(i));
                let some = parts.iter().any(|&i| picked(i));
                let cid = ui.make_persistent_id(("phys_chain", model, c));
                let mut cs = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), cid, false);
                if scroll && active_part.is_some_and(|a| chains.place[a].is_some_and(|p| p.0 == c)) && !all {
                    cs.set_open(true);
                }
                cs.show_header(ui, |ui| {
                    let tw = if parts.iter().any(|i| tweaks.bodies.contains_key(i)) { "  •" } else { "" };
                    let text = RichText::new(format!("{}{tw}", ch.name)).color(if some && !all { theme::KEY } else { Color32::from_gray(225) });
                    let r = ui.selectable_label(all, text).on_hover_text(format!("{} · {} parts · click: pick them all", ch.original, parts.len()));
                    if scroll && all && active_part.is_some_and(|a| parts.contains(&a)) {
                        r.scroll_to_me(Some(egui::Align::Center));
                    }
                    if r.clicked() {
                        out = Some((parts.clone(), Some(ch.name.clone())));
                    }
                    ui.label(RichText::new(format!("{} · {}", ch.original, parts.len())).size(10.5).color(theme::TEXT_DIM));
                })
                .body(|ui| {
                    for (si, sub) in ch.subs.iter().enumerate() {
                        if ch.subs.len() > 1 {
                            let r = ui.selectable_label(sub.parts.iter().all(|&i| picked(i)), RichText::new(format!("Strand {}", si + 1)).size(11.5)).on_hover_text("Click: pick this strand's parts");
                            if r.clicked() {
                                out = Some((sub.parts.clone(), Some(format!("{} · strand {}", ch.name, si + 1))));
                            }
                        }
                        ui.indent(("strand", si), |ui| {
                            for (pos, &i) in sub.parts.iter().enumerate() {
                                part_row(ui, i, format!("{}", pos + 1), &mut out);
                            }
                        });
                    }
                });
            }
        });
    }
    out
}
