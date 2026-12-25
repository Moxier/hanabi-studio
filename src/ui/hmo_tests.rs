//! .hmo keeps every layer and modifier (BRIEF-hmo-layers): saved and opened through the app.

use crate::app::App;
use crate::layers::{Blend, MotionLayer};
use crate::modifiers::{ModKind, ModTarget, Modifier};
use crate::motion::{BoneKey, Curve, Motion};
use glam::{Quat, Vec3};

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("hanabi-hmo-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d.join(name)
}

fn noise() -> Modifier {
    Modifier::new(ModKind::Noise(Default::default()), ModTarget::AllBones)
}

/// pose_app's rig with no motion yet.
fn fresh(ctx: &egui::Context) -> App {
    let mut app = super::autokey_tests::pose_app(ctx);
    app.scene.models[0].motion = Motion::default();
    app.scene.update(0.0);
    app
}

/// A model with three layers (keys, blend, weight, mute/solo/lock, mask) and modifiers on two,
/// the second layer active.
fn layered(ctx: &egui::Context) -> App {
    let mut app = super::autokey_tests::pose_app(ctx);
    let m = &mut app.scene.models[0];
    m.motion.modifiers.push(Modifier::new(ModKind::Smooth(Default::default()), ModTarget::AllBones));
    m.with_layers(|layers, _| {
        let mut l = MotionLayer::new("Arms", Blend::Additive);
        l.weight = 0.6;
        l.lock = true;
        l.mask = Some(vec!["右腕".into()]);
        l.motion.set_bone_key("右腕", BoneKey { frame: 10, pos: Vec3::ZERO, rot: Quat::from_rotation_x(0.4), curves: [Curve::LINEAR; 4] });
        l.motion.modifiers.push(noise());
        layers.push(l);
        let mut l = MotionLayer::new("Head", Blend::Override);
        (l.mute, l.solo) = (true, true);
        l.motion.set_bone_key("首", BoneKey { frame: 5, pos: Vec3::ZERO, rot: Quat::from_rotation_y(0.3), curves: [Curve::EASE_IN; 4] });
        layers.push(l);
    });
    m.set_active_layer(1);
    app.scene.update(0.0);
    app
}

/// Everything about the layers that must survive: per layer name, settings, keys, modifiers.
fn layers_of(app: &App) -> String {
    let m = &app.scene.models[0];
    let v: Vec<String> = (0..m.layers.len())
        .map(|i| {
            let l = &m.layers[i];
            let mo = m.layer_motion(i);
            format!("{} {:?} {} {} {} {} {:?} {} {}", l.name, l.blend, l.weight, l.mute, l.solo, l.lock, l.mask, serde_json::to_string(&mo.bones).unwrap(), serde_json::to_string(&mo.modifiers).unwrap())
        })
        .collect();
    format!("{} layers, active {}: {}", m.layers.len(), m.active_layer, v.join(" | "))
}

/// The evaluated pose (every bone's world matrix) at a few frames.
fn poses(app: &mut App) -> Vec<glam::Mat4> {
    let mut out = Vec::new();
    for f in [0.0, 7.0, 12.0, 30.0] {
        app.scene.user_set_frame(f);
        app.scene.update(0.0);
        let m = &app.scene.models[0];
        out.extend((0..m.data.bones.len()).map(|i| m.bone_world(i)));
    }
    out
}

fn close(a: &[glam::Mat4], b: &[glam::Mat4]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.abs_diff_eq(*y, 1e-4))
}

