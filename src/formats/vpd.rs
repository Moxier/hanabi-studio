//! VPD pose files (text, usually Shift-JIS).

use super::reader::decode_sjis;
use glam::{Quat, Vec3};

#[derive(Clone, Debug, Default)]
pub struct Pose {
    pub model_name: String,
    pub bones: Vec<(String, Vec3, Quat)>,
    pub morphs: Vec<(String, f32)>,
}

fn nums(s: &str) -> Vec<f32> {
    s.split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .filter_map(|t| t.trim().parse::<f32>().ok())
        .collect()
}

pub fn read(data: &[u8]) -> Result<Pose, String> {
    let text = match std::str::from_utf8(data) {
        Ok(s) => s.to_string(),
        Err(_) => decode_sjis(data),
    };
    if !text.trim_start_matches('\u{feff}').starts_with("Vocaloid Pose Data file") {
        return Err("not a VPD pose file".into());
    }
    // Strip comments.
    let clean: String = text
        .lines()
        .map(|l| match l.find("//") {
            Some(i) => &l[..i],
            None => l,
        })
        .collect::<Vec<_>>()
        .join("\n");
    let mut pose = Pose::default();
    let mut lines = clean.lines().map(str::trim).filter(|l| !l.is_empty());
    lines.next();
    if let Some(n) = lines.next() {
        pose.model_name = n.trim_end_matches(';').trim_end_matches(".osm").to_string();
    }
    let rest: Vec<&str> = lines.collect();
    let mut i = 0;
    while i < rest.len() {
        let l = rest[i];
        if let Some(open) = l.find('{') {
            let head = &l[..open];
            let name = l[open + 1..].trim().to_string();
            let mut body = Vec::new();
            i += 1;
            while i < rest.len() && !rest[i].starts_with('}') {
                body.push(rest[i]);
                i += 1;
            }
            if head.starts_with("Bone") && body.len() >= 2 {
                let t = nums(body[0]);
                let q = nums(body[1]);
                if t.len() >= 3 && q.len() >= 4 {
                    // an all-zero rotation (some tools write it for "no turn") or nan/inf in the
                    // text becomes no turn, as in the binary formats, instead of broken numbers
                    let quat = Quat::from_xyzw(q[0], q[1], q[2], q[3]);
                    let quat = if quat.is_finite() && quat.length_squared() > 1e-8 { quat.normalize() } else { Quat::IDENTITY };
                    let pos = Vec3::new(t[0], t[1], t[2]);
                    pose.bones.push((name, if pos.is_finite() { pos } else { Vec3::ZERO }, quat));
                }
            } else if head.starts_with("Morph") && !body.is_empty() {
                if let Some(w) = nums(body[0]).first() {
                    pose.morphs.push((name, *w));
                }
            }
        }
        i += 1;
    }
    Ok(pose)
}

/// Write a pose (UTF-8 is not what older tools expect, so encode as Shift-JIS).
pub fn write(p: &Pose) -> Vec<u8> {
    let mut s = String::new();
    s.push_str("Vocaloid Pose Data file\r\n\r\n");
    s.push_str(&format!("{}.osm;\r\n", p.model_name));
    s.push_str(&format!("{};\r\n\r\n", p.bones.len()));
    for (i, (n, t, q)) in p.bones.iter().enumerate() {
        s.push_str(&format!(
            "Bone{i}{{{n}\r\n  {:.6},{:.6},{:.6};\r\n  {:.6},{:.6},{:.6},{:.6};\r\n}}\r\n\r\n",
            t.x, t.y, t.z, q.x, q.y, q.z, q.w
        ));
    }
    for (i, (n, w)) in p.morphs.iter().enumerate() {
        s.push_str(&format!("Morph{i}{{{n}\r\n  {:.6};\r\n}}\r\n\r\n", w));
    }
    let (b, _, _) = encoding_rs::SHIFT_JIS.encode(&s);
    b.into_owned()
}

// Tests for reading and writing VPD pose files (text). The poses are made here.
#[cfg(test)]
mod tests {
    use super::*;

    fn pose() -> Pose {
        Pose {
            model_name: "テストモデル".into(),
            bones: vec![
                ("センター".into(), Vec3::new(0.5, -1.25, 2.0), Quat::IDENTITY),
                ("左腕".into(), Vec3::ZERO, Quat::from_rotation_z(0.8).normalize()),
            ],
            morphs: vec![("まばたき".into(), 1.0), ("あ".into(), 0.35)],
        }
    }

