//! Self-test of depth-of-field focus on a real dance with its MMD camera (part of `--selftest`).

use crate::effects::{Node, NodeKind, PVal};
use crate::focus::{depth_of, focus_distance, focus_bone, focus_model, target_at, Dof, FocusMode};
use crate::model::ModelData;
use crate::motion::{CameraKey, Curve, Motion};
use crate::scene::Scene;
use glam::Vec3;
use std::path::Path;
use std::sync::Arc;

fn line(fails: &mut i32, ok: bool, text: String) {
    println!("{}  {text}", if ok { "ok  " } else { "FAIL" });
    if !ok {
        *fails += 1;
    }
}

fn dof_node(mode: usize, lens_from_camera: bool, zone: f32, pull: f32) -> Node {
    let mut n = Node::new(1, NodeKind::DepthOfField, [0.0, 0.0]);
    n.set("Focus on", PVal::I(mode));
    n.set("Lens", PVal::I(if lens_from_camera { 0 } else { 1 }));
    n.set("Sharp zone", PVal::F(zone));
    n.set("Focus pull", PVal::F(pull));
    n
}

/// Blur size per unit of defocus, as the renderer works it out (pixels at 1080 lines).
fn blur_k(d: &Dof, fov: f32, focus: f32) -> f32 {
    let f = d.focal_mm(fov) / 80.0;
    let aperture = f / d.fstop.max(0.5);
    aperture * f / (focus - f).max(0.05) / (24.0 / 80.0) * 1080.0 * 0.5
}

fn read_motion(p: &Path) -> Option<Motion> {
    crate::formats::vmd::read(&std::fs::read(p).ok()?).ok()
}

