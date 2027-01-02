//! The main camera's near and far planes, fitted every frame to what is in view.
//!
//! A depth buffer has a fixed number of steps between the near and far plane, crowded towards
//! the near one: with a fixed near of 0.5 a telephoto shot from 1,300 units away gets steps of
//! about 0.2 units, too coarse to tell a cloak from the lining under it. Fitting the planes to
//! the models in view keeps the steps tiny at any distance.
//!
//! What counts: shown models and props (dancers, stage models, accessories), their onion-skin
//! ghosts, and their mirror images when a mirror floor or water reflects them. The floor,
//! water surface, particles and light beams don't count: they are drawn with depth clamping, so
//! they can't be cut off by the planes (see `render`). Sky and background pictures are drawn
//! without depth at all.
//!
//! How a model is bounded: each bone gets the rest-pose box of the vertices it moves (with
//! their vertex-morph offsets); skinning blends those bones' transforms, so every posed vertex
//! lies inside the box of the transformed boxes. Big rigid parts (a stage, a sky dome, a long
//! floor) are split into small groups of triangles instead, and a group that reaches towards
//! the camera is clipped to the view exactly, so a stage that surrounds the camera only pulls
//! the near plane in as far as its nearest part actually in the picture.

use crate::model::{ModelData, MorphKind};
use glam::{Mat4, Vec3, Vec4};

/// Never nearer than this (also the planes used when nothing is in view).
pub const MIN_NEAR: f32 = 0.5;
pub const DEFAULT_FAR: f32 = 4000.0;

/// The main camera's near and far planes for one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DepthRange {
    pub near: f32,
    pub far: f32,
}

impl Default for DepthRange {
    fn default() -> Self {
        Self { near: MIN_NEAR, far: DEFAULT_FAR }
    }
}

impl DepthRange {
    /// A depth-buffer value (0..1) as view-space depth (distance in front of the camera), like
    /// the shaders' lin_depth().
    pub fn lin_depth(self, d01: f32, ortho: bool) -> f32 {
        let (n, f) = (self.near, self.far);
        if ortho {
            n + d01 * (f - n)
        } else {
            let z = d01 * 2.0 - 1.0;
            2.0 * n * f / (f + n - z * (f - n))
        }
    }
    /// The depth-buffer value (0..1) of a view-space depth (the inverse of `lin_depth`).
    #[cfg(test)]
    pub fn depth01(self, depth: f32, ortho: bool) -> f32 {
        let (n, f) = (self.near, self.far);
        if ortho {
            (depth - n) / (f - n)
        } else {
            let z = (f + n - 2.0 * n * f / depth) / (f - n);
            z * 0.5 + 0.5
        }
    }
}

/// A bone box bigger than this (diagonal, scene units) with rigid triangles is split into
/// triangle groups.
const BIG_PART: f32 = 40.0;
/// Triangles per group when a big rigid part is split.
const LEAF_TRIS: usize = 32;

/// One group of rigid triangles of a big part, in rest pose.
#[derive(Clone, Debug)]
pub struct Leaf {
    pub bone: usize,
    pub min: Vec3,
    pub max: Vec3,
    pub tris: Vec<[Vec3; 3]>,
}

/// What bounds a model's mesh in any pose, worked out once when it loads.
#[derive(Clone, Debug, Default)]
pub struct DepthBounds {
    /// (bone, rest box of the vertices it moves).
    pub bones: Vec<(usize, Vec3, Vec3)>,
    /// Big rigid parts, as triangle groups.
    pub leaves: Vec<Leaf>,
}

fn grow(b: &mut Option<(Vec3, Vec3)>, p: Vec3) {
    *b = Some(match *b {
        Some((lo, hi)) => (lo.min(p), hi.max(p)),
        None => (p, p),
    });
}

