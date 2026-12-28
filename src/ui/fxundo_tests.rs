//! Undo for the look (effects, Color page, materials, Shadow quality, Graph page), driven like
//! the app does: each frame first watches for edits (as `App::ui` does), then draws.

use crate::app::App;
use crate::effects::{NodeKind, PVal};
use crate::paramkeys::KeyClick;
use crate::ui::keying::KeyOwner;
use egui::{Pos2, Rect};
use serde_json::json;

const SUN: &str = "fx.ray_lighting.sun_strength";

fn fx_app(ctx: &egui::Context) -> App {
    let mut app = crate::selftest_tlperf::headless_app(ctx);
    assert!(app.apply_preset("Ray Lighting (PBR)", true));
    app.edits_restart();
    app
}

fn ray(app: &App) -> u32 {
    app.graph.fx_of(NodeKind::RayLighting).expect("Ray Lighting").id
}

fn sun(app: &App) -> f32 {
    app.graph.node(ray(app)).unwrap().f("Sun strength")
}

fn set_sun(app: &mut App, v: f32) {
    let id = ray(app);
    app.graph.node_mut(id).unwrap().set("Sun strength", PVal::F(v));
}

/// One app update: the edit watcher first (as in `App::ui`), then, with `panel`, the Sun
/// strength row of Effects → Stage → Lighting.
fn frame(app: &mut App, ctx: &egui::Context, t: &mut f64, events: Vec<egui::Event>, panel: bool) {
    *t += 1.0 / 60.0;
    let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(420.0, 200.0))), events, time: Some(*t), ..Default::default() };
    let _ = ctx.run_ui(raw, |ui| {
        app.auto_key_objects(ui.ctx());
        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(id) = app.graph.fx_of(NodeKind::RayLighting).map(|n| n.id).filter(|_| panel) {
                app.lighting_rows(ui, id, &["Sun strength"]);
            }
        });
    });
}

fn idle(app: &mut App, ctx: &egui::Context, t: &mut f64, n: usize) {
    for _ in 0..n {
        frame(app, ctx, t, Vec::new(), true);
    }
}

/// The widest widget drawn that can be dragged (the slider) or only clicked (the setting's
/// name, whose double-click resets it).
fn widget(ctx: &egui::Context, drag: bool) -> Rect {
    ctx.viewport(|v| {
        v.this_pass.widgets.layers().flat_map(|(_, w)| w.iter()).filter(|w| w.sense.senses_drag() == drag && w.sense.senses_click() != drag || drag && w.sense.senses_drag()).map(|w| w.rect).max_by(|a, b| a.width().total_cmp(&b.width())).expect("widget")
    })
}

fn pointer(p: Pos2, down: Option<bool>) -> Vec<egui::Event> {
    let mut v = vec![egui::Event::PointerMoved(p)];
    if let Some(d) = down {
        v.push(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: d, modifiers: egui::Modifiers::NONE });
    }
    v
}

/// Drag the Sun strength slider with the mouse from `a` to `b` (0..1 along it), in 10 moves.
fn drag_slider(app: &mut App, ctx: &egui::Context, t: &mut f64, a: f32, b: f32) {
    let r = widget(ctx, true);
    let at = |f: f32| Pos2::new(r.left() + r.width() * f, r.center().y);
    for ev in [pointer(at(a), None), pointer(at(a), Some(true))] {
        frame(app, ctx, t, ev, true);
    }
    for i in 1..=10 {
        frame(app, ctx, t, pointer(at(a + (b - a) * i as f32 / 10.0), None), true);
    }
    frame(app, ctx, t, pointer(at(b), Some(false)), true);
    idle(app, ctx, t, 2);
    *t += 1.0;
}

fn kittest_frame() -> eframe::Frame {
    eframe::Frame::_new_kittest()
}

