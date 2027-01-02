//! Format-independent model data. PMX, PMD and X loaders all produce a `ModelData`.

use glam::{Quat, Vec2, Vec3, Vec4};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default)]
pub struct Vertex {
    pub pos: Vec3,
    pub normal: Vec3,
    pub uv: Vec2,
    pub bones: [i32; 4],
    pub weights: [f32; 4],
    pub edge_scale: f32,
    /// SDEF data (C, R0, R1); approximated as linear blend on the GPU.
    pub sdef: Option<[Vec3; 3]>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SphereMode {
    Off,
    Multiply,
    Add,
    SubTexture,
}

#[derive(Clone, Debug)]
pub enum Toon {
    None,
    /// Built-in procedural ramp 0..=9 (shared toon). Generated, not shipped.
    Shared(u8),
    Texture(i32),
}

#[derive(Clone, Debug)]
pub struct Material {
    pub name: String,
    pub name_en: String,
    pub diffuse: Vec4,
    pub specular: Vec3,
    pub specular_power: f32,
    pub ambient: Vec3,
    pub double_sided: bool,
    pub ground_shadow: bool,
    pub cast_shadow: bool,
    pub receive_shadow: bool,
    pub edge: bool,
    pub edge_color: Vec4,
    pub edge_size: f32,
    pub texture: i32,
    pub sphere: i32,
    pub sphere_mode: SphereMode,
    pub toon: Toon,
    pub index_count: u32,
    pub memo: String,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            name: String::new(),
            name_en: String::new(),
            diffuse: Vec4::new(0.8, 0.8, 0.8, 1.0),
            specular: Vec3::splat(0.1),
            specular_power: 5.0,
            ambient: Vec3::splat(0.4),
            double_sided: false,
            ground_shadow: true,
            cast_shadow: true,
            receive_shadow: true,
            edge: true,
            edge_color: Vec4::new(0.0, 0.0, 0.0, 1.0),
            edge_size: 1.0,
            texture: -1,
            sphere: -1,
            sphere_mode: SphereMode::Off,
            toon: Toon::None,
            index_count: 0,
            memo: String::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct IkLink {
    pub bone: i32,
    pub limit: Option<(Vec3, Vec3)>,
}

#[derive(Clone, Debug)]
pub struct Ik {
    pub target: i32,
    pub iterations: i32,
    pub limit_angle: f32,
    pub links: Vec<IkLink>,
}

#[derive(Clone, Debug)]
pub struct Bone {
    pub name: String,
    pub name_en: String,
    pub position: Vec3,
    pub parent: i32,
    pub level: i32,
    pub rotatable: bool,
    pub movable: bool,
    pub visible: bool,
    pub operable: bool,
    pub after_physics: bool,
    pub tail_bone: i32,
    pub tail_offset: Vec3,
    pub append_parent: i32,
    pub append_ratio: f32,
    pub append_rotate: bool,
    pub append_translate: bool,
    pub append_local: bool,
    pub fixed_axis: Option<Vec3>,
    pub local_axes: Option<(Vec3, Vec3)>,
    pub ik: Option<Ik>,
}

impl Bone {
    pub fn new(name: &str, position: Vec3, parent: i32) -> Self {
        Self {
            name: name.to_string(),
            name_en: String::new(),
            position,
            parent,
            level: 0,
            rotatable: true,
            movable: false,
            visible: true,
            operable: true,
            after_physics: false,
            tail_bone: -1,
            tail_offset: Vec3::ZERO,
            append_parent: -1,
            append_ratio: 0.0,
            append_rotate: false,
            append_translate: false,
            append_local: false,
            fixed_axis: None,
            local_axes: None,
            ik: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct MaterialMorphOffset {
    pub material: i32,
    pub additive: bool,
    pub diffuse: Vec4,
    pub specular: Vec3,
    pub specular_power: f32,
    pub ambient: Vec3,
    pub edge_color: Vec4,
    pub edge_size: f32,
    pub texture_tint: Vec4,
    pub sphere_tint: Vec4,
    pub toon_tint: Vec4,
}

#[derive(Clone, Debug)]
pub enum MorphKind {
    Group(Vec<(i32, f32)>),
    Vertex(Vec<(u32, Vec3)>),
    Bone(Vec<(i32, Vec3, Quat)>),
    Uv(Vec<(u32, Vec4)>),
    Material(Vec<MaterialMorphOffset>),
    Flip(Vec<(i32, f32)>),
    Impulse(Vec<(i32, bool, Vec3, Vec3)>),
}

#[derive(Clone, Debug)]
pub struct Morph {
    pub name: String,
    pub name_en: String,
    /// 1 eyebrow, 2 eye, 3 mouth, 4 other (0 = system)
    pub panel: u8,
    pub kind: MorphKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Shape {
    Sphere,
    Box,
    Capsule,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum RigidMode {
    FollowBone,
    Physics,
    PhysicsWithBonePosition,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RigidBody {
    pub name: String,
    pub bone: i32,
    pub group: u8,
    pub mask: u16,
    pub shape: Shape,
    pub size: Vec3,
    pub position: Vec3,
    pub rotation: Vec3,
    pub mass: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub restitution: f32,
    pub friction: f32,
    pub mode: RigidMode,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Joint {
    pub name: String,
    pub a: i32,
    pub b: i32,
    pub position: Vec3,
    pub rotation: Vec3,
    pub lin_min: Vec3,
    pub lin_max: Vec3,
    pub ang_min: Vec3,
    pub ang_max: Vec3,
    pub spring_lin: Vec3,
    pub spring_ang: Vec3,
}

#[derive(Clone, Debug)]
pub struct DisplayFrame {
    pub name: String,
    pub special: bool,
    /// (is_morph, index)
    pub items: Vec<(bool, i32)>,
}

#[derive(Clone, Debug, Default)]
pub struct ModelData {
    pub name: String,
    pub name_en: String,
    pub comment: String,
    pub path: Option<PathBuf>,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub textures: Vec<String>,
    pub materials: Vec<Material>,
    pub bones: Vec<Bone>,
    pub morphs: Vec<Morph>,
    pub frames: Vec<DisplayFrame>,
    pub rigid_bodies: Vec<RigidBody>,
    pub joints: Vec<Joint>,
    /// True for .x accessories (no skeleton of their own).
    pub is_accessory: bool,
    /// Embedded RGBA textures (procedural demo model), keyed by texture index.
    pub embedded_textures: Vec<Option<(u32, u32, Vec<u8>)>>,
    /// Broken links the loader repaired (what, how many), shown as a warning; empty for a
    /// correct file. See `repair_links`.
    pub repairs: Vec<(String, usize)>,
}

impl ModelData {
    /// For each bone: is it in one of the display groups (so it has a timeline group of its own)?
    pub fn bones_in_groups(&self) -> Vec<bool> {
        let mut v = vec![false; self.bones.len()];
        for &(is_morph, i) in self.frames.iter().flat_map(|f| &f.items) {
            if let Some(x) = usize::try_from(i).ok().filter(|_| !is_morph).and_then(|i| v.get_mut(i)) {
                *x = true;
            }
        }
        v
    }

    pub fn bone_index(&self, name: &str) -> Option<usize> {
        self.bones.iter().position(|b| b.name == name)
    }
    pub fn morph_index(&self, name: &str) -> Option<usize> {
        self.morphs.iter().position(|m| m.name == name)
    }

    /// Make sure every model has at least one bone and display frames.
    pub fn finalize(&mut self) {
        self.repair_numbers();
        if self.bones.is_empty() {
            let mut b = Bone::new("root", Vec3::ZERO, -1);
            b.movable = true;
            self.bones.push(b);
        }
        self.repair_links();
        if self.frames.is_empty() || self.frames.iter().all(|f| f.items.is_empty()) {
            self.frames.clear();
            self.frames.push(DisplayFrame {
                name: "Root".into(),
                special: true,
                items: vec![(false, 0)],
            });
            self.frames.push(DisplayFrame {
                name: "Bones".into(),
                special: false,
                items: (1..self.bones.len() as i32).filter(|&i| self.bones[i as usize].operable).map(|i| (false, i)).collect(),
            });
            self.frames.push(DisplayFrame {
                name: "Expressions".into(),
                special: true,
                items: (0..self.morphs.len() as i32).map(|i| (true, i)).collect(),
            });
        }
        if self.materials.is_empty() && !self.indices.is_empty() {
            self.materials.push(Material {
                name: "default".into(),
                index_count: self.indices.len() as u32,
                ..Default::default()
            });
        }
        // Fix knee-style IK links in PMD which have no explicit limits.
        if self.embedded_textures.len() < self.textures.len() {
            self.embedded_textures.resize(self.textures.len(), None);
        }
    }

    /// Repair every number in the model that points at something (a bone, vertex, morph,
    /// material, texture, rigid body) that doesn't exist, so a damaged file can't crash the
    /// program later. -1 (0xFFFF in PMD) is the formats' normal "none" and is left alone; only
    /// values past the end (or below -1) count as broken. What "treat it as none" means:
    ///
    /// | Broken link                                   | Repair                                        |
    /// |-----------------------------------------------|-----------------------------------------------|
    /// | bone parent missing, or the bone itself       | no parent                                     |
    /// | bone parents going round in a loop            | the bone that closes the loop gets no parent  |
    /// | (A -> B -> A, or longer)                      |                                               |
    /// | bone tail (end) bone missing                  | no tail bone                                  |
    /// | inherit ("append") bone missing               | inherits nothing                              |
    /// | IK target missing                             | that IK is turned off                         |
    /// | IK link bone missing                          | that link is removed                          |
    /// | vertex weight on a missing bone               | that weight is dropped, the rest scaled to 1; |
    /// |                                               | none left: the vertex follows bone 0          |
    /// | material claims more faces than there are     | cut to fit (whole triangles)                  |
    /// | face corner on a missing vertex               | that triangle is removed                      |
    /// | morph entry on a missing vertex / bone /      | that entry is removed                         |
    /// | morph / material / rigid body                 |                                               |
    /// | display list entry on a missing bone / morph  | that entry is removed                         |
    /// | material texture / sphere / toon file missing | no texture (shared toons 01-10 are fine)      |
    /// | rigid body on a missing bone                  | not attached to a bone                        |
    /// | joint on a missing rigid body                 | that joint is removed                         |
    ///
    /// Records what was repaired in `repairs` (empty for a correct file).
    pub fn repair_links(&mut self) {
        let nb = self.bones.len() as i32;
        let nv = self.vertices.len();
        let bad = |i: i32, n: i32| i < -1 || i >= n;
        let mut count: Vec<(&'static str, usize)> = Vec::new();
        let mut add = |what: &'static str, n: usize| {
            if n > 0 {
                match count.iter_mut().find(|c| c.0 == what) {
                    Some(c) => c.1 += n,
                    None => count.push((what, n)),
                }
            }
        };
        // bones
        for i in 0..self.bones.len() {
            let b = &mut self.bones[i];
            if bad(b.parent, nb) || b.parent == i as i32 {
                b.parent = -1;
                add("bone parent", 1);
            }
            if bad(b.tail_bone, nb) {
                b.tail_bone = -1;
                add("bone end", 1);
            }
            if bad(b.append_parent, nb) {
                b.append_parent = -1;
                b.append_rotate = false;
                b.append_translate = false;
                add("inherited turn", 1);
            }
            if let Some(ik) = &mut b.ik {
                if bad(ik.target, nb) {
                    b.ik = None;
                    add("IK setting", 1);
                } else {
                    let before = ik.links.len();
                    ik.links.retain(|l| !bad(l.bone, nb));
                    add("IK setting", before - ik.links.len());
                }
            }
        }
        // parent loops (A -> B -> A, or longer) would make posing go round forever: walk up
        // from every bone; when the walk comes back to a bone on its own path, the bone it
        // came from (the one that closes the loop) gets no parent
        {
            // 0 = not seen, 1 = on the path being walked, 2 = known to reach the root
            let mut state = vec![0u8; self.bones.len()];
            for start in 0..self.bones.len() {
                let mut path = Vec::new();
                let mut i = start;
                while state[i] == 0 {
                    state[i] = 1;
                    path.push(i);
                    let p = self.bones[i].parent;
                    if p < 0 {
                        break;
                    }
                    let p = p as usize;
                    if state[p] == 1 {
                        self.bones[i].parent = -1;
                        add("bone parent loop", 1);
                        break;
                    }
                    i = p;
                }
                for b in path {
                    state[b] = 2;
                }
            }
        }
        // vertex weights: -1 keeps its old meaning (its weight goes to bone 0); a missing bone
        // loses its weight, the rest is scaled back to 1, and with nothing left: bone 0
        for v in &mut self.vertices {
            let mut broken = false;
            for i in 0..4 {
                if bad(v.bones[i], nb) {
                    v.bones[i] = 0;
                    v.weights[i] = 0.0;
                    broken = true;
                } else if v.bones[i] < 0 {
                    v.bones[i] = 0;
                    v.weights[i] = if i == 0 && v.weights.iter().all(|w| *w == 0.0) { 1.0 } else { v.weights[i] };
                }
            }
            let s: f32 = v.weights.iter().sum();
            if s > 1e-6 {
                for w in &mut v.weights {
                    *w /= s;
                }
            } else {
                v.weights = [1.0, 0.0, 0.0, 0.0];
                if broken {
                    v.bones = [0; 4];
                }
            }
            if broken {
                add("vertex weight", 1);
            }
        }
        // material face counts against the faces there are (whole triangles)
        let mut total = 0u32;
        for m in &mut self.materials {
            let left = (self.indices.len() as u32).saturating_sub(total);
            let mut c = m.index_count.min(left);
            if c != m.index_count {
                c -= c % 3;
                m.index_count = c;
                add("material face count", 1);
            }
            total += m.index_count;
        }
        // faces on missing vertices
        if self.indices.iter().any(|&i| i as usize >= nv) {
            let mut out = Vec::with_capacity(self.indices.len());
            let mut start = 0usize;
            let mut dropped = 0usize;
            let mut keep = |tri: &[u32], out: &mut Vec<u32>| {
                if tri.iter().all(|&i| (i as usize) < nv) {
                    out.extend_from_slice(tri);
                    true
                } else {
                    dropped += 1;
                    false
                }
            };
            for m in &mut self.materials {
                let end = start + m.index_count as usize;
                let mut kept = 0u32;
                for tri in self.indices[start..end].chunks(3) {
                    if keep(tri, &mut out) {
                        kept += tri.len() as u32;
                    }
                }
                m.index_count = kept;
                start = end;
            }
            for tri in self.indices[start..].chunks(3) {
                keep(tri, &mut out);
            }
            self.indices = out;
            add("face", dropped);
        }
        // morphs
        let (nm, nmat, nrb) = (self.morphs.len() as i32, self.materials.len() as i32, self.rigid_bodies.len() as i32);
        for mo in &mut self.morphs {
            let before;
            let after;
            match &mut mo.kind {
                MorphKind::Group(v) | MorphKind::Flip(v) => {
                    before = v.len();
                    v.retain(|(i, _)| !bad(*i, nm));
                    after = v.len();
                }
                MorphKind::Vertex(v) => {
                    before = v.len();
                    v.retain(|(i, _)| (*i as usize) < nv);
                    after = v.len();
                }
                MorphKind::Uv(v) => {
                    before = v.len();
                    v.retain(|(i, _)| (*i as usize) < nv);
                    after = v.len();
                }
                MorphKind::Bone(v) => {
                    before = v.len();
                    v.retain(|(i, ..)| !bad(*i, nb));
                    after = v.len();
                }
                MorphKind::Material(v) => {
                    before = v.len();
                    v.retain(|o| !bad(o.material, nmat));
                    after = v.len();
                }
                MorphKind::Impulse(v) => {
                    before = v.len();
                    v.retain(|(i, ..)| !bad(*i, nrb));
                    after = v.len();
                }
            }
            add("expression entry", before - after);
        }
        // display lists
        for f in &mut self.frames {
            let before = f.items.len();
            f.items.retain(|&(is_morph, i)| !bad(i, if is_morph { nm } else { nb }));
            add("display list entry", before - f.items.len());
        }
        // material textures (shared toons 01-10 aren't texture links)
        let nt = self.textures.len() as i32;
        for m in &mut self.materials {
            if bad(m.texture, nt) {
                m.texture = -1;
                add("texture link", 1);
            }
            if bad(m.sphere, nt) {
                m.sphere = -1;
                add("texture link", 1);
            }
            if let Toon::Texture(t) = m.toon {
                if bad(t, nt) {
                    m.toon = Toon::None;
                    add("texture link", 1);
                }
            }
        }
        // physics
        for rb in &mut self.rigid_bodies {
            if bad(rb.bone, nb) {
                rb.bone = -1;
                add("physics part's bone", 1);
            }
        }
        let before = self.joints.len();
        self.joints.retain(|j| !bad(j.a, nrb) && !bad(j.b, nrb));
        add("physics joint", before - self.joints.len());
        self.repairs = count.into_iter().map(|(w, n)| (w.to_string(), n)).collect();
    }

    /// "1 bone parent, 2 faces, 1 physics joint" (empty when nothing was repaired).
    pub fn repairs_text(&self) -> String {
        self.repairs.iter().map(|(w, n)| format!("{n} {w}{}", if *n == 1 { "" } else { "s" })).collect::<Vec<_>>().join(", ")
    }

    /// How many broken links were repaired in all.
    pub fn repair_count(&self) -> usize {
        self.repairs.iter().map(|r| r.1).sum()
    }

    /// Some community models store "not a number" values (for example a rigid body rotation),
    /// which would break skinning or the physics engine. Replace them with safe values.
    /// Returns how many values were repaired.
    pub fn repair_numbers(&mut self) -> usize {
        fn v3(v: &mut Vec3, d: Vec3) -> usize {
            if v.is_finite() {
                0
            } else {
                *v = Vec3::select(v.is_finite_mask(), *v, d);
                1
            }
        }
        fn f(v: &mut f32, d: f32) -> usize {
            if v.is_finite() {
                0
            } else {
                *v = d;
                1
            }
        }
        let mut n = 0;
        for v in &mut self.vertices {
            n += v3(&mut v.pos, Vec3::ZERO);
            n += v3(&mut v.normal, Vec3::Y);
            if !v.uv.is_finite() {
                v.uv = Vec2::ZERO;
                n += 1;
            }
            for w in &mut v.weights {
                n += f(w, 0.0);
            }
            n += f(&mut v.edge_scale, 1.0);
            if let Some(s) = &v.sdef {
                if !s.iter().all(|x| x.is_finite()) {
                    v.sdef = None;
                    n += 1;
                }
            }
        }
        for b in &mut self.bones {
            n += v3(&mut b.position, Vec3::ZERO);
            n += v3(&mut b.tail_offset, Vec3::ZERO);
            n += f(&mut b.append_ratio, 0.0);
            if let Some(a) = &b.fixed_axis {
                if !a.is_finite() || a.length_squared() < 1e-12 {
                    b.fixed_axis = None;
                    n += 1;
                }
            }
            if let Some((x, z)) = &b.local_axes {
                if !x.is_finite() || !z.is_finite() {
                    b.local_axes = None;
                    n += 1;
                }
            }
            if let Some(ik) = &mut b.ik {
                n += f(&mut ik.limit_angle, 1.0);
                for l in &mut ik.links {
                    if let Some((lo, hi)) = &l.limit {
                        if !lo.is_finite() || !hi.is_finite() {
                            l.limit = None;
                            n += 1;
                        }
                    }
                }
            }
        }
        for rb in &mut self.rigid_bodies {
            n += v3(&mut rb.size, Vec3::splat(0.1));
            n += v3(&mut rb.position, Vec3::ZERO);
            n += v3(&mut rb.rotation, Vec3::ZERO);
            n += f(&mut rb.mass, 1.0);
            n += f(&mut rb.linear_damping, 0.5);
            n += f(&mut rb.angular_damping, 0.5);
            n += f(&mut rb.restitution, 0.0);
            n += f(&mut rb.friction, 0.5);
        }
        for j in &mut self.joints {
            n += v3(&mut j.position, Vec3::ZERO);
            n += v3(&mut j.rotation, Vec3::ZERO);
            n += v3(&mut j.lin_min, Vec3::ZERO);
            n += v3(&mut j.lin_max, Vec3::ZERO);
            n += v3(&mut j.ang_min, Vec3::ZERO);
            n += v3(&mut j.ang_max, Vec3::ZERO);
            n += v3(&mut j.spring_lin, Vec3::ZERO);
            n += v3(&mut j.spring_ang, Vec3::ZERO);
        }
        for m in &mut self.morphs {
            match &mut m.kind {
                MorphKind::Vertex(list) => list.iter_mut().for_each(|(_, o)| n += v3(o, Vec3::ZERO)),
                MorphKind::Bone(list) => list.iter_mut().for_each(|(_, t, r)| {
                    n += v3(t, Vec3::ZERO);
                    if !r.is_finite() {
                        *r = Quat::IDENTITY;
                        n += 1;
                    }
                }),
                MorphKind::Uv(list) => list.iter_mut().for_each(|(_, o)| {
                    if !o.is_finite() {
                        *o = Vec4::ZERO;
                        n += 1;
                    }
                }),
                _ => {}
            }
        }
        n
    }

    pub fn bounds(&self) -> (Vec3, Vec3) {
        let mut mn = Vec3::splat(f32::MAX);
        let mut mx = Vec3::splat(f32::MIN);
        for v in &self.vertices {
            mn = mn.min(v.pos);
            mx = mx.max(v.pos);
        }
        if self.vertices.is_empty() {
            (Vec3::ZERO, Vec3::ZERO)
        } else {
            (mn, mx)
        }
    }
}

/// The bone's name on the other side, if its name says a side: 左 / 右 anywhere, or Left / Right /
/// L / R as a word of their own (arm_L, J_L_Arm, LeftHand, leftArm; not Upright, Hair Long).
pub fn mirror_name(name: &str) -> Option<String> {
    for (a, b) in [("左", "右"), ("右", "左")] {
        if name.contains(a) {
            return Some(name.replacen(a, b, 1));
        }
    }
    for (a, b) in [("L", "R"), ("R", "L"), ("Left", "Right"), ("Right", "Left"), ("left", "right"), ("right", "left")] {
        for (i, _) in name.match_indices(a) {
            let (head, tail) = (&name[..i], &name[i + a.len()..]);
            let mut t = tail.chars();
            let (t1, t2) = (t.next().unwrap_or(' '), t.next().unwrap_or(' '));
            // "Left" may follow a small letter (UpperLeft), "left" and "L" no letter at all
            let starts = a.len() > 1 && a.starts_with(char::is_uppercase) || !head.ends_with(|c: char| c.is_ascii_alphanumeric());
            // after it: no letter, or the next word's capital (LeftHand, LHand; not LONG)
            let ends = !t1.is_ascii_alphabetic() || t1.is_ascii_uppercase() && (a.len() > 1 || t2.is_ascii_lowercase());
            if starts && ends {
                return Some(format!("{head}{b}{tail}"));
            }
        }
    }
    None
}

// Tests for the repair of bone parent loops (the other repairs are tested with the PMX and
// PMD readers). The model is the built-in demo mannequin, so no third-party file is needed.
#[cfg(test)]
mod tests {
    use super::*;

    /// Every bone's parents end at a bone with no parent (no loop left).
    fn reaches_the_root(d: &ModelData) -> bool {
        (0..d.bones.len()).all(|start| {
            let mut i = start as i32;
            for _ in 0..=d.bones.len() {
                if i < 0 {
                    return true;
                }
                i = d.bones[i as usize].parent;
            }
            false
        })
    }

    /// The demo mannequin's IK target, its parent and grandparent (bones used by the IK).
    fn ik_bones(d: &ModelData) -> (usize, usize, usize) {
        let ik = d.bones.iter().find_map(|b| b.ik.as_ref()).expect("the mannequin has IK");
        let t = ik.target as usize;
        let p = d.bones[t].parent as usize;
        let g = d.bones[p].parent as usize;
        (t, p, g)
    }

    /// Add the model to a scene with physics on and play some frames; true when that crashed.
    fn crashes_the_scene(d: ModelData) -> bool {
        std::panic::catch_unwind(move || {
            let mut scene = crate::scene::Scene::new();
            scene.models.clear();
            scene.stage.physics = true;
            let i = scene.add_model(d);
            scene.models[i].motion = crate::demo::dance();
            scene.playing = true;
            for f in 0..30 {
                scene.frame = f as f32;
                scene.evaluate();
            }
        })
        .is_err()
    }

    // If this fails, two bones that are each other's parent (A -> B -> A) make the program
    // hang or crash when the model is posed; the loop must be cut, with a warning.
    #[test]
    fn two_bone_parent_loop_with_ik_is_cut_and_plays() {
        let mut d = crate::demo::mannequin();
        let (t, p, _) = ik_bones(&d);
        d.bones[p].parent = t as i32; // the IK target's parent now has the target as parent
        d.finalize();
        assert!(reaches_the_root(&d), "the loop is gone");
        assert_eq!(d.repairs, vec![("bone parent loop".to_string(), 1)]);
        assert!(!crashes_the_scene(d), "the repaired model plays");
    }

    // If this fails, a longer loop (A -> B -> C -> A) through IK bones hangs or crashes the
    // program; it must be cut too, counted once.
    #[test]
    fn three_bone_parent_loop_with_ik_is_cut_and_plays() {
        let mut d = crate::demo::mannequin();
        let (t, _, g) = ik_bones(&d);
        d.bones[g].parent = t as i32; // grandparent -> target -> parent -> grandparent
        d.finalize();
        assert!(reaches_the_root(&d), "the loop is gone");
        assert_eq!(d.repairs, vec![("bone parent loop".to_string(), 1)]);
        assert!(!crashes_the_scene(d), "the repaired model plays");
    }

    // If this fails, a correct model (no loops) is reported as having one.
    #[test]
    fn correct_bones_have_no_parent_loop() {
        let mut d = crate::demo::mannequin();
        d.finalize();
        assert!(d.repairs.is_empty(), "{}", d.repairs_text());
    }
}
