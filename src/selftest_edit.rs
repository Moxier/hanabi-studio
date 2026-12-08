//! Self-test (part of `--selftest`): the Edit-menu tools and the attach system, on the real
//! files in the test folder.

use crate::motion::Motion;
use std::path::PathBuf;

fn line(fails: &mut i32, ok: bool, what: String) {
    println!("{}  {what}", if ok { "ok  " } else { "FAIL" });
    if !ok {
        *fails += 1;
    }
}

/// Every frame of `a` and `b` plays the same (bones, expressions, camera, light).
fn same_playback(a: &Motion, b: &Motion) -> Option<String> {
    let end = a.max_frame().max(b.max_frame()) + 2;
    for f in 0..=end {
        let t = f as f32;
        for name in a.bones.keys() {
            let (x, y) = (a.eval_bone(name, t), b.eval_bone(name, t));
            let same = match (x, y) {
                (Some(x), Some(y)) => (x.0 - y.0).length() < 1e-5 && (x.1.dot(y.1).abs() - 1.0).abs() < 1e-5,
                (None, None) => true,
                _ => false,
            };
            if !same {
                return Some(format!("bone {name} at frame {f}"));
            }
        }
        for name in a.morphs.keys() {
            if a.eval_morph(name, t).map(|w| (w * 1e5).round()) != b.eval_morph(name, t).map(|w| (w * 1e5).round()) {
                return Some(format!("expression {name} at frame {f}"));
            }
        }
        let (x, y) = (a.eval_camera(t), b.eval_camera(t));
        if x.as_ref().map(|c| (c.target, c.rot, c.distance, c.fov)) != y.as_ref().map(|c| (c.target, c.rot, c.distance, c.fov)) {
            let close = match (&x, &y) {
                (Some(x), Some(y)) => (x.target - y.target).length() < 1e-4 && (x.rot - y.rot).length() < 1e-4 && (x.distance - y.distance).abs() < 1e-4 && (x.fov - y.fov).abs() < 1e-4,
                _ => false,
            };
            if !close {
                return Some(format!("camera at frame {f}"));
            }
        }
        if a.eval_light(t) != b.eval_light(t) {
            return Some(format!("light at frame {f}"));
        }
    }
    None
}

pub fn run(motions: &[(PathBuf, Motion)], root: &std::path::Path) -> i32 {
    let mut fails = 0;
    if motions.is_empty() {
        return 0;
    }
    println!("\n## Remove unchanged keys\n");
    let (mut total, mut gone) = (0usize, 0usize);
    for (p, m) in motions {
        let mut r = m.clone();
        let n = crate::tools::remove_unchanged_keys(&mut r, |_, _| true);
        total += m.key_count();
        gone += n;
        let diff = same_playback(m, &r);
        let short = p.strip_prefix(root).unwrap_or(p).display().to_string();
        let ok = diff.is_none() && r.key_count() + n == m.key_count();
        if n > 0 || !ok {
            line(&mut fails, ok, format!("{short}: removed {n} of {} keys · plays the same: {}", m.key_count(), diff.as_deref().map(|d| format!("no ({d})")).unwrap_or_else(|| "yes".into())));
        }
    }
    line(&mut fails, true, format!("{} motions · {gone} of {total} keys were unchanged", motions.len()));
    fails
}

fn far(a: glam::Mat4, b: glam::Mat4) -> f32 {
    (a.w_axis.truncate() - b.w_axis.truncate()).length() + (a.x_axis.truncate() - b.x_axis.truncate()).length() + (a.y_axis.truncate() - b.y_axis.truncate()).length()
}