#[test]
fn saving_hmo_writes_every_layer_and_modifier() {
    // If this fails, a .hmo of a layered model holds only the Base (its other layers, their
    // settings and every modifier are lost), or the message doesn't say what was saved.
    let ctx = egui::Context::default();
    let mut a = layered(&ctx);
    let p = tmp("written.hmo");
    let msg = a.save_motion_to(&p, false).unwrap();
    assert!(msg.starts_with("Saved 3 layers, 2 modifiers, 3 keys to "), "{msg}");
    let f = crate::motion::load_own_file(&std::fs::read_to_string(&p).unwrap()).unwrap();
    assert_eq!((f.version, f.layers.len(), f.active_layer), (3, 3, 1));
    assert_eq!(f.motion.modifiers.len(), 1, "the Base's Smooth");
    assert_eq!((f.layers[1].name.as_str(), f.layers[1].weight, f.layers[1].lock, f.layers[1].modifiers.len()), ("Arms", 0.6, true, 1));
    assert!(f.layers[2].mute && f.layers[2].solo && f.layers[2].motion.bones.contains_key("首"));
    // the camera: keys and modifiers
    a.scene.camera_motion.modifiers.push(noise());
    let msg = a.save_motion_to(&p, true).unwrap();
    assert!(msg.starts_with("Saved 1 modifier, 0 keys"), "{msg}");
    assert_eq!(crate::motion::load_own_file(&std::fs::read_to_string(&p).unwrap()).unwrap().motion.modifiers.len(), 1);
}

