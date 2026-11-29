//! PMD (legacy model) reader, written from the public description of the file layout.

use super::reader::{Reader, Res};
use crate::model::*;
use glam::Vec3;

pub fn read(data: &[u8]) -> Res<ModelData> {
    let mut r = Reader::new(data);
    if r.bytes(3)? != b"Pmd" {
        return Err("not a PMD file".into());
    }
    let _ver = r.f32()?;
    let mut m = ModelData {
        name: r.sjis_fixed(20)?,
        comment: r.sjis_fixed(256)?,
        ..Default::default()
    };

    let n = r.u32()? as i64;
    let vc = r.count(n, 38, "vertices")?;
    let mut edge_flags = Vec::with_capacity(vc);
    for _ in 0..vc {
        let pos = r.vec3()?;
        let normal = r.vec3()?;
        let uv = r.vec2()?;
        let b0 = r.u16()? as i32;
        let b1 = r.u16()? as i32;
        let w = r.u8()? as f32 / 100.0;
        let edge_off = r.u8()?;
        edge_flags.push(edge_off);
        m.vertices.push(Vertex {
            pos,
            normal,
            uv,
            bones: [b0, b1, 0, 0],
            weights: [w, 1.0 - w, 0.0, 0.0],
            edge_scale: if edge_off == 0 { 1.0 } else { 0.0 },
            sdef: None,
        });
    }
    let n = r.u32()? as i64;
    let ic = r.count(n, 2, "face corners")?;
    for _ in 0..ic {
        m.indices.push(r.u16()? as u32);
    }

    let n = r.u32()? as i64;
    let mc = r.count(n, 70, "materials")?;
    let mut tex_lookup: Vec<String> = Vec::new();
    let mut tex_index = |name: &str, list: &mut Vec<String>| -> i32 {
        if name.is_empty() {
            return -1;
        }
        if let Some(i) = list.iter().position(|t| t == name) {
            return i as i32;
        }
        list.push(name.to_string());
        (list.len() - 1) as i32
    };
    for i in 0..mc {
        let d = r.vec3()?;
        let alpha = r.f32()?;
        let specular_power = r.f32()?;
        let specular = r.vec3()?;
        let ambient = r.vec3()?;
        let toon = r.u8()?;
        let edge = r.u8()?;
        let index_count = r.u32()?;
        let texname = r.sjis_fixed(20)?;
        let mut tex = -1;
        let mut sph = -1;
        let mut sphere_mode = SphereMode::Off;
        for part in texname.split('*') {
            let lower = part.to_lowercase();
            if lower.ends_with(".sph") {
                sph = tex_index(part, &mut tex_lookup);
                sphere_mode = SphereMode::Multiply;
            } else if lower.ends_with(".spa") {
                sph = tex_index(part, &mut tex_lookup);
                sphere_mode = SphereMode::Add;
            } else if !part.is_empty() {
                tex = tex_index(part, &mut tex_lookup);
            }
        }
        m.materials.push(Material {
            name: format!("material{i}"),
            diffuse: d.extend(alpha),
            specular,
            specular_power,
            ambient,
            double_sided: alpha < 1.0,
            edge: edge == 1,
            edge_size: 1.0,
            texture: tex,
            sphere: sph,
            sphere_mode,
            toon: if toon == 255 { Toon::None } else { Toon::Shared(toon.min(9)) },
            index_count,
            ..Default::default()
        });
    }
    m.textures = tex_lookup;

    let n = r.u16()? as i64;
    let bc = r.count(n, 39, "bones")?;
    let mut bone_types = Vec::new();
    let mut ik_parents = Vec::new();
    for _ in 0..bc {
        let name = r.sjis_fixed(20)?;
        let parent = r.u16()?;
        let tail = r.u16()?;
        let kind = r.u8()?;
        let ikp = r.u16()?;
        let pos = r.vec3()?;
        let mut b = Bone::new(&name, pos, if parent == 0xFFFF { -1 } else { parent as i32 });
        b.tail_bone = if tail == 0xFFFF || tail == 0 { -1 } else { tail as i32 };
        b.movable = matches!(kind, 1 | 2);
        b.visible = !matches!(kind, 7);
        b.operable = !matches!(kind, 4 | 6 | 7);
        if kind == 5 || kind == 9 {
            b.append_parent = ikp as i32;
            b.append_rotate = true;
            b.append_ratio = if kind == 9 { tail as f32 * 0.01 } else { 1.0 };
            if kind == 9 {
                b.tail_bone = -1;
            }
        }
        if kind == 8 {
            // twist bone: axis along bone direction, filled later
        }
        bone_types.push(kind);
        ik_parents.push(ikp);
        m.bones.push(b);
    }

    let n = r.u16()? as i64;
    let ikc = r.count(n, 11, "IK settings")?;
    for _ in 0..ikc {
        let ik_bone = r.u16()? as usize;
        let target = r.u16()? as i32;
        let n = r.u8()? as i64;
        let chain = r.count(n, 2, "IK links")?;
        let iterations = r.u16()? as i32;
        let limit = r.f32()?;
        let mut links = Vec::new();
        for _ in 0..chain {
            let li = r.u16()? as i32;
            let name = m.bones.get(li as usize).map(|b| b.name.clone()).unwrap_or_default();
            let limit = if name.contains("ひざ") {
                Some((Vec3::new(-std::f32::consts::PI, 0.0, 0.0), Vec3::new(-0.008, 0.0, 0.0)))
            } else {
                None
            };
            links.push(IkLink { bone: li, limit });
        }
        if let Some(b) = m.bones.get_mut(ik_bone) {
            // PMD stores the per-iteration limit in units of 4 radians.
            b.ik = Some(Ik { target, iterations, limit_angle: limit * 4.0, links });
            b.level = 0;
        }
    }
    // Bones bent by IK are evaluated after the IK bone in PMD; bump their level.
    let _ = &ik_parents;

    // Morphs (skins)
    let n = r.u16()? as i64;
    let sc = r.count(n, 25, "expressions")?;
    let mut base: Vec<u32> = Vec::new();
    for _ in 0..sc {
        let name = r.sjis_fixed(20)?;
        let n = r.u32()? as i64;
        let kind = r.u8()?;
        let n = r.count(n, 16, "expression entries")?;
        let mut offs = Vec::new();
        for _ in 0..n {
            let idx = r.u32()?;
            let p = r.vec3()?;
            offs.push((idx, p));
        }
        if kind == 0 {
            base = offs.iter().map(|o| o.0).collect();
            continue;
        }
        let v = offs
            .into_iter()
            .filter_map(|(i, p)| base.get(i as usize).map(|&vi| (vi, p)))
            .collect();
        m.morphs.push(Morph { name, name_en: String::new(), panel: kind, kind: MorphKind::Vertex(v) });
    }
    // Display lists
    let mut frames: Vec<DisplayFrame> = vec![
        DisplayFrame { name: "Root".into(), special: true, items: vec![(false, 0)] },
        DisplayFrame { name: "表情".into(), special: true, items: vec![] },
    ];
    let n = r.u8()? as i64;
    let mdc = r.count(n, 2, "expression list entries")?;
    for _ in 0..mdc {
        let i = r.u16()? as i32;
        if i > 0 {
            frames[1].items.push((true, i - 1));
        }
    }
    let n = r.u8()? as i64;
    let bnc = r.count(n, 50, "bone lists")?;
    for _ in 0..bnc {
        let name = r.sjis_fixed(50)?;
        frames.push(DisplayFrame { name: name.trim().to_string(), special: false, items: vec![] });
    }
    let n = r.u32()? as i64;
    let bdc = r.count(n, 3, "bone list entries")?;
    for _ in 0..bdc {
        let b = r.u16()? as i32;
        let f = r.u8()? as usize;
        if let Some(fr) = frames.get_mut(f + 1) {
            fr.items.push((false, b));
        }
    }
    m.frames = frames;

    // Optional English names
    if r.remaining() > 0 {
        let has_en = r.u8()?;
        if has_en == 1 {
            m.name_en = r.sjis_fixed(20)?;
            r.skip(256)?;
            for i in 0..m.bones.len() {
                m.bones[i].name_en = r.sjis_fixed(20)?;
            }
            for i in 0..m.morphs.len() {
                m.morphs[i].name_en = r.sjis_fixed(20)?;
            }
            r.skip(50 * bnc as usize)?;
        }
    }
    // Custom toon texture names: we keep the shared procedural ramps instead.
    if r.remaining() >= 1000 {
        r.skip(1000)?;
    }
    // Rigid bodies
    if r.remaining() >= 4 {
        let n = r.u32()? as i64;
        let rc = r.count(n, 83, "rigid bodies")?;
        for _ in 0..rc {
            let name = r.sjis_fixed(20)?;
            let bone = r.u16()?;
            let group = r.u8()?;
            let mask = r.u16()?;
            let shape = match r.u8()? {
                0 => Shape::Sphere,
                1 => Shape::Box,
                _ => Shape::Capsule,
            };
            let size = r.vec3()?;
            let pos = r.vec3()?;
            let rot = r.vec3()?;
            let bone_i = if bone == 0xFFFF { -1 } else { bone as i32 };
            let bpos = if bone_i >= 0 {
                m.bones.get(bone_i as usize).map(|b| b.position).unwrap_or(Vec3::ZERO)
            } else {
                m.bones.first().map(|b| b.position).unwrap_or(Vec3::ZERO)
            };
            m.rigid_bodies.push(RigidBody {
                name,
                bone: bone_i,
                group,
                mask,
                shape,
                size,
                position: pos + bpos,
                rotation: rot,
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
        let n = r.u32()? as i64;
        let jc = r.count(n, 124, "joints")?;
        for _ in 0..jc {
            m.joints.push(Joint {
                name: r.sjis_fixed(20)?,
                a: r.u32()? as i32,
                b: r.u32()? as i32,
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
    // Bones driven by IK links are evaluated after their IK bone.
    let ik_link_bones: Vec<i32> = m
        .bones
        .iter()
        .filter_map(|b| b.ik.as_ref())
        .flat_map(|ik| ik.links.iter().map(|l| l.bone))
        .collect();
    let _ = ik_link_bones;
    m.finalize();
    // Fixed axes for twist bones, after finalize has repaired any tail bone that doesn't exist
    // (it would crash here otherwise).
    for i in 0..m.bones.len() {
        if bone_types[i] == 8 && m.bones[i].tail_bone >= 0 {
            let t = m.bones[m.bones[i].tail_bone as usize].position;
            m.bones[i].fixed_axis = Some((t - m.bones[i].position).normalize_or_zero());
        }
    }
    Ok(m)
}

// Tests for the PMD (older model format) reader. The test model is written here byte by byte
// from the public file layout, so no third-party model file is needed.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::reader::encode_sjis_fixed;

    /// Knobs to break the tiny model on purpose.
    #[derive(Clone)]
    struct TinyPmd {
        vertex_count: Option<u32>,
        first_face: u16,
        second_bone_parent: u16,
        second_bone_kind: u8,
        second_bone_tail: u16,
    }

    impl Default for TinyPmd {
        fn default() -> Self {
            Self { vertex_count: None, first_face: 0, second_bone_parent: 0, second_bone_kind: 0, second_bone_tail: 0xFFFF }
        }
    }

    fn f32s(o: &mut Vec<u8>, v: &[f32]) {
        for x in v {
            o.extend(x.to_le_bytes());
        }
    }

    impl TinyPmd {
        /// The file, and where its display lists end (what follows is optional).
        fn bytes(&self) -> (Vec<u8>, usize) {
            let mut o = Vec::new();
            o.extend(b"Pmd");
            f32s(&mut o, &[1.0]);
            o.extend(encode_sjis_fixed("テスト", 20));
            o.extend(encode_sjis_fixed("made for loader tests", 256));
            // three vertices
            o.extend(self.vertex_count.unwrap_or(3).to_le_bytes());
            for p in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 5.0, 0.0]] {
                f32s(&mut o, &p);
                f32s(&mut o, &[0.0, 0.0, -1.0, 0.25, 0.75]);
                o.extend(0u16.to_le_bytes());
                o.extend(1u16.to_le_bytes());
                o.extend([60, 0]); // 60 % on bone 0, edge on
            }
            o.extend(3u32.to_le_bytes());
            for i in [self.first_face, 1, 2] {
                o.extend(i.to_le_bytes());
            }
            // one material over the triangle
            o.extend(1u32.to_le_bytes());
            f32s(&mut o, &[0.9, 0.8, 0.7, 1.0, 5.0, 0.1, 0.1, 0.1, 0.4, 0.4, 0.4]);
            o.extend([255, 1]);
            o.extend(3u32.to_le_bytes());
            o.extend(encode_sjis_fixed("skin.png", 20));
            // two bones: センター and 上半身 under it
            o.extend(2u16.to_le_bytes());
            for (name, parent, tail, kind, pos) in [("センター", 0xFFFFu16, 1u16, 1u8, [0.0f32, 0.0, 0.0]), ("上半身", self.second_bone_parent, self.second_bone_tail, self.second_bone_kind, [0.0, 5.0, 0.0])] {
                o.extend(encode_sjis_fixed(name, 20));
                o.extend(parent.to_le_bytes());
                o.extend(tail.to_le_bytes());
                o.push(kind);
                o.extend(0u16.to_le_bytes());
                f32s(&mut o, &pos);
            }
            o.extend(0u16.to_le_bytes()); // no IK
            // morphs: the base list, then one that moves the top vertex
            o.extend(2u16.to_le_bytes());
            o.extend(encode_sjis_fixed("base", 20));
            o.extend(3u32.to_le_bytes());
            o.push(0);
            for i in 0..3u32 {
                o.extend(i.to_le_bytes());
                f32s(&mut o, &[0.0, 0.0, 0.0]);
            }
            o.extend(encode_sjis_fixed("あ", 20));
            o.extend(1u32.to_le_bytes());
            o.push(3);
            o.extend(2u32.to_le_bytes());
            f32s(&mut o, &[0.0, 0.5, 0.0]);
            // no display lists
            o.push(0);
            o.push(0);
            o.extend(0u32.to_le_bytes());
            let lists_end = o.len();
            o.push(0); // no English names
            o.extend([0u8; 1000]); // shared toon file names
            // one rigid body, no joints
            o.extend(1u32.to_le_bytes());
            o.extend(encode_sjis_fixed("top", 20));
            o.extend(1u16.to_le_bytes());
            o.push(0);
            o.extend(0xFFFFu16.to_le_bytes());
            o.push(2);
            f32s(&mut o, &[1.0, 4.0, 0.0, 0.0, 2.5, 0.0, 0.0, 0.0, 0.0, 1.0, 0.5, 0.5, 0.0, 0.5]);
            o.push(1);
            o.extend(0u32.to_le_bytes());
            (o, lists_end)
        }
    }

    fn read_safely(data: &[u8]) -> Result<Res<ModelData>, String> {
        let data = data.to_vec();
        std::panic::catch_unwind(move || read(&data)).map_err(|_| "the reader crashed".to_string())
    }

    // If this fails, a correct PMD model loads with wrong names, shape, bones, morphs or
    // physics.
    #[test]
    fn tiny_pmd_reads_back_exactly() {
        let m = read(&TinyPmd::default().bytes().0).expect("the tiny model reads");
        assert_eq!(m.name, "テスト");
        assert_eq!(m.vertices.len(), 3);
        assert_eq!(m.vertices[2].pos, Vec3::new(0.0, 5.0, 0.0));
        assert!((m.vertices[0].weights[0] - 0.6).abs() < 1e-6, "the 60 % weight is kept");
        assert_eq!(m.indices, vec![0, 1, 2]);
        assert_eq!(m.materials.len(), 1);
        assert_eq!(m.textures, vec!["skin.png".to_string()]);
        assert_eq!(m.bones.len(), 2);
        assert_eq!(m.bones[0].name, "センター");
        assert_eq!(m.bones[0].parent, -1);
        assert_eq!(m.bones[1].parent, 0);
        assert_eq!(m.morphs.len(), 1, "the base list isn't an expression");
        assert!(matches!(&m.morphs[0].kind, MorphKind::Vertex(v) if v == &vec![(2, Vec3::new(0.0, 0.5, 0.0))]));
        assert_eq!(m.rigid_bodies.len(), 1);
        assert_eq!(m.rigid_bodies[0].mode, RigidMode::Physics);
    }

    // If this fails, a PMD file that was cut short crashes the program, or opens as a broken
    // model instead of giving an error. (A file may stop after its display lists: what
    // follows is optional.)
    #[test]
    fn pmd_cut_short_anywhere_gives_an_error_not_a_crash() {
        let (data, lists_end) = TinyPmd::default().bytes();
        for cut in 0..data.len() {
            match read_safely(&data[..cut]) {
                Err(e) => panic!("cut at byte {cut}: {e}"),
                Ok(Ok(_)) if cut < lists_end => panic!("cut at byte {cut} (of {}) opened as if it were whole", data.len()),
                _ => {}
            }
        }
    }

    // If this fails, random or wrong files open as a PMD model or crash.
    #[test]
    fn files_that_are_not_pmd_are_refused() {
        for bad in [&b""[..], b"Pm", b"PMX not this one", &[0u8; 300]] {
            assert!(matches!(read_safely(bad), Ok(Err(_))), "{bad:?} should be refused");
        }
    }

    // If this fails, a damaged file claiming a million vertices with no data behind them
    // crashes or hangs instead of giving an error.
    #[test]
    fn pmd_claiming_more_vertices_than_it_holds_is_refused() {
        let data = TinyPmd { vertex_count: Some(1_000_000), ..Default::default() }.bytes().0;
        assert!(matches!(read_safely(&data), Ok(Err(_))));
    }

    // If this fails, a "twist" bone that points at a tail bone which doesn't exist crashes the
    // program while the file is read.
    #[test]
    fn pmd_twist_bone_with_a_missing_tail_opens_repaired_not_a_crash() {
        let data = TinyPmd { second_bone_kind: 8, second_bone_tail: 77, ..Default::default() }.bytes().0;
        let m = read_safely(&data).expect("the reader doesn't crash").expect("the model opens");
        assert_eq!(m.bones[1].tail_bone, -1, "the missing tail counts as none");
        assert_eq!(m.bones[1].fixed_axis, None, "so the twist has no axis to follow");
        assert_eq!(m.repairs, vec![("bone end".to_string(), 1)]);
    }

    // If this fails, a correct twist bone (its tail exists) is reported as damaged or loses
    // its twist axis.
    #[test]
    fn pmd_twist_bone_with_a_real_tail_is_left_alone() {
        let mut d = TinyPmd { second_bone_kind: 8, ..Default::default() }.bytes().0;
        // make the first bone (センター, whose tail is bone 1 above it) a twist bone: its kind
        // byte sits 24 bytes into its record
        let first = d.windows(20).position(|w| w == encode_sjis_fixed("センター", 20).as_slice()).unwrap();
        d[first + 24] = 8; // kind
        let m = read(&d).unwrap();
        assert!(m.repairs.is_empty(), "{}", m.repairs_text());
        assert_eq!(m.bones[0].tail_bone, 1);
        let axis = m.bones[0].fixed_axis.expect("the twist bone gets its axis");
        assert!((axis - Vec3::Y).length() < 1e-5, "along the bone, up to its tail: {axis:?}");
    }

    // If this fails, a face pointing at a vertex that doesn't exist is kept (garbage when
    // drawn) instead of being removed with a warning.
    #[test]
    fn pmd_with_a_face_pointing_at_a_missing_vertex_is_repaired_with_a_warning() {
        let m = read(&TinyPmd { first_face: 500, ..Default::default() }.bytes().0).expect("opens");
        assert!(m.indices.is_empty(), "the only triangle is removed");
        assert_eq!(m.materials[0].index_count, 0);
        assert_eq!(m.repairs, vec![("face".to_string(), 1)]);
    }

    // If this fails, a bone whose parent doesn't exist isn't repaired (posing or playing it
    // can crash).
    #[test]
    fn pmd_with_a_bone_parent_out_of_range_is_repaired_with_a_warning() {
        let m = read(&TinyPmd { second_bone_parent: 300, ..Default::default() }.bytes().0).expect("opens");
        assert_eq!(m.bones[1].parent, -1);
        assert_eq!(m.repairs, vec![("bone parent".to_string(), 1)]);
    }

    // If this fails, a correct PMD (which uses 0xFFFF for "no parent" and "no tail") is
    // reported as damaged or changed by the repair.
    #[test]
    fn correct_pmd_with_none_values_has_nothing_to_repair() {
        let m = read(&TinyPmd::default().bytes().0).unwrap();
        assert_eq!(m.bones[0].parent, -1);
        assert_eq!(m.bones[1].tail_bone, -1);
        assert!(m.repairs.is_empty(), "nothing to repair, got: {}", m.repairs_text());
    }

    // If this fails, a PMD with broken links crashes the program when it is added to the
    // scene and played with physics.
    #[test]
    fn pmd_with_broken_links_still_plays_in_the_scene() {
        let m = read(&TinyPmd { second_bone_parent: 300, first_face: 500, second_bone_kind: 8, second_bone_tail: 77, ..Default::default() }.bytes().0).expect("opens");
        let crashed = std::panic::catch_unwind(move || {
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
        .is_err();
        assert!(!crashed);
    }

    // If this fails, a damaged PMD claiming four billion vertices makes the program try to
    // reserve the memory before reading anything (and close), instead of a clear error.
    #[test]
    fn pmd_claiming_billions_of_vertices_is_refused() {
        let data = TinyPmd { vertex_count: Some(u32::MAX), ..Default::default() }.bytes().0;
        match read_safely(&data) {
            Ok(Err(e)) => assert!(e.contains("damaged") && e.contains("vertices"), "message: {e}"),
            other => panic!("expected a damaged-file error, got {:?}", other.map(|r| r.map(|m| m.vertices.len()))),
        }
    }
}
