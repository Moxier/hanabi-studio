//! Extra lights as objects of the scene (rows of the Scene list, like models and props): each
//! has an id, can sit in a group, be hidden, cast shadows and follow a bone. Before 2026-12 they
//! were stored in the effect graph (`EffectGraph::lights`); `take_old_lights` moves those over.

use crate::material::{LightKind, SceneLight};
use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};

/// An extra light placed in the scene.
#[derive(Clone, Debug, PartialEq)]
pub struct LightObj {
    /// Unique for the whole run (see `scene::new_object_id`); not saved.
    pub id: u64,
    pub light: SceneLight,
    /// The group it's in (`Scene::groups`).
    pub group: Option<u64>,
    /// Set by `Scene::sync_groups`: a group it's in is hidden.
    pub group_hidden: bool,
    /// Casts shadows (spot and directional lights).
    pub shadows: bool,
    /// Follows a bone: (model id, bone). Its position is then relative to the bone and its
    /// direction turns with it.
    pub attach: Option<(u64, usize)>,
    /// Attached to a bone of a model whose file wasn't found: (its place in the project's
    /// model list, bone name), kept so saving writes it back.
    pub attach_missing: Option<(usize, String)>,
}

impl LightObj {
    pub fn new(light: SceneLight) -> Self {
        Self { id: crate::scene::new_object_id(), light, group: None, group_hidden: false, shadows: false, attach: None, attach_missing: None }
    }

    /// On (its eye) and not hidden by a group.
    pub fn shown(&self) -> bool {
        self.light.enabled && !self.group_hidden
    }

    /// The bone it follows, in the scene (None when not attached or the model is gone).
    pub fn bone_matrix(&self, scene: &crate::scene::Scene) -> Option<Mat4> {
        let (mid, b) = self.attach?;
        let m = &scene.models[scene.model_by_id(mid)?];
        (b < m.skel.states.len()).then(|| m.bone_world(b))
    }

    /// Where it is and where it points, in the scene.
    pub fn world(&self, scene: &crate::scene::Scene) -> (Vec3, Vec3) {
        let (p, d) = (Vec3::from(self.light.position), self.light.direction());
        match self.bone_matrix(scene) {
            Some(m) => (m.transform_point3(p), m.transform_vector3(d).normalize_or(d)),
            None => (p, d),
        }
    }

    /// Put it at this place and direction in the scene (relative to its bone when attached).
    pub fn set_world(&mut self, scene: &crate::scene::Scene, pos: Vec3, dir: Vec3) {
        let bone = self.bone_matrix(scene);
        self.set_world_in(bone, pos, dir);
    }

    /// `set_world` with its bone's matrix already worked out (`bone_matrix`).
    pub fn set_world_in(&mut self, bone: Option<Mat4>, pos: Vec3, dir: Vec3) {
        let (p, d) = match bone {
            Some(m) => {
                let inv = m.inverse();
                (inv.transform_point3(pos), inv.transform_vector3(dir))
            }
            None => (pos, dir),
        };
        self.light.position = p.to_array();
        set_direction(&mut self.light, d);
    }

    /// Follow a bone (or stop: None), staying where it is now.
    pub fn attach_to(&mut self, scene: &crate::scene::Scene, to: Option<(u64, usize)>) {
        let (pos, dir) = self.world(scene);
        self.attach = to;
        self.attach_missing = None;
        self.set_world(scene, pos, dir);
    }
}

/// Pitch and yaw (degrees) that point a light along `dir` (see `SceneLight::direction`).
pub fn set_direction(l: &mut SceneLight, dir: Vec3) {
    let d = dir.normalize_or(Vec3::NEG_Y);
    l.pitch = d.y.clamp(-1.0, 1.0).asin().to_degrees();
    if d.x.abs() + d.z.abs() > 1e-5 {
        l.yaw = d.x.atan2(d.z).to_degrees();
    }
}

/// A light as saved in a project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjLight {
    #[serde(flatten)]
    pub light: SceneLight,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shadows: bool,
    /// Index into the project's groups.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<usize>,
    /// (place in the project's model list, bone name).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attach: Option<(usize, String)>,
}

/// Lights saved inside an older effect graph (`EffectGraph::lights`), moved into the scene.
/// Returns how many were moved.
pub fn take_old_lights(scene: &mut crate::scene::Scene, graph: &mut crate::effects::EffectGraph) -> usize {
    let n = graph.lights.len();
    for l in graph.lights.drain(..) {
        scene.lights.push(LightObj::new(l));
    }
    n
}

/// A new light of this kind, named after the kind and how many lights there are.
pub fn new_light(kind: LightKind, count: usize) -> SceneLight {
    let mut l = SceneLight::new(kind);
    l.position = [(count as f32 * 9.0) - 9.0, 16.0, -12.0];
    l.name = format!("{} {}", kind.label(), count + 1);
    l
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_light_on_a_bone_moves_and_turns_with_it_and_stays_put_when_attached() {
        // If this fails, a light attached to a hand or head jumps when it's attached, doesn't
        // follow the bone, or points the wrong way.
        let mut scene = crate::scene::Scene::new();
        scene.models.clear();
        let i = scene.add_model(crate::demo::mannequin());
        scene.models[i].world = Mat4::from_translation(Vec3::new(3.0, 0.0, 0.0)) * Mat4::from_rotation_y(0.7);
        let mid = scene.models[i].id;
        let mut l = LightObj::new(SceneLight::new(LightKind::Spot));
        let (p0, d0) = l.world(&scene);
        l.attach_to(&scene, Some((mid, 1)));
        let (p1, d1) = l.world(&scene);
        assert!(p0.distance(p1) < 1e-3 && d0.distance(d1) < 1e-3, "attaching doesn't move it: {p0} {p1} / {d0} {d1}");
        // the model moves: the light goes along and turns with it
        scene.models[i].world = Mat4::from_translation(Vec3::new(10.0, 2.0, 0.0)) * Mat4::from_rotation_y(0.7 + std::f32::consts::FRAC_PI_2);
        let (p2, d2) = l.world(&scene);
        assert!(p2.distance(p1) > 1.0, "it follows the bone");
        assert!(d2.dot(d1) < 0.9, "it turns with the bone");
        l.attach_to(&scene, None);
        let (p3, d3) = l.world(&scene);
        assert!(p3.distance(p2) < 1e-3 && d3.distance(d2) < 1e-3, "detaching leaves it where it is");
    }

    #[test]
    fn pitch_and_yaw_point_a_light_where_it_was_asked() {
        // If this fails, setting a light's direction (by dragging or attaching) points it
        // somewhere else.
        let mut l = SceneLight::new(LightKind::Spot);
        for d in [Vec3::new(0.3, -0.8, 0.5), Vec3::new(-1.0, 0.2, -0.1), Vec3::new(0.0, -1.0, 0.0001)] {
            set_direction(&mut l, d);
            assert!(l.direction().distance(d.normalize()) < 1e-3, "{d} → {}", l.direction());
        }
    }
}