/// AI tool calls that all arrive in one app update (`process_mcp`).
fn mcp_calls(app: &mut App, calls: &[(&str, serde_json::Value)]) {
    let (tx, rx) = std::sync::mpsc::channel();
    app.mcp = Some(crate::mcp::Mcp { rx, port: None, calls: 0 });
    let mut replies = Vec::new();
    for (name, args) in calls {
        let (rtx, rrx) = std::sync::mpsc::channel();
        tx.send(crate::mcp::ToolCall { name: name.to_string(), args: args.clone(), reply: rtx }).unwrap();
        replies.push(rrx);
    }
    app.process_mcp(&mut kittest_frame());
    for r in replies {
        r.recv().unwrap().expect("tool call");
    }
}

fn sun_call(v: f32) -> (&'static str, serde_json::Value) {
    ("set_effect_param", json!({"node": "Ray Lighting", "param": "Sun strength", "value": v}))
}

#[test]
fn a_real_slider_drag_is_one_undo_step_named_after_it_and_undo_redo_bring_back_the_exact_values() {
    // If this fails, dragging an effect slider (Sun strength 3 → about 6) adds no undo step,
    // or one per mouse move, or Undo / Redo don't put the exact values back, or the Undo
    // history doesn't say what changed.
    let ctx = egui::Context::default();
    let mut app = fx_app(&ctx);
    let mut t = 0.0;
    idle(&mut app, &ctx, &mut t, 2);
    let n = app.undo.len();
    assert_eq!(sun(&app), 3.0);
    drag_slider(&mut app, &ctx, &mut t, 3.0 / 8.0, 0.8);
    let v = sun(&app);
    assert!(v > 5.0, "the drag moved the slider: {v}");
    assert_eq!(app.undo.len(), n + 1, "one drag, one step");
    let label = &app.undo.last().unwrap().label;
    assert_eq!(label, &format!("Ray Lighting: Sun strength 3.00 → {v:.2}"));
    app.do_undo();
    idle(&mut app, &ctx, &mut t, 3);
    assert_eq!(sun(&app), 3.0);
    assert_eq!((app.undo.len(), app.redo.len()), (n, 1));
    app.do_redo();
    idle(&mut app, &ctx, &mut t, 3);
    assert_eq!(sun(&app), v);
    assert_eq!((app.undo.len(), app.redo.len()), (n + 1, 0));
}

#[test]
fn several_undos_then_several_redos_keep_every_redo_step() {
    // If this fails, the frame after an Undo sees the value put back as a new edit: it adds a
    // step and Redo is lost.
    let ctx = egui::Context::default();
    let mut app = fx_app(&ctx);
    let mut t = 0.0;
    for v in [4.0, 5.0, 6.0] {
        mcp_calls(&mut app, &[sun_call(v)]);
        idle(&mut app, &ctx, &mut t, 2);
    }
    assert_eq!(app.undo.len(), 3);
    for want in [5.0, 4.0, 3.0] {
        app.do_undo();
        idle(&mut app, &ctx, &mut t, 2);
        assert_eq!(sun(&app), want);
    }
    assert_eq!((app.undo.len(), app.redo.len()), (0, 3));
    for want in [4.0, 5.0, 6.0] {
        app.do_redo();
        idle(&mut app, &ctx, &mut t, 2);
        assert_eq!(sun(&app), want);
    }
    assert_eq!((app.undo.len(), app.redo.len()), (3, 0));
}

