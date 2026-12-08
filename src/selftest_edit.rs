//! Self-test (part of `--selftest`): the Edit-menu tools and the attach system, on the real
//! files in the test folder.

use crate::motion::Motion;
use std::path::PathBuf;

fn line(fails: &mut i32, ok: bool, what: String) {
    println!("{}  {what}", if ok { "ok  " } else { "FAIL" });
    if !ok {
        *fails += 1;
    }
}

/// Every frame of `a` and `b` plays the same (bones, expressions, camera, light).
fn same_playback(a: &Motion, b: &Motion) -> Option<String> {
    let end = a.max_frame().max(b.max_frame()) + 2;
    for f in 0..=end {
        let t = f as f32;
        for name in a.bones.keys() {
            let (x, y) = (a.eval_bone(name, t), b.eval_bone(name, t));
            let same = match (x, y) {
                (Some(x), Some(y)) => (x.0 - y.0).length() < 1e-5 && (x.1.dot(y.1).abs() - 1.0).abs() < 1e-5,
                (None, None) => true,
                _ => false,
            };
            if !same {
                return Some(format!("bone {name} at frame {f}"));
            }
        }
        for name in a.morphs.keys() {
            if a.eval_morph(name, t).map(|w| (w * 1e5).round()) != b.eval_morph(name, t).map(|w| (w * 1e5).round()) {
                return Some(format!("expression {name} at frame {f}"));
            }
        }
        let (x, y) = (a.eval_camera(t), b.eval_camera(t));
        if x.as_ref().map(|c| (c.target, c.rot, c.distance, c.fov)) != y.as_ref().map(|c| (c.target, c.rot, c.distance, c.fov)) {
            let close = match (&x, &y) {
                (Some(x), Some(y)) => (x.target - y.target).length() < 1e-4 && (x.rot - y.rot).length() < 1e-4 && (x.distance - y.distance).abs() < 1e-4 && (x.fov - y.fov).abs() < 1e-4,
                _ => false,
            };
            if !close {
                return Some(format!("camera at frame {f}"));
            }
        }
        if a.eval_light(t) != b.eval_light(t) {
            return Some(format!("light at frame {f}"));
        }
    }
    None
}

pub fn run(motions: &[(PathBuf, Motion)], root: &std::path::Path) -> i32 {
    let mut fails = 0;
    if motions.is_empty() {
        return 0;
    }
    println!("\n## Remove unchanged keys\n");
    let (mut total, mut gone) = (0usize, 0usize);
    for (p, m) in motions {
        let mut r = m.clone();
        let n = crate::tools::remove_unchanged_keys(&mut r, |_, _| true);
        total += m.key_count();
        gone += n;
        let diff = same_playback(m, &r);
        let short = p.strip_prefix(root).unwrap_or(p).display().to_string();
        let ok = diff.is_none() && r.key_count() + n == m.key_count();
        if n > 0 || !ok {
            line(&mut fails, ok, format!("{short}: removed {n} of {} keys · plays the same: {}", m.key_count(), diff.as_deref().map(|d| format!("no ({d})")).unwrap_or_else(|| "yes".into())));
        }
    }
    line(&mut fails, true, format!("{} motions · {gone} of {total} keys were unchanged", motions.len()));
    fails
}
