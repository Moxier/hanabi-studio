//! VMD motion reader and writer (bone, morph, camera, light, self-shadow and visibility/IK keys).

use super::reader::{encode_sjis_fixed, Reader, Res, Writer};
use crate::motion::*;
use glam::Vec3;

const HEADER2: &[u8] = b"Vocaloid Motion Data 0002";

pub fn read(data: &[u8]) -> Res<Motion> {
    let mut r = Reader::new(data);
    let header = r.bytes(30)?;
    let name_len = if header.starts_with(HEADER2) {
        20
    } else if header.starts_with(b"Vocaloid Motion Data file") {
        10
    } else {
        return Err("not a VMD motion file".into());
    };
    let mut m = Motion { model_name: r.sjis_fixed(name_len)?, ..Default::default() };

    let n = r.u32()? as i64;
    let bc = r.count(n, 111, "bone keys")?;
    for _ in 0..bc {
        let name = r.sjis_fixed(15)?;
        let frame = r.u32()?;
        let pos = r.vec3()?;
        let rot = r.quat()?;
        let ib = r.bytes(64)?;
        let mut curves = [Curve::default(); 4];
        for (i, c) in curves.iter_mut().enumerate() {
            *c = Curve { x1: ib[i] & 0x7f, y1: ib[i + 4] & 0x7f, x2: ib[i + 8] & 0x7f, y2: ib[i + 12] & 0x7f };
        }
        m.bones.entry(name).or_default().push(BoneKey { frame, pos, rot, curves });
    }
    for v in m.bones.values_mut() {
        sort_keys(v, |k| k.frame);
    }
    if r.remaining() >= 4 {
        let n = r.u32()? as i64;
        let mc = r.count(n, 23, "expression keys")?;
        for _ in 0..mc {
            let name = r.sjis_fixed(15)?;
            let frame = r.u32()?;
            let weight = r.f32()?;
            m.morphs.entry(name).or_default().push(MorphKey { frame, weight });
        }
        for v in m.morphs.values_mut() {
            sort_keys(v, |k| k.frame);
        }
    }
    if r.remaining() >= 4 {
        let n = r.u32()? as i64;
        let cc = r.count(n, 61, "camera keys")?;
        for _ in 0..cc {
            let frame = r.u32()?;
            let distance = r.f32()?;
            let target = r.vec3()?;
            let rot = r.vec3()?;
            let ib = r.bytes(24)?;
            let fov = r.u32()? as f32;
            let persp = r.u8()?;
            let mut curves = [Curve::default(); 6];
            for (i, c) in curves.iter_mut().enumerate() {
                let o = i * 4;
                *c = Curve { x1: ib[o] & 0x7f, x2: ib[o + 1] & 0x7f, y1: ib[o + 2] & 0x7f, y2: ib[o + 3] & 0x7f };
            }
            m.camera.push(CameraKey { frame, target, rot, distance, fov, ortho: persp != 0, curves });
        }
        sort_keys(&mut m.camera, |k| k.frame);
    }
    if r.remaining() >= 4 {
        let n = r.u32()? as i64;
        let lc = r.count(n, 28, "light keys")?;
        for _ in 0..lc {
            let frame = r.u32()?;
            let color = r.vec3()?;
            let direction = r.vec3()?;
            m.light.push(LightKey { frame, color, direction });
        }
        sort_keys(&mut m.light, |k| k.frame);
    }
    if r.remaining() >= 4 {
        let n = r.u32()? as i64;
        let sc = r.count(n, 9, "shadow keys")?;
        for _ in 0..sc {
            let frame = r.u32()?;
            let mode = r.u8()?;
            let distance = r.f32()?;
            m.shadow.push(ShadowKey { frame, mode, distance });
        }
        sort_keys(&mut m.shadow, |k| k.frame);
    }
    if r.remaining() >= 4 {
        let n = r.u32()? as i64;
        let ic = r.count(n, 9, "IK keys")?;
        for _ in 0..ic {
            let frame = r.u32()?;
            let visible = r.u8()? != 0;
            let n = r.u32()? as i64;
            let n = r.count(n, 21, "IK switches")?;
            let mut ik = Vec::new();
            for _ in 0..n {
                let name = r.sjis_fixed(20)?;
                let on = r.u8()? != 0;
                ik.push((name, on));
            }
            m.show_ik.push(ShowIkKey { frame, visible, ik });
        }
        sort_keys(&mut m.show_ik, |k| k.frame);
    }
    Ok(m)
}

