//! The shared screen: modes, panels, Home, the timeline's states and what a click may do.

use crate::app::{App, Workspace};
use crate::ui::shell::view_pointer;
use egui::{pos2, vec2, Modifiers, Pos2, Rect};

const WIN: egui::Vec2 = vec2(1600.0, 940.0);

fn demo(ctx: &egui::Context) -> App {
    crate::ui::theme::apply(ctx);
    let mut app = crate::selftest_tlperf::headless_app(ctx);
    let i = app.scene.add_model(crate::demo::mannequin());
    app.scene.models[i].motion = crate::demo::dance();
    app.scene.selected = Some(i);
    app.scene.play_end = 240;
    app.edits_restart();
    // (no graphics in a test: its message window would sit over the page)
    app.render_error = None;
    app
}

/// Draw the whole window `n` times.
fn draw(app: &mut App, ctx: &egui::Context, t: &mut f64, n: usize, size: egui::Vec2, events: Vec<egui::Event>) {
    let mut ef = eframe::Frame::_new_kittest();
    let mut events = Some(events);
    for _ in 0..n {
        *t += 1.0 / 60.0;
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(*t), events: events.take().unwrap_or_default(), ..Default::default() };
        let _ = ctx.run_ui(raw, |ui| eframe::App::ui(app, ui, &mut ef));
    }
}

fn camera_key(distance: f32) -> crate::motion::CameraKey {
    use crate::motion::{CameraKey, Curve};
    CameraKey { frame: 0, target: glam::Vec3::new(0.0, 10.0, 0.0), rot: glam::Vec3::ZERO, distance, fov: 30.0, ortho: false, curves: [Curve::LINEAR; 6] }
}

#[test]
fn japanese_names_show_in_both_weights() {
    // If this fails, a Japanese group or model name turns into boxes where the text is bold.
    use egui::FontFamily;
    let f = crate::ui::theme::font_definitions();
    let (normal, bold) = (&f.families[&FontFamily::Proportional], &f.families[&FontFamily::Name("semibold".into())]);
    assert_eq!((normal[0].as_str(), bold[0].as_str()), ("inter", "inter-semibold"));
    assert_eq!(bold[1..], normal[..], "the same fallbacks, in the same order");
}

#[test]
fn a_dropdown_and_a_panel_button_are_26_high() {
    // If this fails, buttons and dropdowns in one row have different heights and the rows jump.
    let ctx = egui::Context::default();
    crate::ui::theme::apply(&ctx);
    let mut h = (0.0, 0.0, 0.0);
    for _ in 0..3 {
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            let c = crate::ui::theme::combo("test_combo", "Same as scene").show_ui(ui, |_| {}).response.rect.height();
            let b = crate::ui::theme::button(ui, "Load…").rect.height();
            let plain = ui.button("Load…").rect.height();
            h = (c, b, plain);
        });
    }
    assert_eq!((h.0, h.1), (26.0, 26.0), "combo and panel button (egui's own: {})", h.2);
}

#[test]
fn going_to_render_and_back_leaves_the_free_view_where_it_was() {
    // If this fails, a look at the Render mode's output preview drops the view you had.
    let ctx = egui::Context::default();
    let mut app = demo(&ctx);
    let mut t = 0.0;
    app.scene.camera_motion.set_camera_key(camera_key(-40.0));
    draw(&mut app, &ctx, &mut t, 2, WIN, vec![]);
    app.scene.camera.distance = -17.0;
    app.scene.camera_edited = true;
    let mine = app.scene.camera.clone();
    for ws in [Workspace::Effects, Workspace::Color, Workspace::Animation] {
        app.go_mode(ws);
        draw(&mut app, &ctx, &mut t, 2, WIN, vec![]);
        assert_eq!(app.scene.camera, mine, "{ws:?} moved the view");
    }
    app.go_mode(Workspace::Render);
    draw(&mut app, &ctx, &mut t, 2, WIN, vec![]);
    assert_eq!(app.scene.camera.distance, -40.0, "the output preview shows the camera keys");
    app.render_free = true;
    draw(&mut app, &ctx, &mut t, 2, WIN, vec![]);
    assert_eq!(app.scene.camera, mine, "Free view is the view you had");
    app.render_free = false;
    draw(&mut app, &ctx, &mut t, 2, WIN, vec![]);
    app.go_mode(Workspace::Animation);
    draw(&mut app, &ctx, &mut t, 2, WIN, vec![]);
    assert_eq!(app.scene.camera, mine);
    assert!(app.scene.camera_edited);
}

#[test]
fn turning_the_output_preview_switches_to_the_free_view() {
    // If this fails, turning the Render view is lost (it snaps back to the camera keys) or it
    // changes the camera keys the video uses.
    let ctx = egui::Context::default();
    let mut app = demo(&ctx);
    let mut t = 0.0;
    app.scene.camera_motion.set_camera_key(camera_key(-40.0));
    let keys = app.scene.camera_motion.camera.clone();
    app.go_mode(Workspace::Render);
    draw(&mut app, &ctx, &mut t, 3, WIN, vec![]);
    assert!(app.output_preview());
    let on_keys = app.scene.camera.clone();
    let view = app.viewport_rect;
    assert!(view.width() > 100.0, "the view is on screen: {view:?}");
    let (a, b) = (view.center(), view.center() + vec2(80.0, 30.0));
    let right = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: Modifiers::NONE };
    for e in [vec![egui::Event::PointerMoved(a)], vec![right(a, true)], vec![egui::Event::PointerMoved(a + vec2(20.0, 8.0))], vec![egui::Event::PointerMoved(b)], vec![right(b, false)]] {
        draw(&mut app, &ctx, &mut t, 1, WIN, e);
    }
    draw(&mut app, &ctx, &mut t, 2, WIN, vec![]);
    assert!(app.render_free, "turning the preview goes to Free view");
    assert_ne!(app.scene.camera.rot, on_keys.rot, "the turn is kept");
    assert_eq!(app.scene.camera.distance, on_keys.distance, "it starts from the picture that was on screen");
    assert_eq!(app.scene.camera_motion.camera, keys, "the camera keys are unchanged");
}

#[test]
fn nothing_under_the_floating_bar_reacts_to_the_mouse() {
    // If this fails, a bone hidden behind the bar lights up (and can be picked) through it.
    let ctx = egui::Context::default();
    let mut got = Vec::new();
    for (i, at) in [pos2(300.0, 30.0), pos2(300.0, 300.0)].into_iter().enumerate() {
        for k in 0..2 {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 400.0))), time: Some((i * 2 + k) as f64 / 60.0), events: vec![egui::Event::PointerMoved(at)], ..Default::default() };
            let mut p = None;
            let _ = ctx.run_ui(raw, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    egui::Area::new(egui::Id::NULL.with("bar")).fixed_pos(pos2(200.0, 10.0)).show(ui.ctx(), |ui| ui.allocate_exact_size(vec2(200.0, 34.0), egui::Sense::click()));
                    p = view_pointer(ui);
                });
            });
            if k == 1 {
                got.push(p);
            }
        }
    }
    assert_eq!(got, vec![None, Some(pos2(300.0, 300.0))]);
}
