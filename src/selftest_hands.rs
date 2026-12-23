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


/// A hand pose loaded from a real motion: touching Index Curl writes only the index joints, the
/// other finger bones stay bit-identical, and the index keeps what the tool doesn't model.
pub fn run_vmd(dancers: &[(String, Arc<ModelData>)], dances: &[(String, crate::motion::Motion)]) -> i32 {
    use crate::hands::HandEdit;
    // the first dancer with a left hand and a dance that bends its index finger
    let found = dancers.iter().filter_map(|(n, d)| Some((n, d, HandRig::find(d, true)?))).find_map(|(n, d, rig)| {
        let idx = d.bones[*rig.fingers[1].get(1)?].name.clone();
        dances.iter().find_map(|(dn, m)| {
            let k = m.bones.get(&idx)?.iter().max_by(|a, b| a.rot.w.abs().total_cmp(&b.rot.w.abs()).reverse())?;
            (k.rot.w.abs() < 0.995).then(|| (n, d, rig.clone(), dn, m, k.frame))
        })
    });
    let Some((name, d, rig, dance, m, frame)) = found else {
        println!("note  hands from a motion: no dancer + dance with a bent index finger to check");
        return 0;
    };
    let mut now: std::collections::HashMap<usize, glam::Quat> = rig.all_bones().into_iter().map(|b| (b, m.eval_bone(&d.bones[b].name, frame as f32).map(|k| k.1).unwrap_or_default())).collect();
    let before = now.clone();
    let cur = HandPose::read(&rig, |b| now[&b]);
    let mut new = cur;
    new.curl[1] = if cur.curl[1] > 0.5 { cur.curl[1] - 0.1 } else { cur.curl[1] + 0.1 };
    let out = HandEdit::Finger(1).rotations(&rig, &cur, &new, |b| now[&b]);
    let only_index = out.iter().map(|w| w.0).collect::<Vec<_>>() == rig.fingers[1];
    for &(b, q) in &out {
        now.insert(b, q);
    }
    let others: Vec<usize> = rig.all_bones().into_iter().filter(|b| !rig.fingers[1].contains(b)).collect();
    let same = others.iter().all(|b| now[b].to_array().map(f32::to_bits) == before[b].to_array().map(f32::to_bits));
    let kept = cur.finger_rotations(&rig, 1).into_iter().zip(new.finger_rotations(&rig, 1)).all(|((b, was), (_, will))| (was.inverse() * before[&b]).angle_between(will.inverse() * now[&b]) < 1e-3);
    let ok = only_index && same && kept;
    println!(
        "{}  {name} + {dance} frame {frame}: Index Curl {:.0}→{:.0} % writes only the index ({only_index}) · other {} finger bones bit-identical ({same}) · index keeps its unmodelled turn ({kept})",
        if ok { "ok  " } else { "FAIL" },
        cur.curl[1] * 100.0,
        new.curl[1] * 100.0,
        others.len()
    );
    (!ok) as i32
}
