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
pub(super) fn pose_app(ctx: &egui::Context) -> App {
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
pub(super) fn view_frame(app: &mut App, ctx: &egui::Context, time: f64, events: Vec<egui::Event>) {
    view_frame_with(app, ctx, time, events, None);
}

/// The same, with `mesh` as the bone under the mouse on the model's surface (On mesh picking).
pub(super) fn view_frame_with(app: &mut App, ctx: &egui::Context, time: f64, events: Vec<egui::Event>, mesh: Option<usize>) {
    let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(1280.0, 720.0));
    let raw = egui::RawInput { screen_rect: Some(rect), events, time: Some(time), ..Default::default() };
    let _ = ctx.run_ui(raw, |ui| {
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            let (rect, resp) = ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
            let painter = ui.painter_at(rect);
            let proj = crate::ui::viewport::Projector { vp: glam::Mat4::orthographic_rh(-12.0, 12.0, -1.0, 17.0, -100.0, 100.0), rect };
            app.end_gizmo_drag(ui, &resp);
            app.gizmo_and_bones(ui, &resp, &proj, &painter, rect, mesh, None);
        });
    });
}

pub(super) fn pointer(p: Pos2, down: Option<bool>) -> Vec<egui::Event> {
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

/// One frame of the app's auto key check, with these input events at `time`.
fn tick(app: &mut App, ctx: &egui::Context, time: f64, events: Vec<egui::Event>) {
    let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))), events, time: Some(time), ..Default::default() };
    let _ = ctx.run_ui(raw, |ui| app.auto_key_objects(ui.ctx()));
}

fn press(down: bool) -> Vec<egui::Event> {
    pointer(Pos2::new(400.0, 300.0), Some(down))
}

/// The camera keyed at 0 and 60, the playhead at 30, Auto key on.
fn camera_app(ctx: &egui::Context) -> App {
    let mut app = pose_app(ctx);
    app.auto_key = true;
    let k = |f| app.scene.camera.to_key(f, [Curve::LINEAR; 6]);
    let (a, b) = (k(0), k(60));
    app.scene.camera_motion.set_camera_key(a);
    app.scene.camera_motion.set_camera_key(b);
    app
}

fn cam_frames(app: &App) -> Vec<u32> {
    app.scene.camera_motion.camera.iter().map(|k| k.frame).collect()
}

#[test]
fn orbiting_the_selected_camera_keys_it_on_release_in_one_undo_step() {
    // If this fails, moving a keyed, selected camera with Auto key on isn't keyed when the
    // drag ends (or keys on every mouse move, or takes several Ctrl+Z).
    let ctx = egui::Context::default();
    let mut app = camera_app(&ctx);
    app.sel_camera = true;
    let undo = app.undo.len();
    tick(&mut app, &ctx, 0.0, press(true));
    for i in 0..10 {
        crate::ui::navgizmo::orbit(&mut app.scene, egui::vec2(5.0, 0.0), 1.0, false);
        tick(&mut app, &ctx, 0.1 + i as f64 * 0.02, Vec::new());
    }
    assert_eq!(cam_frames(&app), vec![0, 60], "keyed before the drag ended");
    let rot = app.scene.camera.rot;
    tick(&mut app, &ctx, 0.5, press(false));
    tick(&mut app, &ctx, 0.6, Vec::new());
    assert_eq!(cam_frames(&app), vec![0, 30, 60]);
    assert_eq!(app.scene.camera_motion.camera[1].rot, rot, "the key holds the new view");
    assert!(!app.scene.camera_edited, "still marked unkeyed");
    assert_eq!(app.undo.len(), undo + 1);
    app.do_undo();
    assert_eq!(cam_frames(&app), vec![0, 60]);
}

#[test]
fn zooming_keys_the_camera_a_moment_after_the_wheel_stops() {
    let ctx = egui::Context::default();
    let mut app = camera_app(&ctx);
    app.sel_camera = true;
    let wheel = || vec![egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0.0, 1.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: egui::Modifiers::NONE }];
    for i in 0..3 {
        app.zoom_view(20.0);
        tick(&mut app, &ctx, i as f64 * 0.05, wheel());
    }
    tick(&mut app, &ctx, 0.2, Vec::new());
    assert_eq!(cam_frames(&app), vec![0, 60], "keyed while the wheel was still turning");
    // egui eases the scroll out over a few frames (the zoom follows it): the wait starts after
    for k in 0..30 {
        tick(&mut app, &ctx, 0.3 + k as f64 / 30.0, Vec::new());
    }
    assert_eq!(cam_frames(&app), vec![0, 30, 60], "not keyed once the wheel had stopped");
}