#[test]
fn a_file_from_a_newer_app_says_so() {
    // If this fails, opening a .hmo saved by a newer version gives a confusing serde error
    // instead of saying the app needs updating.
    let e = crate::motion::load_own_file(r#"{"format":"hanabi-motion","version":9,"fps":30,"motion":"","future":1}"#).err().unwrap();
    assert!(e.contains("newer Hanabi Studio") && e.contains("format 9"), "{e}");
}

#[test]
fn a_layered_model_saved_as_hmo_opens_with_every_layer_and_modifier() {
    // If this fails, saving a motion as .hmo loses layers (keys, blend, weight, mute / solo /
    // lock, mask, which one is active) or modifiers, so opening it doesn't give the same motion.
    let ctx = egui::Context::default();
    let mut a = layered(&ctx);
    let want = layers_of(&a);
    let pose = poses(&mut a);
    let p = tmp("layered.hmo");
    let msg = a.save_motion_to(&p, false).unwrap();
    assert!(msg.starts_with("Saved 3 layers, 2 modifiers, "), "{msg}");
    let mut b = fresh(&ctx);
    b.open_path(&p);
    assert!(!b.status_err, "{}", b.status);
    assert_eq!(layers_of(&b), want);
    assert!(close(&poses(&mut b), &pose), "the evaluated pose differs");
}

#[test]
fn one_layer_with_a_modifier_round_trips() {
    // If this fails, a .hmo of a motion with no extra layers drops its modifier (Smooth, Noise…).
    let ctx = egui::Context::default();
    let mut a = super::autokey_tests::pose_app(&ctx);
    a.scene.models[0].motion.modifiers.push(noise());
    let want = layers_of(&a);
    let pose = poses(&mut a);
    let p = tmp("one.hmo");
    a.save_motion_to(&p, false).unwrap();
    let mut b = fresh(&ctx);
    b.open_path(&p);
    assert_eq!(layers_of(&b), want);
    assert!(close(&poses(&mut b), &pose));
}

#[test]
fn camera_motion_with_a_modifier_round_trips() {
    // If this fails, saving the camera as .hmo drops its modifiers.
    let ctx = egui::Context::default();
    let mut a = super::autokey_tests::pose_app(&ctx);
    for f in [0, 30] {
        let mut k = a.scene.camera.to_key(f, [Curve::LINEAR; 6]);
        k.distance = -30.0 - f as f32;
        a.scene.camera_motion.set_camera_key(k);
    }
    a.scene.camera_motion.modifiers.push(Modifier::new(ModKind::Noise(Default::default()), ModTarget::Camera));
    let want = serde_json::to_string(&a.scene.camera_motion).unwrap();
    let p = tmp("camera.hmo");
    a.save_motion_to(&p, true).unwrap();
    let mut b = fresh(&ctx);
    b.open_path(&p);
    assert!(!b.status_err, "{}", b.status);
    assert_eq!(serde_json::to_string(&b.scene.camera_motion).unwrap(), want);
}

#[test]
fn a_version_2_file_still_opens_the_same() {
    // If this fails, .hmo files saved before layers were kept (version 2) don't open as before.
    let ctx = egui::Context::default();
    let a = super::autokey_tests::pose_app(&ctx);
    let p = tmp("v2.hmo");
    // exactly what the app wrote before version 3
    let v2 = crate::motion::OwnMotionFile { format: "hanabi-motion".into(), version: 2, fps: 30.0, motion: a.scene.models[0].motion.clone(), modifiers: Vec::new(), layers: Vec::new(), active_layer: 0 };
    std::fs::write(&p, serde_json::to_string(&v2).unwrap()).unwrap();
    assert!(std::fs::read_to_string(&p).unwrap().contains("\"version\":2"));
    let mut b = fresh(&ctx);
    b.open_path(&p);
    assert!(!b.status_err, "{}", b.status);
    assert_eq!(serde_json::to_string(&b.scene.models[0].motion.bones).unwrap(), serde_json::to_string(&a.scene.models[0].motion.bones).unwrap());
}

#[test]
fn loading_a_layered_hmo_onto_a_model_that_moves_replaces_or_adds_in_one_undo_step() {
    // If this fails, the Load question's "Replace" doesn't give the file's layers and modifiers,
    // "Add as new layer" doesn't put them on top (the file's Base as an Override layer named
    // after it), the model's own motion is touched by Add, or either makes more than one undo
    // step.
    let ctx = egui::Context::default();
    let mut a = layered(&ctx);
    let want = layers_of(&a);
    let p = tmp("dance.hmo");
    a.save_motion_to(&p, false).unwrap();
    // Replace
    let mut b = super::autokey_tests::pose_app(&ctx);
    let own = layers_of(&b);
    b.open_path(&p);
    assert_eq!(b.import_ask.as_deref(), Some(p.as_path()), "the Load question");
    b.import_ask = None;
    let undo = b.undo.len();
    b.answer_import(&p, false);
    assert_eq!(layers_of(&b), want, "Replace");
    assert_eq!(b.undo.len(), undo + 1);
    b.do_undo();
    assert_eq!(layers_of(&b), own, "one Ctrl+Z brings the model's own motion back");
    // Add as new layer
    let mut b = super::autokey_tests::pose_app(&ctx);
    let base_keys = serde_json::to_string(&b.scene.models[0].motion.bones).unwrap();
    let undo = b.undo.len();
    b.answer_import(&p, true);
    assert_eq!(b.undo.len(), undo + 1);
    let m = &b.scene.models[0];
    let names: Vec<&str> = m.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["Base", "dance", "Arms", "Head"]);
    assert_eq!(serde_json::to_string(&m.layer_motion(0).bones).unwrap(), base_keys, "the model's Base is untouched");
    assert_eq!(m.layers[1].blend, Blend::Override);
    assert_eq!(m.layer_motion(1).modifiers.len(), 1, "the file's Base keeps its Smooth");
    assert!(m.layer_motion(1).bones.contains_key("左腕"));
    let (arms, head) = (&m.layers[2], &m.layers[3]);
    assert!(arms.blend == Blend::Additive && arms.weight == 0.6 && arms.lock && arms.mask.is_some() && m.layer_motion(2).modifiers.len() == 1);
    assert!(head.mute && head.solo && m.layer_motion(3).bones.contains_key("首"));
    b.do_undo();
    assert_eq!(b.scene.models[0].layers.len(), 1);
}

#[test]
fn mcp_save_motion_and_load_file_round_trip_a_layered_model() {
    // If this fails, the AI connection's save_motion / load_file lose layers or modifiers in a
    // .hmo, or their descriptions stopped saying so.
    let ctx = egui::Context::default();
    let mut frame = eframe::Frame::_new_kittest();
    let mut a = layered(&ctx);
    let want = layers_of(&a);
    let p = tmp("mcp.hmo");
    let path = p.to_string_lossy().to_string();
    let msg = a.tool("save_motion", &serde_json::json!({ "path": path }), &mut frame).unwrap();
    assert!(msg.as_str().unwrap().starts_with("Saved 3 layers, 2 modifiers"), "{msg}");
    let mut b = fresh(&ctx);
    b.tool("load_file", &serde_json::json!({ "path": path }), &mut frame).unwrap();
    assert_eq!(layers_of(&b), want);
    let tools = include_str!("../mcp.rs");
    assert!(tools.contains("a .hmo brings back its layers and modifiers") && tools.contains("every layer and modifier kept live"));
}
