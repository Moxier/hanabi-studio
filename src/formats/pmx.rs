//! PMX 2.0 / 2.1 model reader, written from the public description of the file layout.

use super::reader::{Reader, Res};
use crate::model::*;
use glam::Vec3;

struct Globals {
    utf8: bool,
    extra_uv: u8,
    vertex_index: u8,
    texture_index: u8,
    material_index: u8,
    bone_index: u8,
    morph_index: u8,
    rigid_index: u8,
}

fn text(r: &mut Reader, g: &Globals) -> Res<String> {
    let len = r.i32()?;
    if len <= 0 {
        return Ok(String::new());
    }
    let b = r.bytes(len as usize)?;
    if g.utf8 {
        Ok(String::from_utf8_lossy(b).into_owned())
    } else {
        let u: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        Ok(String::from_utf16_lossy(&u))
    }
}

pub fn read(data: &[u8]) -> Res<ModelData> {
    let mut r = Reader::new(data);
    let magic = r.bytes(4)?;
    if &magic[..3] != b"PMX" {
        return Err("not a PMX file".into());
    }
    let _version = r.f32()?;
    let n = r.u8()? as usize;
    let gb = r.bytes(n)?;
    let gv = |i: usize, d: u8| gb.get(i).copied().unwrap_or(d);
    let g = Globals {
        utf8: gv(0, 0) == 1,
        extra_uv: gv(1, 0),
        vertex_index: gv(2, 4),
        texture_index: gv(3, 4),
        material_index: gv(4, 4),
        bone_index: gv(5, 4),
        morph_index: gv(6, 4),
        rigid_index: gv(7, 4),
    };
    let mut m = ModelData {
        name: text(&mut r, &g)?,
        name_en: text(&mut r, &g)?,
        comment: text(&mut r, &g)?,
        ..Default::default()
    };
    let _comment_en = text(&mut r, &g)?;

    // Vertices
    // smallest vertex: position, normal, uv, extra uvs, weight type, one bone, edge scale
    let n = r.i32()? as i64;
    let vc = r.count(n, 37 + 16 * g.extra_uv as usize + g.bone_index as usize, "vertices")?;
    m.vertices.reserve(vc);
    for _ in 0..vc {
        let pos = r.vec3()?;
        let normal = r.vec3()?;
        let uv = r.vec2()?;
        for _ in 0..g.extra_uv {
            r.vec4()?;
        }
        let kind = r.u8()?;
        let mut v = Vertex {
            pos,
            normal,
            uv,
            bones: [0; 4],
            weights: [0.0; 4],
            edge_scale: 1.0,
            sdef: None,
        };
        let bi = g.bone_index;
        match kind {
            0 => {
                v.bones[0] = r.index(bi, false)?;
                v.weights[0] = 1.0;
            }
            1 => {
                v.bones[0] = r.index(bi, false)?;
                v.bones[1] = r.index(bi, false)?;
                let w = r.f32()?;
                v.weights[0] = w;
                v.weights[1] = 1.0 - w;
            }
            2 | 4 => {
                for i in 0..4 {
                    v.bones[i] = r.index(bi, false)?;
                }
                for i in 0..4 {
                    v.weights[i] = r.f32()?;
                }
            }
            3 => {
                v.bones[0] = r.index(bi, false)?;
                v.bones[1] = r.index(bi, false)?;
                let w = r.f32()?;
                v.weights[0] = w;
                v.weights[1] = 1.0 - w;
                let c = r.vec3()?;
                let r0 = r.vec3()?;
                let r1 = r.vec3()?;
                v.sdef = Some([c, r0, r1]);
            }
            k => return Err(format!("unknown vertex weight type {k}")),
        }
        v.edge_scale = r.f32()?;
        m.vertices.push(v);
    }

    // Faces
    let n = r.i32()? as i64;
    let ic = r.count(n, g.vertex_index as usize, "face corners")?;
    m.indices.reserve(ic);
    for _ in 0..ic {
        m.indices.push(r.index(g.vertex_index, true)? as u32);
    }

    // Textures
    let n = r.i32()? as i64;
    let tc = r.count(n, 4, "textures")?;
    for _ in 0..tc {
        m.textures.push(text(&mut r, &g)?.replace('\\', "/"));
    }

    // Materials
    let n = r.i32()? as i64;
    let mc = r.count(n, 84 + 2 * g.texture_index as usize, "materials")?;
    for _ in 0..mc {
        let name = text(&mut r, &g)?;
        let name_en = text(&mut r, &g)?;
        let diffuse = r.vec4()?;
        let specular = r.vec3()?;
        let specular_power = r.f32()?;
        let ambient = r.vec3()?;
        let flags = r.u8()?;
        let edge_color = r.vec4()?;
        let edge_size = r.f32()?;
        let texture = r.index(g.texture_index, false)?;
        let sphere = r.index(g.texture_index, false)?;
        let sphere_mode = match r.u8()? {
            1 => SphereMode::Multiply,
            2 => SphereMode::Add,
            3 => SphereMode::SubTexture,
            _ => SphereMode::Off,
        };
        let shared = r.u8()?;
        let toon = if shared == 1 {
            Toon::Shared(r.u8()?)
        } else {
            let t = r.index(g.texture_index, false)?;
            if t < 0 {
                Toon::None
            } else {
                Toon::Texture(t)
            }
        };
        let memo = text(&mut r, &g)?;
        let index_count = r.i32()?.max(0) as u32;
        m.materials.push(Material {
            name,
            name_en,
            diffuse,
            specular,
            specular_power,
            ambient,
            double_sided: flags & 1 != 0,
            ground_shadow: flags & 2 != 0,
            cast_shadow: flags & 4 != 0,
            receive_shadow: flags & 8 != 0,
            edge: flags & 16 != 0,
            edge_color,
            edge_size,
            texture,
            sphere,
            sphere_mode,
            toon,
            index_count,
            memo,
        });
    }

    // Bones
    let n = r.i32()? as i64;
    let bc = r.count(n, 26 + g.bone_index as usize + (g.bone_index as usize).min(12), "bones")?;
    for _ in 0..bc {
        let name = text(&mut r, &g)?;
        let name_en = text(&mut r, &g)?;
        let position = r.vec3()?;
        let parent = r.index(g.bone_index, false)?;
        let level = r.i32()?;
        let flags = r.u16()?;
        let mut b = Bone::new(&name, position, parent);
        b.name_en = name_en;
        b.level = level;
        b.rotatable = flags & 0x0002 != 0;
        b.movable = flags & 0x0004 != 0;
        b.visible = flags & 0x0008 != 0;
        b.operable = flags & 0x0010 != 0;
        b.after_physics = flags & 0x1000 != 0;
        if flags & 0x0001 != 0 {
            b.tail_bone = r.index(g.bone_index, false)?;
        } else {
            b.tail_offset = r.vec3()?;
        }
        if flags & (0x0100 | 0x0200) != 0 {
            b.append_parent = r.index(g.bone_index, false)?;
            b.append_ratio = r.f32()?;
            b.append_rotate = flags & 0x0100 != 0;
            b.append_translate = flags & 0x0200 != 0;
            b.append_local = flags & 0x0080 != 0;
        }
        if flags & 0x0400 != 0 {
            b.fixed_axis = Some(r.vec3()?.normalize_or_zero());
        }
        if flags & 0x0800 != 0 {
            let x = r.vec3()?;
            let z = r.vec3()?;
            b.local_axes = Some((x, z));
        }
        if flags & 0x2000 != 0 {
            r.i32()?;
        }
        if flags & 0x0020 != 0 {
            let target = r.index(g.bone_index, false)?;
            let iterations = r.i32()?;
            let limit_angle = r.f32()?;
            let n = r.i32()? as i64;
            let lc = r.count(n, g.bone_index as usize + 1, "IK links")?;
            let mut links = Vec::new();
            for _ in 0..lc {
                let bone = r.index(g.bone_index, false)?;
                let has = r.u8()?;
                let limit = if has == 1 {
                    let a = r.vec3()?;
                    let c = r.vec3()?;
                    Some((a.min(c), a.max(c)))
                } else {
                    None
                };
                links.push(IkLink { bone, limit });
            }
            b.ik = Some(Ik { target, iterations, limit_angle, links });
        }
        m.bones.push(b);
    }

    // Morphs
    let n = r.i32()? as i64;
    let morph_count = r.count(n, 14, "expressions")?;
    for _ in 0..morph_count {
        let name = text(&mut r, &g)?;
        let name_en = text(&mut r, &g)?;
        let panel = r.u8()?;
        let kind = r.u8()?;
        // smallest entry of this kind of expression
        let entry = match kind {
            0 | 9 => g.morph_index as usize + 4,
            1 => g.vertex_index as usize + 12,
            2 => g.bone_index as usize + 28,
            3..=7 => g.vertex_index as usize + 16,
            8 => g.material_index as usize + 113,
            10 => g.rigid_index as usize + 25,
            _ => 1,
        };
        let n = r.i32()? as i64;
        let oc = r.count(n, entry, "expression entries")?;
        let k = match kind {
            0 => {
                let mut v = Vec::new();
                for _ in 0..oc {
                    v.push((r.index(g.morph_index, false)?, r.f32()?));
                }
                MorphKind::Group(v)
            }
            1 => {
                let mut v = Vec::new();
                for _ in 0..oc {
                    v.push((r.index(g.vertex_index, true)? as u32, r.vec3()?));
                }
                MorphKind::Vertex(v)
            }
            2 => {
                let mut v = Vec::new();
                for _ in 0..oc {
                    v.push((r.index(g.bone_index, false)?, r.vec3()?, r.quat()?));
                }
                MorphKind::Bone(v)
            }
            3..=7 => {
                let mut v = Vec::new();
                for _ in 0..oc {
                    v.push((r.index(g.vertex_index, true)? as u32, r.vec4()?));
                }
                if kind == 3 {
                    MorphKind::Uv(v)
                } else {
                    MorphKind::Uv(Vec::new())
                }
            }
            8 => {
                let mut v = Vec::new();
                for _ in 0..oc {
                    v.push(MaterialMorphOffset {
                        material: r.index(g.material_index, false)?,
                        additive: r.u8()? == 1,
                        diffuse: r.vec4()?,
                        specular: r.vec3()?,
                        specular_power: r.f32()?,
                        ambient: r.vec3()?,
                        edge_color: r.vec4()?,
                        edge_size: r.f32()?,
                        texture_tint: r.vec4()?,
                        sphere_tint: r.vec4()?,
                        toon_tint: r.vec4()?,
                    });
                }
                MorphKind::Material(v)
            }
            9 => {
                let mut v = Vec::new();
                for _ in 0..oc {
                    v.push((r.index(g.morph_index, false)?, r.f32()?));
                }
                MorphKind::Flip(v)
            }
            10 => {
                let mut v = Vec::new();
                for _ in 0..oc {
                    v.push((r.index(g.rigid_index, false)?, r.u8()? == 1, r.vec3()?, r.vec3()?));
                }
                MorphKind::Impulse(v)
            }
            k => return Err(format!("unknown morph type {k}")),
        };
        m.morphs.push(Morph { name, name_en, panel, kind: k });
    }

    // Display frames
    let n = r.i32()? as i64;
    let fc = r.count(n, 13, "display lists")?;
    for _ in 0..fc {
        let name = text(&mut r, &g)?;
        let _en = text(&mut r, &g)?;
        let special = r.u8()? == 1;
        let n = r.i32()? as i64;
        let ec = r.count(n, 1 + (g.bone_index.min(g.morph_index)) as usize, "display list entries")?;
        let mut items = Vec::new();
        for _ in 0..ec {
            let t = r.u8()?;
            if t == 0 {
                items.push((false, r.index(g.bone_index, false)?));
            } else {
                items.push((true, r.index(g.morph_index, false)?));
            }
        }
        m.frames.push(DisplayFrame { name, special, items });
    }

    // Rigid bodies (missing in some stripped files, so stop gracefully)
    if r.remaining() >= 4 {
        let n = r.i32()? as i64;
        let rc = r.count(n, 69 + g.bone_index as usize, "rigid bodies")?;
        for _ in 0..rc {
            let name = text(&mut r, &g)?;
            let _en = text(&mut r, &g)?;
            let bone = r.index(g.bone_index, false)?;
            let group = r.u8()?;
            let mask = r.u16()?;
            let shape = match r.u8()? {
                0 => Shape::Sphere,
                1 => Shape::Box,
                _ => Shape::Capsule,
            };
            m.rigid_bodies.push(RigidBody {
                name,
                bone,
                group,
                mask,
                shape,
                size: r.vec3()?,
                position: r.vec3()?,
                rotation: r.vec3()?,
                mass: r.f32()?,
                linear_damping: r.f32()?,
                angular_damping: r.f32()?,
                restitution: r.f32()?,
                friction: r.f32()?,
                mode: match r.u8()? {
                    0 => RigidMode::FollowBone,
                    1 => RigidMode::Physics,
                    _ => RigidMode::PhysicsWithBonePosition,
                },
            });
        }
    }
    if r.remaining() >= 4 {
        let n = r.i32()? as i64;
        let jc = r.count(n, 105 + 2 * g.rigid_index as usize, "joints")?;
        for _ in 0..jc {
            let name = text(&mut r, &g)?;
            let _en = text(&mut r, &g)?;
            let _kind = r.u8()?;
            m.joints.push(Joint {
                name,
                a: r.index(g.rigid_index, false)?,
                b: r.index(g.rigid_index, false)?,
                position: r.vec3()?,
                rotation: r.vec3()?,
                lin_min: r.vec3()?,
                lin_max: r.vec3()?,
                ang_min: r.vec3()?,
                ang_max: r.vec3()?,
                spring_lin: r.vec3()?,
                spring_ang: r.vec3()?,
            });
        }
    }
    // PMX 2.1 soft bodies are not simulated; they are ignored.
    let _ = Vec3::ZERO;
    m.finalize();
    Ok(m)
}

