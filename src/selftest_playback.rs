//! Self-test (part of `--selftest`): unregistered edits don't freeze anything during playback.
//! A bone, an expression and the camera are changed without keying, playback starts, and ten
//! frames later all three follow their keys again. Edits made while playing are dropped when
//! playback loops back to the start.

use crate::model::ModelData;
use crate::motion::{BoneKey, CameraKey, Curve, MorphKey, Motion};
use crate::scene::{CameraState, Scene};
use glam::{Quat, Vec3};
use std::sync::Arc;

pub fn run(models: &[(String, Arc<ModelData>)]) -> i32 {
    let Some((name, d)) = models.iter().find(|m| m.1.bone_index("左腕").is_some() && m.1.morph_index("まばたき").is_some()) else {
        return 0;
    };
    println!("\n## Unkeyed edits and playback\n");
    let mut fails = 0;
    let mut line = |ok: bool, what: String| {
        println!("{}  {what}", if ok { "ok  " } else { "FAIL" });
        if !ok {
            fails += 1;
        }
    };
    let mut scene = Scene::new();
    scene.models.clear();
    scene.stage.physics = false;
    let i = scene.add_model((**d).clone());
    let arm = d.bone_index("左腕").unwrap();
    let blink = d.morph_index("まばたき").unwrap();
    let mut m = Motion::default();
    for (f, a) in [(0, 0.0), (30, 0.9)] {
        m.set_bone_key("左腕", BoneKey { frame: f, pos: Vec3::ZERO, rot: Quat::from_rotation_z(a), curves: [Curve::LINEAR; 4] });
        m.set_morph_key("まばたき", MorphKey { frame: f, weight: f as f32 / 30.0 });
    }
    scene.models[i].motion = m;
    let mut cam = Motion::default();
    for (f, dist) in [(0, -40.0), (30, -70.0)] {
        cam.set_camera_key(CameraKey { frame: f, target: Vec3::new(0.0, 10.0, 0.0), rot: Vec3::ZERO, distance: dist, fov: 30.0, ortho: false, curves: [Curve::LINEAR; 6] });
    }
    scene.camera_motion = cam;
    scene.camera_follows_motion = true;
    scene.play_start = 0;
    scene.play_end = 100;
    scene.loop_play = false;
    scene.set_frame(0.0);
    scene.evaluate();
    // unregistered edits at frame 0
    let odd = Quat::from_rotation_x(1.2);
    scene.models[i].pose_edit.insert(arm, (Vec3::ZERO, odd));
    scene.models[i].morph_edit.insert(blink, 0.5);
    scene.camera = CameraState { distance: -99.0, ..CameraState::default() };
    scene.camera_edited = true;
    scene.evaluate();
    let held = scene.models[i].bone_pose(arm).1.angle_between(odd) < 1e-3 && (scene.models[i].morph_weights[blink] - 0.5).abs() < 1e-3 && (scene.camera.distance + 99.0).abs() < 1e-3;
    line(held, format!("{name}: the edits show while paused (arm, まばたき, camera)"));
    let dropped = scene.start_playback();
    let step = 1.0 / scene.fps.max(1.0);
    for _ in 0..10 {
        scene.update(step);
    }
    let f = scene.frame;
    let (rot, w, dist) = (scene.models[i].bone_pose(arm).1, scene.models[i].morph_weights[blink], scene.camera.distance);
    // what the keys alone give at this frame
    scene.discard_unkeyed();
    scene.evaluate();
    let (rot_k, w_k, dist_k) = (scene.models[i].bone_pose(arm).1, scene.models[i].morph_weights[blink], scene.camera.distance);
    let moving = (f - 10.0).abs() < 0.6 && (w_k - f / 30.0).abs() < 0.05;
    line(dropped && moving, format!("playback started (edits reported as discarded) and reached frame {f:.1}"));
    line(rot.angle_between(rot_k).to_degrees() < 0.5 && rot.angle_between(odd) > 0.1, format!("左腕 follows its keys ({:.1}° from the keyed pose)", rot.angle_between(rot_k).to_degrees()));
    line((w - w_k).abs() < 1e-3, format!("まばたき follows its keys ({w:.3}, keys say {w_k:.3})"));
    line((dist - dist_k).abs() < 1e-3 && (dist + 99.0).abs() > 1.0, format!("the camera follows its keys (distance {dist:.2}, keys say {dist_k:.2})"));
    // edits made while playing don't survive looping back to the start
    scene.loop_play = true;
    scene.models[i].pose_edit.insert(arm, (Vec3::ZERO, odd));
    scene.camera_edited = true;
    scene.frame = scene.play_end as f32 - 0.1;
    scene.update(step * 3.0);
    line(!scene.has_unkeyed() && scene.frame < 5.0, format!("looping back to the start drops edits made while playing (frame {:.1})", scene.frame));
    scene.playing = false;
    fails
}

/// Fast scrubbing: the time to evaluate the scene per UI frame while the playhead jumps 10
/// frames at a time across 300 frames of a dance, with physics, the old way (reset and settle
/// on every jump) and while scrubbing (reset only), for 1 and 2 models; then letting go settles
/// once. Target: under 20 ms (50 fps) while scrubbing.
pub fn run_scrub(dancers: &[(String, Arc<ModelData>)], dances: &[(String, Motion)]) -> i32 {
    let Some((dance, mo)) = dances.first() else { return 0 };
    if dancers.is_empty() {
        return 0;
    }
    println!("\n## Scrubbing with physics\n");
    let mut fails = 0;
    for n in 1..=dancers.len().min(2) {
        let mut scene = Scene::new();
        scene.models.clear();
        scene.stage.physics = true;
        for (_, d) in &dancers[..n] {
            let i = scene.add_model((**d).clone());
            scene.models[i].motion = mo.clone();
        }
        let mut pass = |scene: &mut Scene, scrubbing: bool| -> f64 {
            scene.set_scrubbing(scrubbing);
            let t = std::time::Instant::now();
            let mut k = 0;
            for f in (10..=300).step_by(10) {
                scene.set_frame(f as f32);
                scene.evaluate();
                k += 1;
            }
            t.elapsed().as_secs_f64() * 1000.0 / k as f64
        };
        scene.set_frame(0.0);
        scene.evaluate();
        let old = pass(&mut scene, false);
        scene.set_frame(0.0);
        scene.evaluate();
        let new = pass(&mut scene, true);
        // letting go: one settle at the final frame, then the usual small steps
        let t = std::time::Instant::now();
        scene.set_scrubbing(false);
        scene.evaluate();
        let settle = t.elapsed().as_secs_f64() * 1000.0;
        let t = std::time::Instant::now();
        scene.evaluate();
        let after = t.elapsed().as_secs_f64() * 1000.0;
        let ok = new < 20.0 && settle > after * 3.0;
        let names: Vec<&str> = dancers[..n].iter().map(|d| d.0.rsplit('/').next().unwrap_or(&d.0)).collect();
        println!(
            "{}  {} model(s) ({}) + {dance}, 10-frame jumps over 300 frames: {old:.1} ms per frame before (reset + settle each jump) → {new:.1} ms while scrubbing (target under 20 ms); letting go settles once ({settle:.1} ms, the next frame {after:.1} ms)",
            if ok { "ok  " } else { "FAIL" },
            n,
            names.join(", ")
        );
        fails += (!ok) as i32;
    }
    fails
}
