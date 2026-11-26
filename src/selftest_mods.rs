//! Self-test of the motion modifiers on real dances and models (part of `--selftest`).

use crate::model::ModelData;
use crate::modifiers::*;
use crate::motion::Motion;
use crate::scene::Scene;
use glam::Mat4;
use std::sync::Arc;
use std::time::Instant;

struct Report {
    fails: i32,
}
impl Report {
    fn line(&mut self, ok: bool, text: String) {
        println!("{}  {text}", if ok { "ok  " } else { "FAIL" });
        if !ok {
            self.fails += 1;
        }
    }
}

fn scene_with(data: &ModelData, motion: &Motion) -> Scene {
    let mut scene = Scene::new();
    scene.models.clear();
    let i = scene.add_model(data.clone());
    scene.models[i].motion = motion.clone();
    scene.stage.physics = false;
    scene.play_end = motion.max_frame();
    scene
}

/// Every bone's world matrix at a frame (no physics, so only the motion counts).
fn pose(scene: &mut Scene, f: f32) -> Vec<Mat4> {
    scene.frame = f;
    scene.evaluate();
    scene.models[0].skel.states.iter().map(|s| s.global).collect()
}

fn max_angle_deg(a: &[Mat4], b: &[Mat4], bone: usize) -> f32 {
    let qa = glam::Quat::from_mat4(&a[bone]).normalize();
    let qb = glam::Quat::from_mat4(&b[bone]).normalize();
    qa.angle_between(qb).to_degrees()
}

/// Play `frames` frames with physics on, return frames per second.
fn play_fps(scene: &mut Scene, frames: u32) -> f32 {
    scene.stage.physics = true;
    scene.playing = true;
    scene.force_reset_physics();
    let t0 = Instant::now();
    for f in 0..frames {
        scene.frame = f as f32;
        scene.evaluate();
    }
    scene.playing = false;
    scene.stage.physics = false;
    frames as f32 / t0.elapsed().as_secs_f32()
}