pub fn run(root: &Path, dancers: &[(String, Arc<ModelData>)]) -> i32 {
    let mut fails = 0;
    let (Some(dance), Some(cam)) = (read_motion(&root.join("motions/EYES/Motion-EYE.vmd")), read_motion(&root.join("motions/EYES/CAM-EYE.vmd"))) else {
        return 0;
    };
    let Some((dname, data)) = dancers.iter().find(|d| d.1.bone_index("頭").is_some()) else { return 0 };
    println!("\n## Depth of field focus\n");
    println!("      model “{dname}” · dance motions/EYES/Motion-EYE.vmd with its camera CAM-EYE.vmd ({} keys)", cam.camera.len());
    let mut scene = Scene::new();
    scene.models.clear();
    let i = scene.add_model((**data).clone());
    let mut mo = dance.clone();
    mo.fit_to_model(data);
    scene.models[i].motion = mo;
    scene.camera_motion = cam.clone();
    scene.camera_follows_motion = true;
    scene.stage.physics = false;
    let end = scene.camera_motion.max_frame().min(scene.models[0].motion.max_frame());
    scene.play_end = end;

    // 1. "Model" keeps the face sharp; the camera target often isn't on the character.
    let model = Dof::of(&dof_node(0, true, 4.0, 0.0));
    let target = Dof::of(&dof_node(1, true, 4.0, 0.0));
    let (mut n, mut sharp_model, mut sharp_target, mut worst_target) = (0, 0, 0, 0.0f32);
    for f in (0..end).step_by(3) {
        scene.frame = f as f32;
        scene.evaluate();
        let view = scene.camera.view();
        let m = focus_model(&scene, 0).unwrap();
        let head = depth_of(&view, m.bone_world(focus_bone(m, 0)).w_axis.truncate());
        if head <= 0.5 {
            continue; // head behind the camera: not in the picture
        }
        n += 1;
        let fm = focus_distance(&scene, &model, &view);
        let ft = focus_distance(&scene, &target, &view);
        sharp_model += ((head - fm).abs() <= 2.0) as i32;
        sharp_target += ((head - ft).abs() <= 2.0) as i32;
        worst_target = worst_target.max((head - ft).abs());
    }
    line(
        &mut fails,
        n > 0 && sharp_model == n,
        format!("1  face sharp in “Model” at {sharp_model}/{n} frames · “Camera target” only {sharp_target}/{n} (misses the face by up to {worst_target:.0} units)"),
    );

    // 2. An animated zoom changes the blur with "Lens: From camera", not with Manual.
    let fovs: Vec<f32> = cam.camera.iter().map(|k| k.fov).collect();
    let (lo, hi) = (fovs.iter().cloned().fold(f32::MAX, f32::min), fovs.iter().cloned().fold(0.0f32, f32::max));
    let manual = Dof::of(&dof_node(0, false, 4.0, 0.0));
    let (kc_lo, kc_hi) = (blur_k(&model, hi, 40.0), blur_k(&model, lo, 40.0));
    let (km_lo, km_hi) = (blur_k(&manual, hi, 40.0), blur_k(&manual, lo, 40.0));
    line(
        &mut fails,
        hi > lo && kc_hi > kc_lo * 1.05 && (km_hi - km_lo).abs() < 1e-4,
        format!("2  camera FOV {lo:.0}°–{hi:.0}°: From camera {:.0}–{:.0} mm, blur ×{:.1} · Manual stays ×1.0", crate::focus::focal_from_fov(hi), crate::focus::focal_from_fov(lo), kc_hi / kc_lo.max(1e-6)),
    );

    // 3. Focus pull 10 snaps at camera cuts (real camera: every shot start; plus a made-up cut).
    let pulled = Dof::of(&dof_node(1, true, 4.0, 10.0));
    let starts = crate::modifiers::shot_starts(&crate::keyfit::camera_cuts(&scene.camera_motion.camera));
    let mut snaps = 0;
    for &s in &starts {
        scene.frame = s as f32;
        scene.evaluate();
        let got = focus_distance(&scene, &pulled, &scene.camera.view());
        snaps += ((got - target_at(&scene, &pulled, s as u32)).abs() < 1e-3) as usize;
    }
    let key = |frame: u32, d: f32| CameraKey { frame, target: Vec3::new(0.0, 10.0, 0.0), rot: Vec3::ZERO, distance: -d, fov: 30.0, ortho: false, curves: [Curve::LINEAR; 6] };
    let mut syn = Scene::new();
    syn.models.clear();
    syn.camera_motion.camera = vec![key(0, 30.0), key(100, 30.0), key(101, 80.0), key(150, 80.0), key(200, 30.0), key(260, 30.0)];
    syn.camera_follows_motion = true;
    let at = |s: &mut Scene, f: f32| {
        s.frame = f;
        s.evaluate();
        focus_distance(s, &pulled, &s.camera.view())
    };
    let (before, after) = (at(&mut syn, 100.0), at(&mut syn, 101.0));
    let lag = at(&mut syn, 200.0); // a slow move (150–200), not a cut: the pull lags behind
    line(
        &mut fails,
        snaps == starts.len() && (before - 30.0).abs() < 1e-3 && (after - 80.0).abs() < 1e-3 && lag > 30.5,
        format!("3  focus pull 10: snaps at all {} cuts of the real camera · made-up cut 30 → {after:.1} in one frame · a slow move is followed with lag ({lag:.1} vs 30)", starts.len()),
    );

    // 4. Old projects: Auto focus on → Camera target, with the old lens and no sharp zone.
    let mut old = Node::new(1, NodeKind::DepthOfField, [0.0, 0.0]);
    old.values = vec![PVal::B(true), PVal::F(42.0), PVal::F(2.0), PVal::F(85.0), PVal::I(1), PVal::F(1.5), PVal::F(18.0)];
    old.upgrade();
    let od = Dof::of(&old);
    scene.frame = 300.0;
    scene.evaluate();
    let focus_new = focus_distance(&scene, &od, &scene.camera.view());
    let focus_old = scene.camera.distance.abs().max(1.0);
    let k_old = {
        let f = 85.0 / 80.0;
        (f / 2.0) * f / (focus_old - f).max(0.05) / (24.0 / 80.0) * 1080.0 * 0.5
    };
    let same = od.mode == FocusMode::CameraTarget && !od.lens_from_camera && od.sharp_zone == 0.0 && od.pull == 0.0 && focus_new == focus_old && (blur_k(&od, scene.camera.fov, focus_new) - k_old).abs() < 1e-4;
    let mut off = Node::new(1, NodeKind::DepthOfField, [0.0, 0.0]);
    off.values = vec![PVal::B(false), PVal::F(42.0), PVal::F(2.0), PVal::F(85.0), PVal::I(1), PVal::F(1.5), PVal::F(18.0)];
    off.upgrade();
    let fixed = Dof::of(&off).mode == FocusMode::Fixed;
    line(&mut fails, same && fixed, format!("4  old project: Auto focus on → Camera target with the same focus and blur: {same} · off → Fixed distance: {fixed}"));

    // 5. The same frame gives the same focus however it is reached (render = viewport).
    let frames: Vec<u32> = (0..end.min(900)).step_by(7).collect();
    let mut forward = Vec::new();
    for &f in &frames {
        scene.frame = f as f32;
        scene.evaluate();
        forward.push(focus_distance(&scene, &pulled, &scene.camera.view()));
    }
    let mut same_order = true;
    for (k, &f) in frames.iter().enumerate().rev() {
        scene.frame = f as f32;
        scene.evaluate();
        same_order &= focus_distance(&scene, &pulled, &scene.camera.view()) == forward[k];
    }
    line(&mut fails, same_order, format!("5  focus from the frame number only: {} frames played backwards give the same focus: {same_order}", frames.len()));
    fails
}
