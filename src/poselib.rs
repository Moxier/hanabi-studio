//! The pose library: poses saved as .vpd files with a picture, in the config folder's
//! `poses/` folder, one sub-folder per category (Body, Hands, Face).

use crate::formats::vpd::Pose;
use glam::{Quat, Vec3};
use std::path::{Path, PathBuf};

pub const CATEGORIES: [&str; 3] = ["Body", "Hands", "Face"];

#[derive(Clone, Debug, PartialEq)]
pub struct PoseEntry {
    pub path: PathBuf,
    pub name: String,
    pub category: String,
}

impl PoseEntry {
    /// The picture saved next to the pose.
    pub fn thumb(&self) -> PathBuf {
        self.path.with_extension("png")
    }
}

/// `<config>/poses`.
pub fn root() -> PathBuf {
    crate::ui::home::config_dir().join("poses")
}

/// Every pose in a library folder, by category then name.
pub fn scan(root: &Path) -> Vec<PoseEntry> {
    let mut out = Vec::new();
    for cat in CATEGORIES {
        let Ok(rd) = std::fs::read_dir(root.join(cat)) else { continue };
        let mut v: Vec<PoseEntry> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().map(|e| e.eq_ignore_ascii_case("vpd")).unwrap_or(false))
            .map(|p| PoseEntry { name: p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), category: cat.to_string(), path: p })
            .collect();
        v.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        out.extend(v);
    }
    out
}

/// A file name that doesn't clash with a pose already in the folder.
pub fn free_path(root: &Path, category: &str, name: &str) -> PathBuf {
    let clean: String = name.chars().map(|c| if "/\\:*?\"<>|".contains(c) { '_' } else { c }).collect();
    let clean = if clean.trim().is_empty() { "Pose".to_string() } else { clean.trim().to_string() };
    let dir = root.join(category);
    let mut p = dir.join(format!("{clean}.vpd"));
    let mut k = 2;
    while p.exists() {
        p = dir.join(format!("{clean} {k}.vpd"));
        k += 1;
    }
    p
}

pub fn save(path: &Path, pose: &Pose) -> Result<(), String> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, crate::formats::vpd::write(pose)).map_err(|e| e.to_string())
}

pub fn load(path: &Path) -> Result<Pose, String> {
    crate::formats::vpd::read(&std::fs::read(path).map_err(|e| e.to_string())?)
}

/// Rename a pose (and its picture); returns the new path.
pub fn rename(e: &PoseEntry, name: &str) -> Result<PathBuf, String> {
    let root = e.path.parent().and_then(|p| p.parent()).ok_or("no folder")?;
    let to = free_path(root, &e.category, name);
    std::fs::rename(&e.path, &to).map_err(|x| x.to_string())?;
    let _ = std::fs::rename(e.thumb(), to.with_extension("png"));
    Ok(to)
}

pub fn delete(e: &PoseEntry) -> Result<(), String> {
    std::fs::remove_file(&e.path).map_err(|x| x.to_string())?;
    let _ = std::fs::remove_file(e.thumb());
    Ok(())
}

/// The bone values to set: the pose (mirrored left ↔ right if asked) blended from the
/// current pose by `blend` (0..1), only for `only` when given.
pub fn targets(pose: &Pose, mirrored: bool, blend: f32, only: Option<&[String]>, current: impl Fn(&str) -> Option<(Vec3, Quat)>) -> Vec<(String, Vec3, Quat)> {
    let t = blend.clamp(0.0, 1.0);
    pose.bones
        .iter()
        .map(|(n, p, r)| {
            if mirrored {
                let (mp, mr) = crate::tools::mirror_rt(*p, *r);
                (crate::model::mirror_name(n).unwrap_or_else(|| n.clone()), mp, mr)
            } else {
                (n.clone(), *p, *r)
            }
        })
        .filter(|(n, ..)| only.map(|o| o.iter().any(|x| x == n)).unwrap_or(true))
        .filter_map(|(n, p, r)| {
            let (cp, cr) = current(&n)?;
            Some((n, cp.lerp(p, t), cr.slerp(r, t).normalize()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_rescan_apply_mirrored_and_blended() {
        let root = std::env::temp_dir().join(format!("hanabi-poselib-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let pose = Pose { model_name: "test".into(), bones: vec![("左腕".into(), Vec3::ZERO, Quat::from_rotation_z(0.8)), ("頭".into(), Vec3::new(0.0, 0.5, 0.0), Quat::from_rotation_y(0.4))], morphs: vec![] };
        let p = free_path(&root, "Body", "Wave hello");
        save(&p, &pose).unwrap();
        let p2 = free_path(&root, "Body", "Wave hello");
        assert_ne!(p, p2, "a second pose with the same name gets its own file");
        // "restart": read the folder again
        let lib = scan(&root);
        assert_eq!(lib.len(), 1);
        assert_eq!(lib[0].name, "Wave hello");
        let back = load(&lib[0].path).unwrap();
        let rest = |_: &str| Some((Vec3::ZERO, Quat::IDENTITY));
        let full = targets(&back, false, 1.0, None, rest);
        let arm = full.iter().find(|t| t.0 == "左腕").unwrap();
        assert!(arm.2.angle_between(Quat::from_rotation_z(0.8)) < 1e-3);
        let half = targets(&back, false, 0.5, None, rest);
        let arm = half.iter().find(|t| t.0 == "左腕").unwrap();
        assert!((arm.2.angle_between(Quat::IDENTITY) - 0.4).abs() < 1e-3, "50 % blend is halfway");
        let mir = targets(&back, true, 1.0, None, rest);
        let arm = mir.iter().find(|t| t.0 == "右腕").expect("the left arm goes to the right");
        assert!(arm.2.angle_between(Quat::from_rotation_z(-0.8)) < 1e-3, "and turns the other way");
        let only = targets(&back, false, 1.0, Some(&["頭".to_string()]), rest);
        assert_eq!(only.len(), 1);
        let renamed = rename(&lib[0], "Wave").unwrap();
        assert!(renamed.exists() && !lib[0].path.exists());
        delete(&scan(&root)[0]).unwrap();
        assert!(scan(&root).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }
}