#[test]
fn a_double_click_reset_or_an_edit_with_its_own_step_makes_exactly_one_step() {
    // If this fails, resetting a setting (double-click on its name), keying it, a part's
    // setting or an extra light's edit makes two undo steps (its own and the watcher's), or
    // the reset can't be undone.
    let ctx = egui::Context::default();
    let mut app = fx_app(&ctx);
    let mut t = 0.0;
    mcp_calls(&mut app, &[sun_call(5.5)]);
    idle(&mut app, &ctx, &mut t, 2);
    let n = app.undo.len();
    let name = widget(&ctx, false).center();
    frame(&mut app, &ctx, &mut t, pointer(name, None), true);
    for down in [true, false, true, false] {
        frame(&mut app, &ctx, &mut t, pointer(name, Some(down)), true);
    }
    idle(&mut app, &ctx, &mut t, 3);
    assert_eq!(sun(&app), 3.0, "double-click resets");
    assert_eq!(app.undo.len(), n + 1);
    app.do_undo();
    idle(&mut app, &ctx, &mut t, 2);
    assert_eq!(sun(&app), 5.5);
    assert_eq!(app.redo.len(), 1);
    app.do_redo();
    idle(&mut app, &ctx, &mut t, 2);
    assert_eq!(sun(&app), 3.0);

    // a key (its own step, before the keys change)
    let n = app.undo.len();
    app.param_key(KeyOwner::Fx(ray(&app)), SUN, KeyClick::Set);
    idle(&mut app, &ctx, &mut t, 2);
    assert_eq!(app.undo.len(), n + 1);
    // an extra light added (the light panel's own step)
    let n = app.undo.len();
    app.checkpoint();
    app.scene.lights.push(crate::lightobj::LightObj::new(crate::lightobj::new_light(crate::material::LightKind::Point, 0)));
    idle(&mut app, &ctx, &mut t, 2);
    assert_eq!(app.undo.len(), n + 1);
}

#[test]
fn undo_right_after_an_edit_not_recorded_yet_records_it_first_then_takes_it_back() {
    // If this fails, Ctrl+Z, the Undo button or the history pressed in the same update as an
    // effect edit (before the watcher saw it) takes back the step before it instead, or the
    // edit is lost from Redo.
    let ctx = egui::Context::default();
    let mut app = fx_app(&ctx);
    let mut t = 0.0;
    mcp_calls(&mut app, &[sun_call(4.0)]);
    idle(&mut app, &ctx, &mut t, 2);
    set_sun(&mut app, 7.0);
    app.do_undo();
    idle(&mut app, &ctx, &mut t, 2);
    assert_eq!(sun(&app), 4.0);
    assert_eq!((app.undo.len(), app.redo.len()), (1, 1));
    app.do_redo();
    assert_eq!(sun(&app), 7.0);
}

#[test]
fn an_effect_edit_and_a_pose_edit_in_the_same_update_are_two_steps() {
    // If this fails, undoing a pose or key edit also takes back an effect edit made just
    // before it (or the other way round).
    let ctx = egui::Context::default();
    let mut app = fx_app(&ctx);
    let mut t = 0.0;
    idle(&mut app, &ctx, &mut t, 1);
    set_sun(&mut app, 6.0);
    app.checkpoint();
    app.scene.markers.push(crate::scene::Marker { frame: 10, name: "pose edit".into() });
    idle(&mut app, &ctx, &mut t, 2);
    assert_eq!(app.undo.len(), 2);
    app.do_undo();
    assert_eq!((sun(&app), app.scene.markers.len()), (6.0, 0));
    app.do_undo();
    assert_eq!(sun(&app), 3.0);
}

