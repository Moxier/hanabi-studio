//! The view's "Same as Render" (BRIEF-render-preview): its level and samples are the render's.

use crate::app::{App, Workspace};
use crate::quality::{Tier, ViewQuality};

fn app(ctx: &egui::Context) -> App {
    let mut app = super::autokey_tests::pose_app(ctx);
    app.ws = Workspace::Animation;
    app.render_settings.render_quality = Tier::High;
    app.render_settings.render_samples = 0;
    app.prefs.view_quality = ViewQuality::Low;
    app.prefs.view_samples = 0;
    app
}

#[test]
fn same_as_render_takes_the_render_level_and_samples_and_follows_their_changes() {
    // If this fails, Same as Render draws at the view's own level or a stale sample count, so
    // the view no longer shows what the render will write.
    let ctx = egui::Context::default();
    let mut app = app(&ctx);
    assert_eq!(app.view_level().0, Tier::Low, "Low draws Low");
    app.prefs.view_quality = ViewQuality::SameAsRender;
    assert_eq!(app.view_level(), (Tier::High, app.render_samples()));
    app.render_settings.render_quality = Tier::Ultra;
    assert_eq!(app.view_level(), (Tier::Ultra, app.render_samples()));
    app.render_settings.render_samples = 96;
    assert_eq!(app.view_level(), (Tier::Ultra, 96));
    app.prefs.view_samples = 3;
    assert_eq!(app.view_level().1, 96, "the view's own Samples don't count in Same as Render");
}

#[test]
fn the_render_page_always_shows_the_render_picture_whatever_the_view_level() {
    // If this fails, the Render page's picture ("What the render will write") is drawn at the
    // view's level, e.g. Low with 1 sample while the render is High.
    let ctx = egui::Context::default();
    let mut app = app(&ctx);
    app.ws = Workspace::Render;
    assert!(app.same_as_render());
    assert_eq!(app.view_level(), (Tier::High, app.render_samples()));
    app.ws = Workspace::Effects;
    assert!(!app.same_as_render());
}

#[test]
fn mcp_takes_same_as_render_and_ultra_for_the_view() {
    // If this fails, an AI script can't pick Same as Render, or an old script asking for the
    // view's "ultra" gets an error instead of Same as Render.
    let ctx = egui::Context::default();
    let mut app = app(&ctx);
    let mut frame = eframe::Frame::_new_kittest();
    for (word, want) in [("same as render", ViewQuality::SameAsRender), ("high", ViewQuality::High), ("ultra", ViewQuality::SameAsRender), ("Same_As_Render", ViewQuality::SameAsRender)] {
        app.tool("set_render_settings", &serde_json::json!({ "view_quality": word }), &mut frame).unwrap();
        assert_eq!(app.prefs.view_quality, want, "{word}");
    }
    assert!(app.tool("set_render_settings", &serde_json::json!({ "view_quality": "splendid" }), &mut frame).is_err());
    let st = app.tool("get_status", &serde_json::json!({}), &mut frame).unwrap();
    assert_eq!(st["performance"]["view_quality"], "Same as Render");
    assert_eq!(st["performance"]["view_level"], app.render_settings.render_quality.label());
}

#[test]
fn after_a_slow_update_the_scene_is_evaluated_for_the_new_playhead_before_refining_holds_it() {
    // If this fails, on a slow graphics card (one update over 150 ms) the view keeps showing the
    // old frame after the playhead moves: refining already counts as still on the next update,
    // so scene.update() was skipped and nothing evaluated the new frame.
    use std::time::{Duration, Instant};
    let ctx = egui::Context::default();
    let mut app = app(&ctx);
    app.prefs.view_quality = ViewQuality::High;
    app.scene.models[0].motion.set_bone_key("左腕", crate::motion::BoneKey { frame: 60, pos: glam::Vec3::ZERO, rot: glam::Quat::IDENTITY, curves: [crate::motion::Curve::LINEAR; 4] });
    app.scene.frame = 0.0;
    app.scene.update(0.0);
    let arm = |app: &App| app.scene.models[0].skel.states[1].global;
    let at0 = arm(&app);
    // the view refined frame 0 and has been still for longer than SETTLE
    let sig = crate::refine::Sig { view: glam::Mat4::IDENTITY, fov: 30.0, frame: 0.0, size: (100, 100), flags: 0, view_proj: glam::Mat4::IDENTITY, points: Vec::new() };
    app.refine.step(Instant::now() - Duration::from_millis(400), sig, false, false, false, 16);
    assert!(app.refine.still());
    assert!(app.hold_scene(), "still and evaluated: the scene waits");
    // the playhead moves (a timeline click, an arrow key, an AI call)
    app.scene.user_set_frame(40.0);
    assert!(!app.hold_scene(), "the new frame isn't evaluated yet: the scene must update");
    app.scene.update(0.0);
    assert!(!arm(&app).abs_diff_eq(at0, 1e-4), "the arm moved to frame 40's pose");
    assert!(app.hold_scene(), "evaluated: refining may hold it again");
}

#[test]
fn render_page_at_100_percent_shows_one_picture_pixel_per_screen_pixel_and_drags_within_limits() {
    // If this fails, 100 % on the Render page isn't pixel for pixel (the UI scale forgotten), or
    // the picture can be dragged out of sight.
    let ctx = egui::Context::default();
    ctx.set_pixels_per_point(1.25);
    let mut app = app(&ctx);
    app.ws = Workspace::Render;
    (app.render_settings.width, app.render_settings.height) = (1920, 1080);
    let mut frame = eframe::Frame::_new_kittest();
    let area = egui::Rect::from_min_size(egui::pos2(100.0, 50.0), egui::vec2(800.0, 500.0));
    let mut run = |app: &mut App| {
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 700.0))), ..Default::default() };
        let _ = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default().show(ui, |ui| app.viewport(ui, &mut frame, area, false));
        });
        app.viewport_rect
    };
    let fit = run(&mut app);
    assert!(area.contains_rect(fit), "Fit: the whole picture in the room");
    app.render_100 = true;
    let r = run(&mut app);
    assert!((r.width() - 1920.0 / 1.25).abs() < 0.01 && (r.height() - 1080.0 / 1.25).abs() < 0.01, "{r:?}");
    assert!((r.center() - area.center()).length() < 0.01, "starts in the middle");
    app.render_pan = egui::vec2(5000.0, -5000.0);
    let r = run(&mut app);
    // dragged right and up: its left and bottom edges stop at the room's
    assert!((r.left() - area.left()).abs() < 0.01 && (r.bottom() - area.bottom()).abs() < 0.01, "dragged as far as its edge, no further: {r:?}");
}
