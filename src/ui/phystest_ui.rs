//! Seeing physics changes without scrubbing the dance: a Shake test (two seconds of sway and a
//! small hop on センター / 上半身, the same every time, then back to the pose) and Loop 2 s
//! here (plays the two seconds round the playhead over and over while the Physics tool is open).

use crate::app::App;
use glam::{Quat, Vec3};

/// Length of the shake test, in seconds.
pub const SHAKE_LEN: f32 = 2.0;

/// The shake at time `t` (0..SHAKE_LEN): centre offset and upper-body turn. Fixed numbers, so
/// every run is the same.
pub fn shake_at(t: f32) -> (Vec3, Quat) {
    let tau = std::f32::consts::TAU;
    let env = (std::f32::consts::PI * (t / SHAKE_LEN).clamp(0.0, 1.0)).sin();
    let side = 1.4 * (tau * 1.5 * t).sin() * env;
    let hop = 0.9 * (tau * 1.0 * t).sin().max(0.0) * env;
    let sway = Quat::from_rotation_z(0.22 * (tau * 1.5 * t + 0.6).sin() * env) * Quat::from_rotation_y(0.18 * (tau * 0.9 * t).sin() * env);
    (Vec3::new(side, hop, 0.0), sway)
}

impl App {
    /// Start the shake test on the Physics tool's model.
    pub fn start_shake(&mut self) {
        let Some(mi) = self.phys_model() else { return };
        if self.phys_shake.is_some() {
            return;
        }
        if self.scene.playing {
            self.toggle_play();
        }
        let m = &self.scene.models[mi];
        let bones: Vec<usize> = ["センター", "上半身"].iter().filter_map(|n| m.data.bone_index(n)).collect();
        if bones.is_empty() {
            self.set_error("This model has no センター or 上半身 bone to shake");
            return;
        }
        // each bone's edit before the test (to put back) and its pose now (the shake's base)
        let saved = bones.iter().map(|&b| (b, m.pose_edit.get(&b).copied(), m.bone_pose(b))).collect();
        let was = self.scene.stage.physics;
        self.scene.stage.physics = true;
        self.phys_shake = Some((m.id, 0.0, saved, was));
        self.set_status("Shake test: two seconds of sway and a hop, then back to the pose");
    }

    /// Advance the shake test and the 2 s loop (called every frame before the scene updates).
    pub fn phys_test_tick(&mut self, dt: f32) {
        // the loop stops with the tool
        if self.phys_loop.is_some() && !self.physics_tool_open() {
            self.stop_phys_loop();
        }
        let Some((id, t, saved, was)) = self.phys_shake.take() else { return };
        let Some(mi) = self.scene.model_by_id(id) else { return };
        let t = t + dt;
        let m = &mut self.scene.models[mi];
        if t >= SHAKE_LEN || self.scene.playing {
            for (b, e, _) in &saved {
                match e {
                    Some(p) => {
                        m.pose_edit.insert(*b, *p);
                    }
                    None => {
                        m.pose_edit.remove(b);
                    }
                }
            }
            self.scene.stage.physics = was;
            self.set_status("Shake test done · back to the pose");
            return;
        }
        let (off, turn) = shake_at(t);
        for (k, (b, _, (p, r))) in saved.iter().enumerate() {
            let (p, r) = (*p, *r);
            let base = if k == 0 && m.data.bones[*b].name == "センター" { (p + off, r) } else { (p, (turn * r).normalize()) };
            m.pose_edit.insert(*b, base);
        }
        self.phys_shake = Some((id, t, saved, was));
    }

    /// Loop the two seconds round the playhead (or stop looping).
    pub fn toggle_phys_loop(&mut self) {
        if self.phys_loop.is_some() {
            self.stop_phys_loop();
            return;
        }
        let half = self.scene.fps.round().max(1.0) as u32;
        let ph = self.scene.frame.round().max(0.0) as u32;
        let (a, b) = (ph.saturating_sub(half), ph + half);
        self.phys_loop = Some((self.scene.play_start, self.scene.play_end, self.scene.loop_play));
        self.scene.play_start = a;
        self.scene.play_end = b;
        self.scene.loop_play = true;
        self.scene.set_frame(a as f32);
        if !self.scene.playing {
            self.toggle_play();
        }
        self.set_status(format!("Looping frames {a}–{b} while the Physics tool is open"));
    }

    pub fn stop_phys_loop(&mut self) {
        if let Some((a, b, lp)) = self.phys_loop.take() {
            if self.scene.playing {
                self.toggle_play();
            }
            self.scene.play_start = a;
            self.scene.play_end = b;
            self.scene.loop_play = lp;
            self.set_status("Loop stopped · play range back as it was");
        }
    }

    /// Shake test · Loop 2 s here · Reset to animation pose.
    pub fn phys_test_buttons(&mut self, ui: &mut egui::Ui) {
        use crate::ui::{icons, theme};
        let (mut shake, mut lp, mut reset) = (false, false, false);
        let looping = self.phys_loop.is_some();
        // "Test": actions that do something once (the view on/off toggles are under "Show")
        ui.horizontal(|ui| theme::section(ui, "Test"));
        theme::action_grid(ui, 3, |g| {
            shake = g.button(self.phys_shake.is_none(), icons::SHAKE, "Shake test", "Two seconds of sway and a small hop on センター / 上半身, then back to the pose: see how the hair and skirt react (the same every time)").clicked();
            lp = g.button(true, icons::LOOP, if looping { "Stop loop" } else { "Loop 2 s" }, "Play the two seconds round the playhead over and over while the Physics tool is open, so changes show on the real dance").clicked();
            reset = g.button(true, icons::RESET, "Reset", "Reset physics to the animation pose · Alt+P").clicked();
        });
        // the test runs for two seconds: the shared spinner and label while it does
        if let Some((_, t, _, _)) = &self.phys_shake {
            theme::busy(ui, &format!("Shake test · {:.1} s left", (SHAKE_LEN - t).max(0.0)));
        }
        if shake {
            self.start_shake();
        }
        if lp {
            self.toggle_phys_loop();
        }
        if reset {
            self.reset_physics_now();
        }
    }
}
