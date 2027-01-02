//! The bugs found on the Animation page on 1 January 2027 (numbers as in the brief), driven
//! through the real commands and panels with no window.

use super::autokey_tests::pose_app;
use crate::app::App;
use crate::motion::{BoneKey, Curve, Motion, TrackId};
use glam::{Quat, Vec3};
use serde_json::{json, Value};

fn ai(app: &mut App, name: &str, args: Value) -> Result<Value, String> {
    app.tool(name, &args, &mut eframe::Frame::_new_kittest())
}

fn key(frame: u32, z: f32) -> BoneKey {
    BoneKey { frame, pos: Vec3::ZERO, rot: Quat::from_rotation_z(z), curves: [Curve::LINEAR; 4] }
}

fn frames(app: &App, mi: usize, bone: &str) -> Vec<u32> {
    app.scene.models[mi].motion.bones.get(bone).map(|v| v.iter().map(|k| k.frame).collect()).unwrap_or_default()
}

/// One update with the given events over a number box showing `v`; the box gets the keyboard.
fn type_into(v: &mut f32, text: &str) {
    let ctx = egui::Context::default();
    let mut at = egui::Pos2::ZERO;
    let press = |p, d| egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: d, modifiers: egui::Modifiers::NONE };
    let k = |k, m| egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: m };
    for step in 0..7 {
        let events = match step {
            1 => vec![egui::Event::PointerMoved(at)],
            2 => vec![press(at, true)],
            3 => vec![press(at, false)],
            4 => vec![k(egui::Key::A, egui::Modifiers::COMMAND)],
            5 => vec![egui::Event::Text(text.into())],
            6 => vec![k(egui::Key::Enter, egui::Modifiers::NONE)],
            _ => vec![],
        };
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(300.0, 100.0))), events, time: Some(step as f64 * 0.05), ..Default::default() };
        let mut out = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default().show(ui, |ui| at = super::theme::num(ui, egui::DragValue::new(v).max_decimals(3)).rect.center());
        });
        out.textures_delta.clear();
    }
}

#[test]
fn bug_1_a_number_box_takes_numbers_only() {
    // If this fails, typing "nan" or "inf" into Rotation, Position, the camera or a prop makes
    // the model or the whole view vanish and breaks the keys.
    let mut v = 1.5;
    type_into(&mut v, "2.25");
    assert_eq!(v, 2.25, "a plain number must still get in");
    for bad in ["nan", "inf", "-inf", "infinity", "1e39", "9e99"] {
        let mut v = 1.5;
        type_into(&mut v, bad);
        assert_eq!(v, 1.5, "typed {bad}");
    }
}

#[test]
fn bug_1_the_ai_tools_refuse_numbers_that_dont_fit() {
    // If this fails, one bad number from an AI tool makes a bone vanish and is saved in the keys.
    let ctx = egui::Context::default();
    let mut app = pose_app(&ctx);
    let before = app.undo.len();
    let r = ai(&mut app, "pose_bone", json!({"bone": "左腕", "position": [1e39, 0, 0], "key": true}));
    assert!(r.is_err(), "{r:?}");
    assert_eq!(frames(&app, 0, "左腕"), vec![0]);
    assert!(app.scene.models[0].pose_edit.is_empty() && app.undo.len() == before);
    let cam = app.scene.camera.target;
    assert!(ai(&mut app, "set_camera", json!({"target": [1e39, 0, 0]})).is_err());
    assert_eq!(app.scene.camera.target, cam);
}

#[test]
fn bug_1_a_broken_key_is_never_stored() {
    // If this fails, a NaN pose (from anywhere) becomes a key and spreads to the keys after it.
    let mut m = Motion::default();
    m.set_bone_key("a", key(0, 0.2));
    m.set_bone_key("a", BoneKey { pos: Vec3::new(f32::NAN, 0.0, 0.0), ..key(0, 0.2) });
    m.set_bone_key("a", BoneKey { rot: Quat::from_xyzw(0.0, f32::INFINITY, 0.0, 1.0), ..key(5, 0.2) });
    m.set_bone_key("b", BoneKey { pos: Vec3::splat(f32::INFINITY), ..key(5, 0.2) });
    assert_eq!(m.bones["a"].len(), 1);
    assert!(m.bones["a"][0].pos.is_finite());
    assert!(!m.bones.contains_key("b"), "an empty track was left behind");
}