    fn read_safely(data: &[u8]) -> Result<Result<Pose, String>, String> {
        let data = data.to_vec();
        std::panic::catch_unwind(move || read(&data)).map_err(|_| "the reader crashed".to_string())
    }

    // If this fails, a pose saved to the pose library (or for MMD) comes back with the wrong
    // bones, values, expressions or names.
    #[test]
    fn vpd_written_then_read_back_is_the_same_pose() {
        let p = pose();
        let back = read(&write(&p)).expect("our own VPD reads back");
        assert_eq!(back.model_name, p.model_name);
        assert_eq!(back.bones.len(), 2);
        for ((n, t, q), (n2, t2, q2)) in p.bones.iter().zip(&back.bones) {
            assert_eq!(n, n2);
            assert!(t.distance(*t2) < 1e-5);
            assert!(q.angle_between(*q2) < 1e-4);
        }
        assert_eq!(back.morphs.len(), 2);
        assert_eq!(back.morphs[1].0, "あ");
        assert!((back.morphs[1].1 - 0.35).abs() < 1e-5);
    }

    // If this fails, a hand-edited pose file with comments and blank lines (as MMD writes
    // them) loses its bones.
    #[test]
    fn vpd_with_comments_and_blank_lines_still_reads() {
        let text = "Vocaloid Pose Data file\r\n\r\nmiku.osm;  // the model\r\n1;  // bones\r\n\r\nBone0{センター  // centre\r\n  1.0,2.0,3.0;  // move\r\n  0,0,0,1;  // turn\r\n}\r\n";
        let p = read(text.as_bytes()).expect("reads");
        assert_eq!(p.model_name, "miku");
        assert_eq!(p.bones.len(), 1);
        assert_eq!(p.bones[0].0, "センター");
        assert_eq!(p.bones[0].1, Vec3::new(1.0, 2.0, 3.0));
    }

    // If this fails, a file that isn't a pose (an empty file, a picture, a VMD dance) opens as
    // a pose or crashes.
    #[test]
    fn files_that_are_not_vpd_are_refused() {
        for bad in [&b""[..], b"hello", b"Vocaloid Motion Data 0002", &[0xffu8, 0xfe, 0x00, 0x81, 0x40, 0x9f]] {
            assert!(matches!(read_safely(bad), Ok(Err(_))), "{bad:?} should be refused");
        }
    }

    // If this fails, a pose file cut short crashes the program, or keeps a half-read bone.
    #[test]
    fn vpd_cut_short_never_crashes_or_keeps_half_a_bone() {
        let data = write(&pose());
        for cut in 0..data.len() {
            match read_safely(&data[..cut]) {
                Err(e) => panic!("cut at byte {cut}: {e}"),
                Ok(Ok(p)) => assert!(p.bones.iter().all(|(_, t, q)| t.is_finite() && q.is_finite()), "cut at {cut}: a bone with broken numbers"),
                Ok(Err(_)) => {}
            }
        }
    }

    // If this fails, a pose file with an all-zero rotation (written by some tools for "no
    // turn") gives a bone broken numbers, and the model's arm or body disappears.
    #[test]
    fn vpd_with_an_all_zero_rotation_does_not_break_the_bone() {
        let text = "Vocaloid Pose Data file\r\n\r\nm.osm;\r\n1;\r\n\r\nBone0{左腕\r\n  0,0,0;\r\n  0,0,0,0;\r\n}\r\n";
        let p = read(text.as_bytes()).expect("reads");
        assert!(p.bones.iter().all(|(_, _, q)| q.is_finite()), "the rotation came back as {:?}", p.bones.first().map(|b| b.2));
        assert_eq!(p.bones[0].2, Quat::IDENTITY, "no turn");
        // nan / inf written in the text don't get through either
        let text = "Vocaloid Pose Data file\r\n\r\nm.osm;\r\n1;\r\n\r\nBone0{左腕\r\n  nan,0,inf;\r\n  NaN,0,0,1;\r\n}\r\n";
        let p = read(text.as_bytes()).expect("reads");
        assert!(p.bones.iter().all(|(_, t, q)| t.is_finite() && q.is_finite()), "{:?}", p.bones.first());
    }
}
