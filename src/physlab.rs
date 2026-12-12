//! Physics research for the AI (MCP): settle tests, traces and contacts. Tests run the model's
//! own physics privately, in fixed steps with no real-time clock, so the same input always gives
//! the same numbers; the live simulation is put back afterwards.

use crate::physics::{BodyMotion, PhysicsCfg};
use crate::scene::ModelInstance;
use glam::Vec3;

/// Run model `m`'s physics privately at `frame`: rebuilt, put on the bones and settled as after
/// "reset physics", then `steps` fixed steps of 1/`hz` s with the frame held (as while paused).
/// `each(step, body states, simulation)` sees every step; states are indexed like the model's
/// rigid bodies (None for parts that follow bones).
pub fn run_private(m: &mut ModelInstance, cfg: &PhysicsCfg, frame: f32, hz: f32, steps: usize, mut each: impl FnMut(usize, &[Option<BodyMotion>], &crate::physics::Physics)) -> Result<(), String> {
    if m.physics.is_none() {
        return Err(format!("“{}” has no physics", m.name()));
    }
    if !m.shown() {
        return Err(format!("“{}” is hidden", m.name()));
    }
    let hz = hz.clamp(20.0, 960.0);
    let dt = 1.0 / hz;
    let mut c = cfg.clone();
    c.fixed_step = dt;
    let substeps = m.physics.as_ref().map(|p| p.substeps).unwrap_or(2);
    let saved = (m.physics.take(), m.physics_paused, m.physics_frozen, m.physics_enabled);
    m.physics = crate::physics::Physics::new(&m.data, &m.skel);
    if let Some(p) = m.physics.as_mut() {
        p.substeps = substeps;
    }
    m.physics_enabled = true;
    m.physics_frozen = false;
    m.physics_paused = false;
    // the first evaluation without a step puts the parts on their bones and settles them
    m.evaluate(frame, None, true, &c, 0.0);
    let n = m.data.rigid_bodies.len();
    let mut states: Vec<Option<BodyMotion>> = vec![None; n];
    let mut result = Ok(());
    for k in 0..steps {
        m.evaluate(frame, Some(dt), true, &c, (k + 1) as f32 * dt);
        let Some(p) = m.physics.as_ref() else { break };
        if p.failed {
            result = Err("the physics engine failed on this model".into());
            break;
        }
        for (i, s) in states.iter_mut().enumerate() {
            *s = p.body_motion(i);
        }
        each(k, &states, p);
    }
    (m.physics, m.physics_paused, m.physics_frozen, m.physics_enabled) = saved;
    result
}

/// One part's movement over a stretch of steps.
#[derive(Clone, Debug, Default)]
pub struct Track {
    pub pos: Vec<Vec3>,
    pub vel: Vec<Vec3>,
    pub energy: Vec<f32>,
}

impl Track {
    pub fn push(&mut self, s: &BodyMotion) {
        self.pos.push(s.pos);
        self.vel.push(s.vel);
        self.energy.push(s.energy);
    }

    fn mean(&self) -> Vec3 {
        self.pos.iter().copied().sum::<Vec3>() / self.pos.len().max(1) as f32
    }

    /// Root-mean-square distance from its average position.
    pub fn rms(&self) -> f32 {
        let m = self.mean();
        (self.pos.iter().map(|p| (*p - m).length_squared()).sum::<f32>() / self.pos.len().max(1) as f32).sqrt()
    }

    pub fn max_speed(&self) -> f32 {
        self.vel.iter().map(|v| v.length()).fold(0.0, f32::max)
    }

    /// How far its average place moved from the first quarter to the last (a slow creep).
    pub fn drift(&self) -> f32 {
        let q = (self.pos.len() / 4).max(1);
        if self.pos.len() < 2 {
            return 0.0;
        }
        let avg = |s: &[Vec3]| s.iter().copied().sum::<Vec3>() / s.len() as f32;
        (avg(&self.pos[self.pos.len() - q..]) - avg(&self.pos[..q])).length()
    }