#[test]
fn bug_2_half_a_turn_is_the_same_for_both_signs_of_a_rotation() {
    // If this fails, Multiply ×0.5 turns some bones the long way round (180° off).
    let ctx = egui::Context::default();
    let mut app = pose_app(&ctx);
    let r = Quat::from_rotation_z(0.6);
    for q in [r, -r] {
        app.scene.models[0].motion.bones.get_mut("左腕").unwrap()[0].rot = q;
        app.sel_bone = Some(1);
        ai(&mut app, "transform_bones", json!({"scope": "all", "rotation_multiply": 0.5})).unwrap();
        let got = app.scene.models[0].motion.bones["左腕"][0].rot;
        assert!(got.dot(Quat::from_rotation_z(0.3)).abs() > 0.9999, "{got:?}");
    }
}

#[test]
fn bug_3_and_10_generated_motion_has_a_limit_and_undo_gives_the_play_range_back() {
    // If this fails, an AI tool can hang the app and fill the memory, or Undo leaves the play
    // range longer than it was.
    let ctx = egui::Context::default();
    let mut app = pose_app(&ctx);
    app.scene.play_end = 60;
    ai(&mut app, "generate_motion", json!({"kind": "nod", "start": 0, "length": 200})).unwrap();
    assert_eq!(app.scene.play_end, 200);
    app.do_undo();
    assert_eq!(app.scene.play_end, 60);
    app.do_redo();
    assert_eq!(app.scene.play_end, 200);
    app.do_undo();
    let n = app.undo.len();
    for bad in [json!({"kind": "nod", "length": 4294967295u32}), json!({"kind": "nod", "start": 4294967290u32}), json!({"kind": "nod", "start": -5})] {
        assert!(ai(&mut app, "generate_motion", bad.clone()).is_err(), "{bad}");
    }
    assert_eq!((app.undo.len(), app.scene.play_end), (n, 60));
}

/// `pose_app` and a second model with the same bones in another order, one of them missing.
fn two_models(ctx: &egui::Context) -> App {
    let mut app = pose_app(ctx);
    std::sync::Arc::make_mut(&mut app.scene.models[0].data).name = "First".into();
    let mut d = (*app.scene.models[0].data).clone();
    d.name = "Other".into();
    d.bones.swap(1, 2);
    d.bones.truncate(3); // no 首
    let was = app.scene.selected;
    let mi = app.scene.add_model(d);
    app.scene.models[mi].motion.set_bone_key("左腕", key(0, 0.1));
    app.scene.selected = was;
    app
}

/// What the app does at the start of every update, as far as the selection goes.
fn update(app: &mut App) {
    ai(app, "get_scene", json!({})).unwrap();
}

#[test]
fn bug_4_and_5_another_model_keeps_the_bone_by_name_and_drops_the_keys() {
    // If this fails, Delete after a click on another model removes that model's keys, or the
    // wrong bone is selected there.
    let ctx = egui::Context::default();
    let mut app = two_models(&ctx);
    update(&mut app);
    app.sel_bone = Some(1); // 左腕
    app.sel_keys = vec![(TrackId::Bone("左腕".into()), 0), (TrackId::Camera, 0)];
    app.active_key = Some((TrackId::Bone("左腕".into()), 0));
    app.scene.selected = Some(1);
    update(&mut app);
    assert_eq!(app.sel_bone.map(|b| app.scene.models[1].data.bones[b].name.clone()), Some("左腕".into()));
    assert_eq!(app.sel_keys, vec![(TrackId::Camera, 0)], "the camera's keys belong to no model");
    assert!(app.active_key.is_none());
    app.sel_bone = None;
    app.scene.selected = Some(0);
    update(&mut app);
    app.sel_bone = Some(3); // 首
    app.scene.selected = Some(1);
    update(&mut app);
    assert_eq!(app.sel_bone, None, "a bone the other model doesn't have");
}