#[test]
fn changes_nobody_made_add_no_step_and_leave_the_project_saved() {
    // If this fails, opening or recovering a project, a new project, the upgrade of old effect
    // settings, opening the pages, keys moving values (playhead, playback), the Graph page
    // placing its nodes, or a preset's name changing on its own add undo steps or mark the
    // project unsaved.
    let ctx = egui::Context::default();
    let mut app = fx_app(&ctx);
    let mi = app.scene.add_model(crate::demo::mannequin());
    app.scene.selected = Some(mi);
    let mut t = 0.0;
    let dir = std::env::temp_dir().join(format!("hs-fxundo-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("p.hproj");
    app.save_project_to(&path).unwrap();
    // an older file: a node without its newer settings (the upgrade adds them)
    let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let nodes = v.pointer_mut("/effects/nodes").and_then(|n| n.as_array_mut()).unwrap();
    let rl = nodes.iter_mut().find(|n| n["kind"] == "RayLighting").unwrap();
    rl["values"].as_array_mut().unwrap().truncate(3);
    std::fs::write(&path, serde_json::to_string(&v).unwrap()).unwrap();
    app.load_project(&path).unwrap();
    idle(&mut app, &ctx, &mut t, 3);
    assert!(app.undo.is_empty(), "opening: {:?}", app.undo.iter().map(|s| s.label.clone()).collect::<Vec<_>>());
    app.refresh_dirty(true);
    assert!(!app.dirty, "opening leaves it saved");

    // every page drawn once
    let mut ef = kittest_frame();
    // the demo model has no file, so the project opens without it: put it back for the pages
    if app.scene.models.is_empty() {
        let mi = app.scene.add_model(crate::demo::mannequin());
        app.scene.selected = Some(mi);
        app.edits_restart();
    }
    assert!(!app.scene.models[0].data.materials.is_empty());
    app.mat_sel = Some((0, 0));
    app.mat_nodes_open = true;
    let pages = crate::app::Workspace::ALL.iter().flat_map(|&ws| {
        let tabs = if ws == crate::app::Workspace::Effects { vec![crate::app::FxTab::Materials, crate::app::FxTab::Stage, crate::app::FxTab::Screen] } else { vec![crate::app::FxTab::Stage] };
        tabs.into_iter().map(move |tab| (ws, tab))
    });
    for (ws, tab) in pages.collect::<Vec<_>>() {
        app.ws = ws;
        app.fx_tab = tab;
        for _ in 0..2 {
            t += 1.0 / 60.0;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1600.0, 900.0))), time: Some(t), ..Default::default() };
            let _ = ctx.run_ui(raw, |ui| {
                app.auto_key_objects(ui.ctx());
                match ws {
                    crate::app::Workspace::Effects => app.effects_ws(ui, &mut ef),
                    crate::app::Workspace::Color => app.color_ws(ui, &mut ef),
                    crate::app::Workspace::Graph => app.graph_ws(ui, &mut ef),
                    _ => {}
                }
            });
        }
    }
    idle(&mut app, &ctx, &mut t, 2);
    assert!(app.undo.is_empty(), "pages: {:?}", app.undo.iter().map(|s| s.label.clone()).collect::<Vec<_>>());

    // keys moving the value as the playhead moves and plays
    app.scene.frame = 0.0;
    set_sun(&mut app, 2.0);
    app.param_key(KeyOwner::Fx(ray(&app)), SUN, KeyClick::Set);
    app.go_to_frame(60);
    set_sun(&mut app, 6.0);
    app.param_key(KeyOwner::Fx(ray(&app)), SUN, KeyClick::Set);
    idle(&mut app, &ctx, &mut t, 2);
    let n = app.undo.len();
    for f in [10, 20, 30, 45] {
        app.go_to_frame(f);
        idle(&mut app, &ctx, &mut t, 1);
    }
    for f in 0..30 {
        app.scene.frame = f as f32 * 2.0;
        app.scene.playing = true;
        idle(&mut app, &ctx, &mut t, 1);
    }
    app.scene.playing = false;
    assert_eq!(app.undo.len(), n, "keys moving values: {:?}", app.undo.iter().map(|s| s.label.clone()).collect::<Vec<_>>());

    // the preset's name on its own
    app.graph.preset_name = "Something".into();
    idle(&mut app, &ctx, &mut t, 2);
    assert_eq!(app.undo.len(), n);

    // the autosave recovered, then a new project: no step; an edit after either still gets one
    app.open_autosave(path.clone());
    idle(&mut app, &ctx, &mut t, 2);
    assert!(app.undo.is_empty(), "recovering");
    set_sun(&mut app, 4.0);
    idle(&mut app, &ctx, &mut t, 2);
    assert_eq!(app.undo.len(), 1, "an edit after recovering");
    app.new_project();
    idle(&mut app, &ctx, &mut t, 2);
    assert!(app.undo.is_empty());
    app.refresh_dirty(true);
    assert!(!app.dirty, "a new project starts saved");
    app.grade.exposure = 1.0;
    idle(&mut app, &ctx, &mut t, 2);
    app.refresh_dirty(true);
    assert!(app.dirty && app.undo.len() == 1, "an edit marks it unsaved");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_edit_of_a_keyed_setting_is_recorded_before_the_keys_move_it_and_undo_shows_the_keys_there() {
    // If this fails, changing a keyed setting by hand and then moving the playhead loses the
    // edit's undo step, or Undo with the playhead on another frame shows a stale value instead
    // of the keys' value for that frame.
    let ctx = egui::Context::default();
    let mut app = fx_app(&ctx);
    let mut t = 0.0;
    app.scene.frame = 0.0;
    set_sun(&mut app, 2.0);
    app.param_key(KeyOwner::Fx(ray(&app)), SUN, KeyClick::Set);
    app.go_to_frame(60);
    set_sun(&mut app, 6.0);
    app.param_key(KeyOwner::Fx(ray(&app)), SUN, KeyClick::Set);
    app.go_to_frame(30);
    idle(&mut app, &ctx, &mut t, 2);
    let keyed = sun(&app);
    let n = app.undo.len();
    // a hand edit, then the playhead moves in the same update
    set_sun(&mut app, 7.5);
    app.go_to_frame(45);
    assert_eq!(app.undo.len(), n + 1, "the hand edit got its step first");
    let at45 = sun(&app);
    idle(&mut app, &ctx, &mut t, 2);
    assert_eq!(app.undo.len(), n + 1);
    app.do_undo();
    assert_eq!(sun(&app), at45, "keyed settings show their keys' value here");
    assert!(keyed != at45);
}