    /// Main swing frequency in Hz (sign changes of the offset from its average, along the axis
    /// it moves most on); 0 when it doesn't swing.
    pub fn frequency(&self, hz: f32) -> f32 {
        if self.pos.len() < 4 {
            return 0.0;
        }
        let m = self.mean();
        let var = self.pos.iter().fold(Vec3::ZERO, |a, p| a + (*p - m) * (*p - m));
        let axis = if var.x >= var.y && var.x >= var.z { 0 } else if var.y >= var.z { 1 } else { 2 };
        let amp = (var[axis] / self.pos.len() as f32).sqrt();
        if amp < 1e-5 {
            return 0.0;
        }
        // a small dead band so numeric noise around the average doesn't count as swings
        let band = amp * 0.1;
        let mut last = 0i8;
        let mut changes = 0;
        for p in &self.pos {
            let x = p[axis] - m[axis];
            let s = if x > band { 1 } else if x < -band { -1 } else { 0 };
            if s != 0 {
                if last != 0 && s != last {
                    changes += 1;
                }
                last = s;
            }
        }
        changes as f32 / 2.0 / (self.pos.len() as f32 / hz)
    }
}

/// Result of a settle test: kinetic energy, and each simulated part's movement over the last
/// 2 s (worst first).
pub struct SettleReport {
    pub energy_end: f32,
    pub energy_last: f32,
    /// (body index, RMS movement, max speed)
    pub bodies: Vec<(usize, f32, f32)>,
    pub window_steps: usize,
    /// Deepest overlap of any touching pair at any step of the last 2 s.
    pub penetration_max: f32,
    /// All touching pairs' overlaps added up, averaged over the steps of the last 2 s.
    pub penetration_total: f32,
    /// Time of one engine step (with the pose update) in milliseconds: average and worst.
    pub step_ms_avg: f32,
    pub step_ms_max: f32,
    /// Widest turn of any part from its rest direction during the run (degrees), and the
    /// number of flips counted (a part turned over or a skirt hem lifted, see physics.rs).
    pub max_flip_deg: f32,
    pub flip_events: u32,
}

pub fn settle_test(m: &mut ModelInstance, cfg: &PhysicsCfg, frame: f32, seconds: f32, hz: f32) -> Result<SettleReport, String> {
    let hz = hz.clamp(20.0, 960.0);
    let steps = (seconds.clamp(0.1, 120.0) * hz).round() as usize;
    let window = ((2.0 * hz).round() as usize).min(steps);
    let n = m.data.rigid_bodies.len();
    let mut tracks: Vec<Track> = vec![Track::default(); n];
    let mut energy_sum = 0.0f64;
    let mut energy_end = 0.0f32;
    let (mut pen_max, mut pen_sum) = (0.0f32, 0.0f64);
    // the time between two calls is one step (pose update + engine step + reading the parts)
    let (mut t_last, mut ms_sum, mut ms_max) = (std::time::Instant::now(), 0.0f64, 0.0f32);
    let (mut flip_max, mut flips) = (0.0f32, 0u32);
    run_private(m, cfg, frame, hz, steps, |k, st, ph| {
        let ms = t_last.elapsed().as_secs_f32() * 1000.0;
        if k > 0 {
            ms_sum += ms as f64;
            ms_max = ms_max.max(ms);
        }
        let e: f32 = st.iter().flatten().map(|s| s.energy).sum();
        energy_end = e;
        flip_max = flip_max.max(ph.max_flip_deg);
        flips = ph.flip_events;
        if k + window >= steps {
            energy_sum += e as f64;
            for c in ph.contacts() {
                pen_max = pen_max.max(c.depth);
                pen_sum += c.depth as f64;
            }
            for (t, s) in tracks.iter_mut().zip(st) {
                if let Some(s) = s {
                    t.push(s);
                }
            }
        }
        t_last = std::time::Instant::now();
    })?;
    let mut bodies: Vec<(usize, f32, f32)> = tracks.iter().enumerate().filter(|(_, t)| !t.pos.is_empty()).map(|(i, t)| (i, t.rms(), t.max_speed())).collect();
    bodies.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal).then(b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal)));
    Ok(SettleReport {
        energy_end,
        energy_last: (energy_sum / window.max(1) as f64) as f32,
        bodies,
        window_steps: window,
        penetration_max: pen_max,
        penetration_total: (pen_sum / window.max(1) as f64) as f32,
        step_ms_avg: (ms_sum / steps.saturating_sub(1).max(1) as f64) as f32,
        step_ms_max: ms_max,
        max_flip_deg: flip_max,
        flip_events: flips,
    })
}

