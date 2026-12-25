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
    assert_eq!(crate::motion::load_own(&std::fs::read_to_string(&p).unwrap()).unwrap().modifiers.len(), 1);
}

#[test]
fn a_file_from_a_newer_app_says_so() {
    // If this fails, opening a .hmo saved by a newer version gives a confusing serde error
    // instead of saying the app needs updating.
    let e = crate::motion::load_own(r#"{"format":"hanabi-motion","version":9,"fps":30,"motion":"","future":1}"#).unwrap_err();
    assert!(e.contains("newer Hanabi Studio") && e.contains("format 9"), "{e}");
}