#[test]
fn bug_6_camera_keys_copy_and_paste_without_a_model() {
    // If this fails, Ctrl+C / Ctrl+V on camera keys does nothing until a model is selected.
    let ctx = egui::Context::default();
    let mut app = crate::selftest_tlperf::headless_app(&ctx);
    app.scene.selected = None;
    let k = app.scene.camera.to_key(0, [Curve::LINEAR; 6]);
    app.scene.camera_motion.set_camera_key(k);
    app.sel_camera = true;
    app.sel_keys = vec![(TrackId::Camera, 0)];
    app.copy_keys_or_pose();
    app.scene.frame = 40.0;
    app.paste_keys_or_pose(false);
    assert_eq!(app.scene.camera_motion.camera.iter().map(|k| k.frame).collect::<Vec<_>>(), vec![0, 40]);
    app.sel_keys.clear();
    app.key_clip.clear();
    app.copy_keys_or_pose(); // no model, no keys: nothing to copy, and no crash
    app.paste_keys_or_pose(true);
    let n = app.undo.len();
    app.key_clip = vec![(TrackId::Bone("左腕".into()), 0, crate::app::KeyClip::Bone(key(0, 0.1)))];
    app.paste_keys_or_pose(false); // a bone's key needs a model
    assert_eq!(app.undo.len(), n, "nothing was pasted");
}

#[test]
fn bug_7_deleting_no_key_changes_nothing() {
    // If this fails, frame −1 deletes the key at 0, or an empty delete leaves an undo step that
    // undoes nothing.
    let ctx = egui::Context::default();
    let mut app = pose_app(&ctx);
    assert!(ai(&mut app, "delete_keys", json!({"track": "左腕", "frame": -1})).is_err());
    assert_eq!(ai(&mut app, "delete_keys", json!({"track": "左腕", "frame": 7})).unwrap(), json!("no key there"));
    assert_eq!((frames(&app, 0, "左腕"), app.undo.len()), (vec![0], 0));
    assert_eq!(ai(&mut app, "delete_keys", json!({"track": "左腕", "frame": 0})).unwrap(), json!("deleted"));
    assert_eq!(app.undo.len(), 1);
    app.do_undo();
    assert_eq!(frames(&app, 0, "左腕"), vec![0]);
}

#[test]
fn bug_8_frames_out_of_range_are_refused() {
    // If this fails, a huge number from an AI tool throws keys to frame 4 294 967 295.
    let ctx = egui::Context::default();
    let mut app = pose_app(&ctx);
    app.scene.models[0].motion.set_bone_key("左腕", key(50, 0.1));
    for a in ["insert", "delete"] {
        for n in [json!(4294967295u32), json!(1e39), json!(0), json!(-3)] {
            assert!(ai(&mut app, "retime", json!({"action": a, "frames": n})).is_err(), "{a} {n}");
        }
    }
    assert_eq!((frames(&app, 0, "左腕"), app.undo.len()), (vec![0, 50], 0));
    ai(&mut app, "retime", json!({"action": "insert", "frames": 10})).unwrap();
    assert_eq!(frames(&app, 0, "左腕"), vec![0, 60]);
    assert!(ai(&mut app, "set_frame", json!({"frame": 1e12})).is_err());
    assert_eq!(app.scene.frame, 30.0);
    ai(&mut app, "set_frame", json!({"frame": 12})).unwrap();
    assert_eq!(app.scene.frame, 12.0);
}