#[cfg(test)]
mod tests {
    use crate::model::{Bone, ModelData, RigidBody, RigidMode, Shape};
    use serde_json::{json, Value};

    /// An app with the demo mannequin (hair on physics) selected.
    fn app_with_mannequin() -> crate::app::App {
        let mut app = crate::selftest_tlperf::headless_app(&egui::Context::default());
        let mi = app.scene.add_model(crate::demo::mannequin());
        app.scene.models[mi].motion = crate::demo::dance();
        app.scene.selected = Some(mi);
        app.scene.stage.physics = true;
        app
    }

    /// A settle test's numbers without its timings (which differ from run to run).
    fn untimed(mut v: Value) -> Value {
        if let Some(o) = v.as_object_mut() {
            o.remove("step_ms_avg");
            o.remove("step_ms_max");
        }
        v
    }

    fn call(app: &mut crate::app::App, name: &str, a: Value) -> Value {
        app.tool_more(name, &a).expect("the tool exists").unwrap_or_else(|e| panic!("{name} failed: {e}"))
    }

    #[test]
    fn the_settle_test_gives_the_same_numbers_every_time_and_lists_the_worst_part_first() {
        // If this fails, physics_settle_test depends on the clock or on the live simulation (so
        // an AI comparing settings can't trust a difference), or its list isn't worst first.
        let mut app = app_with_mannequin();
        let args = json!({"frame": 30, "seconds": 3});
        let a = call(&mut app, "physics_settle_test", args.clone());
        // the live simulation moving on in between must not change the result
        for _ in 0..20 {
            app.scene.evaluate();
        }
        let b = call(&mut app, "physics_settle_test", args);
        assert_eq!(untimed(a.clone()), untimed(b), "same input, same numbers");
        let parts = a["parts"].as_array().unwrap();
        assert!(!parts.is_empty(), "the hair parts are listed");
        assert!(parts[0]["name"].as_str().is_some_and(|n| n.starts_with("rb ")));
        let rms: Vec<f64> = parts.iter().map(|p| p["rms_movement"].as_f64().unwrap()).collect();
        assert!(rms.windows(2).all(|w| w[0] >= w[1]), "worst first: {rms:?}");
        assert!(a["kinetic_energy_end"].as_f64().unwrap().is_finite());
        assert!(a["kinetic_energy_last_2s_avg"].as_f64().unwrap() >= 0.0);
    }

    #[test]
    fn engine_settings_change_live_show_in_get_physics_and_undo() {
        // If this fails, set_physics_engine doesn't reach get_physics, isn't undoable, or a
        // changed engine setting has no effect on the simulation.
        let mut app = app_with_mannequin();
        let base = call(&mut app, "physics_settle_test", json!({"frame": 30, "seconds": 2}));
        let r = call(&mut app, "set_physics_engine", json!({"settings": {"num_solver_iterations": 12, "contact_softness": {"natural_frequency": 50, "damping_ratio": 2}, "joint_softness": {"natural_frequency": 500}, "contact_skin": 0.02, "min_box_thickness": 0.05, "length_unit": 10, "ccd": true}}));
        assert_eq!(r["default"], json!(false));
        let g = call(&mut app, "get_physics", json!({}));
        let e = &g["settings"]["engine"];
        assert_eq!(e["num_solver_iterations"], json!(12));
        assert_eq!(e["contact_natural_frequency"].as_f64(), Some(50.0));
        assert_eq!(e["joint_natural_frequency"].as_f64(), Some(500.0));
        assert_eq!(e["ccd"], json!(true));
        let changed = call(&mut app, "physics_settle_test", json!({"frame": 30, "seconds": 2}));
        assert_ne!(base["parts"], changed["parts"], "the engine settings change the simulation");
        call(&mut app, "physics_undo", json!({}));
        assert_eq!(app.scene.physics_cfg.engine, crate::physics::EngineCfg::default(), "undo puts the engine back");
        let back = call(&mut app, "physics_settle_test", json!({"frame": 30, "seconds": 2}));
        assert_eq!(untimed(base), untimed(back), "and the simulation is as before");
    }

