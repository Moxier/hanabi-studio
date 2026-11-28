//! Self-test of physics parts in people's terms (part of `--selftest`): chains with friendly
//! names on real models, search by friendly and original names, the feel sliders (exactly
//! back at 0), collision group names, and picking a part with a ray.

use crate::model::ModelData;
use crate::physparts::{apply_feel, group_names, Category, Chains, Fade, Feel};
use std::collections::BTreeSet;
use std::sync::Arc;

pub fn run(models: &[(String, Arc<ModelData>)]) -> i32 {
    let with: Vec<&(String, Arc<ModelData>)> = models.iter().filter(|m| m.1.rigid_bodies.len() >= 20 && !m.1.joints.is_empty()).collect();
    if with.is_empty() {
        return 0;
    }
    println!("\n## Physics parts: chains, names, feel\n");
    let mut fails = 0;
    let mut hair_lr = 0;
    let mut skirts = 0;
    for (name, d) in with.iter().take(8) {
        let ch = Chains::build(d);
        let mut cats: Vec<String> = Vec::new();
        for c in Category::ALL {
            let list: Vec<String> = ch.chains.iter().filter(|x| x.category == c).map(|x| format!("{} ({}) · {}", x.name, x.original, x.parts().len())).collect();
            if c == Category::Body {
                cats.push(format!("Body: {} shapes", ch.body.len()));
            } else if !list.is_empty() {
                cats.push(format!("{}: {}", c.label(), list.join(", ")));
            }
        }
        // every part is somewhere, once
        let placed = ch.place.iter().filter(|p| p.is_some()).count() + ch.body.len();
        let ok = placed == d.rigid_bodies.len();
        if ch.chains.iter().any(|c| c.name.starts_with("Hair L")) && ch.chains.iter().any(|c| c.name.starts_with("Hair R")) {
            hair_lr += 1;
        }
        // search finds the skirt by both names
        let find = |q: &str| ch.chains.iter().any(|c| c.name.to_lowercase().contains(&q.to_lowercase()) || c.original.contains(q));
        if ch.chains.iter().any(|c| c.category == Category::Skirt) {
            skirts += 1;
            if !(find("skirt") && (find("スカート") || find("裾") || !ch.chains.iter().any(|c| c.original.contains("スカート")))) {
                println!("FAIL  {name}: search doesn't find the skirt by both names");
                fails += 1;
            }
        }
        // feel: a change moves every part of the chain, fading root → tip; 0 is exact
        let mut feel_ok = true;
        if let Some(c) = ch.chains.iter().filter(|c| c.parts().len() >= 3).max_by_key(|c| (c.category == Category::Hair, c.parts().len())) {
            let parts: BTreeSet<usize> = c.parts().into_iter().collect();
            let base = (&d.rigid_bodies[..], &d.joints[..]);
            let f = Feel { stiffness: 0.5, ..Default::default() };
            let (_, js) = apply_feel(base, &ch, &parts, &f);
            let changed = js.iter().filter(|(k, j)| *j != d.joints[*k]).count();
            let fade = Feel { fade: Fade::RootToTip, ..f };
            let (_, jf) = apply_feel(base, &ch, &parts, &fade);
            let (_, zero) = apply_feel(base, &ch, &parts, &Feel::default());
            let exact = zero.iter().all(|(k, j)| *j == d.joints[*k]);
            let w = Feel { weight: 0.5, ..Default::default() };
            let (bs, _) = apply_feel(base, &ch, &parts, &w);
            let all_heavier = bs.iter().all(|(i, b)| b.mass > d.rigid_bodies[*i].mass);
            // the fade: the root changes more than the tip
            let root = c.subs[0].parts[0];
            let tip = *c.subs[0].parts.last().unwrap();
            let spring = |js: &[(usize, crate::model::Joint)], part: usize| js.iter().find(|(k, _)| d.joints[*k].b == part as i32).map(|(_, j)| j.spring_ang.length());
            let fades = match (spring(&jf, root), spring(&jf, tip), spring(&js, root), spring(&js, tip)) {
                (Some(r), Some(t), Some(r0), Some(t0)) if r0 > 0.0 && t0 > 0.0 => r / r0 > t / t0 + 1e-3,
                _ => true,
            };
            feel_ok = (changed > 0 || js.iter().all(|(_, j)| j.spring_ang.length() == 0.0)) && exact && all_heavier && fades;
            if !feel_ok {
                println!("FAIL  {name}: feel on {}: {changed} joint(s) changed, exact at 0: {exact}, all heavier: {all_heavier}, fades: {fades}", c.name);
            }
        }
        // Fix clipping on the skirt: it and the body groups collide both ways afterwards
        if let Some(sk) = ch.chains.iter().find(|c| c.category == Category::Skirt) {
            let parts = sk.parts();
            let names = group_names(d, &ch);
            match crate::physparts::fix_clipping_changes(d, &ch, &parts) {
                Some(changes) => {
                    let mut bodies = d.rigid_bodies.clone();
                    for (i, b) in changes {
                        bodies[i] = b;
                    }
                    let body_groups: Vec<usize> = crate::physparts::used_groups(d).into_iter().filter(|&g| names[g].starts_with("Body")).collect();
                    let collides = |a: &crate::model::RigidBody, b: &crate::model::RigidBody| a.mask & (1 << b.group) != 0 && b.mask & (1 << a.group) != 0;
                    let ok = parts.iter().all(|&p| bodies.iter().filter(|b| body_groups.contains(&(b.group as usize))).all(|b| collides(&bodies[p], b)));
                    if !ok {
                        println!("FAIL  {name}: Fix clipping left the skirt going through the body");
                        fails += 1;
                    }
                }
                None => println!("note  {name}: no body collision group to fix clipping against"),
            }
        }
        let groups = group_names(d, &ch);
        let used = crate::physparts::used_groups(d);
        let gnames: Vec<String> = used.iter().map(|&g| groups[g].clone()).collect();
        if ok && feel_ok {
            println!("ok    {name}: {} chains · {} · groups: {}", ch.chains.len(), cats.join(" · "), gnames.join(", "));
        } else {
            if !ok {
                println!("FAIL  {name}: {placed} of {} parts placed", d.rigid_bodies.len());
            }
            fails += 1;
        }
    }
    // picking: a ray from behind the model at 左髪6 hits a part of the Hair L chain
    if let Some((name, d)) = with.iter().find(|m| m.1.rigid_bodies.iter().any(|r| r.name == "左髪6")) {
        let inst = crate::scene::ModelInstance::new(0, (**d).clone());
        let ch = Chains::build(d);
        let target = d.rigid_bodies.iter().position(|r| r.name == "左髪6").unwrap();
        match crate::physics::Physics::new(d, &inst.skel) {
            Some(ph) => {
                let shapes = ph.debug_shapes(d);
                let at = shapes.iter().find(|s| s.0 == target).map(|s| s.1.w_axis.truncate()).unwrap_or_default();
                let o = at + glam::Vec3::new(0.0, 0.0, 40.0);
                let dir = glam::Vec3::new(0.0, 0.0, -1.0);
                let hit = shapes.iter().filter_map(|(i, t, sh, sz, _)| crate::physparts::ray_shape(o, dir, t, *sh, *sz).map(|x| (x, *i))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1);
                let in_hair_l = hit.and_then(|h| ch.place[h]).is_some_and(|(c, ..)| ch.chains[c].name.starts_with("Hair L"));
                let label = hit.map(|h| ch.part_label(d, h)).unwrap_or_else(|| "nothing".into());
                println!("{}  {name}: a click on the left twin-tail picks {label}", if in_hair_l { "ok  " } else { "FAIL" });
                if !in_hair_l {
                    fails += 1;
                }
            }
            None => {
                println!("FAIL  {name}: no physics to pick from");
                fails += 1;
            }
        }
    }
    if hair_lr == 0 || skirts == 0 {
        println!("FAIL  no model with Hair L / Hair R ({hair_lr}) and a Skirt ({skirts}) chain");
        fails += 1;
    }
    fails
}