#[test]
fn removing_an_effect_and_its_keys_is_one_step_and_one_undo_brings_it_all_back() {
    // If this fails, Undo after removing an effect brings it back without its keys, in another
    // place of the chain or without its links, or it takes two Undos.
    let ctx = egui::Context::default();
    let mut app = fx_app(&ctx);
    let mut t = 0.0;
    let id = app.graph.append_before_output(NodeKind::Bloom);
    app.param_key(KeyOwner::Fx(id), "fx.bloom.intensity", KeyClick::Set);
    idle(&mut app, &ctx, &mut t, 2);
    let (chain, links, keys) = (app.graph.chain_ids(), app.graph.links.clone(), app.graph.keys.clone());
    let n = app.undo.len();
    app.apply_fx_actions(vec![crate::ui::fxstack::FxAction::Remove(id)], &chain);
    idle(&mut app, &ctx, &mut t, 2);
    assert!(app.graph.node(id).is_none() && !app.graph.keys.contains_key(&id));
    assert_eq!(app.undo.len(), n + 1);
    assert_eq!(app.undo.last().unwrap().label, "Removed Bloom");
    app.do_undo();
    assert_eq!((app.graph.chain_ids(), &app.graph.links, &app.graph.keys), (chain, &links, &keys));
}

#[test]
fn a_look_that_also_brings_extra_lights_is_one_step() {
    // If this fails, applying a look that changes the effects and the extra lights takes two
    // Undos (or one Undo leaves the lights).
    let ctx = egui::Context::default();
    let mut app = fx_app(&ctx);
    let mut t = 0.0;
    idle(&mut app, &ctx, &mut t, 1);
    // what a saved look from an older version does: new effects plus lights the old way
    assert!(app.apply_preset("Neon Club", true));
    app.graph.lights.push(crate::lightobj::new_light(crate::material::LightKind::Spot, 0));
    idle(&mut app, &ctx, &mut t, 3);
    assert_eq!(app.scene.lights.len(), 1);
    assert_eq!(app.undo.len(), 1);
    assert_eq!(app.undo.last().unwrap().label, "Preset: Neon Club");
    app.do_undo();
    idle(&mut app, &ctx, &mut t, 2);
    assert!(app.scene.lights.is_empty());
    assert!(app.graph.fx_of(NodeKind::RayLighting).is_some());
}