#[test]
fn bug_9_ai_tools_say_so_when_there_is_no_model() {
    // If this fails, an AI is told its edit worked while nothing happened.
    let ctx = egui::Context::default();
    let mut app = crate::selftest_tlperf::headless_app(&ctx);
    app.scene.selected = None;
    app.set_status("Registered 5 key(s) at frame 3");
    for (t, a) in [
        ("key_bones", json!({})),
        ("key_bones", json!({"all_bones": true})),
        ("reset_bones", json!({"whole_pose": true})),
        ("reset_bones", json!({"rotation": true})),
        ("transform_bones", json!({"rotation_multiply": 2})),
        ("retime", json!({"action": "insert"})),
        ("retime", json!({"action": "reverse"})),
        ("pose_tools", json!({"action": "mirror"})),
        ("pose_tools", json!({"action": "copy"})),
        ("pose_tools", json!({"action": "paste"})),
        ("pose_tools", json!({"action": "paste_mirrored"})),
        ("pose_tools", json!({"action": "delete_keys_here"})),
    ] {
        let r = ai(&mut app, t, a.clone());
        assert!(r.is_err(), "{t} {a}: {r:?}");
    }
    assert!(app.undo.is_empty());
}

#[test]
fn bug_9_loading_a_dance_tells_the_ai_about_the_open_question() {
    // If this fails, an AI thinks its dance is loaded while the app waits for an answer.
    let ctx = egui::Context::default();
    let mut app = pose_app(&ctx);
    let p = std::env::temp_dir().join(format!("hs_bug9_{}.vmd", std::process::id()));
    let m = app.scene.models[0].motion.clone();
    std::fs::write(&p, crate::formats::vmd::write(&m)).unwrap();
    app.set_status("old text");
    let r = ai(&mut app, "load_file", json!({"path": p}));
    std::fs::remove_file(&p).ok();
    assert!(app.import_ask.is_some());
    let r = r.unwrap();
    assert!(r.as_str().unwrap().contains("waiting"), "{r}");
}

#[test]
fn bug_11_mirror_names_change_sides_only() {
    // If this fails, Paste mirrored and Select mirror miss bones, or hit the wrong ones, on
    // models with English names.
    let same = |n: &str| assert_eq!(crate::model::mirror_name(n), None, "{n}");
    let pair = |a: &str, b: &str| {
        assert_eq!(crate::model::mirror_name(a).as_deref(), Some(b), "{a}");
        assert_eq!(crate::model::mirror_name(b).as_deref(), Some(a), "{b}");
    };
    for n in ["Upright", "Hair Long", "bright", "Hair Root", "Lower body", "Cleft", "Rig_Root", "Body_Lower", "センター"] {
        same(n);
    }
    for (a, b) in [
        ("左腕", "右腕"),
        ("arm_L", "arm_R"),
        ("arm.L", "arm.R"),
        ("Arm L", "Arm R"),
        ("arm_L.001", "arm_R.001"),
        ("J_L_Arm", "J_R_Arm"),
        ("Arm_LHand", "Arm_RHand"),
        ("L_Arm", "R_Arm"),
        ("LeftArm", "RightArm"),
        ("mixamorig:LeftHand", "mixamorig:RightHand"),
        ("left arm", "right arm"),
        ("leftArm", "rightArm"),
        ("arm_left", "arm_right"),
        ("UpperLeft", "UpperRight"),
        ("Bright_L", "Bright_R"),
    ] {
        pair(a, b);
    }
}

#[test]
fn bug_12_a_timing_change_that_moves_nothing_makes_no_undo_step() {
    // If this fails, Ctrl+Z seems broken: it takes back a Reverse that did nothing.
    let ctx = egui::Context::default();
    let mut app = pose_app(&ctx);
    (app.scene.play_start, app.scene.play_end) = (100, 200);
    app.reverse_frames(100, 200, "Reversed 100–200");
    assert!(app.undo.is_empty());
    assert!(app.status.contains("No keys"), "{}", app.status);
}

#[test]
fn bug_13_a_broken_frame_number_doesnt_crash() {
    // If this fails, a frame that isn't a number closes the app.
    let mut m = Motion::default();
    m.set_bone_key("a", key(0, 0.2));
    m.set_bone_key("a", key(10, 0.4));
    for f in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(m.eval_bone("a", f).is_some_and(|(p, r)| p.is_finite() && r.is_finite()), "{f}");
    }
}

fn add_layer(app: &mut App, blend: crate::layers::Blend, weight: f32) {
    app.scene.models[0].with_layers(|layers, active| {
        let mut l = crate::layers::MotionLayer::new("L2", blend);
        l.weight = weight;
        layers.push(l);
        *active = 1;
    });
}