/// Attach: a stand-in mic follows a dancer's right wrist with no lag, goes to a stand and back
/// without a jump; two dancers hold hands; a loop is refused.
pub fn run_attach(dancers: &[(String, std::sync::Arc<crate::model::ModelData>)], dances: &[(String, Motion)]) -> i32 {
    use crate::scene::Scene;
    let mut fails = 0;
    let Some((name, d)) = dancers.iter().find(|m| m.1.bone_index("右手首").is_some() && m.1.bone_index("左手首").is_some()) else { return 0 };
    let Some((dname, dance)) = dances.iter().max_by_key(|m| m.1.max_frame()) else { return 0 };
    println!("\n## Attach ({name}, {dname})\n");
    // the brief's frames 300 and 600 (a third and two thirds into a short dance)
    let len = dance.max_frame().clamp(90, 800);
    let (f1, f2) = if len >= 700 { (300, 600) } else { (len / 3, 2 * len / 3) };
    let mut scene = Scene::new();
    scene.models.clear();
    scene.stage.physics = false;
    let a = scene.add_model((**d).clone());
    scene.models[a].motion = dance.clone();
    let mic = scene.add_model(crate::demo::mannequin());
    let (aid, hand) = (scene.models[a].id, d.bone_index("右手首").unwrap());
    scene.frame = 0.0;
    scene.evaluate();
    let ok = scene.key_attach(mic, None, Some((aid, hand))).is_ok();
    let (mut lag, mut drift, mut rel_drift, mut jump1, mut jump2) = (0f32, 0f32, 0f32, 0f32, 0f32);
    let mut stand = glam::Mat4::IDENTITY;
    let mut rel0: Option<glam::Mat4> = None;
    let hand_now = |s: &Scene| s.models[a].world * s.models[a].skel.states[hand].global;
    for f in 0..=len {
        scene.frame = f as f32;
        scene.evaluate();
        if f == f1 || f == f2 {
            let before = scene.models[mic].world;
            let to = if f == f1 { None } else { Some((aid, hand)) };
            let _ = scene.key_attach(mic, None, to);
            scene.evaluate();
            let j = far(before, scene.models[mic].world);
            if f == f1 {
                jump1 = j;
                stand = scene.models[mic].world;
            } else {
                jump2 = j;
            }
        }
        let w = scene.models[mic].world;
        if f < f1 {
            lag = lag.max(far(w, hand_now(&scene)));
        } else if f < f2 {
            drift = drift.max(far(w, stand));
        } else {
            let rel = hand_now(&scene).inverse() * w;
            let r0 = *rel0.get_or_insert(rel);
            rel_drift = rel_drift.max(far(rel, r0));
        }
    }
    line(&mut fails, ok && lag < 1e-3, format!("on the right wrist (右手首) frames 0–{}: follows with no lag (off by {lag:.5})", f1 - 1));
    line(&mut fails, jump1 < 1e-3 && drift < 1e-3, format!("frame {f1}: to a stand (the world) without a jump ({jump1:.5}), then stays put ({drift:.5})"));
    line(&mut fails, jump2 < 1e-3 && rel_drift < 1e-3, format!("frame {f2}: back on the hand without a jump ({jump2:.5}), then follows it ({rel_drift:.5})"));

    // two dancers hold hands: A's left wrist on B's right wrist
    let mut scene = Scene::new();
    scene.models.clear();
    scene.stage.physics = false;
    let a = scene.add_model((**d).clone());
    let b = scene.add_model((**d).clone());
    scene.models[a].motion = dance.clone();
    let other = dances.iter().find(|m| m.0 != *dname && m.1.bones.contains_key("右手首")).map(|m| m.1.clone()).unwrap_or_else(|| dance.clone());
    scene.models[b].motion = other;
    let (lw, rw) = (d.bone_index("左手首").unwrap(), d.bone_index("右手首").unwrap());
    let (aid, bid) = (scene.models[a].id, scene.models[b].id);
    scene.frame = 0.0;
    scene.evaluate();
    let ok = scene.key_attach(a, Some(lw), Some((bid, rw))).is_ok();
    let mut rel0: Option<glam::Mat4> = None;
    let mut held = 0f32;
    for f in 0..=len.min(600) {
        scene.frame = f as f32;
        scene.evaluate();
        let ga = scene.models[a].world * scene.models[a].skel.states[lw].global;
        let gb = scene.models[b].world * scene.models[b].skel.states[rw].global;
        let rel = gb.inverse() * ga;
        let r0 = *rel0.get_or_insert(rel);
        // the wrist's own keyed turn changes the relation; its position must stay
        held = held.max((rel.w_axis.truncate() - r0.w_axis.truncate()).length());
    }
    line(&mut fails, ok && held < 1e-3, format!("A's 左手首 holds B's 右手首 while both dance ({} frames, off by {held:.5})", len.min(600)));
    let refused = scene.attach_check(b, Some((aid, lw))).is_err() && scene.key_attach(b, None, Some((aid, 0))).is_err();
    line(&mut fails, refused, "B → A after A → B is refused (a loop)".into());
    fails
}
