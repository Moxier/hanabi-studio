//! Self-tests of shadow switches (part of `--selftest`): the per-object "Casts shadows" switch on
//! a real .x prop, and per-part settings (hidden everywhere, own shadow) on a real PMX model.
//!
//! The object switch on a real .x prop:
//! with it off the prop is left out of the shadow maps (so it leaves no shadow on the floor),
//! turned back on it goes in again, and a saved and reopened project keeps the setting (older
//! projects, without it, open with it on).

use crate::model::ModelData;
use std::sync::Arc;

pub fn run(models: &[(String, Arc<ModelData>)]) -> i32 {
    let Some((name, d)) = models.iter().find(|(_, d)| d.is_accessory && d.path.as_ref().is_some_and(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("x")))) else {
        return 0;
    };
    println!("\n## Casts shadows: a .x prop\n");
    let mut fails = 0;
    let mut check = |ok: bool, what: &str| {
        println!("{}  {name}: {what}", if ok { "ok  " } else { "FAIL" });
        if !ok {
            fails += 1;
        }
    };
    let mut scene = crate::scene::Scene::new();
    let i = scene.add_model((**d).clone());
    check(scene.models[i].casts_shadow && scene.models[i].in_shadow_maps(), "casts shadows when loaded");
    scene.models[i].casts_shadow = false;
    check(!scene.models[i].in_shadow_maps(), "switched off: left out of the shadow maps (no shadow on the floor)");
    // saved and reopened, the switch stays off
    let file = std::env::temp_dir().join(format!("hanabi-selftest-shadows-{}.hproj", std::process::id()));
    let saved = crate::project::save(&scene, &crate::effects::EffectGraph::empty(), &crate::grade::ColorGrade::default(), &crate::export::RenderSettings::default(), Some(&file));
    match saved.and_then(|text| crate::project::open_scene(&text, &file).map(|r| (text, r))) {
        Ok((text, (back, _, _))) => {
            check(back.models.first().is_some_and(|m| !m.casts_shadow), "save + reopen keeps it off");
            // a project from before the switch existed opens with it on
            let old = text.replace("\"casts_shadow\":false,", "").replace("\"casts_shadow\": false,", "");
            match crate::project::open_scene(&old, &file) {
                Ok((back, _, _)) => check(!old.contains("casts_shadow") && back.models.first().is_some_and(|m| m.casts_shadow), "an older project opens with it on"),
                Err(e) => check(false, &format!("an older project didn't open: {e}")),
            }
        }
        Err(e) => check(false, &format!("save + reopen failed: {e}")),
    }
    scene.models[i].casts_shadow = true;
    check(scene.models[i].in_shadow_maps(), "switched back on: in the shadow maps again");
    fails
}

/// Per-part settings on a real PMX model: a part hidden everywhere and a part with Casts shadows
/// off keep to their own model (a second copy of the same model is untouched), save + reopen keeps
/// them, an older project opens unchanged, and the object's own switch still wins.
pub fn run_parts(models: &[(String, Arc<ModelData>)]) -> i32 {
    use crate::scene::{PartFlags, PartShadow};
    let Some((name, d)) = models.iter().find(|(_, d)| !d.is_accessory && d.materials.len() >= 2 && d.path.as_ref().is_some_and(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pmx")))) else {
        return 0;
    };
    println!("\n## Part settings: hidden everywhere, Casts shadows\n");
    let mut fails = 0;
    let mut check = |ok: bool, what: &str| {
        println!("{}  {name}: {what}", if ok { "ok  " } else { "FAIL" });
        if !ok {
            fails += 1;
        }
    };
    // the part to hide and one that casts per the file to switch off (the hair if there is one)
    let hair = d.materials.iter().position(|m| crate::material::ToonPart::guess(&m.name) == crate::material::ToonPart::Hair && m.cast_shadow).or_else(|| d.materials.iter().position(|m| m.cast_shadow));
    let Some(shadowless) = hair else {
        check(false, "no part casts a shadow in the file to test with");
        return fails;
    };
    let hide = if shadowless == 0 { 1 } else { 0 };
    let mut scene = crate::scene::Scene::new();
    let a = scene.add_model((**d).clone());
    let b = scene.add_model((**d).clone());
    scene.models[a].set_part(hide, PartFlags { hidden: true, shadow: PartShadow::File });
    scene.models[a].set_part(shadowless, PartFlags { hidden: false, shadow: PartShadow::Off });
    let m = &scene.models[a];
    check(m.part(hide).hidden && !m.part_casts(hide, true), "a part hidden everywhere casts nothing");
    check(!m.part_casts(shadowless, true) && !m.part(shadowless).hidden, &format!("“{}” with Casts shadows off: shown, casts none", d.materials[shadowless].name));
    check(scene.models[b].parts.is_empty() && scene.models[b].part_casts(shadowless, true), "the other copy of the model is untouched");
    let file = std::env::temp_dir().join(format!("hanabi-selftest-parts-{}.hproj", std::process::id()));
    let text = match crate::project::save(&scene, &crate::effects::EffectGraph::empty(), &crate::grade::ColorGrade::default(), &crate::export::RenderSettings::default(), Some(&file)) {
        Ok(t) => t,
        Err(e) => {
            check(false, &format!("saving failed: {e}"));
            return fails;
        }
    };
    match crate::project::open_scene(&text, &file) {
        Ok((back, _, _)) => {
            let ok = back.models.len() == 2 && back.models[0].part(hide).hidden && back.models[0].part(shadowless).shadow == PartShadow::Off && back.models[1].parts.is_empty();
            check(ok, "save + reopen keeps both settings, on that model only");
        }
        Err(e) => check(false, &format!("reopening failed: {e}")),
    }
    // a project from before part settings
    let old = match serde_json::from_str::<serde_json::Value>(&text) {
        Ok(mut v) => {
            if let Some(ms) = v["models"].as_array_mut() {
                for m in ms {
                    if let Some(o) = m.as_object_mut() {
                        o.remove("parts");
                    }
                }
            }
            v.to_string()
        }
        Err(e) => {
            check(false, &format!("the saved project isn't JSON: {e}"));
            return fails;
        }
    };
    match crate::project::open_scene(&old, &file) {
        Ok((back, _, _)) => check(back.models.iter().all(|m| m.parts.is_empty()), "an older project opens with every part shown, shadows as the file says"),
        Err(e) => check(false, &format!("an older project didn't open: {e}")),
    }
    // the object's switch wins over a part's own On
    scene.models[a].set_part(shadowless, PartFlags { hidden: false, shadow: PartShadow::On });
    scene.models[a].casts_shadow = false;
    check(!scene.models[a].part_casts(shadowless, true), "the object's Casts shadows off wins over a part's On");
    fails
}