impl DepthBounds {
    pub fn build(data: &ModelData) -> Self {
        let nv = data.vertices.len();
        let nb = data.bones.len().max(1);
        // every vertex-morph offset of each vertex, both ways (a weight may be negative)
        let mut moved: Vec<Vec<Vec3>> = vec![Vec::new(); nv];
        for m in &data.morphs {
            if let MorphKind::Vertex(list) = &m.kind {
                for (vi, off) in list {
                    if let Some(v) = moved.get_mut(*vi as usize) {
                        v.push(*off);
                    }
                }
            }
        }
        let bones_of = |vi: usize| -> Vec<usize> {
            let v = &data.vertices[vi];
            let mut out: Vec<usize> = (0..4).filter(|&k| v.weights[k] > 0.0 && v.bones[k] >= 0).map(|k| (v.bones[k] as usize).min(nb - 1)).collect();
            if out.is_empty() {
                out.push(v.bones[0].max(0) as usize % nb);
            }
            out.sort_unstable();
            out.dedup();
            out
        };
        let vbones: Vec<Vec<usize>> = (0..nv).map(bones_of).collect();
        let put = |boxes: &mut Vec<Option<(Vec3, Vec3)>>, vi: usize| {
            let p = data.vertices[vi].pos;
            for &b in &vbones[vi] {
                grow(&mut boxes[b], p);
                for off in &moved[vi] {
                    grow(&mut boxes[b], p + *off);
                    grow(&mut boxes[b], p - *off);
                }
            }
        };
        let mut boxes: Vec<Option<(Vec3, Vec3)>> = vec![None; nb];
        for vi in 0..nv {
            put(&mut boxes, vi);
        }
        // big bones: their rigid triangles (all three corners on that bone alone, no morphs)
        let big: Vec<bool> = boxes.iter().map(|b| b.is_some_and(|(lo, hi)| (hi - lo).length() > BIG_PART)).collect();
        let rigid_on = |vi: usize| -> Option<usize> {
            let b = &vbones[vi];
            (b.len() == 1 && moved[vi].is_empty()).then(|| b[0])
        };
        let mut rigid_tris: Vec<Vec<[Vec3; 3]>> = vec![Vec::new(); nb];
        let mut in_leaf = vec![false; nv];
        let mut loose = vec![false; nv];
        for t in data.indices.chunks_exact(3) {
            let [a, b, c] = [t[0] as usize, t[1] as usize, t[2] as usize];
            if a >= nv || b >= nv || c >= nv {
                continue;
            }
            match (rigid_on(a), rigid_on(b), rigid_on(c)) {
                (Some(x), Some(y), Some(z)) if x == y && y == z && big[x] => {
                    rigid_tris[x].push([data.vertices[a].pos, data.vertices[b].pos, data.vertices[c].pos]);
                    in_leaf[a] = true;
                    in_leaf[b] = true;
                    in_leaf[c] = true;
                }
                _ => {
                    loose[a] = true;
                    loose[b] = true;
                    loose[c] = true;
                }
            }
        }
        if big.iter().any(|b| *b) {
            // the big bones' boxes hold only what isn't in a triangle group
            for (b, bx) in boxes.iter_mut().enumerate() {
                if big[b] {
                    *bx = None;
                }
            }
            for vi in 0..nv {
                if vbones[vi].iter().any(|b| big[*b]) && (loose[vi] || !in_leaf[vi]) {
                    let p = data.vertices[vi].pos;
                    for &b in vbones[vi].iter().filter(|b| big[**b]) {
                        grow(&mut boxes[b], p);
                        for off in &moved[vi] {
                            grow(&mut boxes[b], p + *off);
                            grow(&mut boxes[b], p - *off);
                        }
                    }
                }
            }
        }
        let mut leaves = Vec::new();
        for (b, tris) in rigid_tris.into_iter().enumerate() {
            if !tris.is_empty() {
                split(b, tris, &mut leaves, 0);
            }
        }
        let bones = boxes.into_iter().enumerate().filter_map(|(b, bx)| bx.map(|(lo, hi)| (b, lo, hi))).collect();
        Self { bones, leaves }
    }
}

fn tri_box(tris: &[[Vec3; 3]]) -> (Vec3, Vec3) {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for t in tris {
        for p in t {
            lo = lo.min(*p);
            hi = hi.max(*p);
        }
    }
    (lo, hi)
}

fn split(bone: usize, mut tris: Vec<[Vec3; 3]>, out: &mut Vec<Leaf>, depth: u32) {
    let (lo, hi) = tri_box(&tris);
    if tris.len() <= LEAF_TRIS || depth > 24 {
        out.push(Leaf { bone, min: lo, max: hi, tris });
        return;
    }
    let size = hi - lo;
    let axis = if size.x >= size.y && size.x >= size.z { 0 } else if size.y >= size.z { 1 } else { 2 };
    let key = |t: &[Vec3; 3]| (t[0] + t[1] + t[2])[axis];
    tris.sort_unstable_by(|a, b| key(a).total_cmp(&key(b)));
    let rest = tris.split_off(tris.len() / 2);
    split(bone, tris, out, depth + 1);
    split(bone, rest, out, depth + 1);
}