// Tests for the PMX reader. The test model is written here byte by byte (the same tiny model
// as tests/fixtures/make_pmx.py), so no third-party model file is needed.
#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Knobs to break the tiny model on purpose.
    #[derive(Clone)]
    pub struct TinyPmx {
        pub vertex_count: Option<i32>,
        pub first_face: i32,
        pub second_bone_parent: i32,
        pub rigid_bone: i32,
        pub joint_b: i32,
        /// Faces the material says it has (the file has 48).
        pub material_faces: Option<i32>,
        /// Leave the last face index out of the file (47 instead of 48).
        pub short_faces: bool,
    }

    impl Default for TinyPmx {
        fn default() -> Self {
            Self { vertex_count: None, first_face: 0, second_bone_parent: 0, rigid_bone: 1, joint_b: 1, material_faces: None, short_faces: false }
        }
    }

    fn text(out: &mut Vec<u8>, s: &str) {
        let b: Vec<u8> = s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        out.extend((b.len() as i32).to_le_bytes());
        out.extend(b);
    }
    fn i32s(out: &mut Vec<u8>, v: &[i32]) {
        for x in v {
            out.extend(x.to_le_bytes());
        }
    }
    fn f32s(out: &mut Vec<u8>, v: &[f32]) {
        for x in v {
            out.extend(x.to_le_bytes());
        }
    }

    impl TinyPmx {
        /// The file, and where its display frames end (the physics sections after them are
        /// optional: a file may stop there).
        pub fn bytes(&self) -> (Vec<u8>, usize) {
            let mut o = Vec::new();
            o.extend(b"PMX ");
            f32s(&mut o, &[2.0]);
            o.extend([8, 0, 0, 4, 4, 4, 4, 4, 4]); // UTF-16, no extra uv, all indices 4 bytes
            text(&mut o, "テストモデル");
            text(&mut o, "Test model");
            text(&mut o, "generated for loader tests");
            text(&mut o, "");
            // 12 vertices in three rings of a box column, weighted between two bones
            let mut verts = Vec::new();
            for (ring, y) in [0.0f32, 5.0, 10.0].into_iter().enumerate() {
                for (x, z) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    verts.push(([x, y, z], [x * 0.7, 0.0, z * 0.7], [0.5, ring as f32 / 2.0], 1.0 - ring as f32 / 2.0));
                }
            }
            i32s(&mut o, &[self.vertex_count.unwrap_or(verts.len() as i32)]);
            for (p, n, uv, w) in &verts {
                f32s(&mut o, p);
                f32s(&mut o, n);
                f32s(&mut o, uv);
                o.push(1); // two bones
                i32s(&mut o, &[0, 1]);
                f32s(&mut o, &[*w, 1.0]);
            }
            let mut faces = Vec::new();
            for ring in 0..2 {
                for k in 0..4 {
                    let a = ring * 4 + k;
                    let b = ring * 4 + (k + 1) % 4;
                    faces.extend([a, a + 4, b, b, a + 4, b + 4]);
                }
            }
            faces[0] = self.first_face;
            let full = faces.len() as i32;
            if self.short_faces {
                faces.pop();
            }
            i32s(&mut o, &[faces.len() as i32]);
            i32s(&mut o, &faces);
            i32s(&mut o, &[0]); // no textures
            i32s(&mut o, &[1]); // one material
            text(&mut o, "body");
            text(&mut o, "body");
            f32s(&mut o, &[0.8, 0.5, 0.6, 1.0, 0.2, 0.2, 0.2, 10.0, 0.4, 0.25, 0.3]);
            o.push(0x1E);
            f32s(&mut o, &[0.0, 0.0, 0.0, 1.0, 1.0]);
            i32s(&mut o, &[-1, -1]);
            o.extend([0, 1, 1]);
            text(&mut o, "");
            i32s(&mut o, &[self.material_faces.unwrap_or(full)]);
            // two bones: センター and 上半身 under it
            i32s(&mut o, &[2]);
            for (name, p, parent, flags) in [("センター", [0.0f32, 0.0, 0.0], -1, 0x001Eu16), ("上半身", [0.0, 5.0, 0.0], self.second_bone_parent, 0x001A)] {
                text(&mut o, name);
                text(&mut o, "");
                f32s(&mut o, &p);
                i32s(&mut o, &[parent, 0]);
                o.extend(flags.to_le_bytes());
                f32s(&mut o, &[0.0, 2.0, 0.0]);
            }
            // a vertex morph widening the top ring
            i32s(&mut o, &[1]);
            text(&mut o, "あ");
            text(&mut o, "a");
            o.extend([3, 1]);
            i32s(&mut o, &[4]);
            for i in 8..12 {
                i32s(&mut o, &[i]);
                f32s(&mut o, &[0.5, 0.5, 0.0]);
            }
            // display frames
            i32s(&mut o, &[2]);
            text(&mut o, "Root");
            text(&mut o, "Root");
            o.push(1);
            i32s(&mut o, &[1]);
            o.push(0);
            i32s(&mut o, &[0]);
            text(&mut o, "表情");
            text(&mut o, "Exp");
            o.push(1);
            i32s(&mut o, &[1]);
            o.push(1);
            i32s(&mut o, &[0]);
            let frames_end = o.len();
            // rigid bodies: one following the centre bone, one simulated on the upper bone
            i32s(&mut o, &[2]);
            for (name, bone, pos, mode) in [("base", 0, [0.0f32, 2.5, 0.0], 0u8), ("top", self.rigid_bone, [0.0, 7.5, 0.0], 1)] {
                text(&mut o, name);
                text(&mut o, "");
                i32s(&mut o, &[bone]);
                o.push(0);
                o.extend(0xFFFFu16.to_le_bytes());
                o.push(2);
                f32s(&mut o, &[1.0, 4.0, 0.0]);
                f32s(&mut o, &pos);
                f32s(&mut o, &[0.0, 0.0, 0.0, 1.0, 0.5, 0.5, 0.0, 0.5]);
                o.push(mode);
            }
            // one joint between them
            i32s(&mut o, &[1]);
            text(&mut o, "j");
            text(&mut o, "");
            o.push(0);
            i32s(&mut o, &[0, self.joint_b]);
            f32s(&mut o, &[0.0, 5.0, 0.0, 0.0, 0.0, 0.0]);
            f32s(&mut o, &[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -0.3, -0.3, -0.3, 0.3, 0.3, 0.3, 0.0, 0.0, 0.0, 10.0, 10.0, 10.0]);
            (o, frames_end)
        }
    }

    /// Read without letting a crash (panic) take the test program down.
    fn read_safely(data: &[u8]) -> Result<Res<ModelData>, String> {
        let data = data.to_vec();
        std::panic::catch_unwind(move || read(&data)).map_err(|_| "the reader crashed".to_string())
    }

    // If this fails, a correct PMX model loads with wrong names, shape, bones, morphs or
    // physics (the model looks or moves wrong).
    #[test]
    fn tiny_pmx_reads_back_exactly() {
        let m = read(&TinyPmx::default().bytes().0).expect("the tiny model reads");
        assert_eq!(m.name, "テストモデル");
        assert_eq!(m.name_en, "Test model");
        assert_eq!(m.vertices.len(), 12);
        assert_eq!(m.vertices[5].pos, Vec3::new(1.0, 5.0, -1.0));
        assert!((m.vertices[4].weights[0] - 0.5).abs() < 1e-6, "the weights are kept");
        assert_eq!(m.indices.len(), 48);
        assert_eq!(m.materials.len(), 1);
        assert_eq!(m.materials[0].index_count, 48);
        assert_eq!(m.bones.len(), 2);
        assert_eq!(m.bones[0].name, "センター");
        assert_eq!(m.bones[1].parent, 0);
        assert_eq!(m.bones[1].position, Vec3::new(0.0, 5.0, 0.0));
        assert_eq!(m.morphs.len(), 1);
        assert!(matches!(&m.morphs[0].kind, MorphKind::Vertex(v) if v.len() == 4));
        assert_eq!(m.rigid_bodies.len(), 2);
        assert_eq!(m.rigid_bodies[1].mode, RigidMode::Physics);
        assert_eq!(m.rigid_bodies[1].position, Vec3::new(0.0, 7.5, 0.0));
        assert_eq!(m.joints.len(), 1);
        assert_eq!((m.joints[0].a, m.joints[0].b), (0, 1));
    }

    // If this fails, a PMX file that was cut short (an interrupted download or copy) crashes
    // the program, or opens as a broken model instead of giving an error. A file may stop
    // right after the display frames (some tools strip the physics); that one opens.
    #[test]
    fn pmx_cut_short_anywhere_gives_an_error_not_a_crash() {
        let (data, frames_end) = TinyPmx::default().bytes();
        for cut in 0..data.len() {
            match read_safely(&data[..cut]) {
                Err(e) => panic!("cut at byte {cut}: {e}"),
                Ok(Ok(_)) if cut < frames_end => panic!("cut at byte {cut} (of {}) opened as if it were whole", data.len()),
                _ => {}
            }
        }
    }

    // If this fails, random or wrong files (an empty file, a picture renamed to .pmx) open as
    // a model or crash.
    #[test]
    fn files_that_are_not_pmx_are_refused() {
        for bad in [&b""[..], b"PMX", b"PNG\x89 not a model at all", &[0u8; 64]] {
            assert!(matches!(read_safely(bad), Ok(Err(_))), "{bad:?} should be refused");
        }
    }

    // If this fails, a damaged file claiming a million vertices with no data behind them
    // crashes or hangs instead of giving an error.
    #[test]
    fn pmx_claiming_more_vertices_than_it_holds_is_refused() {
        let data = TinyPmx { vertex_count: Some(1_000_000), ..Default::default() }.bytes().0;
        assert!(matches!(read_safely(&data), Ok(Err(_))));
    }

    // If this fails, a damaged file claiming two billion vertices makes the program try to
    // reserve hundreds of gigabytes before reading anything, and it closes at once. It must
    // give a clear "damaged file" error instead.
    #[test]
    fn pmx_claiming_billions_of_vertices_is_refused() {
        let data = TinyPmx { vertex_count: Some(i32::MAX), ..Default::default() }.bytes().0;
        match read_safely(&data) {
            Ok(Err(e)) => assert!(e.contains("damaged") && e.contains("vertices"), "message: {e}"),
            other => panic!("expected a damaged-file error, got {:?}", other.map(|r| r.map(|m| m.vertices.len()))),
        }
    }

    // If this fails, a correct model that uses -1 ("none") in the usual places (no parent, no
    // texture) is reported as damaged, or changed by the repair.
    #[test]
    fn correct_pmx_with_none_values_has_nothing_to_repair() {
        let m = read(&TinyPmx::default().bytes().0).unwrap();
        assert_eq!(m.bones[0].parent, -1, "the tiny model uses -1 for the centre's parent");
        assert_eq!(m.materials[0].texture, -1, "and for its missing texture");
        assert!(m.repairs.is_empty(), "nothing to repair, got: {}", m.repairs_text());
        assert_eq!(m.repair_count(), 0);
        assert_eq!(m.indices.len(), 48);
    }

    // If this fails, a face pointing at a vertex that doesn't exist is kept (the model draws
    // garbage) instead of being removed with a warning.
    #[test]
    fn pmx_with_a_face_pointing_at_a_missing_vertex_is_repaired_with_a_warning() {
        let m = read(&TinyPmx { first_face: 999, ..Default::default() }.bytes().0).expect("opens");
        assert_eq!(m.indices.len(), 45, "that one triangle is removed");
        assert!(m.indices.iter().all(|&i| (i as usize) < m.vertices.len()));
        assert_eq!(m.materials[0].index_count, 45, "the material's face count follows");
        assert_eq!(m.repairs, vec![("face".to_string(), 1)]);
    }

    // If this fails, a bone whose parent doesn't exist isn't repaired (posing or playing the
    // model can then crash the program).
    #[test]
    fn pmx_with_a_bone_parent_out_of_range_is_repaired_with_a_warning() {
        let m = read(&TinyPmx { second_bone_parent: 57, ..Default::default() }.bytes().0).expect("opens");
        assert_eq!(m.bones[1].parent, -1, "the missing parent counts as none");
        assert_eq!(m.repairs, vec![("bone parent".to_string(), 1)]);
    }

    // If this fails, a rigid body on a missing bone or a joint to a missing part isn't
    // repaired, and the physics can break.
    #[test]
    fn pmx_with_physics_pointing_at_missing_parts_is_repaired_with_a_warning() {
        let m = read(&TinyPmx { rigid_bone: 40, ..Default::default() }.bytes().0).expect("opens");
        assert_eq!(m.rigid_bodies[1].bone, -1, "not attached to a bone");
        assert_eq!(m.repairs, vec![("physics part's bone".to_string(), 1)]);
        let m = read(&TinyPmx { joint_b: 9, ..Default::default() }.bytes().0).expect("opens");
        assert!(m.joints.is_empty(), "the joint to nothing is removed");
        assert_eq!(m.repairs, vec![("physics joint".to_string(), 1)]);
    }

    // If this fails, a material claiming more faces than the file has makes the program read
    // past the end of the faces (garbage or a crash when drawing).
    #[test]
    fn pmx_material_claiming_too_many_faces_is_cut_to_fit() {
        let m = read(&TinyPmx { material_faces: Some(60), ..Default::default() }.bytes().0).expect("opens");
        assert_eq!(m.materials[0].index_count, 48);
        assert_eq!(m.repairs, vec![("material face count".to_string(), 1)]);
        // 47 face indices in the file: cut to whole triangles (45)
        let m = read(&TinyPmx { short_faces: true, ..Default::default() }.bytes().0).expect("opens");
        assert_eq!(m.materials[0].index_count, 45);
        assert_eq!(m.materials[0].index_count % 3, 0);
        assert_eq!(m.repairs, vec![("material face count".to_string(), 1)]);
    }

    // If this fails, opening a damaged model doesn't tell the person (or tells them about a
    // correct one): the load message must warn once, only for damaged files.
    #[test]
    fn loading_a_damaged_pmx_warns_once_and_a_correct_one_does_not() {
        let dir = std::env::temp_dir().join(format!("hanabi-test-repair-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let good = dir.join("good.pmx");
        let bad = dir.join("bad.pmx");
        std::fs::write(&good, TinyPmx::default().bytes().0).unwrap();
        std::fs::write(&bad, TinyPmx { second_bone_parent: 57, first_face: 999, joint_b: 9, ..Default::default() }.bytes().0).unwrap();
        let mut scene = crate::scene::Scene::new();
        scene.models.clear();
        let msg = scene.load_path(&good).expect("the good model opens");
        assert!(!msg.contains('⚠'), "no warning for a correct model: {msg}");
        let msg = scene.load_path(&bad).expect("the damaged model opens");
        assert_eq!(msg.matches('⚠').count(), 1, "one warning: {msg}");
        assert!(msg.contains("3 broken links"), "{msg}");
        assert_eq!(scene.models[1].data.repairs_text(), "1 bone parent, 1 face, 1 physics joint");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Add a model to a scene with physics on and play ten frames; true when that crashed.
    fn crashes_the_scene(t: TinyPmx) -> bool {
        let Ok(m) = read(&t.bytes().0) else { return false };
        std::panic::catch_unwind(move || {
            let mut scene = crate::scene::Scene::new();
            scene.models.clear();
            scene.stage.physics = true;
            scene.add_model(m);
            scene.playing = true;
            for f in 0..10 {
                scene.frame = f as f32;
                scene.evaluate();
            }
        })
        .is_err()
    }

    // If this fails, opening a model whose bone points at a parent that doesn't exist crashes
    // the whole program (the user loses unsaved work).
    #[test]
    fn pmx_with_a_missing_bone_parent_does_not_crash_the_scene() {
        assert!(!crashes_the_scene(TinyPmx { second_bone_parent: 57, ..Default::default() }));
    }

    // If this fails, opening a model whose physics part sits on a bone that doesn't exist
    // crashes the whole program.
    #[test]
    fn pmx_with_a_rigid_body_on_a_missing_bone_does_not_crash_the_scene() {
        assert!(!crashes_the_scene(TinyPmx { rigid_bone: 40, ..Default::default() }));
    }

    // If this fails, opening a model whose joint links a physics part that doesn't exist
    // crashes the whole program.
    #[test]
    fn pmx_with_a_joint_to_a_missing_part_does_not_crash_the_scene() {
        assert!(!crashes_the_scene(TinyPmx { joint_b: 9, ..Default::default() }));
    }

    // If this fails, opening a model with a face pointing at a missing vertex crashes the
    // program (on the CPU side; the GPU side isn't tested here).
    #[test]
    fn pmx_with_a_face_to_a_missing_vertex_does_not_crash_the_scene() {
        assert!(!crashes_the_scene(TinyPmx { first_face: 999, ..Default::default() }));
    }

    // If this fails, a model with every kind of broken link at once crashes the program when
    // it is added to the scene and played with physics.
    #[test]
    fn pmx_with_everything_broken_at_once_still_plays_in_the_scene() {
        assert!(!crashes_the_scene(TinyPmx { second_bone_parent: 57, first_face: 999, rigid_bone: 40, joint_b: 9, material_faces: Some(60), ..Default::default() }));
    }
}