/// Write a motion in the VMD layout so other MMD-compatible tools can open it.
pub fn write(m: &Motion) -> Vec<u8> {
    let mut w = Writer::new();
    let mut header = HEADER2.to_vec();
    header.resize(30, 0);
    w.bytes(&header);
    w.bytes(&encode_sjis_fixed(&m.model_name, 20));

    let total: usize = m.bones.values().map(|v| v.len()).sum();
    w.u32(total as u32);
    for (name, keys) in &m.bones {
        let nb = encode_sjis_fixed(name, 15);
        for k in keys {
            w.bytes(&nb);
            w.u32(k.frame);
            w.vec3(k.pos);
            w.quat(k.rot);
            // 64 interpolation bytes: first row holds X,Y,Z,R x1 / y1 / x2 / y2,
            // following rows repeat it shifted by one byte as the original tool does.
            let c = &k.curves;
            let mut row = [0u8; 16];
            for i in 0..4 {
                row[i] = c[i].x1;
                row[i + 4] = c[i].y1;
                row[i + 8] = c[i].x2;
                row[i + 12] = c[i].y2;
            }
            let mut ib = [0u8; 64];
            for line in 0..4 {
                for j in 0..16 {
                    let src = j + line;
                    ib[line * 16 + j] = if src < 16 { row[src] } else { 0 };
                }
            }
            // Bytes 2,3 of rows 2..4 are traditionally 0x01/0x00 markers; harmless either way.
            w.bytes(&ib);
        }
    }
    let total: usize = m.morphs.values().map(|v| v.len()).sum();
    w.u32(total as u32);
    for (name, keys) in &m.morphs {
        let nb = encode_sjis_fixed(name, 15);
        for k in keys {
            w.bytes(&nb);
            w.u32(k.frame);
            w.f32(k.weight);
        }
    }
    w.u32(m.camera.len() as u32);
    for k in &m.camera {
        w.u32(k.frame);
        w.f32(k.distance);
        w.vec3(k.target);
        w.vec3(k.rot);
        for c in &k.curves {
            w.u8(c.x1);
            w.u8(c.x2);
            w.u8(c.y1);
            w.u8(c.y2);
        }
        w.u32(k.fov.round().max(1.0) as u32);
        w.u8(if k.ortho { 1 } else { 0 });
    }
    w.u32(m.light.len() as u32);
    for k in &m.light {
        w.u32(k.frame);
        w.vec3(k.color);
        w.vec3(k.direction);
    }
    w.u32(m.shadow.len() as u32);
    for k in &m.shadow {
        w.u32(k.frame);
        w.u8(k.mode);
        w.f32(k.distance);
    }
    w.u32(m.show_ik.len() as u32);
    for k in &m.show_ik {
        w.u32(k.frame);
        w.u8(k.visible as u8);
        w.u32(k.ik.len() as u32);
        for (n, on) in &k.ik {
            w.bytes(&encode_sjis_fixed(n, 20));
            w.u8(*on as u8);
        }
    }
    let _ = Vec3::ZERO;
    w.buf
}

// Tests for reading and writing VMD dance files. The motions are made here, so no
// third-party dance file is needed.
#[cfg(test)]
mod tests {
    use super::*;
    use glam::Quat;