#[test]
fn several_ai_calls_in_one_update_are_one_step_each() {
    // If this fails, AI tool calls arriving together merge into one undo step.
    let ctx = egui::Context::default();
    let mut app = fx_app(&ctx);
    let mut t = 0.0;
    mcp_calls(&mut app, &[sun_call(4.0), ("add_effect_node", json!({"node": "Bloom"})), sun_call(5.0)]);
    idle(&mut app, &ctx, &mut t, 2);
    let labels: Vec<_> = app.undo.iter().map(|s| s.label.clone()).collect();
    assert_eq!(labels, ["Ray Lighting: Sun strength 3.00 → 4.00", "Added Bloom", "Ray Lighting: Sun strength 4.00 → 5.00"]);
    app.do_undo();
    app.do_undo();
    assert_eq!((sun(&app), app.graph.fx_of(NodeKind::Bloom).is_some()), (4.0, false));
}

#[test]
fn the_before_after_split_is_never_undone() {
    // If this fails, turning on or moving the Color page's before/after split adds an undo
    // step, or Undo of a colour edit moves the split.
    let ctx = egui::Context::default();
    let mut app = fx_app(&ctx);
    let mut t = 0.0;
    app.grade.split_compare = true;
    app.grade.split_pos = 0.3;
    idle(&mut app, &ctx, &mut t, 2);
    assert!(app.undo.is_empty());
    app.grade.exposure = 0.5;
    idle(&mut app, &ctx, &mut t, 2);
    assert_eq!(app.undo.last().unwrap().label, "Color: exposure 0 → 0.50");
    app.grade.split_pos = 0.7;
    app.do_undo();
    assert_eq!((app.grade.exposure, app.grade.split_compare, app.grade.split_pos), (0.0, true, 0.7));
}

#[test]
fn colour_materials_shadow_quality_presets_and_the_lighting_style_each_undo_in_one_step() {
    // If this fails, one of these can't be undone, takes more than one Undo, or the Undo
    // history doesn't name it.
    let ctx = egui::Context::default();
    let mut app = fx_app(&ctx);
    let mut t = 0.0;
    let mut check = |app: &mut App, edit: &dyn Fn(&mut App), label: &str| {
        let before = crate::ui::fxundo::Look::of(app);
        let n = app.undo.len();
        edit(app);
        idle(app, &ctx, &mut t, 2);
        assert_eq!(app.undo.len(), n + 1, "{label}");
        assert_eq!(app.undo.last().unwrap().label, label);
        app.do_undo();
        assert!(before.matches(app), "undo of {label}");
        app.do_redo();
        idle(app, &ctx, &mut t, 1);
    };
    check(&mut app, &|a| a.grade.saturation = 1.4, "Color: saturation 1 → 1.40");
    check(&mut app, &|a| a.scene.stage.shadow_quality.mode = 5, "Shadow quality: mode 0 → 5");
    check(&mut app, &|a| a.scene.stage.shadow_distance = 90.0, "Shadow distance 60 → 90");
    check(&mut app, &|a| { a.tool("set_material_type", &json!({"material": "Hair", "type": "metal"}), &mut kittest_frame()).unwrap(); }, "Material Hair: Metal");
    check(&mut app, &|a| { a.graph.mat_fx.insert("Hair".into(), Default::default()); }, "Material Hair: own settings");
    let r0 = crate::material::MaterialFx::default().rough as f64;
    let r0 = if r0.fract() == 0.0 { format!("{r0}") } else { format!("{r0:.2}") };
    check(&mut app, &|a| a.graph.mat_fx.get_mut("Hair").unwrap().rough = 0.2, &format!("Material Hair: rough {r0} → 0.20"));
    check(&mut app, &|a| { a.apply_preset("Polished Toon", true); }, "Preset: Polished Toon");
    check(&mut app, &|a| a.set_scene_look(crate::ui::fxstack::SceneLook::Realistic), "Lighting style: Realistic");
    let id = app.graph.fx_of(NodeKind::RayLighting).unwrap().id;
    check(&mut app, &move |a| a.graph.node_mut(id).unwrap().enabled = false, "Ray Lighting off");
    let chain = app.graph.chain_ids();
    if chain.len() >= 2 {
        let c = chain.clone();
        check(&mut app, &move |a| a.apply_fx_actions(vec![crate::ui::fxstack::FxAction::Up(1)], &c), "Reordered effects");
    }
}