#[test]
fn bug_14_a_locked_active_layer_stops_every_timing_change() {
    // If this fails, Insert frames moves the Base and not the locked layer: the two no longer
    // fit, and Undo can't bring them together.
    let ctx = egui::Context::default();
    let mut app = pose_app(&ctx);
    app.scene.models[0].motion.set_bone_key("左腕", key(50, 0.1));
    add_layer(&mut app, crate::layers::Blend::Override, 1.0);
    app.scene.models[0].motion.set_bone_key("左腕", key(50, 0.3));
    app.scene.models[0].layers[1].lock = true;
    let all = |app: &App| (0..2).map(|i| app.scene.models[0].layer_motion(i).bones["左腕"].iter().map(|k| k.frame).collect::<Vec<_>>()).collect::<Vec<_>>();
    let before = all(&app);
    (app.scene.play_start, app.scene.play_end) = (0, 60);
    for a in [json!({"action": "insert", "frames": 5}), json!({"action": "delete", "frames": 5}), json!({"action": "stretch", "factor": 2}), json!({"action": "reverse"})] {
        let r = ai(&mut app, "retime", a.clone());
        assert!(r.as_ref().is_err_and(|e| e.contains("locked")), "{a}: {r:?}");
        assert_eq!(all(&app), before, "{a}");
    }
    assert!(app.undo.is_empty());
    // another layer locked: as before, it stays and the others move
    app.scene.models[0].layers[1].lock = false;
    app.scene.models[0].layers[0].lock = true;
    ai(&mut app, "retime", json!({"action": "insert", "frames": 5})).unwrap();
    assert_eq!(all(&app), vec![vec![0, 50], vec![55]]);
}

#[test]
fn bug_15_a_layer_that_cant_show_a_key_doesnt_take_one() {
    // If this fails, a key on a muted or nearly invisible layer is stored with a wildly wrong
    // pose, and the pose on screen snaps back.
    use crate::layers::Blend;
    let ctx = egui::Context::default();
    for (blend, weight, mute) in [(Blend::Override, 1.0, true), (Blend::Override, 0.0, false), (Blend::Additive, 0.0, false), (Blend::Override, 0.05, false)] {
        let mut app = pose_app(&ctx);
        add_layer(&mut app, blend, weight);
        app.scene.models[0].layers[1].mute = mute;
        app.scene.update(0.0);
        app.sel_bone = Some(1);
        let want = (Vec3::ZERO, Quat::from_rotation_z(0.9));
        app.scene.models[0].pose_edit.insert(1, want);
        app.register_selected();
        let m = &app.scene.models[0];
        assert!(m.motion.bones.is_empty(), "{blend:?} {weight} {mute}: keyed");
        assert_eq!(m.pose_edit.get(&1), Some(&want), "the pose on screen must stay");
        assert!(app.status_err && app.status.contains("L2"), "{}", app.status);
        assert!(app.undo.is_empty());
        assert!(ai(&mut app, "pose_bone", json!({"bone": "左腕", "rotation": [0, 0, 20], "key": true})).is_err());
        assert!(ai(&mut app, "set_morph", json!({"morph": "あ", "weight": 0.5, "key": true})).is_err());
        assert!(app.scene.models[0].motion.morphs.is_empty() && app.undo.is_empty());
        // Auto key: no key either, and it says why
        app.auto_key = true;
        app.auto_key_edits(0, &[(1, Vec3::ZERO, Quat::from_rotation_z(0.5))], &[]);
        assert!(app.scene.models[0].motion.bones.is_empty());
    }
}