    #[test]
    fn the_bullet_experiments_switch_live_over_mcp_as_preferences_not_project_settings() {
        // If this fails, the bullet_* switches of set_physics_engine don't reach the engine or
        // Preferences, get saved in the project, or `defaults` doesn't turn them off again.
        let mut app = app_with_mannequin();
        let r = call(&mut app, "set_physics_engine", json!({"settings": {"bullet_additional_damping": true, "bullet_friction_combine": true, "bullet_springs": true}}));
        let on = crate::physics::BulletToggles { additional_damping: true, friction_combine: true, springs: true, ..Default::default() };
        assert_eq!(r["bullet_experiments"]["springs"], json!(true));
        assert_eq!(app.prefs.physics_bullet, on, "kept in Preferences");
        assert_eq!(app.scene.physics_cfg.engine.bullet, on, "and live in the engine");
        assert_eq!(call(&mut app, "get_physics", json!({}))["bullet_experiments"]["friction_combine"], json!(true));
        let saved = serde_json::to_string(&app.scene.physics_cfg).unwrap();
        assert!(!saved.contains("bullet") && !saved.contains("springs\":true"), "not in the project: {saved}");
        call(&mut app, "physics_undo", json!({}));
        assert_eq!(app.scene.physics_cfg.engine.bullet, on, "undo leaves preferences alone");
        call(&mut app, "set_physics_engine", json!({"settings": {"defaults": true}}));
        assert_eq!(app.prefs.physics_bullet, Default::default(), "defaults turns them all off");
        assert_eq!(app.scene.physics_cfg.engine, crate::physics::EngineCfg::default());
    }

    /// A floor that follows its bone and a ball on it (its centre at `y`; 1.0 = just touching).
    fn ball_at(y: f32) -> ModelData {
        let mut d = ModelData { name: "Ball".into(), ..Default::default() };
        d.bones.push(Bone::new("root", glam::Vec3::ZERO, -1));
        d.bones.push(Bone::new("ball", glam::Vec3::new(0.0, y, 0.0), 0));
        let body = |name: &str, bone, shape, size, position, mode| RigidBody {
            name: name.into(),
            bone,
            group: 0,
            mask: 0xFFFF,
            shape,
            size,
            position,
            rotation: glam::Vec3::ZERO,
            mass: 1.0,
            linear_damping: 0.5,
            angular_damping: 0.5,
            restitution: 0.0,
            friction: 0.5,
            mode,
        };
        d.rigid_bodies.push(body("floor", 0, Shape::Box, glam::Vec3::new(10.0, 0.5, 10.0), glam::Vec3::new(0.0, -0.5, 0.0), RigidMode::FollowBone));
        d.rigid_bodies.push(body("ball", 1, Shape::Sphere, glam::Vec3::new(1.0, 0.0, 0.0), glam::Vec3::new(0.0, y, 0.0), RigidMode::Physics));
        d
    }

    fn ball_on_floor() -> ModelData {
        ball_at(1.0)
    }

    #[test]
    fn the_settle_test_scores_clipping_and_the_corrective_speed_setting_changes_it() {
        // If this fails, physics_settle_test doesn't report how deep parts overlap, or
        // set_physics_engine's normalized_max_corrective_velocity / warmstart_coefficient
        // don't reach the engine (or get_physics).
        // the ball starts half sunk into the floor (0.5 deep)
        let mut app = crate::selftest_tlperf::headless_app(&egui::Context::default());
        let mi = app.scene.add_model(ball_at(0.5));
        app.scene.selected = Some(mi);
        app.scene.stage.physics = true;
        app.scene.physics_cfg.settle_steps = 0;
        let normal = call(&mut app, "physics_settle_test", json!({"frame": 0, "seconds": 3}));
        let max = normal["penetration_max_last_2s"].as_f64().unwrap();
        let total = normal["penetration_total_last_2s_avg"].as_f64().unwrap();
        assert!((0.0..0.25).contains(&max) && total >= 0.0, "pushed back out: {max} {total}");
        // without any push back out, it stays sunk in
        call(&mut app, "set_physics_engine", json!({"settings": {"normalized_max_corrective_velocity": 0.0, "warmstart_coefficient": 0.25}}));
        let e = &call(&mut app, "get_physics", json!({}))["settings"]["engine"];
        assert_eq!(e["normalized_max_corrective_velocity"].as_f64(), Some(0.0));
        assert_eq!(e["warmstart_coefficient"].as_f64(), Some(0.25));
        let sunk = call(&mut app, "physics_settle_test", json!({"frame": 0, "seconds": 3}));
        assert!(sunk["penetration_max_last_2s"].as_f64().unwrap() > 0.3, "stays in without the push-out: {sunk}");
        call(&mut app, "physics_undo", json!({}));
        assert_eq!(app.scene.physics_cfg.engine, crate::physics::EngineCfg::default());
    }