#[test]
fn graph_page_node_moves_links_and_groups_are_one_step_each() {
    // If this fails, moving a node on the Graph page, linking or unlinking effects, or
    // grouping nodes can't be undone or takes more than one step; or the Graph page placing
    // its nodes by itself adds a step.
    let ctx = egui::Context::default();
    let mut app = fx_app(&ctx);
    let mut t = 0.0;
    let mut ef = kittest_frame();
    for _ in 0..2 {
        t += 1.0 / 60.0;
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1600.0, 900.0))), time: Some(t), ..Default::default() };
        let _ = ctx.run_ui(raw, |ui| {
            app.auto_key_objects(ui.ctx());
            app.graph_ws(ui, &mut ef);
        });
    }
    idle(&mut app, &ctx, &mut t, 2);
    assert!(app.undo.is_empty(), "placing nodes: {:?}", app.undo.iter().map(|s| s.label.clone()).collect::<Vec<_>>());
    let key = app.pg.pos.keys().next().cloned().expect("nodes placed");
    let was = app.pg.pos[&key];
    // a drag: several moves while the mouse is down, one step
    for i in 1..=5 {
        app.pg.pos.get_mut(&key).unwrap()[0] += 10.0;
        t += 1.0 / 60.0;
        let down = i < 5;
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 300.0))), events: pointer(Pos2::new(50.0, 50.0), if i == 1 { Some(true) } else if !down { Some(false) } else { None }), time: Some(t), ..Default::default() };
        let _ = ctx.run_ui(raw, |ui| app.auto_key_objects(ui.ctx()));
    }
    idle(&mut app, &ctx, &mut t, 2);
    assert_eq!(app.undo.len(), 1);
    assert_eq!(app.undo[0].label, "Moved a node on the Graph page");
    app.do_undo();
    assert_eq!(app.pg.pos[&key], was);
    app.do_redo();
    let n = app.undo.len();
    let bloom = app.graph.append_before_output(NodeKind::Bloom);
    idle(&mut app, &ctx, &mut t, 2);
    let link = app.graph.links.iter().find(|l| l.from == bloom).cloned().unwrap();
    app.graph.links.retain(|l| *l != link);
    idle(&mut app, &ctx, &mut t, 2);
    app.graph.connect(link.from, link.to, link.slot);
    idle(&mut app, &ctx, &mut t, 2);
    let ids: Vec<u32> = app.graph.chain_ids();
    assert!(app.graph.group(&ids, "Group 1").is_some());
    idle(&mut app, &ctx, &mut t, 2);
    let labels: Vec<_> = app.undo[n..].iter().map(|s| s.label.clone()).collect();
    assert_eq!(labels, ["Added Bloom", "Removed a link", "Linked nodes", "Grouped nodes"]);
    for _ in 0..3 {
        app.do_undo();
    }
    assert!(app.graph.groups.is_empty() && app.graph.links.contains(&link));
}

