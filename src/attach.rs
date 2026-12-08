//! One attach system for props and models (like MMD's outside parent): any object, or one bone
//! of a model, can follow a bone of another model, and change what it follows over time with
//! step keys. Each key keeps an offset, so changing parent doesn't make the object jump. Props
//! also get transform / opacity / visibility keys.

use glam::{EulerRot, Mat4, Quat, Vec3};

/// From `frame` on, the object (or its bone) follows `to` = (model id, bone) — None: the world.
#[derive(Clone, Debug, PartialEq)]
pub struct AttachKey {
    pub frame: u32,
    pub to: Option<(u64, usize)>,
    /// Where the object's frame sits relative to the target's (identity: right on the bone).
    pub offset: Mat4,
    /// A target whose model file is missing: (its placeholder id, bone name). Until it's
    /// found the key follows the world; saving keeps it.
    pub missing: Option<(u64, String)>,
}

impl AttachKey {
    pub fn new(frame: u32, to: Option<(u64, usize)>, offset: Mat4) -> Self {
        Self { frame, to, offset, missing: None }
    }
}

/// What follows: the whole object (`bone` None) or one bone of a model; its keys, by frame.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct AttachTrack {
    pub bone: Option<usize>,
    pub keys: Vec<AttachKey>,
}

impl AttachTrack {
    /// The key in force at `frame` (before the first key: the first one).
    pub fn at(&self, frame: f32) -> Option<&AttachKey> {
        let f = frame.max(0.0).floor() as u32;
        self.keys.iter().rev().find(|k| k.frame <= f).or(self.keys.first())
    }

    /// Put a key in, replacing one on the same frame.
    pub fn set(&mut self, key: AttachKey) {
        match self.keys.binary_search_by_key(&key.frame, |k| k.frame) {
            Ok(i) => self.keys[i] = key,
            Err(i) => self.keys.insert(i, key),
        }
    }

    pub fn frames(&self) -> Vec<u32> {
        self.keys.iter().map(|k| k.frame).collect()
    }
}

/// The whole-object track of a list (if any).
pub fn whole(tracks: &[AttachTrack]) -> Option<&AttachTrack> {
    tracks.iter().find(|t| t.bone.is_none())
}

/// Every model each object follows at some point: (object id, target model id).
pub fn edges(objects: &[(u64, &[AttachTrack])]) -> Vec<(u64, u64)> {
    let mut e = Vec::new();
    for (id, tracks) in objects {
        for t in tracks.iter() {
            for k in &t.keys {
                if let Some((to, _)) = k.to {
                    if !e.contains(&(*id, to)) {
                        e.push((*id, to));
                    }
                }
            }
        }
    }
    e
}

/// Would making `from` follow `to` close a loop (A→B→A)? Looks at every key, at any frame.
pub fn makes_cycle(edges: &[(u64, u64)], from: u64, to: u64) -> bool {
    if from == to {
        return true;
    }
    // can `to` reach `from` already?
    let mut stack = vec![to];
    let mut seen = vec![to];
    while let Some(n) = stack.pop() {
        for &(a, b) in edges {
            if a == n {
                if b == from {
                    return true;
                }
                if !seen.contains(&b) {
                    seen.push(b);
                    stack.push(b);
                }
            }
        }
    }
    false
}

/// The order to work out objects in: what each one follows (now) comes before it. `deps[i]`:
/// the indices object `i` follows. A loop (refused when keyed, but possible in an edited file)
/// is broken by leaving the rest in list order.
pub fn eval_order(deps: &[Vec<usize>]) -> Vec<usize> {
    let n = deps.len();
    let mut state = vec![0u8; n]; // 0 new, 1 in progress, 2 done
    let mut out = Vec::with_capacity(n);
    fn visit(i: usize, deps: &[Vec<usize>], state: &mut [u8], out: &mut Vec<usize>) {
        if state[i] != 0 {
            return;
        }
        state[i] = 1;
        for &d in &deps[i] {
            if d < deps.len() && state[d] == 0 {
                visit(d, deps, state, out);
            }
        }
        state[i] = 2;
        out.push(i);
    }
    for i in 0..n {
        visit(i, deps, &mut state, &mut out);
    }
    out
}

/// A prop key: placement (in the parent's space when attached), opacity and visibility.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PropKey {
    pub frame: u32,
    pub pos: Vec3,
    /// Degrees (x, y, z).
    pub rot: Vec3,
    pub scale: f32,
    pub opacity: f32,
    pub visible: bool,
}