#[test]
fn the_view_never_keys_a_camera_that_isnt_selected_has_no_keys_or_is_free() {
    // If this fails, orbiting the view while posing a bone (or with a camera that has no keys
    // yet, or a free view) writes camera keys.
    let ctx = egui::Context::default();
    // a bone selected
    let mut app = camera_app(&ctx);
    app.sel_bone = Some(1);
    crate::ui::navgizmo::orbit(&mut app.scene, egui::vec2(30.0, 0.0), 1.0, false);
    tick(&mut app, &ctx, 0.0, Vec::new());
    tick(&mut app, &ctx, 1.0, Vec::new());
    assert_eq!(cam_frames(&app), vec![0, 60], "a bone was selected");
    // the camera selected but the view free
    app.sel_camera = true;
    app.scene.view_free = true;
    tick(&mut app, &ctx, 2.0, Vec::new());
    assert_eq!(cam_frames(&app), vec![0, 60], "the view was free");
    // no camera keys at all: the first one is made with Enter
    let mut app = pose_app(&ctx);
    app.auto_key = true;
    app.sel_camera = true;
    crate::ui::navgizmo::orbit(&mut app.scene, egui::vec2(30.0, 0.0), 1.0, false);
    app.zoom_view(20.0);
    tick(&mut app, &ctx, 0.0, Vec::new());
    tick(&mut app, &ctx, 1.0, Vec::new());
    assert!(app.scene.camera_motion.camera.is_empty());
    // Auto key off
    let mut app = camera_app(&ctx);
    app.auto_key = false;
    app.sel_camera = true;
    crate::ui::navgizmo::orbit(&mut app.scene, egui::vec2(30.0, 0.0), 1.0, false);
    tick(&mut app, &ctx, 0.0, Vec::new());
    tick(&mut app, &ctx, 1.0, Vec::new());
    assert_eq!(cam_frames(&app), vec![0, 60], "Auto key was off");
}

#[test]
fn a_camera_edit_still_waiting_is_keyed_where_it_was_made_when_the_playhead_moves() {
    // If this fails, moving the playhead (or pressing Play) right after zooming loses the
    // zoom, or keys it at the new frame.
    let ctx = egui::Context::default();
    let mut app = camera_app(&ctx);
    app.sel_camera = true;
    let wheel = vec![egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0.0, 1.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: egui::Modifiers::NONE }];
    app.zoom_view(40.0);
    let dist = app.scene.camera.distance;
    tick(&mut app, &ctx, 0.0, wheel);
    app.scene.user_set_frame(45.0);
    tick(&mut app, &ctx, 0.05, Vec::new());
    assert_eq!(cam_frames(&app), vec![0, 30, 60]);
    assert_eq!(app.scene.camera_motion.camera[1].distance, dist);
    // and Play
    app.zoom_view(40.0);
    let dist = app.scene.camera.distance;
    tick(&mut app, &ctx, 1.0, vec![egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0.0, 1.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: egui::Modifiers::NONE }]);
    app.toggle_play();
    assert_eq!(cam_frames(&app), vec![0, 30, 45, 60]);
    assert_eq!(app.scene.camera_motion.camera[2].distance, dist);
}

#[test]
fn a_keyed_prop_and_the_keyed_light_are_auto_keyed_and_unkeyed_ones_are_not() {
    let ctx = egui::Context::default();
    let mut app = pose_app(&ctx);
    app.auto_key = true;
    let mut d = crate::model::ModelData { name: "Box".into(), is_accessory: true, ..Default::default() };
    d.bones.clear();
    let p = app.scene.add_model(d);
    let pk = |f: u32| crate::attach::PropKey { frame: f, pos: Vec3::ZERO, rot: Vec3::ZERO, scale: 1.0, opacity: 1.0, visible: true };
    app.scene.models[p].prop_keys = vec![pk(0)];
    app.scene.models[p].acc_pos = Vec3::new(3.0, 0.0, 0.0);
    app.scene.models[p].prop_edited = true;
    app.scene.light_edited = true; // the light has no keys: not keyed
    let undo = app.undo.len();
    tick(&mut app, &ctx, 0.0, Vec::new());
    let m = &app.scene.models[p];
    assert_eq!(m.prop_keys.iter().map(|k| (k.frame, k.pos.x)).collect::<Vec<_>>(), vec![(0, 0.0), (30, 3.0)]);
    assert!(app.scene.camera_motion.light.is_empty(), "a light with no keys got one");
    assert_eq!(app.undo.len(), undo + 1);
    // the light, once it has a key
    app.scene.camera_motion.set_light_key(crate::motion::LightKey { frame: 0, color: Vec3::ONE, direction: Vec3::new(0.0, -1.0, 0.0) });
    app.scene.light.color = Vec3::new(1.0, 0.5, 0.5);
    app.scene.light_edited = true;
    tick(&mut app, &ctx, 1.0, Vec::new());
    assert_eq!(app.scene.camera_motion.light.iter().map(|k| k.frame).collect::<Vec<_>>(), vec![0, 30]);
}

