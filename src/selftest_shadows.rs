//! Self-test of the per-object "Casts shadows" switch on a real .x prop (part of `--selftest`):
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