/// The prop's values at `frame`: position, rotation, scale and opacity in straight lines
/// between keys (like MMD), visibility from the key before (a step).
pub fn eval_prop(keys: &[PropKey], frame: f32) -> Option<PropKey> {
    let first = keys.first()?;
    if frame <= first.frame as f32 {
        return Some(first.clone());
    }
    let i = keys.iter().rposition(|k| k.frame as f32 <= frame)?;
    let a = &keys[i];
    let Some(b) = keys.get(i + 1) else { return Some(a.clone()) };
    let t = ((frame - a.frame as f32) / (b.frame - a.frame).max(1) as f32).clamp(0.0, 1.0);
    Some(PropKey {
        frame: frame.floor() as u32,
        pos: a.pos.lerp(b.pos, t),
        rot: a.rot.lerp(b.rot, t),
        scale: a.scale + (b.scale - a.scale) * t,
        opacity: a.opacity + (b.opacity - a.opacity) * t,
        visible: a.visible,
    })
}

/// A prop's own placement matrix (scale, rotation in degrees, position).
pub fn prop_local(pos: Vec3, rot_deg: Vec3, scale: f32) -> Mat4 {
    Mat4::from_scale_rotation_translation(Vec3::splat(scale), Quat::from_euler(EulerRot::YXZ, rot_deg.y.to_radians(), rot_deg.x.to_radians(), rot_deg.z.to_radians()), pos)
}

/// The offset that keeps an object where it is when it starts following `target` (its
/// current frame `now`, both in world space): target × offset = now.
pub fn keep_world(target: Mat4, now: Mat4) -> Mat4 {
    target.inverse() * now
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attach_keys_step_and_loops_are_found() {
        // If this fails, an attach key holds for the wrong frames, a loop like A→B→A isn't
        // refused, or a parent is worked out after what follows it.
        let mut t = AttachTrack::default();
        t.set(AttachKey::new(0, Some((7, 3)), Mat4::IDENTITY));
        t.set(AttachKey::new(300, None, Mat4::IDENTITY));
        t.set(AttachKey::new(600, Some((7, 3)), Mat4::IDENTITY));
        assert_eq!(t.at(299.9).unwrap().to, Some((7, 3)));
        assert_eq!(t.at(300.0).unwrap().to, None, "a step, no in-between");
        assert_eq!(t.at(650.0).unwrap().frame, 600);
        t.set(AttachKey::new(300, Some((8, 1)), Mat4::IDENTITY));
        assert_eq!(t.keys.len(), 3, "same frame replaces");
        let e = vec![(1, 2), (2, 3)];
        assert!(makes_cycle(&e, 3, 1), "3→1 closes 1→2→3→1");
        assert!(makes_cycle(&e, 2, 2), "itself");
        assert!(!makes_cycle(&e, 1, 3));
        // object 0 follows 2, 2 follows 1
        assert_eq!(eval_order(&[vec![2], vec![], vec![1]]), vec![1, 2, 0]);
        // a loop still gives every object once
        let mut o = eval_order(&[vec![1], vec![0]]);
        o.sort();
        assert_eq!(o, vec![0, 1]);
    }

    #[test]
    fn keep_world_means_no_jump_when_the_parent_changes() {
        // If this fails, an object jumps when it changes what it follows.
        let hand = Mat4::from_rotation_translation(Quat::from_rotation_z(0.7), Vec3::new(3.0, 12.0, -1.0));
        let stand = Mat4::from_translation(Vec3::new(-5.0, 9.0, 2.0));
        let now = hand * Mat4::from_translation(Vec3::new(0.0, 0.5, 0.0));
        let off = keep_world(stand, now);
        assert!((stand * off).abs_diff_eq(now, 1e-4));
    }

    #[test]
    fn prop_keys_move_fade_and_hide_on_cue() {
        // If this fails, a keyed prop doesn't move in a straight line, fade, or hide at its key.
        let k = |f, x: f32, o: f32, v| PropKey { frame: f, pos: Vec3::new(x, 0.0, 0.0), rot: Vec3::ZERO, scale: 10.0, opacity: o, visible: v };
        let keys = vec![k(0, 0.0, 1.0, true), k(10, 10.0, 0.0, true), k(20, 10.0, 0.0, false)];
        let at5 = eval_prop(&keys, 5.0).unwrap();
        assert!((at5.pos.x - 5.0).abs() < 1e-5 && (at5.opacity - 0.5).abs() < 1e-5 && at5.visible);
        assert!(eval_prop(&keys, 19.9).unwrap().visible, "still shown before the hide key");
        assert!(!eval_prop(&keys, 20.0).unwrap().visible, "hidden from its key on");
        assert_eq!(eval_prop(&keys, -3.0).unwrap().pos.x, 0.0, "before the first key: the first");
        assert!(eval_prop(&[], 4.0).is_none());
    }

    #[test]
    fn a_prop_with_three_keys_moves_fades_and_hides_on_cue_in_the_scene() {
        // If this fails, a keyed prop doesn't follow its keys when the scene plays, or a hand
        // edit of it is lost before it can be keyed.
        let mut scene = crate::scene::Scene::new();
        scene.models.clear();
        scene.stage.physics = false;
        let p = scene.add_model(crate::model::ModelData { name: "Mic".into(), is_accessory: true, ..Default::default() });
        let k = |f, x: f32, o: f32, v| PropKey { frame: f, pos: Vec3::new(x, 0.0, 0.0), rot: Vec3::ZERO, scale: 10.0, opacity: o, visible: v };
        scene.models[p].prop_keys = vec![k(0, 0.0, 1.0, true), k(30, 30.0, 0.2, true), k(60, 30.0, 0.2, false)];
        let at = |s: &mut crate::scene::Scene, f: f32| {
            s.frame = f;
            s.evaluate();
            let m = &s.models[p];
            (m.world.w_axis.x, m.acc_opacity, m.visible)
        };
        let (x, o, v) = at(&mut scene, 15.0);
        assert!((x - 15.0).abs() < 1e-4 && (o - 0.6).abs() < 1e-4 && v, "moves and fades");
        assert!(at(&mut scene, 59.0).2, "still shown just before the hide key");
        assert!(!at(&mut scene, 60.0).2, "hidden on cue");
        // a hand edit holds on the same frame, then the keys win again
        scene.models[p].acc_pos.x = 99.0;
        scene.models[p].prop_edited = true;
        assert_eq!(at(&mut scene, 60.0).0, 99.0);
        assert_eq!(at(&mut scene, 10.0).0, 10.0);
    }
}

