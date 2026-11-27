//! Motion layers: a model's motion as a stack (a base dance, then hand fixes, tweaks…), blended
//! bottom to top when it plays. Layer 0 is the Base.
//!
//! The keys of the ACTIVE layer live in `ModelInstance::motion` (where every edit already goes:
//! keys, auto key, paste, tools); the other layers keep theirs in `ModelInstance::layers`, and
//! the active layer's slot there holds an empty placeholder. `set_active_layer` swaps them.

use crate::motion::Motion;
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Blend {
    /// The layer's pose replaces the pose below (mixed by the weight).
    Override,
    /// The layer's keys are offsets from the rest pose, added on top.
    Additive,
}

impl Blend {
    pub fn name(self) -> &'static str {
        match self {
            Blend::Override => "Override",
            Blend::Additive => "Additive",
        }
    }
}

#[derive(Clone, Debug)]
pub struct MotionLayer {
    pub id: u64,
    pub name: String,
    /// Empty while this layer is the active one (its keys are in ModelInstance::motion).
    pub motion: Motion,
    pub blend: Blend,
    /// 0..1.
    pub weight: f32,
    pub mute: bool,
    pub solo: bool,
    pub lock: bool,
    /// Only these bones (None = every bone the layer keys).
    pub mask: Option<Vec<String>>,
}

impl MotionLayer {
    pub fn new(name: &str, blend: Blend) -> Self {
        Self { id: crate::modifiers::new_mod_id(), name: name.to_string(), motion: Motion::default(), blend, weight: 1.0, mute: false, solo: false, lock: false, mask: None }
    }
    pub fn base() -> Self {
        Self::new("Base", Blend::Override)
    }
    pub fn masks(&self, bone: &str) -> bool {
        self.mask.as_ref().map(|m| !m.iter().any(|n| n == bone)).unwrap_or(false)
    }
}

/// Blend a layer's bone pose onto the pose below.
pub fn blend_bone(below: (Vec3, Quat), layer: (Vec3, Quat), blend: Blend, w: f32) -> (Vec3, Quat) {
    let w = w.clamp(0.0, 1.0);
    match blend {
        // at full weight the layer's pose passes through exactly
        Blend::Override if w >= 1.0 => layer,
        Blend::Override => (below.0.lerp(layer.0, w), below.1.slerp(layer.1, w).normalize()),
        Blend::Additive => (below.0 + layer.0 * w, (below.1 * Quat::IDENTITY.slerp(layer.1, w)).normalize()),
    }
}

/// Blend a layer's expression weight onto the weight below.
pub fn blend_morph(below: f32, layer: f32, blend: Blend, w: f32) -> f32 {
    let w = w.clamp(0.0, 1.0);
    match blend {
        Blend::Override => below + (layer - below) * w,
        Blend::Additive => (below + layer * w).clamp(0.0, 1.0),
    }
}

/// The local value an edit stores in a layer so the final pose becomes `want`, given the pose
/// of the layers below (`below`). Additive layers store the difference, Override the value.
pub fn layer_value_for(want: (Vec3, Quat), below: (Vec3, Quat), blend: Blend) -> (Vec3, Quat) {
    invert_blend(want, below, blend, 1.0)
}

/// A rotation scaled: `t` times as far around the same axis.
fn qpow(q: Quat, t: f32) -> Quat {
    let q = if q.w < 0.0 { -q } else { q };
    Quat::from_scaled_axis(q.to_scaled_axis() * t)
}

/// The layer value that, blended onto `below` with this weight, gives `after`.
pub fn invert_blend(after: (Vec3, Quat), below: (Vec3, Quat), blend: Blend, w: f32) -> (Vec3, Quat) {
    let w = w.clamp(0.01, 1.0);
    match blend {
        Blend::Override => (below.0 + (after.0 - below.0) / w, (below.1 * qpow(below.1.inverse() * after.1, 1.0 / w)).normalize()),
        Blend::Additive => ((after.0 - below.0) / w, qpow(below.1.inverse() * after.1, 1.0 / w).normalize()),
    }
}

/// The pose before a layer was blended on, given the pose after it and the layer's value.
/// (An Override layer at full weight hides what's below: then `after` is returned.)
pub fn unblend(after: (Vec3, Quat), layer: (Vec3, Quat), blend: Blend, w: f32) -> (Vec3, Quat) {
    let w = w.clamp(0.0, 1.0);
    match blend {
        Blend::Override if w >= 0.999 => after,
        // slerp(a, b, w) = b · (b⁻¹a)^(1−w)  ⇒  a = b · (b⁻¹·after)^(1/(1−w))
        Blend::Override => ((after.0 - layer.0 * w) / (1.0 - w), (layer.1 * qpow(layer.1.inverse() * after.1, 1.0 / (1.0 - w))).normalize()),
        Blend::Additive => (after.0 - layer.0 * w, (after.1 * Quat::IDENTITY.slerp(layer.1, w).inverse()).normalize()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn additive_and_override_blend() {
        let below = (Vec3::new(1.0, 0.0, 0.0), Quat::from_rotation_z(0.5));
        let up10 = (Vec3::ZERO, Quat::from_rotation_z(10f32.to_radians()));
        let full = blend_bone(below, up10, Blend::Additive, 1.0);
        assert!((full.1.angle_between(below.1) - 10f32.to_radians()).abs() < 1e-4);
        let half = blend_bone(below, up10, Blend::Additive, 0.5);
        assert!((half.1.angle_between(below.1) - 5f32.to_radians()).abs() < 1e-4);
        let over = blend_bone(below, (Vec3::ONE, Quat::IDENTITY), Blend::Override, 1.0);
        assert_eq!(over.0, Vec3::ONE);
        let none = blend_bone(below, (Vec3::ONE, Quat::IDENTITY), Blend::Override, 0.0);
        assert_eq!(none.0, below.0);
        // storing an edit and blending it back gives the edit
        let want = (Vec3::new(2.0, 1.0, 0.0), Quat::from_rotation_x(0.3));
        for b in [Blend::Override, Blend::Additive] {
            let v = layer_value_for(want, below, b);
            let back = blend_bone(below, v, b, 1.0);
            assert!((back.0 - want.0).length() < 1e-5 && back.1.angle_between(want.1) < 1e-4);
        }
        // at part weight, and undoing a layer above
        for b in [Blend::Override, Blend::Additive] {
            let v = invert_blend(want, below, b, 0.4);
            let back = blend_bone(below, v, b, 0.4);
            assert!((back.0 - want.0).length() < 1e-4 && back.1.angle_between(want.1) < 1e-3, "{b:?}");
            let top = (Vec3::new(0.5, 0.0, 0.0), Quat::from_rotation_y(0.4));
            let after = blend_bone(want, top, b, 0.6);
            let before = unblend(after, top, b, 0.6);
            assert!((before.0 - want.0).length() < 1e-4 && before.1.angle_between(want.1) < 1e-3, "unblend {b:?}");
        }
        assert_eq!(blend_morph(0.8, 0.5, Blend::Additive, 1.0), 1.0);
        assert!((blend_morph(0.2, 1.0, Blend::Override, 0.5) - 0.6).abs() < 1e-6);
    }
}