#[test]
fn bug_15_every_key_on_a_layer_shows_the_pose_that_was_keyed() {
    // If this fails, a big turn keyed on a half-strength layer comes out as another pose.
    use crate::layers::Blend;
    let ctx = egui::Context::default();
    for blend in [Blend::Override, Blend::Additive] {
        for weight in [0.1, 0.4, 0.5, 0.8, 1.0] {
            for deg in [-170.0f32, -90.0, -30.0, 10.0, 60.0, 120.0, 175.0] {
                let mut app = pose_app(&ctx);
                add_layer(&mut app, blend, weight);
                app.scene.update(0.0);
                app.sel_bone = Some(1);
                let want = Quat::from_rotation_z(deg.to_radians());
                app.scene.models[0].pose_edit.insert(1, (Vec3::ZERO, want));
                app.register_selected();
                if app.status_err {
                    continue; // refused with a reason: fine
                }
                app.scene.update(0.0);
                let (_, got) = app.scene.models[0].bone_pose(1);
                let off = got.angle_between(want).to_degrees();
                assert!(off < 1.0, "{blend:?} at {weight}: {deg}° came out {off}° off");
            }
        }
    }
}

#[test]
fn bug_16_models_cant_follow_each_other_in_a_loop() {
    // If this fails, an AI tool (or a project file) ties two models to each other and both vanish.
    let ctx = egui::Context::default();
    let mut app = two_models(&ctx);
    let a = app.scene.models[0].name().to_string();
    let own = ai(&mut app, "set_object", json!({"index": 0, "name": a, "attach_to_model": a, "attach_to_bone": "センター"}));
    assert!(own.is_err(), "{own:?}");
    ai(&mut app, "set_object", json!({"index": 1, "name": "Other", "attach_to_model": a, "attach_to_bone": "センター"})).unwrap();
    let back = ai(&mut app, "set_object", json!({"index": 0, "name": a, "attach_to_model": "Other", "attach_to_bone": "センター", "position": [3, 0, 0]}));
    assert!(back.is_err(), "{back:?}");
    assert!(app.scene.models[0].attach.is_none() && app.scene.models[0].acc_pos == Vec3::ZERO, "half of a refused call was done");
}

#[test]
fn bug_17_a_far_away_first_beat_doesnt_hang() {
    // If this fails, an AI tool or a project file with a silly beat offset freezes the app for good.
    let ctx = egui::Context::default();
    let mut app = pose_app(&ctx);
    ai(&mut app, "set_timeline", json!({"bpm": 400, "beat_offset": -1e30})).unwrap();
    assert_eq!(app.scene.beat_offset, -100_000.0);
    ai(&mut app, "set_timeline", json!({"beat_offset": 1e30})).unwrap();
    assert_eq!(app.scene.beat_offset, 100_000.0);
}

#[test]
fn bug_18_undo_brings_back_the_keys_that_were_selected() {
    // If this fails, Delete after an Undo removes keys nobody selected.
    let ctx = egui::Context::default();
    let mut app = two_models(&ctx);
    update(&mut app);
    let t = || TrackId::Bone("左腕".into());
    app.scene.models[0].motion.set_bone_key("左腕", key(10, 0.2));
    app.scene.models[0].motion.set_bone_key("左腕", key(20, 0.2));
    app.sel_keys = vec![(t(), 10)];
    app.active_key = Some((t(), 10));
    app.checkpoint();
    app.scene.models[0].motion.move_key(&t(), 10, 20);
    (app.sel_keys, app.active_key) = (vec![(t(), 20)], Some((t(), 20)));
    app.do_undo();
    assert_eq!((app.sel_keys.clone(), app.active_key.clone()), (vec![(t(), 10)], Some((t(), 10))));
    app.do_redo();
    assert_eq!(app.sel_keys, vec![(t(), 20)]);
    // another model is selected since: none of its keys get selected
    app.scene.selected = Some(1);
    update(&mut app);
    app.do_undo();
    assert!(app.sel_keys.is_empty() && app.active_key.is_none());
}

#[test]
fn bug_18_a_new_or_opened_project_starts_with_no_keys_selected() {
    // If this fails, Delete in a project just opened removes keys picked in the one before.
    let ctx = egui::Context::default();
    let mut app = pose_app(&ctx);
    let pick = |app: &mut App| {
        app.sel_keys = vec![(TrackId::Camera, 0)];
        app.active_key = Some((TrackId::Camera, 0));
    };
    let p = std::env::temp_dir().join(format!("hs_bug18_{}.hproj", std::process::id()));
    app.save_project_to(&p).unwrap();
    pick(&mut app);
    app.load_project(&p).ok();
    std::fs::remove_file(&p).ok();
    assert!(app.sel_keys.is_empty() && app.active_key.is_none(), "after Open");
    pick(&mut app);
    app.new_project();
    assert!(app.sel_keys.is_empty() && app.active_key.is_none(), "after New");
}

