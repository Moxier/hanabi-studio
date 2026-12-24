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

/// A small rig: センター, 左腕 / 右腕 (mirror pair) and 首, one expression; 左腕 keyed at 0 with a
/// turn, 首 never touched. Playhead at 30.
fn pose_app(ctx: &egui::Context) -> App {
    use crate::model::Bone;
    let mut app = crate::selftest_tlperf::headless_app(ctx);
    let mut d = crate::model::ModelData::default();
    d.bones.push(Bone::new("センター", Vec3::new(0.0, 8.0, 0.0), -1));
    d.bones.push(Bone::new("左腕", Vec3::new(1.0, 12.0, 0.0), 0));
    d.bones.push(Bone::new("右腕", Vec3::new(-1.0, 12.0, 0.0), 0));
    d.bones.push(Bone::new("首", Vec3::new(0.0, 13.0, 0.0), 0));
    d.morphs.push(Morph { name: "あ".into(), name_en: String::new(), panel: 3, kind: MorphKind::Group(Vec::new()) });
    let mi = app.scene.add_model(d);
    app.scene.selected = Some(mi);
    app.scene.models[mi].motion.set_bone_key("左腕", BoneKey { frame: 0, pos: Vec3::ZERO, rot: glam::Quat::from_rotation_z(0.6), curves: [Curve::LINEAR; 4] });
    app.scene.frame = 30.0;
    app.scene.update(0.0);
    app
}

fn key_at(app: &App, bone: &str, f: u32) -> Option<BoneKey> {
    app.scene.models[0].motion.bones.get(bone).and_then(|v| v.iter().find(|k| k.frame == f)).cloned()
}

/// Do `edit` with Auto key on: the bones in `expect` get a key at the playhead holding the new
/// pose (still there after moving away and back), untouched bones get none, and one undo
/// removes all of it. With Auto key off the same edit writes no key.
fn check_route(name: &str, expect: &[(&str, glam::Quat)], untouched: &[&str], edit: impl Fn(&mut App)) {
    let ctx = egui::Context::default();
    let mut app = pose_app(&ctx);
    app.auto_key = true;
    let before = (motion_text(&app), app.undo.len());
    edit(&mut app);
    for (bone, rot) in expect {
        let k = key_at(&app, bone, 30).unwrap_or_else(|| panic!("{name}: no key on {bone} at the playhead"));
        assert!(k.rot.dot(*rot).abs() > 0.9999, "{name}: {bone} keyed {:?}, expected the new pose {:?}", k.rot, rot);
    }
    for bone in untouched {
        assert!(key_at(&app, bone, 30).is_none(), "{name}: keyed {bone}, which it didn't change");
    }
    assert_eq!(app.undo.len(), before.1 + 1, "{name}: undo steps");
    app.scene.user_set_frame(50.0);
    app.scene.update(0.0);
    app.scene.user_set_frame(30.0);
    app.scene.update(0.0);
    for (bone, rot) in expect {
        let b = app.scene.models[0].data.bone_index(bone).unwrap();
        assert!(app.scene.models[0].bone_pose(b).1.dot(*rot).abs() > 0.9999, "{name}: {bone} lost its pose after moving the playhead");
    }
    app.do_undo();
    assert!(motion_text(&app) == before.0, "{name}: one undo didn't remove the keys");
    // Auto key off: nothing keyed
    let mut app = pose_app(&ctx);
    app.auto_key = false;
    let keys = motion_text(&app);
    edit(&mut app);
    assert!(motion_text(&app) == keys, "{name}: keyed with Auto key off");
}

#[test]
fn pasting_mirroring_and_resetting_a_pose_with_auto_key_keys_what_changed_in_one_undo_step() {
    // If this fails, one of these pose edits with Auto key on leaves the pose unkeyed (it
    // vanishes when the playhead moves), keys the old pose, keys bones it didn't change, or
    // takes more than one Ctrl+Z.
    use glam::Quat;
    let turn = Quat::from_rotation_z(0.6);
    let copied = |app: &mut App| {
        app.copy_keys_or_pose();
        app.scene.models[0].pose_edit.clear();
    };
    // the arm at rest at 30 when pasting: change it first, copy, then put it back
    check_route("paste pose", &[("左腕", Quat::from_rotation_z(0.3))], &["首", "右腕"], |app| {
        app.scene.models[0].pose_edit.insert(1, (Vec3::ZERO, Quat::from_rotation_z(0.3)));
        copied(app);
        app.scene.update(0.0);
        app.paste_keys_or_pose(false);
    });
    let mirrored = crate::tools::mirror_rt(Vec3::ZERO, turn).1;
    // the right arm (at rest) mirrored onto the left one: the left arm comes back to rest
    check_route("paste mirrored", &[("右腕", mirrored), ("左腕", Quat::IDENTITY)], &["首", "センター"], |app| {
        copied(app);
        app.paste_keys_or_pose(true);
    });
    check_route("mirror pose", &[("右腕", mirrored), ("左腕", Quat::IDENTITY)], &["首", "センター"], |app| app.mirror_current_pose());
    check_route("reset whole pose", &[("左腕", Quat::IDENTITY)], &["首", "右腕", "センター"], |app| app.reset_pose(false));
    check_route("scene list reset", &[("左腕", Quat::IDENTITY)], &["首", "右腕"], |app| {
        app.reset_model_pose(0);
    });
}

