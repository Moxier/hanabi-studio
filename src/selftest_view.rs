//! Self-test of where the view's "model" follow point sits on real models (part of
//! `--selftest`): around the body's middle (hips / waist), not at the feet, the head or the
//! world's centre.

use crate::model::ModelData;
use std::sync::Arc;

pub fn run(models: &[(String, Arc<ModelData>)]) -> i32 {
    let people: Vec<&(String, Arc<ModelData>)> = models.iter().filter(|m| m.1.bone_index("上半身").is_some() && m.1.bone_index("頭").is_some()).collect();
    if people.is_empty() {
        return 0;
    }
    println!("\n## View follow: where \"model\" is\n");
    let mut fails = 0;
    for (name, d) in people.iter().take(8) {
        let mut m = crate::scene::ModelInstance::new(0, (**d).clone());
        let dd = m.data.clone();
        m.skel.update(&dd, false);
        m.skel.update(&dd, true);
        let Some(p) = crate::viewpreset::model_point(&m) else {
            println!("FAIL  {name}: no follow point");
            fails += 1;
            continue;
        };
        let head = m.bone_world(d.bone_index("頭").unwrap()).w_axis.truncate();
        let floor = (0..d.bones.len()).map(|b| m.bone_world(b).w_axis.y).fold(f32::MAX, f32::min);
        let h = (p.y - floor) / (head.y - floor).max(1e-3);
        let nearest = (0..d.bones.len()).filter(|&b| !m.physics_bones[b]).min_by(|&a, &b| m.bone_world(a).w_axis.truncate().distance(p).total_cmp(&m.bone_world(b).w_axis.truncate().distance(p))).map(|b| d.bones[b].name.clone()).unwrap_or_default();
        let ok = (0.3..=0.75).contains(&h) && p.x.abs() < 3.0;
        println!("{}  {name}: at {:.0}% of the height to the head, nearest bone {nearest}", if ok { "ok  " } else { "FAIL" }, h * 100.0);
        if !ok {
            fails += 1;
        }
    }
    fails
}
