//! Self-test of motion layers on a real dance (part of `--selftest`).

use crate::layers::{Blend, MotionLayer};
use crate::model::ModelData;
use crate::motion::{BoneKey, Curve, Motion};
use crate::scene::Scene;
use glam::{Quat, Vec3};
use std::sync::Arc;
use std::time::Instant;

fn line(fails: &mut i32, ok: bool, text: String) {
    println!("{}  {text}", if ok { "ok  " } else { "FAIL" });
    if !ok {
        *fails += 1;
    }
}

/// Local (keyed) rotation of every bone at a frame, after the layers are blended.
fn local_pose(scene: &mut Scene, f: f32) -> Vec<(Vec3, Quat)> {
    scene.frame = f;
    scene.evaluate();
    scene.models[0].skel.states.iter().map(|s| (s.anim_pos, s.anim_rot)).collect()
}

pub fn add_layer(scene: &mut Scene, name: &str, blend: Blend, motion: Motion) -> usize {
    let m = &mut scene.models[0];
    let mut l = MotionLayer::new(name, blend);
    l.motion = motion;
    m.layers.push(l);
    m.layer_caches.resize_with(m.layers.len(), Default::default);
    m.layers.len() - 1
}

pub fn finger_names(data: &ModelData) -> Vec<String> {
    let fingers = ["親指", "人指", "中指", "薬指", "小指"];
    data.bones.iter().filter(|b| fingers.iter().any(|f| b.name.contains(f))).map(|b| b.name.clone()).collect()
}