/// One thing to fit: a model (or ghost) placed with `world`, posed with `skin`.
pub struct Item<'a> {
    pub world: Mat4,
    pub skin: &'a [Mat4],
    pub bounds: &'a DepthBounds,
}

/// Running nearest/farthest depth of what's in view.
struct Fit {
    view: Mat4,
    vp: Mat4,
    lo: f32,
    hi: f32,
}

/// A point in clip space (from the frame's projection; only x, y, w matter) and its depth.
#[derive(Clone, Copy)]
struct P {
    c: Vec4,
    d: f32,
}

impl Fit {
    fn point(&self, m: &Mat4, p: Vec3) -> P {
        let w = *m * p.extend(1.0);
        P { c: self.vp * w, d: -(self.view * w).z }
    }
    /// The corners of a box (rest space, placed by `m`), or None when it's wholly off-screen.
    fn corners(&self, m: &Mat4, lo: Vec3, hi: Vec3) -> Option<[P; 8]> {
        let mut out = [P { c: Vec4::ZERO, d: 0.0 }; 8];
        for (i, o) in out.iter_mut().enumerate() {
            let p = Vec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z });
            *o = self.point(m, p);
        }
        for plane in 0..5 {
            if out.iter().all(|p| side(p, plane) < 0.0) {
                return None;
            }
        }
        Some(out)
    }
    fn take(&mut self, d0: f32, d1: f32) {
        self.lo = self.lo.min(d0);
        self.hi = self.hi.max(d1);
    }
    fn bone_box(&mut self, m: &Mat4, lo: Vec3, hi: Vec3) {
        if let Some(c) = self.corners(m, lo, hi) {
            let d0 = c.iter().map(|p| p.d).fold(f32::INFINITY, f32::min);
            let d1 = c.iter().map(|p| p.d).fold(f32::NEG_INFINITY, f32::max);
            self.take(d0, d1);
        }
    }
    fn leaf(&mut self, m: &Mat4, leaf: &Leaf) {
        let Some(c) = self.corners(m, leaf.min, leaf.max) else { return };
        let d0 = c.iter().map(|p| p.d).fold(f32::INFINITY, f32::min);
        let d1 = c.iter().map(|p| p.d).fold(f32::NEG_INFINITY, f32::max);
        // a group well clear of the camera counts by its box; one reaching towards the camera
        // counts by the parts of its triangles actually in view
        if d0 > MIN_NEAR && d0 > 0.5 * d1 {
            self.take(d0, d1);
            return;
        }
        for t in &leaf.tris {
            let poly: Vec<P> = t.iter().map(|p| self.point(m, *p)).collect();
            if let Some((a, b)) = clip_depths(poly) {
                self.take(a, b);
            }
        }
    }
}

/// Signed distance to the frame's sides (planes 0..3) and the camera plane (4); >= 0 is inside.
fn side(p: &P, plane: usize) -> f32 {
    match plane {
        0 => p.c.w - p.c.x,
        1 => p.c.w + p.c.x,
        2 => p.c.w - p.c.y,
        3 => p.c.w + p.c.y,
        _ => p.d - 1e-3,
    }
}

/// The nearest and farthest depth of a polygon's part inside the view (None: none of it is).
fn clip_depths(mut poly: Vec<P>) -> Option<(f32, f32)> {
    for plane in 0..5 {
        let mut out = Vec::with_capacity(poly.len() + 2);
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            let (sa, sb) = (side(&a, plane), side(&b, plane));
            if sa >= 0.0 {
                out.push(a);
            }
            if (sa >= 0.0) != (sb >= 0.0) {
                let t = sa / (sa - sb);
                out.push(P { c: a.c + (b.c - a.c) * t, d: a.d + (b.d - a.d) * t });
            }
        }
        if out.is_empty() {
            return None;
        }
        poly = out;
    }
    let d0 = poly.iter().map(|p| p.d).fold(f32::INFINITY, f32::min);
    let d1 = poly.iter().map(|p| p.d).fold(f32::NEG_INFINITY, f32::max);
    Some((d0, d1))
}