#[test]
fn a_typed_value_is_one_step() {
    // If this fails, typing a number into an effect slider's box makes no undo step, or one
    // per key pressed.
    let ctx = egui::Context::default();
    let mut app = fx_app(&ctx);
    let mut t = 0.0;
    idle(&mut app, &ctx, &mut t, 2);
    let boxr = ctx.viewport(|v| {
        let mut w: Vec<Rect> = v.this_pass.widgets.layers().flat_map(|(_, w)| w.iter()).filter(|w| w.sense.senses_drag()).map(|w| w.rect).collect();
        w.sort_by(|a, b| b.width().total_cmp(&a.width()));
        w[1]
    });
    let p = boxr.center();
    frame(&mut app, &ctx, &mut t, pointer(p, None), true);
    frame(&mut app, &ctx, &mut t, pointer(p, Some(true)), true);
    frame(&mut app, &ctx, &mut t, pointer(p, Some(false)), true);
    let key = |k: egui::Key, mods: egui::Modifiers| egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: mods };
    frame(&mut app, &ctx, &mut t, vec![key(egui::Key::A, egui::Modifiers::COMMAND)], true);
    for ch in ["5", ".", "2", "5"] {
        frame(&mut app, &ctx, &mut t, vec![egui::Event::Text(ch.into())], true);
    }
    frame(&mut app, &ctx, &mut t, vec![key(egui::Key::Enter, egui::Modifiers::NONE)], true);
    idle(&mut app, &ctx, &mut t, 3);
    assert_eq!(sun(&app), 5.25);
    assert_eq!(app.undo.len(), 1, "{:?}", app.undo.iter().map(|s| s.label.clone()).collect::<Vec<_>>());
    assert_eq!(app.undo[0].label, "Ray Lighting: Sun strength 3.00 → 5.25");
    app.do_undo();
    assert_eq!(sun(&app), 3.0);
}

/// Cost on a real project (not run by default): HS_UNDO_PROJECT=/path/copy.hproj
/// cargo test --release undo_cost -- --ignored --nocapture
#[test]
#[ignore]
fn undo_cost_on_a_real_project() {
    // If this fails, the project in HS_UNDO_PROJECT didn't open.
    let Ok(p) = std::env::var("HS_UNDO_PROJECT") else { return };
    let ctx = egui::Context::default();
    let mut app = crate::selftest_tlperf::headless_app(&ctx);
    app.load_project(std::path::Path::new(&p)).unwrap();
    // every material with its own settings, as after a pass over the Materials page
    let names: Vec<String> = app.scene.models.iter().flat_map(|m| m.data.materials.iter().map(|x| x.name.clone())).collect();
    for n in &names {
        app.graph.mat_fx.entry(n.clone()).or_insert_with(|| crate::material::MaterialFx::from_preset(crate::effects::MatPreset::guess(n), 0.55));
    }
    app.edits_restart();
    let rss = || std::fs::read_to_string("/proc/self/statm").ok().and_then(|s| s.split_whitespace().nth(1).and_then(|v| v.parse::<u64>().ok())).unwrap_or(0) * 4096;
    let n = 2000;
    let t0 = std::time::Instant::now();
    let mut same = 0;
    for _ in 0..n {
        same += app.look_seen.matches(&app) as u32;
    }
    let per = t0.elapsed().as_secs_f64() * 1e6 / n as f64;
    let t1 = std::time::Instant::now();
    let copy = crate::ui::fxundo::Look::of(&app);
    let copy_us = t1.elapsed().as_secs_f64() * 1e6;
    let before = rss();
    let steps: Vec<_> = (0..1000).map(|_| std::sync::Arc::new(crate::ui::fxundo::Look::of(&app))).collect();
    let after = rss();
    let json = serde_json::to_string(&app.graph).unwrap().len();
    println!("materials {} mat_fx {} nodes {} | compare per frame {per:.1} µs (same {same}/{n}) | one copy {copy_us:.0} µs | 80 changed steps +{:.2} MB (from 1000 copies) | graph as JSON {:.0} KB", names.len(), app.graph.mat_fx.len(), app.graph.nodes.len(), (after.saturating_sub(before)) as f64 / 1e6 * 80.0 / 1000.0, json as f64 / 1e3);
    drop((copy, steps));
}
