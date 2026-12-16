//! Spotting MME effect controllers: small `.x` files that only exist so MMD shows a handle for
//! an MME screen effect (the effect itself is the `.fx` file beside it). Hanabi Studio doesn't
//! run MME effects, so instead of loading a meaningless little mesh it says so and points at
//! its own effect that does a similar job. Stages and props in `.x` still load as before.

use crate::effects::NodeKind;
use std::path::{Path, PathBuf};

/// A controller's mesh is a handle, not scenery: at most this many points.
const HANDLE_POINTS: usize = 64;

/// Well-known kinds of MME effect, by words found in their controller's file name, and the
/// built-in effect (or preset) that does a similar job. Short words must match the whole name.
const KNOWN: &[(&str, Suggest)] = &[
    ("autoluminous", Suggest::Node(NodeKind::Bloom)),
    ("luminous", Suggest::Node(NodeKind::Bloom)),
    ("diffusion", Suggest::Node(NodeKind::Bloom)),
    ("bloom", Suggest::Node(NodeKind::Bloom)),
    ("glare", Suggest::Node(NodeKind::Bloom)),
    ("al", Suggest::Node(NodeKind::Bloom)),
    ("bokeh", Suggest::Node(NodeKind::DepthOfField)),
    ("svdof", Suggest::Node(NodeKind::DepthOfField)),
    ("dof", Suggest::Node(NodeKind::DepthOfField)),
    ("workingfloor", Suggest::Node(NodeKind::MirrorFloor)),
    ("mirrorfloor", Suggest::Node(NodeKind::MirrorFloor)),
    ("wf", Suggest::Node(NodeKind::MirrorFloor)),
    ("ssao", Suggest::Node(NodeKind::Ssao)),
    ("sao", Suggest::Node(NodeKind::Ssao)),
    ("tonemap", Suggest::Node(NodeKind::Tonemap)),
    ("godray", Suggest::Node(NodeKind::LightShafts)),
    ("sunshaft", Suggest::Node(NodeKind::LightShafts)),
    ("lightshaft", Suggest::Node(NodeKind::LightShafts)),
    ("kirakira", Suggest::Node(NodeKind::Particles)),
    ("particle", Suggest::Node(NodeKind::Particles)),
    ("motionblur", Suggest::Node(NodeKind::MotionBlur)),
    ("mblur", Suggest::Node(NodeKind::MotionBlur)),
    ("fog", Suggest::Node(NodeKind::Fog)),
    ("vignette", Suggest::Node(NodeKind::Vignette)),
    ("chromatic", Suggest::Node(NodeKind::ChromaticAberration)),
    ("filmgrain", Suggest::Node(NodeKind::FilmGrain)),
    ("grain", Suggest::Node(NodeKind::FilmGrain)),
    ("outline", Suggest::Node(NodeKind::Outline)),
    ("edge", Suggest::Node(NodeKind::Outline)),
    ("ssr", Suggest::Node(NodeKind::ScreenReflections)),
    ("exposure", Suggest::Node(NodeKind::AutoExposure)),
    ("posterize", Suggest::Node(NodeKind::Posterize)),
    ("raymmd", Suggest::Preset("Ray Lighting (PBR)")),
    ("ray", Suggest::Preset("Ray Lighting (PBR)")),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Suggest {
    /// A built-in effect (added in the Effects page).
    Node(NodeKind),
    /// A built-in look (Effects page → Presets…).
    Preset(&'static str),
}

/// The file name's letters and digits, lower case, without the trailing number
/// ("AutoLuminous4" → "autoluminous", "o_Tonemap" → "otonemap").
fn plain_name(path: &Path) -> String {
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
    let s: String = stem.chars().filter(|c| c.is_alphanumeric()).collect();
    s.trim_end_matches(|c: char| c.is_ascii_digit()).to_string()
}

/// The built-in effect that does a job like this MME effect's (by its file name).
pub fn suggestion(path: &Path) -> Option<Suggest> {
    let name = plain_name(path);
    KNOWN.iter().find(|(w, _)| if w.len() <= 3 { name == *w } else { name.contains(w) }).map(|(_, s)| *s)
}

/// The `.fx` / `.fxsub` file beside `path` with the same name (any letter case), if there is one.
pub fn effect_file_beside(path: &Path) -> Option<PathBuf> {
    let stem = path.file_stem()?.to_string_lossy().to_lowercase();
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| {
        let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        (ext == "fx" || ext == "fxsub") && p.file_stem().is_some_and(|s| s.to_string_lossy().to_lowercase() == stem)
    })
}

/// Whether an effect file draws over the whole picture (a post effect), from its header.
fn is_post_effect(fx: &Path) -> bool {
    use std::io::Read;
    let mut head = Vec::new();
    let Ok(f) = std::fs::File::open(fx) else { return false };
    let _ = f.take(64 * 1024).read_to_end(&mut head);
    let text = String::from_utf8_lossy(&head).to_ascii_lowercase();
    text.contains("postprocess")
}

/// If the `.x` file at `path` is an MME effect controller, the message to show instead of
/// loading it. `points`: how many points its mesh has (None when it couldn't be read as a mesh).
pub fn controller_message(path: &Path, points: Option<usize>) -> Option<String> {
    let beside = effect_file_beside(path);
    let handle = points.is_none_or(|n| n <= HANDLE_POINTS);
    let known = suggestion(path);
    let controller = beside.as_deref().is_some_and(is_post_effect) || (handle && (beside.is_some() || known.is_some()));
    if !controller {
        return None;
    }
    let fname = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let tip = match known {
        Some(Suggest::Node(k)) => {
            let tab = match k {
                NodeKind::Particles | NodeKind::LightBeams | NodeKind::Water | NodeKind::MirrorFloor => "Stage",
                NodeKind::ShadingStyle | NodeKind::RayLighting | NodeKind::Sky => "Materials",
                _ => "Camera & Screen",
            };
            format!("The built-in “{}” effect does a similar job: Effects page → {tab}.", k.info().title)
        }
        Some(Suggest::Preset(p)) => format!("The built-in “{p}” look does a similar job: Effects page → Camera & Screen → Presets…"),
        None => "Try the built-in effects instead: Effects page → Stage or Camera & Screen.".to_string(),
    };
    Some(format!("“{fname}” is an MME effect controller, not a stage or prop. Hanabi Studio doesn't run MME effects, so it wasn't loaded. {tip}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hanabi-test-mme-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn an_effect_controller_x_is_refused_with_a_similar_built_in_effect() {
        // If this fails, loading an MME effect controller (.x beside its .fx) silently adds a
        // useless little mesh again, or the message doesn't point at a built-in effect.
        let d = folder("ctl");
        let x = d.join("AutoLuminous4.x");
        std::fs::write(&x, "xof 0303txt 0032\n").unwrap();
        std::fs::write(d.join("AutoLuminous4.fx"), "// a post effect\nfloat Script : STANDARDSGLOBAL < string ScriptOrder = \"postprocess\"; >;").unwrap();
        let m = controller_message(&x, Some(3)).expect("a controller");
        assert!(m.contains("AutoLuminous4.x") && m.contains("MME") && m.contains("Bloom") && m.contains("Camera & Screen"), "{m}");
        // a post effect is a controller even when its handle is a bigger mesh
        assert!(controller_message(&x, Some(5000)).is_some());
        // the name alone (no .fx beside it) with a handle-sized mesh, in another letter case
        let lone = d.join("workingfloor.X");
        assert!(controller_message(&lone, Some(4)).unwrap().contains("Mirror Floor"));
        assert!(controller_message(&d.join("ray.x"), None).unwrap().contains("Ray Lighting (PBR)"), "a controller that isn't a readable mesh");
        assert!(controller_message(&d.join("MyEffect.x"), Some(4)).is_none(), "an unknown name with no .fx is a small prop");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn stages_and_props_in_x_files_still_load() {
        // If this fails, a real stage or prop in a .x file is refused as an effect controller.
        let d = folder("stage");
        // a stage mesh with an object shader of the same name (not a post effect)
        let stage = d.join("Stage.x");
        std::fs::write(d.join("Stage.fx"), "float4x4 WorldViewProj : WORLDVIEWPROJECTION;").unwrap();
        assert!(controller_message(&stage, Some(12_000)).is_none());
        // a prop whose name contains an effect word, but a real mesh and no .fx
        assert!(controller_message(&d.join("FogMachine.x"), Some(900)).is_none());
        assert!(controller_message(&d.join("Mic.x"), Some(40)).is_none(), "a small prop with an ordinary name");
        // every .x stage, prop and sky dome among the test files (when they're there)
        fn walk(d: &Path, out: &mut Vec<PathBuf>) {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("x")) {
                    out.push(p);
                }
            }
        }
        let mut xs = Vec::new();
        walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../test-assets"), &mut xs);
        for p in &xs {
            let pts = std::fs::read(p).ok().and_then(|data| crate::formats::xfile::read(&data).ok()).map(|m| m.vertices.len());
            assert!(controller_message(p, pts).is_none(), "{}", p.display());
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