/// The near and far planes for this frame: just in front of the nearest thing in view and just
/// behind the farthest, never nearer than `MIN_NEAR`; today's 0.5 / 4000 when nothing is in
/// view. `proj` is any projection of this frame's camera (only its sideways framing is used),
/// `extra` the copies to include as well (identity for the models themselves, plus the mirror
/// when the floor reflects).
pub fn fit(items: &[Item], extra: &[Mat4], view: Mat4, proj: Mat4) -> DepthRange {
    let mut f = Fit { view, vp: proj * view, lo: f32::INFINITY, hi: f32::NEG_INFINITY };
    for it in items {
        for x in extra {
            let base = *x * it.world;
            for (b, lo, hi) in &it.bounds.bones {
                let m = base * it.skin.get(*b).copied().unwrap_or(Mat4::IDENTITY);
                f.bone_box(&m, *lo, *hi);
            }
            for leaf in &it.bounds.leaves {
                let m = base * it.skin.get(leaf.bone).copied().unwrap_or(Mat4::IDENTITY);
                f.leaf(&m, leaf);
            }
        }
    }
    if !f.lo.is_finite() || !f.hi.is_finite() {
        return DepthRange::default();
    }
    // a little room for outlines, fur shells and the soft edges of the boxes
    let near = (f.lo - 3.0 - 0.002 * f.lo.abs()).max(MIN_NEAR);
    let far = (f.hi + 3.0 + 0.002 * f.hi.abs()).max(near + 1.0);
    DepthRange { near, far }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Vertex;
    use crate::scene::CameraState;

    fn vert(p: Vec3, bone: i32) -> Vertex {
        Vertex { pos: p, normal: Vec3::Y, uv: glam::Vec2::ZERO, bones: [bone, 0, 0, 0], weights: [1.0, 0.0, 0.0, 0.0], edge_scale: 1.0, sdef: None }
    }

    /// A box-shaped "model" (12 triangles) from `lo` to `hi`, on bone 0.
    fn box_model(lo: Vec3, hi: Vec3) -> ModelData {
        let mut d = ModelData::default();
        for i in 0..8 {
            d.vertices.push(vert(Vec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z }), 0));
        }
        d.indices = vec![0, 1, 3, 0, 3, 2, 4, 5, 7, 4, 7, 6, 0, 1, 5, 0, 5, 4, 2, 3, 7, 2, 7, 6, 0, 2, 6, 0, 6, 4, 1, 3, 7, 1, 7, 5];
        d
    }

    fn camera(distance: f32, fov: f32) -> CameraState {
        CameraState { target: Vec3::new(0.0, 10.0, 0.0), distance, fov, ..CameraState::default() }
    }

    fn range_of(models: &[ModelData], cam: &CameraState) -> DepthRange {
        let bounds: Vec<DepthBounds> = models.iter().map(DepthBounds::build).collect();
        let items: Vec<Item> = bounds.iter().map(|b| Item { world: Mat4::IDENTITY, skin: &[], bounds: b }).collect();
        fit(&items, &[Mat4::IDENTITY], cam.view(), cam.proj(16.0 / 9.0))
    }

    #[test]
    fn a_telephoto_shot_puts_the_near_plane_just_in_front_of_the_model() {
        // If this fails, a far-away camera with a narrow lens keeps a near plane far in front of
        // the model, and close layers (a cloak over its lining) turn black and stripy again.
        let dancer = box_model(Vec3::new(-4.0, 0.0, -3.0), Vec3::new(4.0, 20.0, 3.0));
        let r = range_of(&[dancer], &camera(-1300.0, 1.0));
        assert!(r.near > 1280.0 && r.near < 1297.0, "near {}", r.near);
        assert!(r.far > 1303.0 && r.far < 1320.0, "far {}", r.far);
        // depth steps of a 24-bit buffer at the model: far finer than the 0.2 units of before
        let step = 1300.0f32.powi(2) * (r.far - r.near) / (r.near * r.far * (1u32 << 24) as f32);
        assert!(step < 0.001, "step {step}");
    }

    #[test]
    fn the_default_camera_and_an_empty_view_keep_safe_planes() {
        // If this fails, the usual close shots lose depth precision, cut into the model, or an
        // empty scene gets odd planes.
        let dancer = box_model(Vec3::new(-4.0, 0.0, -3.0), Vec3::new(4.0, 20.0, 3.0));
        let cam = CameraState::default();
        let r = range_of(&[dancer], &cam);
        let d = cam.distance.abs();
        assert!(r.near >= MIN_NEAR && r.near < d - 3.0, "near {} at distance {d}", r.near);
        assert!(r.far > d + 3.0 && r.far <= DEFAULT_FAR, "far {}", r.far);
        assert_eq!(range_of(&[], &cam), DepthRange::default(), "nothing in view: today's 0.5 / 4000");
        // a model behind the camera or off to the side doesn't count
        let behind = box_model(Vec3::new(-1.0, 0.0, -400.0), Vec3::new(1.0, 2.0, -390.0));
        assert_eq!(range_of(&[behind], &camera(-45.0, 30.0)), DepthRange::default());
    }

    #[test]
    fn something_between_the_camera_and_the_model_is_never_cut_off() {
        // If this fails, a prop or a second dancer between a telephoto camera and the model is
        // clipped away by the fitted near plane.
        let dancer = box_model(Vec3::new(-4.0, 0.0, -3.0), Vec3::new(4.0, 20.0, 3.0));
        // the camera sits at z = +1300 looking at the dancer (distance is negative = in front)
        let eye_z = camera(-1300.0, 1.0).eye().z;
        let z = eye_z * 0.5;
        let prop = box_model(Vec3::new(-1.0, 9.0, z - 1.0), Vec3::new(1.0, 11.0, z + 1.0));
        let r = range_of(&[dancer, prop], &camera(-1300.0, 1.0));
        assert!(r.near < (eye_z - z).abs() - 1.0, "near {} cuts the prop at depth {}", r.near, (eye_z - z).abs());
    }

    #[test]
    fn a_stage_around_the_camera_only_pulls_the_near_plane_to_its_part_in_view() {
        // If this fails, loading a big stage or sky dome around a telephoto camera drops the
        // near plane back to 0.5 even though nothing near the camera is in the picture.
        let dancer = box_model(Vec3::new(-4.0, 0.0, -3.0), Vec3::new(4.0, 20.0, 3.0));
        // a 6000-unit floor quad under everything, and a far back wall behind the dancer
        let mut floor = ModelData::default();
        for p in [Vec3::new(-3000.0, -0.1, -3000.0), Vec3::new(3000.0, -0.1, -3000.0), Vec3::new(-3000.0, -0.1, 3000.0), Vec3::new(3000.0, -0.1, 3000.0)] {
            floor.vertices.push(vert(p, 0));
        }
        floor.indices = vec![0, 1, 3, 0, 3, 2];
        let cam = camera(-1300.0, 1.0);
        let r = range_of(&[dancer.clone(), floor.clone()], &cam);
        // the floor in the picture lies around the dancer's feet, so near stays close to her
        assert!(r.near > 1000.0, "near {}", r.near);
        // looking down at the floor from above, its nearest part in view sets the near plane
        let down = CameraState { target: Vec3::ZERO, rot: Vec3::new(60f32.to_radians(), 0.0, 0.0), distance: -40.0, fov: 30.0, ..CameraState::default() };
        let r = range_of(&[floor], &down);
        assert!(r.near >= MIN_NEAR && r.near < 40.0, "near {}", r.near);
    }

    #[test]
    fn depth_buffer_values_turn_back_into_the_same_distance_with_any_planes() {
        // If this fails, clicking in the view (focus pick, bone pick on the mesh) finds the
        // wrong distance once the planes are fitted to the shot.
        for r in [DepthRange::default(), DepthRange { near: 1285.0, far: 1316.0 }, DepthRange { near: 3.0, far: 90.0 }] {
            for t in [0.0f32, 0.1, 0.5, 0.9, 1.0] {
                let d = r.near + (r.far - r.near) * t;
                for ortho in [false, true] {
                    let back = r.lin_depth(r.depth01(d, ortho), ortho);
                    assert!((back - d).abs() < d * 1e-4 + 1e-3, "{r:?} {d} ortho {ortho}: {back}");
                }
            }
        }
    }
}