#[test]
fn a_library_pose_with_auto_key_keys_its_expressions_too() {
    // If this fails, applying a pose from the library with Auto key on keys the bones but
    // leaves its expressions unkeyed (they vanish when the playhead moves).
    let ctx = egui::Context::default();
    let mut app = pose_app(&ctx);
    app.auto_key = true;
    app.pose_blend = 1.0;
    let dir = std::env::temp_dir().join(format!("hst-poselib-{}", std::process::id()));
    let path = dir.join("smile.vpd");
    let pose = crate::formats::vpd::Pose { model_name: String::new(), bones: vec![("首".into(), Vec3::ZERO, glam::Quat::from_rotation_x(0.2))], morphs: vec![("あ".into(), 0.7)] };
    crate::poselib::save(&path, &pose).unwrap();
    let undo = app.undo.len();
    app.apply_library_pose(&crate::poselib::PoseEntry { path: path.clone(), name: "smile".into(), category: "Face".into() }, false);
    let _ = std::fs::remove_dir_all(&dir);
    let m = &app.scene.models[0];
    assert!(key_at(&app, "首", 30).is_some(), "the bone wasn't keyed");
    let k = m.motion.morphs.get("あ").and_then(|v| v.iter().find(|k| k.frame == 30)).map(|k| k.weight);
    assert!(k.is_some_and(|w| (w - 0.7).abs() < 1e-4), "the expression keyed {k:?}, expected 0.7");
    assert_eq!(app.undo.len(), undo + 1);
}

/// The 3D view's gizmo and bones, drawn on their own (1280×720, a fixed front view).
fn view_frame(app: &mut App, ctx: &egui::Context, time: f64, events: Vec<egui::Event>) {
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(1280.0, 720.0));
    let raw = egui::RawInput { screen_rect: Some(rect), events, time: Some(time), ..Default::default() };
    let _ = ctx.run_ui(raw, |ui| {
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            let (rect, resp) = ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
            let painter = ui.painter_at(rect);
            let proj = crate::ui::viewport::Projector { vp: glam::Mat4::orthographic_rh(-12.0, 12.0, -1.0, 17.0, -100.0, 100.0), rect };
            app.gizmo_and_bones(ui, &resp, &proj, &painter, rect, None, None);
        });
    });
}

fn pointer(p: Pos2, down: Option<bool>) -> Vec<egui::Event> {
    let mut v = vec![egui::Event::PointerMoved(p)];
    if let Some(d) = down {
        v.push(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: d, modifiers: egui::Modifiers::NONE });
    }
    v
}

#[test]
fn a_gizmo_drag_of_ten_mouse_moves_is_one_undo_step() {
    // If this fails, a gizmo drag with Auto key on makes two undo steps (one when it starts,
    // one more when the key is written on release), or none, or doesn't key.
    let ctx = egui::Context::default();
    let mut app = pose_app(&ctx);
    app.auto_key = true;
    app.gizmo = crate::app::GizmoMode::Rotate;
    app.sel_bone = Some(1);
    app.sel_bones = (app.scene.models[0].id, [1].into());
    let before = (motion_text(&app), app.undo.len());
    // 左腕 at (1, 12): inside its rings a drag turns it freely
    let c = Pos2::new((1.0 + 12.0) / 24.0 * 1280.0, (1.0 - 13.0 / 18.0) * 720.0);
    let a = c + egui::vec2(6.0, 6.0);
    let mut t = 0.0;
    for ev in [pointer(a, None), pointer(a, None), pointer(a, Some(true))] {
        t += 1.0 / 60.0;
        view_frame(&mut app, &ctx, t, ev);
    }
    for i in 1..=10 {
        t += 1.0 / 60.0;
        view_frame(&mut app, &ctx, t, pointer(a + egui::vec2(3.0 * i as f32, 1.0 * i as f32), None));
    }
    t += 1.0 / 60.0;
    view_frame(&mut app, &ctx, t, pointer(a + egui::vec2(30.0, 10.0), Some(false)));
    view_frame(&mut app, &ctx, t + 0.1, Vec::new());
    let k = key_at(&app, "左腕", 30).expect("the drag wasn't keyed");
    assert!(k.rot.dot(glam::Quat::from_rotation_z(0.6)).abs() < 0.9999, "the key holds the old pose");
    assert_eq!(app.undo.len(), before.1 + 1, "undo steps for one drag");
    app.do_undo();
    assert!(motion_text(&app) == before.0, "one undo didn't remove the drag's key");
}