#[test]
fn bug_16_a_project_with_a_loop_opens_with_one_side_loose() {
    // If this fails, a project where two models follow each other opens with both gone.
    let ctx = egui::Context::default();
    let mut app = two_models(&ctx);
    let ids = [app.scene.models[0].id, app.scene.models[1].id];
    app.scene.models[0].set_attach(Some((ids[1], 0)));
    app.scene.models[1].set_attach(Some((ids[0], 0)));
    assert_eq!(app.scene.drop_attach_loops(), vec!["First".to_string()]);
    assert!(app.scene.models[0].attach.is_none() && app.scene.models[1].attach == Some((ids[0], 0)));
    assert!(app.scene.drop_attach_loops().is_empty(), "a normal attachment stays");
}

#[test]
fn bug_17_the_beat_lines_end_for_any_first_beat() {
    // If this fails, drawing the timeline never ends.
    let ctx = egui::Context::default();
    let mut app = pose_app(&ctx);
    app.scene.bpm = 400.0;
    for off in [-1e30, 1e30, -100_000.0, 12.5] {
        app.scene.beat_offset = off;
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 300.0))), ..Default::default() };
        let mut out = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default().show(ui, |ui| app.timeline(ui));
        });
        out.textures_delta.clear();
    }
}

#[test]
fn bug_19_moving_keys_onto_others_says_how_many_it_replaced() {
    // If this fails, a drag over other keys wipes them without a word.
    let ctx = egui::Context::default();
    let mut app = pose_app(&ctx);
    for f in [10, 20, 30] {
        app.scene.models[0].motion.set_bone_key("左腕", key(f, 0.2));
    }
    let t = |f| (TrackId::Bone("左腕".into()), f);
    app.sel_keys = vec![t(20), t(30)];
    app.move_selected_keys(-10, false); // 20 → 10 (taken), 30 → 20 (its own)
    assert_eq!(frames(&app, 0, "左腕"), vec![0, 10, 20]);
    assert_eq!(app.status, "Moved keys by -10 frame(s) (1 key(s) there were replaced)");
    app.move_selected_keys(100, false);
    assert_eq!(app.status, "Moved keys by 100 frame(s)");
    app.sel_keys = vec![t(110)];
    app.move_selected_keys(10, true);
    assert_eq!(app.status, "Duplicated 1 key(s), +10 frame(s) away (1 key(s) there were replaced)");
    app.sel_keys = vec![t(0)];
    app.move_selected_keys(-5, false); // can't go below 0: nothing happens
    assert_eq!(frames(&app, 0, "左腕"), vec![0, 110, 120]);
}

#[test]
fn a_locked_layer_keeps_the_undo_step_of_what_did_change() {
    // If this fails, deleting camera keys together with a locked layer's keys can't be undone.
    let ctx = egui::Context::default();
    let mut app = pose_app(&ctx);
    add_layer(&mut app, crate::layers::Blend::Override, 1.0);
    app.scene.models[0].motion.set_bone_key("左腕", key(50, 0.3));
    app.scene.models[0].layers[1].lock = true;
    let k = app.scene.camera.to_key(50, [Curve::LINEAR; 6]);
    app.scene.camera_motion.set_camera_key(k);
    app.lock_guard_tick(&ctx);
    app.sel_keys = vec![(TrackId::Bone("左腕".into()), 50), (TrackId::Camera, 50)];
    app.delete_selected_keys();
    app.lock_guard_tick(&ctx);
    assert_eq!(frames(&app, 0, "左腕"), vec![50], "the locked layer");
    assert!(app.scene.camera_motion.camera.is_empty());
    app.do_undo();
    assert_eq!(app.scene.camera_motion.camera.len(), 1, "the camera key can't be brought back");
}
