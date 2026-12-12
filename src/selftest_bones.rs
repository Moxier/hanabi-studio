//! How long the view takes to draw a big model's bones (symbols, links, the gizmo), with no
//! window: the real drawing code into a plain egui context, then tessellated.
#![cfg_attr(not(test), allow(dead_code))]

use crate::model::{Bone, ModelData};
use crate::ui::viewport::Projector;
use egui::{pos2, vec2, Event, Pos2, Rect, Sense};
use glam::{Mat4, Vec3};

/// The size the view is drawn at, in points.
const VIEW: egui::Vec2 = vec2(1280.0, 720.0);

/// `n` bones in chains of 12 standing side by side (like hair strands and fingers): every
/// third bone movable, every seventh a twist bone, the first of each chain an IK bone.
pub fn rig(n: usize) -> ModelData {
    let mut d = ModelData { name: "Rig".into(), ..Default::default() };
    for i in 0..n {
        let (chain, k) = (i / 12, i % 12);
        let pos = Vec3::new((chain % 25) as f32 * 0.8 - 10.0, k as f32 * 1.4 + (chain / 25) as f32 * 0.4, 0.0);
        let mut b = Bone::new(&format!("b{i:03}"), pos, if k == 0 { -1 } else { i as i32 - 1 });
        b.movable = i % 3 == 0;
        if i % 7 == 3 {
            b.fixed_axis = Some(Vec3::X);
        }
        d.bones.push(b);
    }
    d
}

/// Milliseconds per frame to draw the bones of a `n`-bone rig (draw + tessellate), with a few
/// selected, one active, one moved and not keyed, and the mouse over one.
pub fn measure(n: usize) -> f64 {
    let ctx = egui::Context::default();
    let mut app = crate::selftest_tlperf::headless_app(&ctx);
    let mi = app.scene.add_model(rig(n));
    app.scene.selected = Some(mi);
    app.scene.stage.show_bones = true;
    app.sel_bone = Some(30);
    app.scene.models[mi].pose_edit.insert(40, (Vec3::ZERO, glam::Quat::IDENTITY));
    let proj_m = Mat4::orthographic_rh(-12.0, 12.0, -1.0, 17.0, -100.0, 100.0);
    let mut frame = |t: f64| -> f64 {
        let start = std::time::Instant::now();
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, VIEW)), events: vec![Event::PointerMoved(pos2(640.0, 360.0))], time: Some(t), ..Default::default() };
        let out = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
                let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
                let painter = ui.painter_at(rect);
                let proj = Projector { vp: proj_m, rect };
                app.gizmo_and_bones(ui, &resp, &proj, &painter, rect, None, None);
            });
        });
        let _ = ctx.tessellate(out.shapes, out.pixels_per_point);
        start.elapsed().as_secs_f64() * 1000.0
    };
    for i in 0..5 {
        frame(i as f64 / 60.0);
    }
    let runs = 100;
    (0..runs).map(|i| frame(1.0 + i as f64 / 60.0)).sum::<f64>() / runs as f64
}

/// Target: the bones of a 600-bone model in under 2 ms a frame.
pub const TARGET_MS: f64 = 2.0;

pub fn run() -> i32 {
    let ms = measure(600);
    let ok = ms < TARGET_MS;
    println!("{}  bones in the view: {ms:.2} ms per frame for 600 bones (target under {TARGET_MS} ms)", if ok { "ok   " } else { "SLOW " });
    i32::from(!ok)
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore]
    fn bone_drawing_timings() {
        // Not a check: prints the timing (cargo test --release -- --ignored --nocapture).
        println!("600 bones: {:.2} ms per frame", super::measure(600));
    }
}