#[test]
fn deselecting_a_bone_mid_drag_ends_the_drag_and_number_fields_still_key() {
    // If this fails, a gizmo drag interrupted by deselecting its bone stays "running", and
    // Auto key stops keying the Pose tab's number fields until another gizmo drag ends.
    let ctx = egui::Context::default();
    let mut app = pose_app(&ctx);
    app.auto_key = true;
    app.gizmo = crate::app::GizmoMode::Rotate;
    app.sel_bone = Some(1);
    app.sel_bones = (app.scene.models[0].id, [1].into());
    let c = Pos2::new((1.0 + 12.0) / 24.0 * 1280.0, (1.0 - 13.0 / 18.0) * 720.0);
    let a = c + egui::vec2(6.0, 6.0);
    let mut t = 0.0;
    for ev in [pointer(a, None), pointer(a, None), pointer(a, Some(true))] {
        t += 1.0 / 60.0;
        view_frame(&mut app, &ctx, t, ev);
    }
    for i in 1..=4 {
        t += 1.0 / 60.0;
        view_frame(&mut app, &ctx, t, pointer(a + egui::vec2(6.0 * i as f32, 2.0 * i as f32), None));
    }
    assert!(app.gizmo_drag.is_some(), "the drag didn't start");
    // the bone is deselected (e.g. Esc) while the button is still down, then let go
    app.sel_bone = None;
    app.sel_bones.1.clear();
    t += 1.0 / 60.0;
    view_frame(&mut app, &ctx, t, pointer(a + egui::vec2(30.0, 10.0), Some(false)));
    assert!(app.gizmo_drag.is_none(), "the drag is still running");
    assert!(key_at(&app, "左腕", 30).is_some(), "the drag's edit wasn't keyed");
    // a number field edit now keys
    app.edit_bone(0, 3, Vec3::ZERO, glam::Quat::from_rotation_x(0.3));
    assert!(key_at(&app, "首", 30).is_some(), "a number field edit after the interrupted drag wasn't keyed");
}

#[test]
fn only_plain_k_toggles_auto_key_and_both_ways_say_so() {
    // If this fails, Ctrl+K / Alt+K / Shift+K also flip Auto key, or turning it on or off
    // (K or the button) says nothing.
    let ctx = egui::Context::default();
    let mut app = pose_app(&ctx);
    app.auto_key = false;
    let mut press = |app: &mut App, modifiers: egui::Modifiers| {
        let raw = egui::RawInput { events: vec![egui::Event::Key { key: egui::Key::K, physical_key: None, pressed: true, repeat: false, modifiers }], ..Default::default() };
        let _ = ctx.run_ui(raw, |ui| app.handle_shortcuts(ui.ctx()));
    };
    for m in [egui::Modifiers::COMMAND, egui::Modifiers::ALT, egui::Modifiers::SHIFT] {
        press(&mut app, m);
        assert!(!app.auto_key, "{m:?}+K turned Auto key on");
    }
    press(&mut app, egui::Modifiers::NONE);
    assert!(app.auto_key && app.status == "Auto key on", "{}", app.status);
    app.toggle_auto_key(); // the button
    assert!(!app.auto_key && app.status == "Auto key off");
    let src = include_str!("timeline.rs");
    assert!(src.contains("\"Auto key: edits become keyframes at the playhead · K\""));
}