/// The Pose tab drawn on its own, 360×900.
fn pose_frame(app: &mut App, ctx: &egui::Context, time: f64, events: Vec<egui::Event>) {
    let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(360.0, 900.0))), events, time: Some(time), ..Default::default() };
    let _ = ctx.run_ui(raw, |ui| {
        egui::CentralPanel::default().show(ui, |ui| app.pose_tab(ui, 0));
    });
}

/// The Pose tab's first number field (rotation X).
fn first_number_field(ctx: &egui::Context) -> Rect {
    ctx.viewport(|v| v.prev_pass.widgets.layers().flat_map(|(_, w)| w.iter()).filter(|w| w.sense.senses_drag() && w.rect.width() < 120.0).map(|w| w.rect).min_by(|a, b| a.top().total_cmp(&b.top())).unwrap())
}

#[test]
fn pose_number_fields_make_one_undo_step_per_drag_and_per_typed_value() {
    // If this fails, editing a bone's numbers in the Pose tab with Auto key on makes no undo
    // step (Ctrl+Z can't remove the key) or one per mouse move / typed character.
    let ctx = egui::Context::default();
    let mut app = pose_app(&ctx);
    app.auto_key = true;
    app.sel_bone = Some(3);
    let mut t = 0.0;
    let mut step = |app: &mut App, ev: Vec<egui::Event>| {
        t += 1.0 / 60.0;
        pose_frame(app, &ctx, t, ev);
    };
    step(&mut app, Vec::new());
    step(&mut app, Vec::new());
    let f = first_number_field(&ctx);
    // a drag of 10 mouse moves
    let before = (motion_text(&app), app.undo.len());
    step(&mut app, pointer(f.center(), None));
    step(&mut app, pointer(f.center(), Some(true)));
    for i in 1..=10 {
        step(&mut app, pointer(f.center() + egui::vec2(4.0 * i as f32, 0.0), None));
    }
    step(&mut app, pointer(f.center() + egui::vec2(40.0, 0.0), Some(false)));
    step(&mut app, Vec::new());
    assert!(key_at(&app, "首", 30).is_some(), "the drag wasn't keyed");
    assert_eq!(app.undo.len(), before.1 + 1, "undo steps for one drag");
    app.do_undo();
    assert!(motion_text(&app) == before.0, "one undo didn't remove the drag's key");
    // a typed value: click into the field, type 45, Enter
    let before = (motion_text(&app), app.undo.len());
    step(&mut app, pointer(f.center(), Some(true)));
    step(&mut app, pointer(f.center(), Some(false)));
    step(&mut app, vec![egui::Event::Key { key: egui::Key::A, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND }]);
    for ch in ["4", "5"] {
        step(&mut app, vec![egui::Event::Text(ch.into())]);
    }
    step(&mut app, vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }]);
    step(&mut app, Vec::new());
    let k = key_at(&app, "首", 30).expect("the typed value wasn't keyed");
    assert!((crate::motion::euler_deg(k.rot).x - 45.0).abs() < 0.01, "keyed {:?}", crate::motion::euler_deg(k.rot));
    assert_eq!(app.undo.len(), before.1 + 1, "undo steps for one typed value");
    app.do_undo();
    assert!(motion_text(&app) == before.0, "one undo didn't remove the typed value's key");
}

#[test]
fn re_keying_a_frame_keeps_its_curve_and_a_new_key_gets_the_default() {
    // If this fails, touching a bone on a frame that already has a key (with Auto key or
    // Enter) wipes the key's hand-made interpolation.
    let ctx = egui::Context::default();
    let mut app = pose_app(&ctx);
    let custom = [Curve::EASE_IN, Curve::SHARP, Curve::STEP, Curve::EASE_OUT];
    app.scene.models[0].motion.set_bone_key("左腕", BoneKey { frame: 30, pos: Vec3::ZERO, rot: glam::Quat::from_rotation_z(0.2), curves: custom });
    app.scene.update(0.0);
    app.auto_key = true;
    app.default_curve = Curve::LINEAR;
    app.edit_bone(0, 1, Vec3::ZERO, glam::Quat::from_rotation_z(0.4));
    let k = key_at(&app, "左腕", 30).unwrap();
    assert!(k.rot.dot(glam::Quat::from_rotation_z(0.4)).abs() > 0.9999 && k.curves == custom, "auto key: {:?}", k.curves);
    app.sel_bone = Some(1);
    app.register_selected();
    assert_eq!(key_at(&app, "左腕", 30).unwrap().curves, custom, "Enter wiped the curve");
    app.scene.user_set_frame(40.0);
    app.scene.update(0.0);
    app.edit_bone(0, 1, Vec3::ZERO, glam::Quat::from_rotation_z(0.5));
    assert_eq!(key_at(&app, "左腕", 40).unwrap().curves, [Curve::LINEAR; 4], "a new key didn't get the curve chosen for new keys");
}
