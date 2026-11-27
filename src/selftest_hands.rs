//! Self-test of the hand helpers on real models (part of `--selftest`).

use crate::hands::{HandPose, HandRig};
use crate::model::ModelData;
use crate::scene::ModelInstance;
use glam::Vec3;
use std::sync::Arc;

/// World positions of every bone with these local rotations (no keys, no physics).
fn posed(m: &mut ModelInstance, rots: &[(usize, glam::Quat)]) -> Vec<Vec3> {
    let d = m.data.clone();
    m.skel.reset_anim();
    for &(b, q) in rots {
        m.skel.states[b].anim_rot = q;
    }
    m.skel.update(&d, false);
    m.skel.update(&d, true);
    m.skel.states.iter().map(|s| s.global.w_axis.truncate()).collect()
}

pub fn run(models: &[(String, Arc<ModelData>)]) -> i32 {
    let with_hands: Vec<&(String, Arc<ModelData>)> = models.iter().filter(|m| HandRig::find(&m.1, true).is_some() && HandRig::find(&m.1, false).is_some()).collect();
    if with_hands.is_empty() {
        return 0;
    }
    println!("\n## Hands\n");
    let mut fails = 0;
    let mut closed_ok = 0;
    for (name, data) in with_hands.iter().take(6) {
        let mut m = ModelInstance::new(0, (**data).clone());
        let (l, r) = (HandRig::find(data, true).unwrap(), HandRig::find(data, false).unwrap());
        let rest = posed(&mut m, &[]);
        let fist = posed(&mut m, &HandPose::fist(1.0).rotations(&l));
        // a little curl shows which way each joint turns: it must start toward the palm
        let small = posed(&mut m, &HandPose::fist(0.2).rotations(&l));
        // every finger closes toward the palm (−normal), no joint bends backwards, tips come nearer the wrist
        let palm = -l.spread_axis;
        let mut bad: Vec<String> = Vec::new();
        for f in 0..5 {
            let j = &l.fingers[f];
            if j.len() < 2 {
                continue;
            }
            for w in j.windows(2) {
                let before = (rest[w[1]] - rest[w[0]]).normalize_or_zero();
                let after = (small[w[1]] - small[w[0]]).normalize_or_zero();
                if f > 0 && after.dot(palm) <= before.dot(palm) {
                    bad.push(format!("{} joint", crate::hands::FINGERS[f]));
                }
            }
            if let (Some(&tip), Some(wr)) = (j.last(), l.wrist) {
                if f > 0 && (fist[tip] - fist[wr]).length() >= (rest[tip] - rest[wr]).length() {
                    bad.push(format!("{} tip", crate::hands::FINGERS[f]));
                }
            }
        }
        // the right hand with the same amounts mirrors the left (x → −x)
        let fist_r = posed(&mut m, &HandPose::fist(1.0).rotations(&r));
        let mut worst = 0.0f32;
        let mut size = 0.0f32;
        for f in 0..5 {
            for (a, b) in l.fingers[f].iter().zip(&r.fingers[f]) {
                let mirrored = fist[*a] * Vec3::new(-1.0, 1.0, 1.0);
                worst = worst.max((mirrored - fist_r[*b]).length());
                if let Some(wr) = l.wrist {
                    size = size.max((rest[*a] - rest[wr]).length());
                }
            }
        }
        let mirror_ok = worst <= size.max(0.1) * 0.08;
        let ok = bad.is_empty() && mirror_ok;
        closed_ok += ok as i32;
        println!(
            "{}  {name}: fist 100% closes the left hand{} · right hand mirrors it within {worst:.2} (hand size {size:.1})",
            if ok { "ok  " } else { "FAIL" },
            if bad.is_empty() { " with no finger bending backwards".to_string() } else { format!(" — wrong: {}", bad.join(", ")) }
        );
        if !ok {
            fails += 1;
        }
    }
    if closed_ok < 3 {
        println!("FAIL  only {closed_ok} model(s) checked fine (3 needed)");
        fails += 1;
    }
    fails
}