    #[test]
    fn physics_contacts_lists_the_ball_pressing_on_the_floor() {
        // If this fails, physics_contacts doesn't see touching parts, names them wrongly or
        // loses the push between them.
        let mut app = crate::selftest_tlperf::headless_app(&egui::Context::default());
        let mi = app.scene.add_model(ball_on_floor());
        app.scene.selected = Some(mi);
        app.scene.stage.physics = true;
        for _ in 0..90 {
            app.scene.evaluate();
        }
        let r = call(&mut app, "physics_contacts", json!({}));
        let pairs = r["pairs"].as_array().unwrap();
        assert_eq!(pairs.len(), 1, "one touching pair: {r}");
        let names = [pairs[0]["a"].as_str().unwrap(), pairs[0]["b"].as_str().unwrap()];
        assert!(names.contains(&"floor") && names.contains(&"ball"));
        assert!(pairs[0]["normal_impulse"].as_f64().unwrap() > 0.0, "the ball's weight pushes on the floor");
        assert!(pairs[0]["penetration"].as_f64().unwrap() >= 0.0);
        let none = call(&mut app, "physics_contacts", json!({"filter": "nothing like this"}));
        assert_eq!(none["count"], json!(0), "the filter works");
    }

    #[test]
    fn physics_trace_records_every_step_and_finds_a_swing() {
        // If this fails, physics_trace misses steps, mixes up bodies, or can't tell a swinging
        // part (its frequency) from one at rest.
        let mut app = app_with_mannequin();
        let r = call(&mut app, "physics_trace", json!({"bodies": ["rb 3", 0], "steps": 90, "frame": 30}));
        let b = r["bodies"].as_array().unwrap();
        assert_eq!(b[0]["name"], json!("rb 3"));
        assert_eq!(b[0]["samples"].as_array().unwrap().len(), 90, "one sample per step");
        assert_eq!(b[0]["samples"][0].as_array().unwrap().len(), 7, "time, position, velocity");
        assert_eq!(b[1]["follows_bone"], json!(true), "the head follows its bone: no samples");
        let again = call(&mut app, "physics_trace", json!({"bodies": ["rb 3", 0], "steps": 90, "frame": 30}));
        assert_eq!(r, again, "a run from a reset repeats exactly");
        // the live simulation keeps going from where it is
        let live = call(&mut app, "physics_trace", json!({"bodies": [3], "steps": 30}));
        assert_eq!(live["live"], json!(true));
        assert_eq!(live["bodies"][0]["samples"].as_array().unwrap().len(), 30);
        // a test signal: a sine of 2 Hz sampled at 60 Hz for 2 s is found as 2 Hz
        let mut t = super::Track::default();
        for k in 0..120 {
            let x = (k as f32 / 60.0 * 2.0 * std::f32::consts::TAU).sin();
            t.push(&crate::physics::BodyMotion { pos: glam::Vec3::new(x, 0.0, 0.0), vel: glam::Vec3::ZERO, angvel: glam::Vec3::ZERO, energy: 0.0 });
        }
        assert!((t.frequency(60.0) - 2.0).abs() < 0.3, "found {} Hz", t.frequency(60.0));
        assert!(t.drift() < 0.1);
    }

    #[test]
    fn the_calmer_engine_settings_are_the_default_and_old_projects_get_them_too() {
        // If this fails, the defaults chosen in research round 4 (half warm start, 2
        // stabilization passes) were lost, or a project saved without engine settings
        // doesn't pick them up.
        let e = crate::physics::EngineCfg::default();
        assert_eq!(e.warmstart_coefficient, 0.5);
        assert_eq!(e.num_internal_stabilization_iterations, 2);
        let old: crate::physics::EngineCfg = serde_json::from_str("{}").unwrap();
        assert_eq!(old, e);
        let app = crate::selftest_tlperf::headless_app(&egui::Context::default());
        assert_eq!(app.scene.physics_cfg.engine, e);
    }
}