#[test]
fn with_auto_key_on_no_message_says_press_enter() {
    // If this fails, an edit that Auto key already keyed still tells the user to press Enter.
    let ctx = egui::Context::default();
    let mut app = pose_app(&ctx);
    app.auto_key = true;
    app.sel_bone = Some(1);
    let check = |app: &App, what: &str| {
        assert!(app.status.contains("keyed at frame 30") && !app.status.contains("Enter"), "{what}: “{}”", app.status);
    };
    app.copy_keys_or_pose();
    app.scene.models[0].pose_edit.insert(1, (Vec3::ZERO, glam::Quat::from_rotation_z(0.1)));
    app.paste_keys_or_pose(false);
    check(&app, "paste");
    app.mirror_current_pose();
    check(&app, "mirror");
    app.reset_pose(false);
    check(&app, "reset whole pose");
    app.scene.models[0].pose_edit.insert(1, (Vec3::ZERO, glam::Quat::from_rotation_z(0.1)));
    app.reset_selected(false, true);
    check(&app, "reset selected");
    app.tool.scope = crate::ui::animtools::Scope::Pose;
    app.tool.rot_mul = 0.5;
    app.transform_selected();
    check(&app, "multiply & offset");
    app.sel_bone = None;
    app.sel_morph = Some(0);
    app.transform_morphs();
    check(&app, "multiply expressions");
}

#[test]
fn auto_keys_go_to_the_active_layer() {
    // If this fails, with motion layers an Auto key edit lands on the wrong layer.
    use crate::layers::{Blend, MotionLayer};
    let ctx = egui::Context::default();
    let mut app = pose_app(&ctx);
    app.auto_key = true;
    app.scene.models[0].with_layers(|layers, _| layers.push(MotionLayer::new("Layer 2", Blend::Additive)));
    app.scene.models[0].set_active_layer(1);
    app.scene.update(0.0);
    app.mirror_current_pose();
    let m = &app.scene.models[0];
    assert!(m.layer_motion(1).bones.get("右腕").is_some_and(|v| v.iter().any(|k| k.frame == 30)), "no key on the active layer");
    assert!(!m.layer_motion(0).bones.get("右腕").is_some_and(|v| v.iter().any(|k| k.frame == 30)), "keyed the base layer");
}

/// One gizmo drag on 左腕 (inside its rings: a free turn) of `steps` mouse moves.
fn drag_arm(app: &mut App, ctx: &egui::Context, t: &mut f64, steps: usize) {
    app.gizmo = crate::app::GizmoMode::Rotate;
    app.sel_bone = Some(1);
    app.sel_bones = (app.scene.models[0].id, [1].into());
    let c = Pos2::new((1.0 + 12.0) / 24.0 * 1280.0, (1.0 - 13.0 / 18.0) * 720.0);
    let a = c + egui::vec2(6.0, 6.0);
    let mut step = |app: &mut App, ev| {
        *t += 1.0 / 60.0;
        view_frame(app, ctx, *t, ev);
    };
    for ev in [pointer(a, None), pointer(a, None), pointer(a, Some(true))] {
        step(app, ev);
    }
    for i in 1..=steps {
        step(app, pointer(a + egui::vec2(4.0 * i as f32, 1.5 * i as f32), None));
    }
    step(app, pointer(a + egui::vec2(4.0 * steps as f32, 1.5 * steps as f32), Some(false)));
    step(app, Vec::new());
    // far apart, so two drags never look like a double-click
    *t += 1.0;
}

/// Ctrl+Z / Ctrl+Y, then the next frame's update (which puts the pose on the skeleton).
fn undo(app: &mut App) {
    app.do_undo();
    app.scene.update(0.0);
}

fn redo(app: &mut App) {
    app.do_redo();
    app.scene.update(0.0);
}

fn arm(app: &App) -> glam::Quat {
    app.scene.models[0].bone_pose(1).1
}

fn same(a: glam::Quat, b: glam::Quat) -> bool {
    a.dot(b).abs() > 0.99999
}

