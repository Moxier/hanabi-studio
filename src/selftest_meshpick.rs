//! Self-test of on-mesh bone picking on real models (part of `--selftest`): the surface near
//! a body part maps to the bone a person would pose (the CPU side of the GPU pick pass).

use crate::meshpick::PickRig;
use crate::model::ModelData;
use glam::Vec3;
use std::sync::Arc;

/// The bone that most strongly drives the vertex nearest to `p` (what the pick pass reports).
fn dominant_near(d: &ModelData, p: Vec3) -> Option<usize> {
    let v = d.vertices.iter().min_by(|a, b| a.pos.distance_squared(p).total_cmp(&b.pos.distance_squared(p)))?;
    let k = (0..4).max_by(|&a, &b| v.weights[a].total_cmp(&v.weights[b]))?;
    (v.bones[k] >= 0).then_some(v.bones[k] as usize)
}

pub fn run(models: &[(String, Arc<ModelData>)]) -> i32 {
    let std_rig: Vec<&(String, Arc<ModelData>)> = models
        .iter()
        .filter(|m| ["左腕", "左ひじ", "左手首", "頭", "上半身2", "左足ＩＫ", "左足首"].iter().all(|n| m.1.bone_index(n).is_some()))
        .collect();
    if std_rig.is_empty() {
        return 0;
    }
    println!("\n## On-mesh bone picking\n");
    let mut fails = 0;
    let mut checked = 0;
    for (name, d) in std_rig.iter().take(6) {
        let physics = crate::scene::physics_bone_flags(d);
        let ik_on = vec![true; d.bones.len()];
        let rig = PickRig::new(d, &physics, &ik_on);
        let b = |n: &str| d.bone_index(n).unwrap();
        let pos = |n: &str| d.bones[b(n)].position;
        let nm = |i: Option<usize>| i.map(|i| d.bones[i].name.clone()).unwrap_or_else(|| "—".into());
        let mut bad: Vec<String> = Vec::new();
        let check = |what: &str, got: Option<usize>, want: &[&str]| -> Option<String> {
            (!want.iter().any(|w| nm(got) == *w)).then(|| format!("{what} → {} (expected {})", nm(got), want.join(" or ")))
        };
        macro_rules! expect {
            ($($a:expr),*) => {
                if let Some(e) = check($($a),*) {
                    bad.push(e);
                }
            };
        }
        // the surface near a part
        let upper_arm = pos("左腕").lerp(pos("左ひじ"), 0.5);
        expect!("upper arm", dominant_near(d, upper_arm).and_then(|x| rig.target(x, true)), &["左腕"]);
        let head = pos("頭") + Vec3::Y * 1.2;
        expect!("head", dominant_near(d, head).and_then(|x| rig.target(x, true)), &["頭"]);
        // the bones themselves
        expect!("hand bone", rig.target(b("左手首"), true), &["左手首"]);
        expect!("chest bone", rig.target(b("上半身2"), true), &["上半身2"]);
        expect!("foot (Feet pick IK)", rig.target(b("左足首"), true), &["左足ＩＫ"]);
        expect!("foot (IK off)", rig.target(b("左足首"), false), &["左足首"]);
        if let Some(k) = d.bone_index("左ひざ") {
            expect!("knee (Feet pick IK)", rig.target(k, true), &["左足ＩＫ"]);
        }
        expect!("thigh", rig.target(b("左足"), true), &["左足"]);
        if let Some(k) = d.bone_index("左足首D") {
            expect!("foot helper 左足首D", rig.target(k, true), &["左足ＩＫ"]);
        }
        if let Some(k) = d.bone_index("左腕捩") {
            expect!("arm twist", rig.target(k, true), &["左腕"]);
        }
        // hair: a physics bone under the head picks the head or a posable hair root under it
        let head_i = b("頭");
        let under_head = |mut i: usize| {
            while d.bones[i].parent >= 0 {
                i = d.bones[i].parent as usize;
                if i == head_i {
                    return true;
                }
            }
            false
        };
        if let Some(h) = (0..d.bones.len()).find(|&i| physics[i] && under_head(i)) {
            let t = rig.target(h, true);
            let ok = t.is_some_and(|t| t == head_i || (under_head(t) && rig.posable(t)));
            if !ok {
                bad.push(format!("hair {} → {}", d.bones[h].name, nm(t)));
            }
        }
        expect!("Alt: parent of the hand", rig.parent_of(b("左手首")), &["左ひじ", "左手捩"]);
        // the hover tint covers the twist helpers of the arm too
        let mask = rig.region_mask(b("左腕"), true);
        let has = |i: usize| mask[i / 32] & (1 << (i % 32)) != 0;
        if !has(b("左腕")) {
            bad.push("the upper arm's tint misses the arm itself".into());
        }
        checked += 1;
        if bad.is_empty() {
            println!("ok    {name}: arm, head, hand, chest, feet → IK, hair, Alt parent");
        } else {
            println!("FAIL  {name}: {}", bad.join("; "));
            fails += 1;
        }
    }
    if checked == 0 {
        println!("FAIL  no model with a standard skeleton to check");
        fails += 1;
    }
    fails
}
