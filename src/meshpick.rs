//! On-mesh bone picking: which bone a click on the model's surface selects. The GPU pick pass
//! (render/pick.rs) reports the bone that most strongly drives the surface there; this maps it
//! to a bone a person would pose: physics, hidden and helper bones walk up to the nearest bone
//! in the bone list, twist bones give their arm, and with "Feet pick IK" the lower leg and the
//! foot give the leg's IK bone.

use crate::model::ModelData;

/// How clicks in the view select bones.
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize, Default)]
pub enum SelectMethod {
    /// Only the bone dots (classic).
    Bones,
    /// Only the model's surface; the dots are for show.
    Mesh,
    /// A dot under the cursor wins, anywhere else on the model picks by surface.
    #[default]
    Both,
}

impl SelectMethod {
    pub const ALL: [SelectMethod; 3] = [SelectMethod::Bones, SelectMethod::Mesh, SelectMethod::Both];
    pub fn label(self) -> &'static str {
        match self {
            SelectMethod::Bones => "Bones",
            SelectMethod::Mesh => "Mesh",
            SelectMethod::Both => "Both",
        }
    }
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|m| *m == self).unwrap_or(2)
    }
    pub fn from_index(i: usize) -> Self {
        Self::ALL.get(i).copied().unwrap_or_default()
    }
    pub fn next(self) -> Self {
        Self::from_index((self.index() + 1) % 3)
    }
    pub fn dots(self) -> bool {
        self != SelectMethod::Mesh
    }
    pub fn mesh(self) -> bool {
        self != SelectMethod::Bones
    }
}

/// The view's picking state: the request in flight and the last answer.
#[derive(Default)]
pub struct MeshPick {
    pub next_tag: u64,
    /// (tag, what was asked) of the pick on its way.
    pub sent: Option<(u64, PickAsk)>,
    pub last: Option<(PickAsk, Option<usize>)>,
    /// Alt+click: (model id, bone clicked first, bone reached so far) to step further up.
    pub alt_chain: Option<(u64, usize, usize)>,
}

/// What a pick looked at: the model, the cursor (pixels) and everything that moves the surface
/// (camera, pose); `pose` changes every frame while playing.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PickAsk {
    pub model: u64,
    pub at: (i32, i32),
    pub view: u64,
    pub pose: u64,
}

/// What the mapping needs to know about one model.
pub struct PickRig<'a> {
    pub data: &'a ModelData,
    pub physics: &'a [bool],
    /// IK switched on, per bone (the model's IK toggles).
    pub ik_on: &'a [bool],
    /// Bones listed in the model's display frames (all bones when it has none).
    listed: Vec<bool>,
}

impl<'a> PickRig<'a> {
    pub fn new(data: &'a ModelData, physics: &'a [bool], ik_on: &'a [bool]) -> Self {
        let nb = data.bones.len();
        let mut listed = vec![false; nb];
        let mut any = false;
        for fr in &data.frames {
            for &(is_morph, i) in &fr.items {
                if !is_morph && i >= 0 && (i as usize) < nb {
                    listed[i as usize] = true;
                    any = true;
                }
            }
        }
        if !any {
            listed = vec![true; nb];
        }
        Self { data, physics, ik_on, listed }
    }

    /// A bone the bone list shows and a person poses.
    pub fn posable(&self, i: usize) -> bool {
        let Some(b) = self.data.bones.get(i) else { return false };
        b.visible && b.operable && (b.rotatable || b.movable) && !self.physics.get(i).copied().unwrap_or(false) && self.listed[i]
    }

    /// The posable bone for a surface driven by `bone` (None: nothing above it can be posed).
    pub fn target(&self, bone: usize, feet_ik: bool) -> Option<usize> {
        let t = self.walk_up(bone)?;
        if feet_ik {
            if let Some(k) = self.ik_for(t) {
                return Some(k);
            }
        }
        Some(t)
    }

