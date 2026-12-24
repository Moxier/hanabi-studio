//! Auto key, driven through the real panels with no window (BRIEF-auto-key-fixes).

use crate::app::App;
use crate::hands::{HandPose, HandRig};
use crate::model::{Morph, MorphKind};
use crate::motion::{BoneKey, Curve, MorphKey};
use egui::{Pos2, Rect};
use glam::Vec3;

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Expressions,
    Hands,
    /// no panel drawn
    None,
}

/// One frame of the right panel with `tab` open.
fn draw(app: &mut App, ctx: &egui::Context, tab: Tab, time: f64) {
    let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(360.0, 900.0))), time: Some(time), ..Default::default() };
    let _ = ctx.run_ui(raw, |ui| {
        egui::CentralPanel::default().show(ui, |ui| match tab {
            Tab::Expressions => app.morph_tab(ui, 0),
            Tab::Hands => app.hands_tab(ui, 0),
            Tab::None => {}
        });
    });
}

/// A left hand and 10 expressions, all animated between keys at 0 and 60 (so most frames in
/// between have values with more decimals than the sliders show).
fn animated_app(ctx: &egui::Context) -> App {
    let mut app = crate::selftest_tlperf::headless_app(ctx);
    let mut d = crate::hands::test_hand_data();
    for i in 0..10 {
        d.morphs.push(Morph { name: format!("e{i}"), name_en: String::new(), panel: 1 + (i % 4) as u8, kind: MorphKind::Group(Vec::new()) });
    }
    let rig = HandRig::find(&d, true).unwrap();
    let mi = app.scene.add_model(d);
    app.scene.selected = Some(mi);
    (app.hands_left, app.hands_both) = (true, false);
    let m = &mut app.scene.models[mi];
    for i in 0..10 {
        let name = format!("e{i}");
        m.motion.set_morph_key(&name, MorphKey { frame: 0, weight: 0.0 });
        m.motion.set_morph_key(&name, MorphKey { frame: 60, weight: 1.0 });
    }
    let open = HandPose { curl: [0.0; 5], spread: [0.0; 5], across: 0.0 };
    let closed = HandPose { curl: [0.5, 0.7, 0.8, 0.6, 0.9], spread: [0.0, 0.2, 0.0, -0.1, -0.3], across: 0.4 };
    for (frame, pose) in [(0, open), (60, closed)] {
        for (b, rot) in pose.rotations(&rig) {
            let name = m.data.bones[b].name.clone();
            m.motion.set_bone_key(&name, BoneKey { frame, pos: Vec3::ZERO, rot, curves: [Curve::LINEAR; 4] });
        }
    }
    app.scene.update(0.0);
    app
}

fn motion_text(app: &App) -> String {
    serde_json::to_string(&app.scene.models[0].motion).unwrap()
}

#[test]
fn moving_the_playhead_with_the_expressions_or_hands_tab_open_writes_nothing() {
    // If this fails, a slider in the Expressions or Hands tab reports a change just from being
    // drawn (egui writes the value back rounded): with Auto key on, scrubbing or playing keys
    // every frame passed and fills the undo history; with it off, the false edit overrides the
    // keys (the face froze during playback).
    for tab in [Tab::Expressions, Tab::Hands] {
        for auto in [true, false] {
            let ctx = egui::Context::default();
            let mut app = animated_app(&ctx);
            app.auto_key = auto;
            let (keys, undo) = (motion_text(&app), app.undo.len());
            let mut t = 0.0;
            // scrub 0 → 59, one frame at a time
            for f in 0..60 {
                app.scene.set_frame(f as f32);
                app.scene.update(0.0);
                t += 1.0 / 60.0;
                draw(&mut app, &ctx, tab, t);
                assert!(!app.scene.has_unkeyed(), "auto key {auto}: an unkeyed edit at frame {f} from just drawing the tab");
            }
            // play 0 → 59
            app.scene.set_frame(0.0);
            app.scene.playing = true;
            for _ in 0..59 {
                app.scene.update(1.0 / app.scene.fps);
                t += 1.0 / 60.0;
                draw(&mut app, &ctx, tab, t);
                assert!(!app.scene.has_unkeyed(), "auto key {auto}: an unkeyed edit while playing at frame {}", app.scene.frame);
            }
            assert!(motion_text(&app) == keys, "auto key {auto}: keys were written or changed by moving the playhead");
            assert_eq!(app.undo.len(), undo, "auto key {auto}: undo steps from moving the playhead");
        }
    }
}

#[test]
fn playback_with_the_expressions_tab_open_matches_playback_with_it_closed() {
    // If this fails, opening the Expressions tab changes what plays (the weights froze at the
    // value shown when playback started).
    let run = |tab: Tab| -> Vec<f32> {
        let ctx = egui::Context::default();
        let mut app = animated_app(&ctx);
        app.auto_key = false;
        app.scene.playing = true;
        let mut out = Vec::new();
        for k in 0..55 {
            app.scene.update(1.0 / app.scene.fps);
            draw(&mut app, &ctx, tab, k as f64 / 60.0);
            out.push(app.scene.models[0].morph_weights[0]);
        }
        out
    };
    let (open, closed) = (run(Tab::Expressions), run(Tab::None));
    assert_eq!(open, closed);
    assert!(closed[49] > 0.8, "the expression should be at {} near frame 50", closed[49]);
}

#[test]
fn every_slider_changes_its_value_only_when_the_user_moves_it() {
    // If this fails, a slider was made with egui::Slider::new directly: egui then writes the
    // shown value back rounded/clamped on every draw and reports it as an edit. Use
    // theme::slider instead.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut stack = vec![dir];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "rs") && !p.ends_with("ui/theme.rs") && !p.ends_with("ui/autokey_tests.rs") {
                let text = std::fs::read_to_string(&p).unwrap();
                assert!(!text.contains("Slider::new("), "{} makes a raw egui slider", p.display());
            }
        }
    }
}
