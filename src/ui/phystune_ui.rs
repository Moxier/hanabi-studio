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

/// The Physics window's "Locked joints" tooltip.
pub const LOCKED_JOINTS_TIP: &str = "Flexible lets skirt and hair chains bend like in MMD. Rigid joins fully locked parts into one solid piece (older behaviour, faster).";

fn vec3_edit(ui: &mut egui::Ui, v: &mut Vec3, speed: f64, deg: bool) -> bool {
    let mut changed = false;
    for k in 0..3 {
        let mut x = if deg { v[k].to_degrees() } else { v[k] };
        let r = theme::num(ui, egui::DragValue::new(&mut x).speed(speed).max_decimals(3)).on_hover_text(["x", "y", "z"][k]);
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
        RigidMode::FollowBone => theme::PHYS_FOLLOW,
        RigidMode::Physics => theme::PHYS_SIM,
        RigidMode::PhysicsWithBonePosition => theme::PHYS_SIM_BONE,
    }
}

/// Everything the Physics window can change, for undo / redo.
#[derive(Clone, PartialEq)]
pub struct PhysState {
    pub label: String,
    cfg: crate::physics::PhysicsCfg,
    substeps: u32,
    physics_on: bool,
    physics_while_playing: bool,
    models: Vec<(u64, bool, crate::phystune::PhysicsTweaks)>,
}

impl PhysState {
    fn same(&self, o: &PhysState) -> bool {
        self.cfg == o.cfg && self.substeps == o.substeps && self.physics_on == o.physics_on && self.physics_while_playing == o.physics_while_playing && self.models == o.models
    }
}