    /// The posable bone above `bone` (Alt+click steps up the chain with this).
    pub fn parent_of(&self, bone: usize) -> Option<usize> {
        let p = self.data.bones.get(bone)?.parent;
        if p < 0 {
            return None;
        }
        self.walk_up(p as usize)
    }

    fn walk_up(&self, bone: usize) -> Option<usize> {
        let nb = self.data.bones.len();
        let mut i = bone;
        for _ in 0..nb.max(1) * 2 {
            if i >= nb {
                return None;
            }
            let b = &self.data.bones[i];
            let twist = b.fixed_axis.is_some() && b.parent >= 0;
            let ap = b.append_parent;
            let copies = ap >= 0 && (ap as usize) < nb && ap as usize != i && (b.append_rotate || b.append_translate);
            // a "D" bone (足D, ひざD, 足首D) is a full copy of its main bone: pick the main one
            let d_copy = copies && b.append_ratio >= 0.99 && {
                let main = &self.data.bones[ap as usize].name;
                b.name == format!("{main}D") || b.name == format!("{main}Ｄ")
            };
            if self.posable(i) && !twist && !d_copy {
                return Some(i);
            }
            // a helper that copies another bone (足D, 腕捩1…) belongs to that bone
            // (only a full copy: 肩C copies 肩P backwards, its real place is under 肩)
            if (d_copy || !self.posable(i)) && copies && b.append_ratio >= 0.99 {
                i = ap as usize;
                continue;
            }
            if b.parent < 0 {
                return None;
            }
            i = b.parent as usize;
        }
        None
    }

    /// The IK bone that drives `bone` as its target (the foot) or its first link (the knee).
    fn ik_for(&self, bone: usize) -> Option<usize> {
        let bones = &self.data.bones;
        let on = |k: usize| self.ik_on.get(k).copied().unwrap_or(true) && self.posable(k);
        let as_target = (0..bones.len()).find(|&k| on(k) && bones[k].ik.as_ref().is_some_and(|ik| ik.target == bone as i32));
        as_target.or_else(|| (0..bones.len()).find(|&k| on(k) && bones[k].ik.as_ref().is_some_and(|ik| ik.links.first().is_some_and(|l| l.bone == bone as i32) && ik.links.len() >= 2)))
    }

    /// Every bone whose surface picks `target` (for the hover tint), as a bit mask.
    pub fn region_mask(&self, target: usize, feet_ik: bool) -> Vec<u32> {
        let nb = self.data.bones.len();
        let mut mask = vec![0u32; nb.div_ceil(32).max(1)];
        for b in 0..nb {
            if self.target(b, feet_ik) == Some(target) {
                mask[b / 32] |= 1 << (b % 32);
            }
        }
        mask
    }
}

/// The id most of the pick pixels show (0 = nothing), the middle one counting a little extra.
pub fn vote(ids: &[u32]) -> u32 {
    let mut counts: Vec<(u32, u32)> = Vec::new();
    let mid = ids.len() / 2;
    for (k, &id) in ids.iter().enumerate() {
        if id == 0 {
            continue;
        }
        let w = if k == mid { 3 } else { 1 };
        match counts.iter_mut().find(|c| c.0 == id) {
            Some(c) => c.1 += w,
            None => counts.push((id, w)),
        }
    }
    counts.into_iter().max_by_key(|c| c.1).map(|c| c.0).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vote_prefers_majority_and_middle() {
        assert_eq!(vote(&[0; 25]), 0);
        let mut v = [0u32; 25];
        v[12] = 7;
        v[0] = 3;
        assert_eq!(vote(&v), 7);
        for x in v.iter_mut().take(6) {
            *x = 3;
        }
        assert_eq!(vote(&v), 3);
    }

    #[test]
    fn method_cycles() {
        assert_eq!(SelectMethod::Bones.next(), SelectMethod::Mesh);
        assert_eq!(SelectMethod::Both.next(), SelectMethod::Bones);
        assert!(SelectMethod::Both.dots() && SelectMethod::Both.mesh());
        assert!(!SelectMethod::Mesh.dots() && !SelectMethod::Bones.mesh());
    }
}