#[cfg(test)]
mod shadow_tests {
    use crate::motion::{Motion, ShadowKey};

    #[test]
    fn self_shadow_keys_from_a_vmd_switch_the_self_shadow_at_their_frames() {
        // If this fails, a camera VMD's self-shadow keys (MMD's on/off and distance) are read
        // but don't switch the self shadow or set the shadow range when the playhead reaches them.
        let mut m = Motion::default();
        m.shadow = vec![ShadowKey { frame: 0, mode: 1, distance: 0.0125 }, ShadowKey { frame: 40, mode: 0, distance: 0.0125 }, ShadowKey { frame: 80, mode: 2, distance: 0.025 }];
        let bytes = crate::formats::vmd::write(&m);
        let dir = std::env::temp_dir().join(format!("hanabi-shadow-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("shadow.vmd");
        std::fs::write(&path, bytes).unwrap();
        let mut scene = crate::scene::Scene::new();
        scene.models.clear();
        scene.stage.physics = false;
        scene.load_path(&path).expect("a VMD with only shadow keys opens as a camera motion");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(scene.camera_motion.shadow.len(), 3);
        let at = |s: &mut crate::scene::Scene, f: f32| {
            s.frame = f;
            s.evaluate();
            (s.stage.self_shadow, s.stage.shadow_distance)
        };
        assert_eq!(at(&mut scene, 10.0), (true, 60.0), "on, at the usual range");
        assert!(!at(&mut scene, 40.0).0, "off on cue");
        assert!(!at(&mut scene, 79.0).0, "stays off until the next key");
        assert_eq!(at(&mut scene, 80.0), (true, 120.0), "back on, with twice the distance → twice the range");
        // a hand change holds until the playhead moves, then the keys win again
        scene.stage.self_shadow = false;
        assert!(!at(&mut scene, 80.0).0, "hand change holds while still");
        assert!(at(&mut scene, 81.0).0, "keys take over again after moving");
        assert!((crate::motion::shadow_distance(crate::motion::shadow_range(0.02)) - 0.02).abs() < 1e-6, "range ↔ distance round trip");
    }
}