pub fn run(dancers: &[(String, Arc<ModelData>)], dances: &[(String, Motion)]) -> i32 {
    let mut fails = 0;
    let Some((dname, data)) = dancers.iter().filter(|d| d.1.bone_index("右腕").is_some() && !finger_names(&d.1).is_empty()).max_by_key(|d| d.1.bones.len()) else { return 0 };
    let Some((mname, dance)) = dances.iter().max_by_key(|d| d.1.max_frame()) else { return 0 };
    println!("\n## Motion layers\n");
    println!("      model “{dname}” · dance {mname}");
    let mut motion = dance.clone();
    motion.fit_to_model(data);
    let mut scene = Scene::new();
    scene.models.clear();
    scene.add_model((**data).clone());
    scene.models[0].motion = motion.clone();
    scene.stage.physics = false;
    scene.play_end = motion.max_frame();
    let frames: Vec<f32> = (0..motion.max_frame().min(1800)).step_by(11).map(|f| f as f32).collect();
    let base: Vec<Vec<(Vec3, Quat)>> = frames.iter().map(|&f| local_pose(&mut scene, f)).collect();

    // 1. One Base layer plays exactly like before; an empty extra layer changes nothing either.
    let one = scene.models[0].layers.len() == 1;
    let empty = add_layer(&mut scene, "Empty", Blend::Override, Motion::default());
    let with_empty: Vec<Vec<(Vec3, Quat)>> = frames.iter().map(|&f| local_pose(&mut scene, f)).collect();
    scene.models[0].layers.truncate(empty);
    let saved = crate::project::save(&scene, &crate::effects::EffectGraph::empty(), &Default::default(), &Default::default(), None).unwrap_or_default();
    let reopened_one = crate::project::load(&saved).map(|p| p.models[0].layers.is_empty() && p.models[0].motion.key_count() == motion.key_count()).unwrap_or(false);
    line(&mut fails, one && with_empty == base && reopened_one, format!("1  one Base layer: {one} · an empty layer on top plays identically at {} frames: {} · saved like an old project: {reopened_one}", frames.len(), with_empty == base));

    // 2. Additive layer: 右腕 +10° at frame 0 → 10° more all through the dance; 50% → 5°; mute → 0.
    let arm = data.bone_index("右腕").unwrap();
    let mut add = Motion::default();
    add.set_bone_key("右腕", BoneKey { frame: 0, pos: Vec3::ZERO, rot: Quat::from_rotation_z(10f32.to_radians()), curves: [Curve::LINEAR; 4] });
    let li = add_layer(&mut scene, "Arm up", Blend::Additive, add);
    let angle = |scene: &mut Scene| -> (f32, f32) {
        let mut lo = f32::MAX;
        let mut hi = 0.0f32;
        for (k, &f) in frames.iter().enumerate() {
            let p = local_pose(scene, f);
            let a = p[arm].1.angle_between(base[k][arm].1).to_degrees();
            lo = lo.min(a);
            hi = hi.max(a);
        }
        (lo, hi)
    };
    let full = angle(&mut scene);
    scene.models[0].layers[li].weight = 0.5;
    let half = angle(&mut scene);
    scene.models[0].layers[li].weight = 1.0;
    scene.models[0].layers[li].mute = true;
    let muted_exact = frames.iter().enumerate().all(|(k, &f)| local_pose(&mut scene, f) == base[k]);
    let others_same = {
        scene.models[0].layers[li].mute = false;
        let p = local_pose(&mut scene, frames[3]);
        p.iter().enumerate().all(|(b, x)| b == arm || *x == base[3][b])
    };
    line(
        &mut fails,
        (full.0 - 10.0).abs() < 0.05 && (full.1 - 10.0).abs() < 0.05 && (half.0 - 5.0).abs() < 0.05 && (half.1 - 5.0).abs() < 0.05 && muted_exact && others_same,
        format!("2  additive 右腕 +10°: {:.2}–{:.2}° all through · 50%: {:.2}–{:.2}° · muted: exactly the original: {muted_exact} · other bones unchanged: {others_same}", full.0, full.1, half.0, half.1),
    );
    // Editing on a layer: the inspector shows the final pose; a key on the active layer is
    // worked out so the final pose becomes what was posed (here with weight 60%, an additive
    // layer above it, on frame 200).
    let top = add_layer(&mut scene, "Above", Blend::Additive, {
        let mut m = Motion::default();
        m.set_bone_key("右腕", BoneKey { frame: 0, pos: Vec3::ZERO, rot: Quat::from_rotation_x(0.2), curves: [Curve::LINEAR; 4] });
        m
    });
    scene.models[0].layers[li].weight = 0.6;
    scene.models[0].set_active_layer(li);
    let f = 200.0;
    scene.frame = f;
    scene.evaluate();
    let want = (scene.models[0].skel.states[arm].anim_pos, (Quat::from_rotation_y(0.5) * scene.models[0].skel.states[arm].anim_rot).normalize());
    let (kp, kr) = scene.models[0].layer_key_for(arm, f, want);
    scene.models[0].motion.set_bone_key("右腕", BoneKey { frame: f as u32, pos: kp, rot: kr, curves: [Curve::LINEAR; 4] });
    let got = local_pose(&mut scene, f)[arm];
    let err = got.1.angle_between(want.1).to_degrees().max((got.0 - want.0).length() * 100.0);
    line(&mut fails, err < 0.05, format!("2b posing on a layer (60% weight, a layer above): the final pose becomes what was posed, within {err:.3}°"));
    scene.models[0].set_active_layer(0);
    scene.models[0].layers.truncate(top);
    scene.models[0].layers.truncate(li);

    // 3. Override layer with keys only on the fingers: the hands follow it, the body follows Base.
    let fingers = finger_names(data);
    let mut hands = Motion::default();
    for n in &fingers {
        hands.set_bone_key(n, BoneKey { frame: 0, pos: Vec3::ZERO, rot: Quat::from_rotation_x(0.6), curves: [Curve::LINEAR; 4] });
    }
    let hl = add_layer(&mut scene, "Hands", Blend::Override, hands);
    let fidx: Vec<usize> = fingers.iter().filter_map(|n| data.bone_index(n)).collect();
    let (mut hands_ok, mut body_ok) = (true, true);
    for (k, &f) in frames.iter().enumerate().take(40) {
        let p = local_pose(&mut scene, f);
        for (b, x) in p.iter().enumerate() {
            if fidx.contains(&b) {
                hands_ok &= x.1.angle_between(Quat::from_rotation_x(0.6)) < 1e-4;
            } else {
                body_ok &= *x == base[k][b];
            }
        }
    }
    line(&mut fails, hands_ok && body_ok, format!("3  override layer on {} finger bones: the hands follow it: {hands_ok} · the rest follows Base exactly: {body_ok}", fidx.len()));
    scene.models[0].layers.truncate(hl);

    // 5. Split by bones (the fingers) → a new layer; playback is identical.
    scene.models[0].set_active_layer(0);
    let n = scene.models[0].split_bones(&fingers, "Hands");
    let split: Vec<Vec<(Vec3, Quat)>> = frames.iter().map(|&f| local_pose(&mut scene, f)).collect();
    let base_has = fingers.iter().any(|f| scene.models[0].layer_motion(0).bones.contains_key(f));
    line(&mut fails, n > 0 && !base_has && split == base && scene.models[0].layers.len() == 2, format!("5  split {n} finger tracks into layer “Hands”: none left on Base: {} · playback identical: {}", !base_has, split == base));

    // 6. Merge down and Flatten keep the motion (within 0.1°) as a few editable keys.
    let wave = {
        let mut m = Motion::default();
        for (k, f) in [0u32, 400, 800, 1200, 1600].iter().enumerate() {
            let a = if k % 2 == 0 { 8f32 } else { -8.0 };
            m.set_bone_key("右腕", BoneKey { frame: *f, pos: Vec3::ZERO, rot: Quat::from_rotation_z(a.to_radians()), curves: [Curve::EASE_IN_OUT; 4] });
            m.set_bone_key("上半身", BoneKey { frame: *f, pos: Vec3::ZERO, rot: Quat::from_rotation_x((a * 0.5).to_radians()), curves: [Curve::EASE_IN_OUT; 4] });
        }
        m
    };
    add_layer(&mut scene, "Wave", Blend::Additive, wave);
    let before: Vec<Vec<(Vec3, Quat)>> = frames.iter().map(|&f| local_pose(&mut scene, f)).collect();
    let worst = |a: &[Vec<(Vec3, Quat)>], b: &[Vec<(Vec3, Quat)>]| -> f32 {
        let mut w = 0.0f32;
        for (x, y) in a.iter().zip(b) {
            for (p, q) in x.iter().zip(y) {
                let d = p.1.inverse() * q.1;
                let ang = 2.0 * glam::Vec3::new(d.x, d.y, d.z).length().min(1.0).asin();
                w = w.max(ang.to_degrees()).max((p.0 - q.0).length() * 10.0);
            }
        }
        w
    };
    let st = scene.models[0].merge_down(2, None);
    let merged: Vec<Vec<(Vec3, Quat)>> = frames.iter().map(|&f| local_pose(&mut scene, f)).collect();
    let e_merge = worst(&before, &merged);
    let st2 = scene.models[0].flatten();
    let flat: Vec<Vec<(Vec3, Quat)>> = frames.iter().map(|&f| local_pose(&mut scene, f)).collect();
    let e_flat = worst(&before, &flat);
    let editable = st.keys * 5 < st.frames.max(1) && scene.models[0].layers.len() == 1;
    line(
        &mut fails,
        e_merge <= 0.1 && e_flat <= 0.1 && editable,
        format!("6  merge down: {} bones, {} keys for {} frames, worst {e_merge:.3}° · flatten all: {} keys, worst {e_flat:.3}° · one layer left: {}", st.bones, st.keys, st.frames, st2.keys, scene.models[0].layers.len() == 1),
    );
    scene.models[0].motion = motion.clone();

    // 7. Export with layers: baked into one motion, written as VMD and read back, it plays the
    //    same within the export tolerance.
    let mut wave = Motion::default();
    for (k, f) in [0u32, 300, 600, 900].iter().enumerate() {
        let a = if k % 2 == 0 { 12f32 } else { -12.0 };
        wave.set_bone_key("右腕", BoneKey { frame: *f, pos: Vec3::ZERO, rot: Quat::from_rotation_z(a.to_radians()), curves: [Curve::EASE_IN_OUT; 4] });
    }
    add_layer(&mut scene, "Wave", Blend::Additive, wave);
    let mut fist = Motion::default();
    for n in &fingers {
        fist.set_bone_key(n, BoneKey { frame: 0, pos: Vec3::ZERO, rot: Quat::from_rotation_x(0.5), curves: [Curve::LINEAR; 4] });
    }
    add_layer(&mut scene, "Fist", Blend::Override, fist);
    let to = 1000;
    let tol = crate::keyfit::Tolerance::default();
    let baked = scene.models[0].baked_layers(to, tol);
    let back = crate::formats::vmd::read(&crate::formats::vmd::write(&baked));
    let (mut wp, mut wr, mut checked) = (0.0f32, 0.0f32, 0);
    if let Ok(back) = &back {
        for (bi, b) in data.bones.iter().enumerate() {
            if !back.bones.contains_key(&b.name) {
                continue;
            }
            checked += 1;
            for f in (0..=to).step_by(5) {
                let want = scene.models[0].eval_bone_layers(bi, &b.name, f as f32, true).unwrap_or((Vec3::ZERO, Quat::IDENTITY));
                let got = back.eval_bone(&b.name, f as f32).unwrap();
                wp = wp.max((want.0 - got.0).abs().max_element());
                wr = wr.max(want.1.angle_between(got.1).to_degrees());
            }
        }
    }
    line(&mut fails, back.is_ok() && checked > 40 && wp <= tol.pos + 1e-3 && wr <= tol.rot_deg + 0.06, format!("7  export with 3 layers → VMD → read back: {checked} bones within {wp:.3} units / {wr:.2}° (allowed {} / {}°)", tol.pos, tol.rot_deg));
    scene.models[0].layers.truncate(1);
    scene.models[0].set_active_layer(0);

    // 5 layers on a long dance: playback with physics keeps its speed. Saving keeps the stack.
    for (k, blend) in [Blend::Additive, Blend::Override, Blend::Additive, Blend::Additive].into_iter().enumerate() {
        let mut m = Motion::default();
        for (n, _) in motion.bones.iter().take(20 + k * 10) {
            m.set_bone_key(n, BoneKey { frame: 0, pos: Vec3::ZERO, rot: Quat::from_rotation_y(0.02), curves: [Curve::LINEAR; 4] });
            m.set_bone_key(n, BoneKey { frame: 3000, pos: Vec3::ZERO, rot: Quat::from_rotation_y(-0.02), curves: [Curve::EASE_IN_OUT; 4] });
        }
        if blend == Blend::Override {
            m = Motion { bones: m.bones.into_iter().take(5).collect(), ..Default::default() };
        }
        add_layer(&mut scene, &format!("Layer {}", k + 1), blend, m);
    }
    scene.models[0].set_active_layer(2);
    scene.stage.physics = true;
    scene.playing = true;
    scene.force_reset_physics();
    let t0 = Instant::now();
    for f in 0..400 {
        scene.frame = f as f32;
        scene.evaluate();
    }
    let fps = 400.0 / t0.elapsed().as_secs_f32();
    scene.playing = false;
    scene.stage.physics = false;
    let saved = crate::project::save(&scene, &crate::effects::EffectGraph::empty(), &Default::default(), &Default::default(), None).unwrap_or_default();
    let back = crate::project::load(&saved).ok();
    let kept = back
        .as_ref()
        .map(|p| {
            let m = &p.models[0];
            m.layers.len() == 5 && m.active_layer == 2 && m.layers[1].blend == Blend::Additive && m.layers[2].motion.key_count() == scene.models[0].layer_motion(2).key_count() && m.motion.key_count() == motion.key_count()
        })
        .unwrap_or(false);
    line(&mut fails, fps >= 60.0 && kept, format!("P  5 layers, {:.1}-minute dance: playback with physics {fps:.0} fps · save + reopen keeps the 5 layers and the active one: {kept}", motion.max_frame() as f32 / 1800.0));
    fails
}