    /// A small motion with every kind of key the program reads and writes.
    fn small_dance() -> Motion {
        let mut m = Motion { model_name: "テストモデル".into(), ..Default::default() };
        let curve = Curve { x1: 20, y1: 64, x2: 100, y2: 127 };
        for (f, a) in [(0u32, 0.0f32), (15, 0.6), (30, -0.3)] {
            m.set_bone_key("センター", BoneKey { frame: f, pos: Vec3::new(a, 1.0, -a), rot: Quat::from_rotation_y(a).normalize(), curves: [curve, Curve::LINEAR, Curve::EASE_IN_OUT, curve] });
            m.set_bone_key("左腕", BoneKey { frame: f, pos: Vec3::ZERO, rot: Quat::from_rotation_z(a * 2.0).normalize(), curves: [Curve::LINEAR; 4] });
        }
        m.set_morph_key("まばたき", MorphKey { frame: 4, weight: 1.0 });
        m.set_morph_key("あ", MorphKey { frame: 8, weight: 0.35 });
        m.set_camera_key(CameraKey { frame: 0, target: Vec3::new(0.0, 10.0, 0.0), rot: Vec3::new(0.1, -0.2, 0.0), distance: -35.0, fov: 30.0, ortho: false, curves: [curve; 6] });
        m.set_camera_key(CameraKey { frame: 40, target: Vec3::new(1.0, 12.0, 2.0), rot: Vec3::ZERO, distance: -20.0, fov: 45.0, ortho: true, curves: [Curve::LINEAR; 6] });
        m.light.push(LightKey { frame: 0, color: Vec3::new(0.6, 0.5, 0.4), direction: Vec3::new(-0.5, -1.0, 0.5) });
        m.shadow.push(ShadowKey { frame: 0, mode: 1, distance: 0.0125 });
        m.show_ik.push(ShowIkKey { frame: 0, visible: true, ik: vec![("左足ＩＫ".into(), false)] });
        m
    }

    fn json(m: &Motion) -> serde_json::Value {
        serde_json::to_value(m).unwrap()
    }

    fn read_safely(data: &[u8]) -> Result<Res<Motion>, String> {
        let data = data.to_vec();
        std::panic::catch_unwind(move || read(&data)).map_err(|_| "the reader crashed".to_string())
    }

    // If this fails, a dance saved as VMD and opened again (in this program or in MMD) comes
    // back different: wrong poses, curves, expressions, camera or light.
    #[test]
    fn vmd_written_then_read_back_is_the_same_motion() {
        let m = small_dance();
        let back = read(&write(&m)).expect("our own VMD reads back");
        assert_eq!(json(&back), json(&m));
    }

    // If this fails, a dance file cut short (an interrupted download) crashes the program, or
    // opens with keys silently missing. (Older VMD files stop after the bone or expression
    // keys, so a file may end between sections.)
    #[test]
    fn vmd_cut_short_inside_the_keys_gives_an_error_not_a_crash() {
        let m = small_dance();
        let data = write(&m);
        let bones: usize = m.bones.values().map(|v| v.len()).sum();
        let bones_end = 30 + 20 + 4 + bones * 111;
        for cut in 0..data.len() {
            match read_safely(&data[..cut]) {
                Err(e) => panic!("cut at byte {cut}: {e}"),
                Ok(Ok(_)) if cut < bones_end => panic!("cut at byte {cut} inside the bone keys opened as if it were whole"),
                _ => {}
            }
        }
    }

    // If this fails, wrong files (an empty file, a model renamed to .vmd) open as a dance or
    // crash.
    #[test]
    fn files_that_are_not_vmd_are_refused() {
        for bad in [&b""[..], b"Vocaloid Motion", b"PMX \x00\x00\x00@ a model, not a dance", &[0u8; 80]] {
            assert!(matches!(read_safely(bad), Ok(Err(_))), "{bad:?} should be refused");
        }
    }

    // If this fails, a damaged file claiming four billion keys with no data behind them
    // crashes or hangs instead of giving an error.
    #[test]
    fn vmd_claiming_more_keys_than_it_holds_is_refused() {
        let mut data = write(&small_dance());
        data[50..54].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(read_safely(&data), Ok(Err(_))));
    }

    // If this fails, the older VMD layout (MMD's first version, 10-byte model name) no longer
    // opens.
    #[test]
    fn old_style_vmd_still_opens() {
        let mut data = b"Vocaloid Motion Data file".to_vec();
        data.resize(30, 0);
        data.extend(encode_sjis_fixed("old", 10));
        data.extend(1u32.to_le_bytes());
        data.extend(encode_sjis_fixed("センター", 15));
        data.extend(7u32.to_le_bytes());
        for v in [1.0f32, 2.0, 3.0, 0.0, 0.0, 0.0, 1.0] {
            data.extend(v.to_le_bytes());
        }
        data.extend([20u8; 64]);
        let m = read(&data).expect("the old layout reads");
        assert_eq!(m.model_name, "old");
        assert_eq!(m.bones["センター"][0].frame, 7);
        assert_eq!(m.bones["センター"][0].pos, Vec3::new(1.0, 2.0, 3.0));
    }
}