impl App {
    /// The Physics choice (Always / While playing / Off) as a row of buttons; turning physics on
    /// starts it from the animation pose.
    pub fn physics_choice(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Physics");
            let was = self.scene.stage.physics_mode();
            let mut m = was;
            for x in crate::scene::PhysicsMode::ALL {
                ui.selectable_value(&mut m, x, x.label()).on_hover_text(x.hint());
            }
            if m != was {
                self.scene.stage.set_physics_mode(m);
                if was == crate::scene::PhysicsMode::Off {
                    self.scene.force_reset_physics();
                }
                self.set_status(format!("Physics: {}", m.label()));
            }
        });
    }

    pub fn phys_snapshot(&self, label: &str) -> PhysState {
        PhysState {
            label: label.to_string(),
            cfg: self.scene.physics_cfg.clone(),
            substeps: self.scene.stage.physics_substeps,
            physics_on: self.scene.stage.physics,
            physics_while_playing: self.scene.stage.physics_while_playing,
            models: self.scene.models.iter().map(|m| (m.id, m.physics_enabled, m.phys_tweaks.clone())).collect(),
        }
    }

    /// Put a saved physics state back: settings, per-model on/off and part tweaks (models whose
    /// tweaks changed are rebuilt and their presets saved), then reset to the animation pose.
    fn phys_restore(&mut self, st: &PhysState) {
        // the Bullet-like experiments are preferences, not part of the undo history
        let bullet = self.scene.physics_cfg.engine.bullet;
        self.scene.physics_cfg = st.cfg.clone();
        self.scene.physics_cfg.engine.bullet = bullet;
        self.scene.stage.physics_substeps = st.substeps;
        self.scene.stage.physics = st.physics_on;
        self.scene.stage.physics_while_playing = st.physics_while_playing;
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

    /// One step in the app's undo history for a physics change, holding the physics as it was
    /// before: Ctrl+Z puts it back (and Ctrl+Y forward again), like any other edit.
    pub fn phys_checkpoint(&mut self, label: &str, before: PhysState) {
        self.checkpoint();
        self.label_pending = false;
        let mut held = before;
        held.label = label.to_string();
        if let Some(s) = self.undo.last_mut() {
            s.label = format!("Physics: {label}");
            s.value = Some(Box::new(move |a: &mut App| {
                let now = a.phys_snapshot(&held.label);
                a.phys_restore(&held);
                held = now;
            }));
        }
    }

    /// Record an undo step before a change made outside the Physics tool (e.g. by the AI).
    pub fn phys_push_undo(&mut self, label: &str) {
        let st = self.phys_snapshot(label);
        self.phys_checkpoint(label, st);
    }

    /// The Physics tool in its own window ("Pop out" in the tab's ⋯ menu).
    pub fn physics_window(&mut self, ctx: &egui::Context) {
        self.physics_apply_pending(ctx);
        if !self.show_physics {
            return;
        }
        let before = self.phys_snapshot("");
        let mut open = true;
        let mut action = None;
        let resp = egui::Window::new("Physics").open(&mut open).default_width(400.0).default_height(620.0).resizable(true).show(ctx, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                action = self.physics_contents(ui, false);
            });
        });
        if let Some(r) = resp {
            self.phys_win_rect = r.response.rect;
        }
        self.show_physics = open;
        self.phys_track(ctx, before, action);
    }

    /// The Physics tab in the right panel (the tool docked beside the view).
    pub fn physics_tab(&mut self, ui: &mut egui::Ui) {
        if self.show_physics {
            theme::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("The Physics tool is in its own window").color(theme::TEXT_DIM));
                theme::action_grid(ui, 1, |g| {
                    if g.button(true, crate::ui::icons::PHYSICS, "Dock it here", "Close the window and show the tool in this tab").clicked() {
                        self.show_physics = false;
                    }
                });
            });
            return;
        }
        let before = self.phys_snapshot("");
        let action = self.physics_contents(ui, true);
        self.phys_track(ui.ctx(), before, action);
    }

    /// After the tool's contents: a change becomes one undo step (a drag is one step), then
    /// the warning's undo / redo runs.
    fn phys_track(&mut self, ctx: &egui::Context, before: PhysState, action: Option<bool>) {
        let after = self.phys_snapshot("");
        if !after.same(&before) {
            if !self.phys_edit_open {
                let label = if after.cfg != before.cfg || after.substeps != before.substeps || after.physics_on != before.physics_on || after.physics_while_playing != before.physics_while_playing {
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
                self.phys_checkpoint(&label, before);
            }
            self.phys_edit_open = true;
        }
        if !ctx.input(|i| i.pointer.any_down()) {
            self.phys_edit_open = false;
        }
        match action {
            Some(true) => self.do_undo(),
            Some(false) => self.do_redo(),
            None => {}
        }
    }

    /// Everything in the tool (tab or window). Returns an undo (true) / redo asked for by a
    /// warning's button.
    fn physics_contents(&mut self, ui: &mut egui::Ui, docked: bool) -> Option<bool> {
        let mut action = None;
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
            egui::Frame::new().fill(theme::WARN_FILL).stroke(egui::Stroke::new(1.0, theme::KEY)).corner_radius(egui::CornerRadius::same(theme::R_MD as u8)).inner_margin(egui::Margin::same(theme::SP_3 as i8)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(egui::Label::new(RichText::new(format!("⚠ Part of a skirt or hair turned over and stayed there (frame {:.0}): {}", self.scene.frame, parts.join(", "))).color(theme::WARN_TEXT)).selectable(true));
                let (mut reset, mut dismiss) = (false, false);
                theme::action_grid(ui, 2, |g| {
                    reset = g.button(true, crate::ui::icons::RESET, "Reset pose", "Reset physics to the animation pose · Alt+P").clicked();
                    dismiss = g.button(true, crate::ui::icons::CLOSE, "Dismiss", "Hide this note").clicked();
                });
                if reset {
                    self.reset_physics_now();
                }
                if dismiss {
                    self.phys_flips_seen = flips;
                }
            });
        }
        // Warnings with a way back
        let blown: u32 = self.scene.models.iter().filter_map(|m| m.physics.as_ref().map(|p| p.blowups)).sum();
        if blown > self.phys_blowups_seen || self.phys_warning.is_some() {
            egui::Frame::new().fill(theme::ERROR_FILL).stroke(egui::Stroke::new(1.0, theme::ERROR_EDGE)).corner_radius(egui::CornerRadius::same(theme::R_MD as u8)).inner_margin(egui::Margin::same(theme::SP_3 as i8)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let text = match &self.phys_warning {
                    Some((_, w)) => w.clone(),
                    None => format!("Parts flew off and were put back on their bones ({} time(s)). If this started after a change, undo it.", blown - self.phys_blowups_seen),
                };
                ui.add(egui::Label::new(RichText::new(format!("⚠ {text}")).color(theme::ERROR_TEXT)).selectable(true));
                let (mut undo, mut reset, mut dismiss) = (false, false, false);
                let can_undo = !self.undo.is_empty();
                theme::action_grid(ui, 3, |g| {
                    undo = g.button(can_undo, crate::ui::icons::UNDO, "Undo", "Undo the last change · Ctrl+Z").clicked();
                    reset = g.button(true, crate::ui::icons::RESET, "Reset pose", "Reset physics to the animation pose · Alt+P").clicked();
                    dismiss = g.button(true, crate::ui::icons::CLOSE, "Dismiss", "Hide this note").clicked();
                });
                if undo {
                    action = Some(true);
                }
                if reset {
                    self.reset_physics_now();
                }
                if dismiss {
                    self.phys_warning = None;
                    self.phys_blowups_seen = blown;
                }
            });
        }
        ui.horizontal(|ui| {
            self.physics_choice(ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button(crate::ui::icons::img(crate::ui::icons::MORE, 14.0, theme::TEXT_SOFT), |ui| {
                    if docked {
                        if ui.button("Pop out to a window").on_hover_text("The tool in its own window you can move anywhere").clicked() {
                            self.show_physics = true;
                            ui.close();
                        }
                    } else if ui.button("Dock in the right panel").on_hover_text("Close the window; the tool shows in the right panel's Physics tab").clicked() {
                        self.show_physics = false;
                        self.open_physics_tab();
                        ui.close();
                    }
                });
            });
        });
        self.phys_test_buttons(ui);
        // "Show": what the view draws (nothing in the scene changes), as on/off checkboxes,
        // apart from the Test buttons above
        ui.add_space(theme::SP_3);
        ui.horizontal(|ui| theme::section(ui, "Show"));
        egui::Grid::new("phys_show").num_columns(2).spacing(vec2(theme::SP_4, theme::SP_1)).show(ui, |ui| {
            for (k, (on, label, tip)) in [
                (&mut self.phys_tool_shapes, "Shapes", "Show/hide rigid-body shapes in the view (the part under the cursor and the picked parts always show) · Shift+P: shapes and joints"),
                (&mut self.phys_tool_joints, "Joints", "Show/hide joints in the view (shown joints are picked first; the picked ones always show) · Shift+P: shapes and joints"),
                (&mut self.scene.stage.show_physics_bones, "Physics bones", "Show/hide the bones physics moves (view only while this tab is open)"),
                (&mut self.phys_tint_groups, "Colour by group", "Tint every shape by its collision group"),
            ]
            .into_iter()
            .enumerate()
            {
                ui.checkbox(on, label).on_hover_text(tip);
                if k % 2 == 1 {
                    ui.end_row();
                }
            }
        });
        ui.add_space(theme::SP_2);
        let tab = self.phys_tab;
        if let Some(i) = ui.horizontal(|ui| theme::chips(ui, &[("Parts", "Pick parts, chains, feel and collisions", tab == 1), ("Global", "Settings for the whole scene: gravity, wind, stability", tab == 0)])).inner {
            self.phys_tab = if i == 0 { 1 } else { 0 };
        }
        if self.phys_tab == 0 {
            self.physics_global_ui(ui);
        } else {
            self.physics_parts_ui(ui, docked);
        }
        action
    }

    /// Open the Physics tab in the right panel (selecting a model with physics if needed).
    pub fn open_physics_tab(&mut self) {
        if self.scene.selected.and_then(|i| self.scene.models.get(i)).is_none_or(|m| m.data.rigid_bodies.is_empty() || m.is_accessory()) {
            if let Some(i) = self.phys_model() {
                self.scene.selected = Some(i);
            }
        }
        self.sel_camera = false;
        self.sel_audio = false;
        self.set_insp_tab(crate::ui::inspector::InspCtx::Bone, crate::ui::inspector::InspTab::Physics);
    }

    fn physics_global_ui(&mut self, ui: &mut egui::Ui) {
        let dflt = crate::physics::PhysicsCfg::default();
        let sdef = crate::scene::StageSettings::default();
        let mut fixes: Vec<crate::app::ValueFix> = Vec::new();
        ui.spacing_mut().slider_width = 110.0;
        let lc = theme::LABEL_COL;
        // ── Simulation
        let c = self.scene.physics_cfg.clone();
        use crate::physics::LockedJoints;
        let locked_default = LockedJoints::of(&c.engine) == Some(LockedJoints::Flexible);
        let sim_default = c.gravity == dflt.gravity && c.gravity_dir == dflt.gravity_dir && c.fixed_step == dflt.fixed_step && c.damping_mul == dflt.damping_mul && c.spring_mul == dflt.spring_mul && self.scene.stage.physics_substeps == sdef.physics_substeps && locked_default;
        let (open, reset) = self.fold_reset(ui, "phys.sim", "Simulation", "Simulation settings back to their defaults", !sim_default);
        if reset {
            let c = &mut self.scene.physics_cfg;
            (c.gravity, c.gravity_dir, c.fixed_step, c.damping_mul, c.spring_mul) = (dflt.gravity, dflt.gravity_dir, dflt.fixed_step, dflt.damping_mul, dflt.spring_mul);
            LockedJoints::Flexible.apply(&mut c.engine);
            self.scene.stage.physics_substeps = sdef.physics_substeps;
        }
        if open {
            theme::card(ui, |ui| {
                ui.set_width(ui.available_width());
                let c = &mut self.scene.physics_cfg;
                ui.horizontal(|ui| {
                    vlabel!(ui, fixes, "Gravity", lc, c.gravity, dflt.gravity, [] |a| Some(&mut a.scene.physics_cfg.gravity));
                    ui.add(crate::ui::theme::slider(&mut c.gravity, 0.0..=300.0)).on_hover_text("How strongly parts fall (98 = MMD's usual)");
                });
                ui.horizontal(|ui| {
                    vlabel!(ui, fixes, "Direction", lc, c.gravity_dir, dflt.gravity_dir, [] |a| Some(&mut a.scene.physics_cfg.gravity_dir));
                    for (k, v) in c.gravity_dir.iter_mut().enumerate() {
                        theme::num(ui, egui::DragValue::new(v).speed(0.02).range(-1.0..=1.0)).on_hover_text(format!("Which way gravity pulls ({})", ["x", "y", "z"][k]));
                    }
                    if crate::ui::icons::icon_button(ui, crate::ui::icons::CHEVRON_DOWN, "Straight down", false).clicked() {
                        c.gravity_dir = [0.0, -1.0, 0.0];
                    }
                });
                theme::labelled_row(ui, "Time step", "Follow frame rate: sub-steps per frame · Fixed: equal steps at any frame rate", |ui| {
                    let label = |v: f32| if v <= 0.0 { "Follow frame rate".to_string() } else { format!("Fixed 1/{:.0} s", 1.0 / v) };
                    egui::ComboBox::from_id_salt("phys_step").selected_text(label(c.fixed_step)).width(140.0).show_ui(ui, |ui| {
                        for v in [0.0, 1.0 / 60.0, 1.0 / 120.0, 1.0 / 240.0] {
                            ui.selectable_value(&mut c.fixed_step, v, label(v));
                        }
                    });
                });
                theme::labelled_row(ui, "Locked joints", LOCKED_JOINTS_TIP, |ui| {
                    let now = LockedJoints::of(&c.engine);
                    let label = |v: Option<LockedJoints>| match v {
                        Some(LockedJoints::Flexible) => "Flexible (MMD-like)",
                        Some(LockedJoints::Rigid) => "Rigid (classic)",
                        None => "Custom",
                    };
                    egui::ComboBox::from_id_salt("phys_locked").selected_text(label(now)).width(140.0).show_ui(ui, |ui| {
                        for v in [LockedJoints::Flexible, LockedJoints::Rigid] {
                            if ui.selectable_label(now == Some(v), label(Some(v))).clicked() {
                                v.apply(&mut c.engine);
                            }
                        }
                    })
                    .response
                    .on_hover_text(if now.is_none() { "Custom: values set by the AI assistant · picking a choice replaces them" } else { LOCKED_JOINTS_TIP });
                });
                // sub-steps only split a frame's time when following the frame rate; a fixed
                // step already sets the step size, so the setting is shown only then
                if c.fixed_step <= 0.0 {
                    ui.horizontal(|ui| {
                        vlabel!(ui, fixes, "Sub-steps", lc, self.scene.stage.physics_substeps, sdef.physics_substeps, [] |a| Some(&mut a.scene.stage.physics_substeps));
                        ui.add(crate::ui::theme::slider(&mut self.scene.stage.physics_substeps, 1..=8)).on_hover_text("Physics steps per frame: more = steadier, slower");
                    });
                }
                let c = &mut self.scene.physics_cfg;
                ui.horizontal(|ui| {
                    vlabel!(ui, fixes, "Damping ×", lc, c.damping_mul, dflt.damping_mul, [] |a| Some(&mut a.scene.physics_cfg.damping_mul));
                    ui.add(crate::ui::theme::slider(&mut c.damping_mul, 0.0..=3.0).step_by(0.05)).on_hover_text("Multiplies every part's damping: higher = calmer, less swinging");
                });
                ui.horizontal(|ui| {
                    vlabel!(ui, fixes, "Springs ×", lc, c.spring_mul, dflt.spring_mul, [] |a| Some(&mut a.scene.physics_cfg.spring_mul));
                    ui.add(crate::ui::theme::slider(&mut c.spring_mul, 0.0..=4.0).step_by(0.05)).on_hover_text("Multiplies every joint spring: higher = parts spring back to shape faster");
                });
            });
        }
        // ── Wind
        let c = self.scene.physics_cfg.clone();
        let wind_default = c.wind_strength == dflt.wind_strength && c.wind_dir == dflt.wind_dir && c.wind_gusts == dflt.wind_gusts && c.air_drag == dflt.air_drag;
        let (open, reset) = self.fold_reset(ui, "phys.wind", "Wind", "Wind back to its defaults (none)", !wind_default);
        if reset {
            let c = &mut self.scene.physics_cfg;
            (c.wind_strength, c.wind_dir, c.wind_gusts, c.air_drag) = (dflt.wind_strength, dflt.wind_dir, dflt.wind_gusts, dflt.air_drag);
        }
        if open {
            theme::card(ui, |ui| {
                ui.set_width(ui.available_width());
                let c = &mut self.scene.physics_cfg;
                ui.horizontal(|ui| {
                    vlabel!(ui, fixes, "Strength", lc, c.wind_strength, dflt.wind_strength, [] |a| Some(&mut a.scene.physics_cfg.wind_strength));
                    ui.add(crate::ui::theme::slider(&mut c.wind_strength, 0.0..=200.0));
                });
                ui.horizontal(|ui| {
                    vlabel!(ui, fixes, "Direction °", lc, c.wind_dir, dflt.wind_dir, [] |a| Some(&mut a.scene.physics_cfg.wind_dir));
                    ui.add(crate::ui::theme::slider(&mut c.wind_dir, -180.0..=180.0)).on_hover_text("Where the wind blows from, round the stage");
                });
                ui.horizontal(|ui| {
                    vlabel!(ui, fixes, "Gusts", lc, c.wind_gusts, dflt.wind_gusts, [] |a| Some(&mut a.scene.physics_cfg.wind_gusts));
                    ui.add(crate::ui::theme::slider(&mut c.wind_gusts, 0.0..=1.0)).on_hover_text("How much the wind comes and goes");
                });
                ui.horizontal(|ui| {
                    vlabel!(ui, fixes, "Air drag", lc, c.air_drag, dflt.air_drag, [] |a| Some(&mut a.scene.physics_cfg.air_drag));
                    ui.add(crate::ui::theme::slider(&mut c.air_drag, 0.0..=1.0)).on_hover_text("Slows parts moving through the air");
                });
            });
        }
        // ── Stability
        let c = self.scene.physics_cfg.clone();
        let stab_default = c.max_speed == dflt.max_speed && c.big_move == dflt.big_move && c.big_move_dist == dflt.big_move_dist && c.settle_steps == dflt.settle_steps;
        let (open, reset) = self.fold_reset(ui, "phys.stability", "Stability", "Stability settings back to their defaults", !stab_default);
        if reset {
            let c = &mut self.scene.physics_cfg;
            (c.max_speed, c.big_move, c.big_move_dist, c.settle_steps) = (dflt.max_speed, dflt.big_move, dflt.big_move_dist, dflt.settle_steps);
        }
        if open {
            theme::card(ui, |ui| {
                ui.set_width(ui.available_width());
                let c = &mut self.scene.physics_cfg;
                ui.horizontal(|ui| {
                    vlabel!(ui, fixes, "Speed limit", lc, c.max_speed, dflt.max_speed, [] |a| Some(&mut a.scene.physics_cfg.max_speed));
                    ui.add(crate::ui::theme::slider(&mut c.max_speed, 20.0..=1000.0).logarithmic(true)).on_hover_text("Fastest a part may move (stops parts flying off)");
                });
                theme::labelled_row(ui, "Big move", "What hair and cloth do after a sudden big move of the body (a cut or a teleport in the dance)", |ui| {
                    if let Some(i) = theme::chips(ui, &[
                        ("Snap", "Snap back: put hair and cloth straight back on their bones", c.big_move == BigMove::Snap),
                        ("Carry", "Carry: move them with the character, keeping a little swing", c.big_move == BigMove::Soften),
                        ("None", "None: let them be (no special handling)", c.big_move == BigMove::Off),
                    ]) {
                        c.big_move = [BigMove::Snap, BigMove::Soften, BigMove::Off][i];
                    }
                });
                ui.horizontal(|ui| {
                    vlabel!(ui, fixes, "Big = over", lc, c.big_move_dist, dflt.big_move_dist, [] |a| Some(&mut a.scene.physics_cfg.big_move_dist));
                    ui.add(crate::ui::theme::slider(&mut c.big_move_dist, 0.5..=30.0)).on_hover_text("A move counts as big above this many units in one frame");
                });
                ui.horizontal(|ui| {
                    vlabel!(ui, fixes, "Settle steps", lc, c.settle_steps, dflt.settle_steps, [] |a| Some(&mut a.scene.physics_cfg.settle_steps));
                    ui.add(crate::ui::theme::slider(&mut c.settle_steps, 0..=200)).on_hover_text("Steps the physics settles for after a jump to another frame");
                });
            });
        }
        self.apply_value_fixes(fixes);
        // ── Engine experiments (app preferences, not saved in the project)
        let bdef = crate::physics::BulletToggles::default();
        let (open, reset) = self.fold_reset(ui, "phys.bullet", "Engine experiments", "Turn every experiment off", self.prefs.physics_bullet != bdef);
        if reset {
            self.prefs.physics_bullet = bdef;
        }
        if open {
            theme::card(ui, |ui| {
                ui.set_width(ui.available_width());
                let b = &mut self.prefs.physics_bullet;
                ui.checkbox(&mut b.additional_damping, "Bullet extra damping").on_hover_text("Nearly-still parts stop and slow parts lose a little speed each step, like MMD's engine (Bullet)");
                ui.checkbox(&mut b.friction_combine, "Bullet friction mixing").on_hover_text("Two touching parts multiply their friction and bounce, like Bullet (normally they are averaged)");
                ui.checkbox(&mut b.springs, "Bullet joint springs").on_hover_text("Joint springs pull back the way Bullet's do: a capped push set from the offset every step");
                ui.label(RichText::new("Experiments · kept in Preferences, not in the project").size(theme::TEXT_XS).color(theme::TEXT_DIM));
            });
        }
        // ── Per model
        if self.fold(ui, "phys.models", "Per model", None, true) {
            theme::card(ui, |ui| {
                ui.set_width(ui.available_width());
                for m in &mut self.scene.models {
                    if m.physics.is_some() {
                        let failed = m.physics.as_ref().map(|p| p.failed).unwrap_or(false);
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut m.physics_enabled, m.data.name.clone()).on_hover_text("Physics on for this model");
                            if !m.phys_tweaks.is_empty() {
                                ui.label(RichText::new(format!("{} changed parts", m.phys_tweaks.bodies.len() + m.phys_tweaks.joints.len())).size(theme::TEXT_XS).color(theme::KEY));
                            }
                            if failed {
                                ui.label(RichText::new("physics stopped (bad data)").size(theme::TEXT_XS).color(theme::ERROR));
                            }
                        });
                    }
                }
            });
        }
    }

    fn physics_parts_ui(&mut self, ui: &mut egui::Ui, docked: bool) {
        let with_phys: Vec<(u64, String)> = self.scene.models.iter().filter(|m| m.physics.is_some() || !m.data.rigid_bodies.is_empty()).map(|m| (m.id, m.data.name.clone())).collect();
        if with_phys.is_empty() {
            ui.label(RichText::new("No model with physics in the scene.").color(theme::TEXT_DIM));
            return;
        }
        // Which model
        let cur_id = self.phys_model().map(|i| self.scene.models[i].id).unwrap_or(with_phys[0].0);
        let Some(mi) = self.scene.model_by_id(cur_id) else { return };
        if !docked {
            theme::labelled_row(ui, "Model", "The model whose parts you tune (in the right panel it's the selected model)", |ui| {
                egui::ComboBox::from_id_salt("phys_model").selected_text(self.scene.models[mi].data.name.clone()).width(160.0).show_ui(ui, |ui| {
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
        }
        // Changes and presets: one line, then the actions
        let (n_tweaks, key) = {
            let m = &self.scene.models[mi];
            (m.phys_tweaks.bodies.len() + m.phys_tweaks.joints.len(), m.file_key.clone())
        };
        let has_preset = key.as_ref().map(|k| crate::phystune::preset_path(k).is_file()).unwrap_or(false);
        let mut act = 0u8;
        theme::card(ui, |ui| {
            ui.set_width(ui.available_width());
            if n_tweaks == 0 {
                ui.label(RichText::new("Using the model's own physics").size(theme::TEXT_SM).color(theme::TEXT_DIM)).on_hover_text("Changes are saved with the project; the model file is never changed");
            } else {
                ui.label(RichText::new(format!("{n_tweaks} parts changed · saved with the project")).size(theme::TEXT_SM).color(theme::KEY)).on_hover_text("The model file is never changed");
            }
            theme::action_grid(ui, 2, |g| {
                if g.button(n_tweaks > 0, crate::ui::icons::RESET, "Revert all", "Every part back to the model's own values").clicked() {
                    act = 1;
                }
                if g.button(key.is_some() && n_tweaks > 0, crate::ui::icons::IMPORT, "Save as preset…", if key.is_some() { "Save these changes to your library; they apply when this model is loaded again" } else { "Not loaded from a file: its changes are saved with the project only" }).clicked() {
                    act = 2;
                }
                if g.button(true, crate::ui::icons::FOLDER_OPEN, "Load preset…", if has_preset { "Use this model's preset from your library" } else { "Pick a preset file (this model has none in your library yet)" }).clicked() {
                    act = 3;
                }
                if g.button(true, crate::ui::icons::FOLDER_OPEN, "Open folder", "The library of saved physics presets").clicked() {
                    act = 4;
                }
            });
        });
        match act {
            1 => {
                let m = &mut self.scene.models[mi];
                m.phys_tweaks = Default::default();
                m.rebuild_physics();
                self.scene.force_reset_physics();
                self.set_status("Physics back to the model's own values");
            }
            2 => {
                if let Some(k) = &key {
                    match crate::phystune::save(k, &self.scene.models[mi].phys_tweaks) {
                        Ok(()) => self.set_status("Saved this model's physics changes as a preset"),
                        Err(e) => self.set_error(format!("Couldn't save the preset: {e}")),
                    }
                }
            }
            3 => {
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
                        let m = &mut self.scene.models[mi];
                        m.phys_tweaks = t;
                        m.rebuild_physics();
                        self.scene.force_reset_physics();
                        self.set_status(format!("Loaded physics changes from {from} (Ctrl+Z takes them back)"));
                    }
                    None => {
                        if has_preset {
                            self.set_error("That preset couldn't be read");
                        }
                    }
                }
            }
            4 => {
                let d = crate::phystune::preset_dir();
                let _ = std::fs::create_dir_all(&d);
                crate::ui::links::open_external(d.as_os_str());
            }
            _ => {}
        }
        // Rigid bodies / Joints, and the search taking the rest of the row
        let (nb, nj) = (self.scene.models[mi].data.rigid_bodies.len(), self.scene.models[mi].data.joints.len());
        ui.horizontal(|ui| {
            let r = ui.allocate_ui(vec2(170.0, theme::ACTION_H), |ui| {
                ui.horizontal(|ui| theme::chips(ui, &[(&format!("Parts ({nb})"), "Rigid bodies: the chains and body shapes", !self.phys_list_joints), (&format!("Joints ({nj})"), "The joints that hold the parts together", self.phys_list_joints)])).inner
            });
            if let Some(i) = r.inner {
                self.phys_list_joints = i == 1;
            }
            crate::ui::icons::search_field(ui, &mut self.phys_search, "Find part", f32::INFINITY).on_hover_text("Find parts by name: hair, スカート, 髪…");
        });
        let q = self.phys_search.trim().to_lowercase();
        let joints = self.phys_list_joints;
        let mut pick = None;
        let mut pick_set: Option<(Vec<usize>, Option<String>)> = None;
        let chains = self.chains_of(mi);
        let scroll = std::mem::take(&mut self.phys_pick.scroll);
        let mods = ui.input(|i| i.modifiers);
        egui::ScrollArea::vertical().id_salt("phys_parts").max_height(if docked { f32::INFINITY } else { 320.0 }).auto_shrink([false, true]).show(ui, |ui| {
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
        ui.add_space(theme::SP_3);
        // several parts: tune them together
        if self.phys_pick.model == cur_id && self.phys_pick.bodies.len() >= 2 {
            self.feel_card(ui, mi);
            if self.fold(ui, "phys.collisions", "Collisions", None, true) {
                let parts: Vec<usize> = self.phys_pick.bodies.iter().copied().collect();
                theme::card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    self.collisions_ui(ui, mi, &parts);
                });
            }
            self.multi_advanced(ui, mi);
            return;
        }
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
            Ok(_) if !unstable => {
                let msg = self.phys_note.take().unwrap_or_else(|| "Physics updated, checked and reset to the animation pose".to_string());
                self.set_status(msg);
            }
            Ok(_) => self.set_error("This physics change looks unstable: see the Physics window"),
            Err(e) => self.set_error(format!("Couldn't save the physics preset: {e}")),
        }
        self.phys_warning.as_ref().filter(|w| w.0 == id).map(|w| w.1.clone())
    }

    fn body_editor(&mut self, ui: &mut egui::Ui, mi: usize, i: usize) {
        let (orig, base, bone_name, label) = {
            let chains = self.chains_of(mi);
            let m = &self.scene.models[mi];
            let rb = m.data.rigid_bodies[i].clone();
            let bone = m.data.bones.get(rb.bone.max(0) as usize).filter(|_| rb.bone >= 0).map(|b| b.name.clone()).unwrap_or_else(|| "no bone".into());
            (rb, m.phys_base.0.get(i).cloned(), bone, chains.part_label(&m.data, i))
        };
        let mut rb = orig.clone();
        let mut changed = false;
        ui.label(RichText::new(&label).strong().size(theme::TEXT_MD));
        ui.label(RichText::new(format!("on bone {bone_name}")).size(theme::TEXT_XS).color(theme::TEXT_DIM));
        theme::labelled_row(ui, "Type", "How this part moves", |ui| {
            if let Some(m) = mode_segmented(ui, Some(rb.mode)) {
                if m != rb.mode {
                    rb.mode = m;
                    changed = true;
                }
            }
        });
        if self.fold(ui, "phys.collisions", "Collisions", None, true) {
            theme::card(ui, |ui| {
                ui.set_width(ui.available_width());
                self.collisions_ui(ui, mi, &[i]);
            });
        }
        if self.fold(ui, "phys.shape", "Shape and weight", None, true) {
            // value names reset to the model's own value (one undo step, like any edit)
            let b0 = base.clone().unwrap_or_else(|| orig.clone());
            let follows = rb.mode == RigidMode::FollowBone;
            theme::card(ui, |ui| {
                ui.set_width(ui.available_width());
                theme::labelled_row(ui, "Shape", "The collision shape", |ui| {
                    if let Some(k) = theme::chips(ui, &[("Sphere", "Ball", rb.shape == Shape::Sphere), ("Box", "Box", rb.shape == Shape::Box), ("Capsule", "Rounded rod", rb.shape == Shape::Capsule)]) {
                        let sh = [Shape::Sphere, Shape::Box, Shape::Capsule][k];
                        if sh != rb.shape {
                            rb.shape = sh;
                            changed = true;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    if let Some(v) = theme::value_label(ui, "Size", theme::LABEL_COL, rb.size, b0.size) {
                        rb.size = v.max(Vec3::splat(0.01));
                        changed = true;
                    }
                    if vec3_edit(ui, &mut rb.size, 0.01, false) {
                        // A zero or negative size breaks the engine (only checked when edited,
                        // so just looking at a part never changes it).
                        rb.size = rb.size.max(Vec3::splat(0.01));
                        changed = true;
                    }
                });
                let why = "Doesn't apply: this part follows its bone (switch Type to Physics to use it)";
                for (label, v, d, min, max, tip, applies) in [
                    ("Mass", &mut rb.mass, b0.mass, 0.001, 100.0, "Heavier parts push lighter ones and swing more slowly", !follows),
                    ("Move damp.", &mut rb.linear_damping, b0.linear_damping, 0.0, 0.999, "Move damping: 0 = moves freely, 1 = stops almost at once", !follows),
                    ("Turn damp.", &mut rb.angular_damping, b0.angular_damping, 0.0, 0.999, "Turn damping: 0 = swings freely, 1 = barely swings", !follows),
                    ("Bounce", &mut rb.restitution, b0.restitution, 0.0, 1.0, "How much it bounces off other parts", true),
                    ("Friction", &mut rb.friction, b0.friction, 0.0, 2.0, "How much it grips when sliding against other parts", true),
                ] {
                    ui.horizontal(|ui| {
                        if let Some(x) = theme::value_label(ui, label, theme::LABEL_COL, *v, d) {
                            *v = x;
                            changed = true;
                        }
                        let r = ui.add_enabled_ui(applies, |ui| theme::num(ui, egui::DragValue::new(v).speed(0.005).range(min..=max).clamp_existing_to_range(false).max_decimals(3)).on_hover_text(tip).on_disabled_hover_text(why)).inner;
                        changed |= r.changed();
                    });
                }
                let tweaked = base.as_ref() != Some(&orig);
                let mut revert = false;
                theme::action_grid(ui, 1, |g| {
                    let tip = match (&base, tweaked) {
                        (Some(b), true) => format!("Back to the model's values ({} · mass {:.2})", mode_name(b.mode), b.mass),
                        _ => "This part has the model's own values".to_string(),
                    };
                    revert = g.button(tweaked, crate::ui::icons::RESET, "Revert this part", &tip).clicked();
                });
                if revert {
                    if let Some(b) = base.clone() {
                        rb = b;
                        changed = true;
                    }
                }
            });
        }
        if changed {
            self.commit_part(mi, Some((i, rb)), None);
        }
    }

    fn joint_editor(&mut self, ui: &mut egui::Ui, mi: usize, i: usize) {
        let (orig, base, a_name, b_name) = {
            let chains = self.chains_of(mi);
            let m = &self.scene.models[mi];
            let j = m.data.joints[i].clone();
            let name = |k: i32| if k >= 0 && (k as usize) < m.data.rigid_bodies.len() { chains.part_label(&m.data, k as usize) } else { "-".into() };
            (j.clone(), m.phys_base.1.get(i).cloned(), name(j.a), name(j.b))
        };
        let mut j = orig.clone();
        let mut changed = false;
        ui.label(RichText::new(&j.name).strong().size(theme::TEXT_MD));
        ui.label(RichText::new(format!("joins {a_name} ↔ {b_name}")).size(theme::TEXT_XS).color(theme::TEXT_DIM));
        theme::hint(ui, "Same min and max locks an axis; min bigger than max leaves it free.");
        // value names reset to the model's own value (turn limits shown in degrees)
        let j0 = base.clone().unwrap_or_else(|| orig.clone());
        let deg = |v: Vec3| Vec3::new(v.x.to_degrees(), v.y.to_degrees(), v.z.to_degrees());
        let rad = |v: Vec3| Vec3::new(v.x.to_radians(), v.y.to_radians(), v.z.to_radians());
        theme::card(ui, |ui| {
            ui.set_width(ui.available_width());
            for (label, v, d, speed, is_deg) in [
                ("Move min", &mut j.lin_min, j0.lin_min, 0.01, false),
                ("Move max", &mut j.lin_max, j0.lin_max, 0.01, false),
                ("Turn min °", &mut j.ang_min, j0.ang_min, 0.5, true),
                ("Turn max °", &mut j.ang_max, j0.ang_max, 0.5, true),
                ("Move spring", &mut j.spring_lin, j0.spring_lin, 0.5, false),
                ("Turn spring", &mut j.spring_ang, j0.spring_ang, 0.5, false),
            ] {
                ui.horizontal(|ui| {
                    let (shown, dshown) = if is_deg { (deg(*v), deg(d)) } else { (*v, d) };
                    if let Some(x) = theme::value_label(ui, label, theme::LABEL_COL, shown, dshown) {
                        *v = if is_deg { rad(x) } else { x };
                        changed = true;
                    }
                    changed |= vec3_edit(ui, v, speed, is_deg);
                });
            }
            let tweaked = base.as_ref() != Some(&orig);
            let mut revert = false;
            theme::action_grid(ui, 1, |g| {
                revert = g.button(tweaked, crate::ui::icons::RESET, "Revert this joint", if tweaked { "Back to the model's values" } else { "This joint has the model's own values" }).clicked();
            });
            if revert {
                if let Some(b) = base.clone() {
                    j = b;
                    changed = true;
                }
            }
        });
        if changed {
            self.commit_part(mi, None, Some((i, j)));
        }
    }
}

/// Part type as a segmented control, each with its coloured dot (the colours of the view).
/// None = the picked parts differ.
pub fn mode_segmented(ui: &mut egui::Ui, cur: Option<RigidMode>) -> Option<RigidMode> {
    let modes = [RigidMode::Physics, RigidMode::PhysicsWithBonePosition, RigidMode::FollowBone];
    // short labels that fit the cells; the full meaning is in each tooltip
    let labels = ["Physics", "Phys + bone", "Bone"];
    let n = 3.0;
    // each cell is as wide as its dot + label, and the room left over is shared equally, so a
    // long label gets the room it needs; the cells and gaps fill the row exactly (never wider)
    let font = egui::FontId::proportional(theme::TEXT_SM);
    let need: Vec<f32> = labels.iter().map(|l| ui.painter().layout_no_wrap(l.to_string(), font.clone(), theme::TEXT).size().x + 25.0).collect();
    let room = ui.available_width() - ui.spacing().item_spacing.x * (n - 1.0);
    let spare = ((room - need.iter().sum::<f32>()) / n).max(0.0);
    let mut out = None;
    for (k, m) in modes.into_iter().enumerate() {
        let w = if spare > 0.0 { (need[k] + spare).floor() } else { (room / n).floor().max(40.0) };
        let (rect, resp) = ui.allocate_exact_size(vec2(w, theme::ACTION_H - 2.0), egui::Sense::click());
        let on = cur == Some(m);
        let fade = if resp.enabled() { 1.0 } else { theme::DISABLED_ALPHA };
        let hot = resp.enabled() && resp.hovered();
        let p = ui.painter();
        p.rect_filled(rect, theme::RADIUS, (if on { theme::ACCENT.linear_multiply(0.28) } else if hot { theme::BTN_HOVER } else { theme::BG3 }).linear_multiply(fade));
        if on {
            p.rect_stroke(rect, theme::RADIUS, egui::Stroke::new(1.0, theme::ACCENT.linear_multiply(0.8 * fade)), egui::StrokeKind::Inside);
        }
        p.circle_filled(egui::pos2(rect.left() + 10.0, rect.center().y), 4.0, mode_color(m).linear_multiply(fade));
        let col = (if on { theme::TEXT_HI } else { theme::TEXT_SOFT }).linear_multiply(fade);
        // a label too long for its cell ends in "…" (the full name is in the tooltip)
        let mut job = egui::text::LayoutJob::simple_singleline(labels[k].to_string(), egui::FontId::proportional(theme::TEXT_SM), col);
        job.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 23.0).max(8.0));
        let g = ui.fonts_mut(|f| f.layout_job(job));
        p.galley(egui::pos2(rect.left() + 19.0, rect.center().y - g.size().y * 0.5), g, col);
        let tip = match m {
            RigidMode::Physics => "Physics: moved by the simulation",
            RigidMode::PhysicsWithBonePosition => "Physics + bone position: simulated turning, kept at the bone's position",
            RigidMode::FollowBone => "Follow bone: moves with its bone (a collision shape for the rest)",
        };
        theme::focus_ring(ui, &resp);
        if resp.on_hover_text(tip).on_disabled_hover_text(tip).clicked() {
            out = Some(m);
        }
    }
    out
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
            ui.label(RichText::new("●").color(mode_color(rb.mode)).size(theme::TEXT_XS)).on_hover_text(mode_name(rb.mode));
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
            let (toggle, header, _) = st
                .show_header(ui, |ui| {
                    ui.label(RichText::new(format!("Body · {} shapes", list.len())).strong()).on_hover_text("Collision shapes that follow the bones (the body the hair and skirt bump into)");
                })
                .body(|ui| {
                    for i in list {
                        let n = &d.rigid_bodies[i].name;
                        part_row(ui, i, format!("{} ({n})", friendly(&stem(n))), &mut out);
                    }
                });
            theme::fold_focus(ui, &toggle, header.response.rect);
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
        let (toggle, header, _) = st.show_header(ui, |ui| {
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
                let (ctoggle, cheader, _) = cs.show_header(ui, |ui| {
                    let tw = if parts.iter().any(|i| tweaks.bodies.contains_key(i)) { "  •" } else { "" };
                    let text = RichText::new(format!("{}{tw}", ch.name)).color(if some && !all { theme::KEY } else { theme::TEXT });
                    let r = ui.selectable_label(all, text).on_hover_text(format!("{} · {} parts · click: pick them all", ch.original, parts.len()));
                    if scroll && all && active_part.is_some_and(|a| parts.contains(&a)) {
                        r.scroll_to_me(Some(egui::Align::Center));
                    }
                    if r.clicked() {
                        out = Some((parts.clone(), Some(ch.name.clone())));
                    }
                    ui.label(RichText::new(format!("{} · {}", ch.original, parts.len())).size(theme::TEXT_XS).color(theme::TEXT_DIM));
                })
                .body(|ui| {
                    for (si, sub) in ch.subs.iter().enumerate() {
                        if ch.subs.len() > 1 {
                            let r = ui.selectable_label(sub.parts.iter().all(|&i| picked(i)), RichText::new(format!("Strand {}", si + 1)).size(theme::TEXT_SM)).on_hover_text("Click: pick this strand's parts");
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
                theme::fold_focus(ui, &ctoggle, cheader.response.rect);
            }
        });
        theme::fold_focus(ui, &toggle, header.response.rect);
    }
    out
}

#[cfg(test)]
mod tests {
    use crate::physics::LockedJoints;

    /// Draw the docked Physics tab (Global page) once with these input events; returns where
    /// each piece of text was drawn.
    fn physics_frame(app: &mut crate::app::App, ctx: &egui::Context, t: &mut f64, events: Vec<egui::Event>) -> Vec<(String, egui::Pos2)> {
        *t += 1.0 / 60.0;
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(520.0, 2400.0))), events, time: Some(*t), ..Default::default() };
        let out = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default().show(ui, |ui| app.physics_tab(ui));
        });
        fn walk(s: &egui::Shape, texts: &mut Vec<(String, egui::Pos2)>) {
            match s {
                egui::Shape::Text(t) => texts.push((t.galley.text().to_string(), t.visual_bounding_rect().center())),
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, texts)),
                _ => {}
            }
        }
        let mut texts = Vec::new();
        out.shapes.iter().for_each(|c| walk(&c.shape, &mut texts));
        texts
    }

    fn click(app: &mut crate::app::App, ctx: &egui::Context, t: &mut f64, at: egui::Pos2) -> Vec<(String, egui::Pos2)> {
        let b = egui::PointerButton::Primary;
        physics_frame(app, ctx, t, vec![egui::Event::PointerMoved(at)]);
        physics_frame(app, ctx, t, vec![egui::Event::PointerButton { pos: at, button: b, pressed: true, modifiers: Default::default() }]);
        physics_frame(app, ctx, t, vec![egui::Event::PointerButton { pos: at, button: b, pressed: false, modifiers: Default::default() }]);
        physics_frame(app, ctx, t, vec![])
    }

    fn find(texts: &[(String, egui::Pos2)], label: &str) -> Option<egui::Pos2> {
        texts.iter().find(|(s, _)| s == label).map(|(_, p)| *p)
    }

    #[test]
    fn the_locked_joints_choice_switches_and_physics_undo_restores_it() {
        // If this fails, the Physics window's "Locked joints" control doesn't show the scene's
        // choice, picking Rigid doesn't change the engine settings, the change isn't one undo
        // step (Ctrl+Z must bring Flexible back), or values set over MCP don't show as Custom.
        let ctx = egui::Context::default();
        let mut app = crate::selftest_tlperf::headless_app(&ctx);
        let mi = app.scene.add_model(crate::demo::mannequin());
        app.scene.selected = Some(mi);
        app.phys_tab = 0;
        let mut t = 0.0;
        physics_frame(&mut app, &ctx, &mut t, vec![]);
        let texts = physics_frame(&mut app, &ctx, &mut t, vec![]);
        assert!(find(&texts, "Locked joints").is_some(), "the control is in the Physics tab");
        let combo = find(&texts, "Flexible (MMD-like)").expect("a new scene shows Flexible");
        assert_eq!(LockedJoints::of(&app.scene.physics_cfg.engine), Some(LockedJoints::Flexible));
        let undo_before = app.undo.len();
        let open = click(&mut app, &ctx, &mut t, combo);
        let rigid = find(&open, "Rigid (classic)").expect("the list offers Rigid");
        let after = click(&mut app, &ctx, &mut t, rigid);
        assert_eq!(LockedJoints::of(&app.scene.physics_cfg.engine), Some(LockedJoints::Rigid), "picking Rigid sets its values");
        assert!(find(&after, "Rigid (classic)").is_some(), "and the control shows it");
        assert_eq!(app.undo.len(), undo_before + 1, "one undo step");
        app.do_undo();
        assert_eq!(LockedJoints::of(&app.scene.physics_cfg.engine), Some(LockedJoints::Flexible), "undo brings Flexible back");
        app.do_redo();
        assert_eq!(LockedJoints::of(&app.scene.physics_cfg.engine), Some(LockedJoints::Rigid), "redo picks Rigid again");
        // values set over MCP that match neither choice
        app.scene.physics_cfg.engine.locked_extra_iterations = 7;
        let texts = physics_frame(&mut app, &ctx, &mut t, vec![]);
        let custom = find(&texts, "Custom").expect("other values show as Custom");
        let open = click(&mut app, &ctx, &mut t, custom);
        let flex = find(&open, "Flexible (MMD-like)").expect("the list offers Flexible");
        click(&mut app, &ctx, &mut t, flex);
        assert_eq!(LockedJoints::of(&app.scene.physics_cfg.engine), Some(LockedJoints::Flexible), "picking a choice replaces custom values");
    }

    #[test]
    fn the_physics_part_type_and_big_move_labels_are_short_enough_not_to_be_cut() {
        // If this fails, the Type row ("+ bone…", "Follow…") or Big move ("Snap b…") is cut
        // off in the inspector at 1920 again: keep the labels short, the meaning in tooltips.
        let me = include_str!("phystune_ui.rs");
        assert!(me.contains(r#"["Physics", "Phys + bone", "Bone"]"#));
        for l in ["(\"Snap\", ", "(\"Carry\", ", "(\"None\", "] {
            assert!(me.contains(l), "Big move label {l}");
        }
    }

    #[test]
    fn the_physics_panel_keeps_test_actions_and_show_toggles_apart() {
        // If this fails, Shake test / Loop / Reset and the view toggles (Shapes, Joints,
        // Physics bones, Colour by group) look like one kind of button again: actions under
        // "Test" as buttons, view toggles under "Show" as checkboxes.
        let test = include_str!("phystest_ui.rs");
        assert!(test.contains("theme::section(ui, \"Test\")") && test.contains("theme::action_grid(ui, 3"));
        let me = include_str!("phystune_ui.rs");
        let show = &me[me.find("theme::section(ui, \"Show\")").unwrap()..];
        let show = &show[..show.find("let tab = self.phys_tab").unwrap()];
        assert!(show.contains("ui.checkbox(on, label).on_hover_text(tip)"));
        for t in ["\"Shapes\"", "\"Joints\"", "\"Physics bones\"", "\"Colour by group\""] {
            assert!(show.contains(t), "{t} left the Show group");
        }
    }

    #[test]
    fn the_physics_overlay_has_a_toolbar_toggle_and_the_shift_p_shortcut() {
        // If this fails, the "Physics overlay" toggle next to Physics… or its Shift+P shortcut
        // (shapes and joints together) is gone, or missing from the shortcuts list.
        let anim = include_str!("anim.rs");
        assert!(anim.contains("icons::PHYS_OVERLAY") && anim.contains("self.toggle_phys_overlay()"));
        let app = include_str!("../app.rs");
        assert!(app.contains("Key::P if !cmd && !m.alt && m.shift && self.ws == Workspace::Animation => self.toggle_phys_overlay()"));
        assert!(crate::app::SHORTCUTS.iter().any(|(k, _)| *k == "Shift+P"));
    }
}