pub fn run(dancers: &[(String, Arc<ModelData>)], dances: &[(String, Motion)]) -> i32 {
    let mut r = Report { fails: 0 };
    let (Some((dname, data)), Some((mname, dance))) = (dancers.iter().max_by_key(|d| d.1.bones.len()), dances.iter().max_by_key(|d| d.1.max_frame())) else {
        return 0;
    };
    println!("\n## Motion modifiers\n");
    println!("      model “{dname}” ({} bones) · dance {mname} ({} frames)", data.bones.len(), dance.max_frame());
    let mut motion = dance.clone();
    motion.fit_to_model(data);
    let mut scene = scene_with(data, &motion);
    let end = motion.max_frame().min(1800);
    let frames: Vec<f32> = (0..end).step_by(7).map(|f| f as f32).collect();
    let orig: Vec<Vec<Mat4>> = frames.iter().map(|&f| pose(&mut scene, f)).collect();
    let orig_morphs: Vec<Vec<f32>> = frames
        .iter()
        .map(|&f| {
            pose(&mut scene, f);
            scene.models[0].morph_weights.clone()
        })
        .collect();
    let keys_before = serde_json::to_string(&(&scene.models[0].motion.bones, &scene.models[0].motion.morphs)).unwrap_or_default();

    // 1. Smooth (Spring, default settings) on all bones changes the arms; off gives the original exactly.
    scene.models[0].motion.modifiers.push(Modifier::new(ModKind::Smooth(SmoothParams::default()), ModTarget::AllBones));
    let arm = data.bone_index("左腕").or_else(|| data.bone_index("右腕"));
    let on: Vec<Vec<Mat4>> = frames.iter().map(|&f| pose(&mut scene, f)).collect();
    let arm_diff = arm.map(|b| orig.iter().zip(&on).map(|(a, o)| max_angle_deg(a, o, b)).fold(0.0, f32::max)).unwrap_or(0.0);
    let changed = scene.models[0].mod_cache.changed_bones();
    r.line(arm_diff > 0.5 && arm_diff < 90.0 && changed > 0, format!("1a Smooth on: {changed} bones changed, the arm lags/overshoots the keys by up to {arm_diff:.1}°"));
    scene.models[0].motion.modifiers[0].enabled = false;
    let off: Vec<Vec<Mat4>> = frames.iter().map(|&f| pose(&mut scene, f)).collect();
    r.line(off == orig, format!("1b Smooth off: the pose equals the original exactly at {} frames: {}", frames.len(), off == orig));
    scene.models[0].motion.modifiers[0].enabled = true;

    // 2. Expressions and keys untouched; bones inside IK chains are left to the IK solver.
    let morphs_same = frames.iter().zip(&orig_morphs).all(|(&f, w)| {
        pose(&mut scene, f);
        &scene.models[0].morph_weights == w
    });
    let keys_after = serde_json::to_string(&(&scene.models[0].motion.bones, &scene.models[0].motion.morphs)).unwrap_or_default();
    let mut links = Vec::new();
    for b in &data.bones {
        if let Some(ik) = &b.ik {
            links.extend(ik.links.iter().filter(|l| l.bone >= 0).map(|l| l.bone as usize));
        }
    }
    let links_free = links.iter().all(|&b| scene.models[0].mod_cache.bone_delta(b, 50.0).is_none());
    let ik_ctrl = data.bones.iter().position(|b| b.ik.is_some() && b.name.contains("ＩＫ"));
    let ik_ctrl_smoothed = ik_ctrl.map(|b| scene.models[0].mod_cache.bone_delta(b, 50.0).is_some()).unwrap_or(false);
    r.line(
        morphs_same && keys_before == keys_after && links_free,
        format!("2  expressions equal: {morphs_same} · keys unchanged: {} · {} IK-chain bones left to IK: {links_free} · IK controllers smoothed: {ik_ctrl_smoothed}", keys_before == keys_after, links.len()),
    );

    // 3. Physics bones are skipped by default; playback with physics stays smooth.
    let phys: Vec<usize> = scene.models[0].physics_bones.iter().enumerate().filter(|(_, p)| **p).map(|(i, _)| i).collect();
    let phys_free = phys.iter().all(|&b| scene.models[0].mod_cache.bone_delta(b, 50.0).is_none());
    let fps_on = play_fps(&mut scene, 400);
    scene.models[0].motion.modifiers[0].enabled = false;
    let fps_off = play_fps(&mut scene, 400);
    scene.models[0].motion.modifiers[0].enabled = true;
    r.line(
        phys_free && fps_on >= 60.0,
        format!("3  {} bones, {} moved by physics, all skipped: {phys_free} · playback with physics {fps_on:.0} fps with Smooth, {fps_off:.0} fps without", data.bones.len(), phys.len()),
    );

    // 4. A 4-minute dance: the smoothing is worked out in under 2 s and playback keeps its speed.
    let mut long = motion.clone();
    while long.max_frame() < 4 * 60 * 30 {
        let at = long.max_frame() + 1;
        long.merge(&motion, at);
    }
    long.modifiers = vec![Modifier::new(ModKind::Smooth(SmoothParams::default()), ModTarget::AllBones)];
    let mut big = scene_with(data, &long);
    let t0 = Instant::now();
    pose(&mut big, 0.0);
    let build = t0.elapsed().as_secs_f32();
    let cache_ms = big.models[0].mod_cache.last_build_ms;
    let fps_long = play_fps(&mut big, 400);
    r.line(build < 2.0 && fps_long >= 60.0, format!("4  {:.1}-minute dance: worked out in {cache_ms:.0} ms (first frame {:.0} ms) · playback {fps_long:.0} fps", long.max_frame() as f32 / 30.0 / 60.0, build * 1000.0));

    // 5. Scrubbing backwards and jumping around gives exactly the poses of playing forwards.
    let steps: Vec<f32> = (0..400).map(|k| k as f32 * 0.75).collect();
    let played: Vec<Vec<Mat4>> = steps.iter().map(|&f| pose(&mut scene, f)).collect();
    let mut same = true;
    for (k, &f) in steps.iter().enumerate().rev() {
        same &= pose(&mut scene, f) == played[k];
    }
    let mut seed = 12345u32;
    for _ in 0..200 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let k = (seed >> 8) as usize % steps.len();
        same &= pose(&mut scene, steps[k]) == played[k];
    }
    r.line(same, format!("5  scrubbing backwards and 200 random jumps give the played pose exactly: {same}"));

    // 6. Bake + reduce a smoothed 1-minute dance: few keys, within the tolerance.
    let tol = crate::keyfit::Tolerance::default();
    let minute = 60 * 30;
    let sm = scene.models[0].motion.clone();
    let phys_flags = scene.models[0].physics_bones.clone();
    let t0 = Instant::now();
    let (tracks, st) = bake_bones(&sm, data, &phys_flags, 30.0, 0, minute, tol);
    let bake_s = t0.elapsed().as_secs_f32();
    let mut cache = ModCache::default();
    cache.refresh(&sm, data, &phys_flags, 30.0, minute, true);
    let baked = Motion { bones: tracks.clone(), ..Default::default() };
    let (mut worst_p, mut worst_r) = (0.0f32, 0.0f32);
    for (name, _) in &tracks {
        let Some(b) = data.bone_index(name) else { continue };
        for f in 0..=minute {
            let (p, q) = sm.eval_bone(name, f as f32).unwrap_or((glam::Vec3::ZERO, glam::Quat::IDENTITY));
            let (dp, dq) = cache.bone_delta(b, f as f32).unwrap_or((glam::Vec3::ZERO, glam::Quat::IDENTITY));
            let (bp, bq) = baked.eval_bone(name, f as f32).unwrap();
            worst_p = worst_p.max((p + dp - bp).abs().max_element());
            worst_r = worst_r.max((dq * q).normalize().angle_between(bq).to_degrees());
        }
    }
    r.line(
        st.percent() < 20.0 && worst_p <= tol.pos + 1e-3 && worst_r <= tol.rot_deg + 1e-2,
        format!("6  bake + reduce, 1 minute, {} bones: {} keys = {:.1}% of a key on every frame, in {bake_s:.1} s · worst difference {worst_p:.3} units / {worst_r:.2}° (allowed {} / {}°)", st.tracks, st.keys, st.percent(), tol.pos, tol.rot_deg),
    );

    // 8. A VMD exported with the modifiers baked in reads back as the same motion.
    let full = baked_copy(&sm, Some((data, &phys_flags)), 30.0, minute, tol);
    let bytes = crate::formats::vmd::write(&full);
    let back = crate::formats::vmd::read(&bytes);
    let (mut wp, mut wr, mut checked) = (0.0f32, 0.0f32, 0);
    let mut morphs_kept = false;
    if let Ok(back) = &back {
        morphs_kept = back.morphs.values().map(|v| v.len()).sum::<usize>() == sm.morphs.values().map(|v| v.len()).sum::<usize>();
        for (name, _) in &tracks {
            let Some(b) = data.bone_index(name) else { continue };
            if !back.bones.contains_key(name) {
                continue;
            }
            checked += 1;
            for f in (0..=minute).step_by(3) {
                let (p, q) = sm.eval_bone(name, f as f32).unwrap_or((glam::Vec3::ZERO, glam::Quat::IDENTITY));
                let (dp, dq) = cache.bone_delta(b, f as f32).unwrap_or((glam::Vec3::ZERO, glam::Quat::IDENTITY));
                let (bp, bq) = back.eval_bone(name, f as f32).unwrap();
                wp = wp.max((p + dp - bp).abs().max_element());
                wr = wr.max((dq * q).normalize().angle_between(bq).to_degrees());
            }
        }
    }
    r.line(
        back.is_ok() && checked == tracks.len() && morphs_kept && wp <= tol.pos + 1e-3 && wr <= tol.rot_deg + 1e-2,
        format!("8  VMD with modifiers baked in ({} KB) reads back: {checked}/{} bones within {wp:.3} units / {wr:.2}° · expression keys kept: {morphs_kept}", bytes.len() / 1024, tracks.len()),
    );

    // Noise: the same on every playback, and only on its bones; the camera too.
    let smooth = scene.models[0].motion.modifiers.clone();
    let breathing = noise_presets(false)[0].1.clone();
    scene.models[0].motion.modifiers = vec![Modifier::new(ModKind::Noise(breathing), ModTarget::Bones(vec!["上半身".into(), "上半身2".into()]))];
    let a: Vec<Vec<Mat4>> = steps.iter().step_by(5).map(|&f| pose(&mut scene, f)).collect();
    let b: Vec<Vec<Mat4>> = steps.iter().step_by(5).map(|&f| pose(&mut scene, f)).collect();
    let nb = scene.models[0].mod_cache.changed_bones();
    let want = ["上半身", "上半身2"].iter().filter(|n| data.bone_index(n).is_some()).count();
    let mut cam_keys = Vec::new();
    for (f, x) in [(0u32, 0.0f32), (60, 10.0), (61, -10.0), (150, -4.0)] {
        cam_keys.push(crate::motion::CameraKey { frame: f, target: glam::Vec3::new(x, 10.0, 0.0), rot: glam::Vec3::ZERO, distance: -45.0, fov: 30.0, ortho: false, curves: [crate::motion::Curve::LINEAR; 6] });
    }
    scene.camera_motion.camera = cam_keys;
    scene.camera_motion.modifiers = vec![Modifier::new(ModKind::Noise(noise_presets(true)[0].1.clone()), ModTarget::Camera)];
    let cams = |scene: &mut Scene| -> Vec<(glam::Vec3, glam::Vec3)> {
        (0..150)
            .map(|f| {
                scene.frame = f as f32;
                scene.evaluate();
                (scene.camera.target, scene.camera.rot)
            })
            .collect()
    };
    let c1 = cams(&mut scene);
    let c2 = cams(&mut scene);
    scene.mods_bypass = true;
    let c0 = cams(&mut scene);
    scene.mods_bypass = false;
    let moved = c1.iter().zip(&c0).map(|(a, b)| (a.0 - b.0).length()).fold(0.0f32, f32::max);
    r.line(
        a == b && nb == want && c1 == c2 && moved > 0.01 && moved < 0.5,
        format!("N  Noise: “Idle breathing” the same on every playback: {} · changes {nb} bones (upper body: {want}) · handheld camera wobbles up to {moved:.2} units, the same every time: {}", a == b, c1 == c2),
    );
    // camera bake: noise baked into keys, the cut at 60/61 stays a cut
    let cm = scene.camera_motion.clone();
    let cam_ok = match bake_camera(&cm, 30.0, 0, 150, tol) {
        Some((keys, cst)) => {
            let m2 = Motion { camera: keys.clone(), ..Default::default() };
            let cut = keys.iter().any(|k| k.frame == 60) && keys.iter().any(|k| k.frame == 61);
            let worst = (0..=150).map(|f| (m2.eval_camera(f as f32).unwrap().target - c1.get(f).map(|c| c.0).unwrap_or(m2.eval_camera(f as f32).unwrap().target)).length()).fold(0.0f32, f32::max);
            println!("      camera bake: {} keys for 151 frames, cut kept: {cut}, worst {worst:.3} units", cst.keys);
            cut && worst <= tol.pos + 1e-3
        }
        None => false,
    };
    r.line(cam_ok, format!("6c camera noise baked into keys within the tolerance, the cut stays a cut: {cam_ok}"));
    scene.models[0].motion.modifiers = smooth;
    scene.camera_motion = Motion::default();

    // 9. Saving and reopening keeps the stacks (bones and camera); older projects have none.
    let mut cam = Modifier::new(ModKind::Smooth(SmoothParams { mode: SmoothMode::Gaussian, radius: 5.0, ..Default::default() }), ModTarget::Camera);
    cam.range = Some((10, 200));
    scene.camera_motion.modifiers = vec![cam];
    scene.models[0].motion.modifiers[0].strength = 0.7;
    let saved = crate::project::save(&scene, &crate::effects::EffectGraph::empty(), &Default::default(), &Default::default(), None).unwrap_or_default();
    let back = crate::project::load(&saved).ok();
    let kept = back.as_ref().map(|p| p.models[0].modifiers == scene.models[0].motion.modifiers && p.camera_modifiers == scene.camera_motion.modifiers).unwrap_or(false);
    let mut old: serde_json::Value = serde_json::from_str(&saved).unwrap_or_default();
    if let Some(o) = old.as_object_mut() {
        o.remove("camera_modifiers");
        if let Some(ms) = o.get_mut("models").and_then(|m| m.as_array_mut()) {
            for m in ms {
                m.as_object_mut().map(|m| m.remove("modifiers"));
            }
        }
    }
    let old_ok = crate::project::load(&old.to_string()).map(|p| p.camera_modifiers.is_empty() && p.models.iter().all(|m| m.modifiers.is_empty())).unwrap_or(false);
    r.line(kept && old_ok, format!("9  save + reopen keeps the modifier stacks: {kept} · a project from before modifiers opens with none: {old_ok}"));
    r.fails
}