#[test]
fn with_auto_key_off_ctrl_z_takes_back_a_gizmo_drag_and_ctrl_y_redoes_it() {
    // If this fails, with Auto key off an unkeyed pose edit can't be undone: the undo step
    // held only the keys, so the bone stayed where it was dragged.
    let ctx = egui::Context::default();
    let mut app = pose_app(&ctx);
    app.auto_key = false;
    let mut t = 0.0;
    let start = arm(&app);
    drag_arm(&mut app, &ctx, &mut t, 6);
    let first = arm(&app);
    assert!(!same(first, start), "the drag didn't turn the arm");
    drag_arm(&mut app, &ctx, &mut t, 6);
    let second = arm(&app);
    assert!(!same(second, first));
    undo(&mut app);
    assert!(same(arm(&app), first), "the first Ctrl+Z didn't go back to after the first drag");
    undo(&mut app);
    assert!(same(arm(&app), start), "the second Ctrl+Z didn't put the arm back");
    assert!(!app.scene.has_unkeyed(), "an edit is left after undoing them all");
    redo(&mut app);
    assert!(same(arm(&app), first), "Ctrl+Y didn't redo the first drag");
    redo(&mut app);
    assert!(same(arm(&app), second), "Ctrl+Y didn't redo the second drag");
    assert!(app.scene.models[0].motion.bones.get("左腕").is_some_and(|v| v.len() == 1), "keys were written with Auto key off");
}

#[test]
fn with_auto_key_off_ctrl_z_takes_back_a_number_field_edit() {
    let ctx = egui::Context::default();
    let mut app = pose_app(&ctx);
    app.auto_key = false;
    app.sel_bone = Some(3);
    let mut t = 0.0;
    let mut step = |app: &mut App, ev: Vec<egui::Event>| {
        t += 1.0 / 60.0;
        pose_frame(app, &ctx, t, ev);
    };
    step(&mut app, Vec::new());
    step(&mut app, Vec::new());
    let f = first_number_field(&ctx);
    step(&mut app, pointer(f.center(), None));
    step(&mut app, pointer(f.center(), Some(true)));
    for i in 1..=10 {
        step(&mut app, pointer(f.center() + egui::vec2(4.0 * i as f32, 0.0), None));
    }
    step(&mut app, pointer(f.center() + egui::vec2(40.0, 0.0), Some(false)));
    assert!(app.scene.has_unkeyed(), "the field didn't change the bone");
    assert!(key_at(&app, "首", 30).is_none(), "keyed with Auto key off");
    undo(&mut app);
    assert!(!app.scene.has_unkeyed(), "Ctrl+Z left the edit");
    assert!(same(app.scene.models[0].bone_pose(3).1, glam::Quat::IDENTITY));
}

#[test]
fn a_keyed_edit_then_an_unkeyed_one_undo_in_the_right_order() {
    // If this fails, undoing mixes up a keyed edit and a later unkeyed one.
    let ctx = egui::Context::default();
    let mut app = pose_app(&ctx);
    let mut t = 0.0;
    app.auto_key = true;
    drag_arm(&mut app, &ctx, &mut t, 6);
    let keyed = arm(&app);
    assert!(key_at(&app, "左腕", 30).is_some());
    app.auto_key = false;
    drag_arm(&mut app, &ctx, &mut t, 6);
    assert!(!same(arm(&app), keyed));
    undo(&mut app);
    assert!(same(arm(&app), keyed) && key_at(&app, "左腕", 30).is_some(), "the first Ctrl+Z should only take back the unkeyed drag");
    assert!(!app.scene.has_unkeyed());
    undo(&mut app);
    assert!(key_at(&app, "左腕", 30).is_none(), "the second Ctrl+Z should take back the key");
    assert!(same(arm(&app), glam::Quat::from_rotation_z(0.6)), "the arm isn't back on its old key");
}

#[test]
fn with_auto_key_off_ctrl_z_takes_back_moving_a_keyed_camera_or_prop() {
    let ctx = egui::Context::default();
    let mut app = camera_app(&ctx);
    app.auto_key = false;
    app.sel_camera = true;
    let before = app.scene.camera.clone();
    tick(&mut app, &ctx, 0.0, press(true));
    for i in 0..5 {
        crate::ui::navgizmo::orbit(&mut app.scene, egui::vec2(5.0, 0.0), 1.0, false);
        tick(&mut app, &ctx, 0.1 + i as f64 * 0.02, Vec::new());
    }
    tick(&mut app, &ctx, 0.5, press(false));
    tick(&mut app, &ctx, 1.0, Vec::new());
    assert!(app.scene.camera_edited && app.undo.len() == 1, "one undo step for the orbit, unkeyed ({} steps)", app.undo.len());
    undo(&mut app);
    assert!(!app.scene.camera_edited, "Ctrl+Z left the orbit");
    app.scene.update(0.0);
    assert_eq!(app.scene.camera.rot, before.rot, "the view isn't back");
    redo(&mut app);
    assert!(app.scene.camera_edited, "Ctrl+Y didn't bring the orbit back");
    assert_eq!(cam_frames(&app), vec![0, 60]);
}
