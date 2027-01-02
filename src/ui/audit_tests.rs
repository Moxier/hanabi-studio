//! Animation tools audit (BRIEF-tools-audit-fixes), driven through the real panels with no window.

use crate::app::App;
use crate::model::{Bone, Morph, MorphKind};
use crate::motion::{BoneKey, Curve, MorphKey};
use crate::ui::inspector::{tabs_for, InspCtx};
use egui::{Pos2, Rect};
use glam::{Quat, Vec3};

/// A model (bones, expressions, two layers), a prop, an extra light and a keyed camera, with
/// odd and out-of-range values everywhere a slider shows them.
fn odd_app(ctx: &egui::Context) -> App {
    use crate::layers::{Blend, MotionLayer};
    let mut app = crate::selftest_tlperf::headless_app(ctx);
    let mut d = crate::hands::test_hand_data();
    d.bones.push(Bone::new("首", Vec3::new(0.0, 13.0, 0.0), -1));
    for i in 0..4 {
        d.morphs.push(Morph { name: format!("e{i}"), name_en: String::new(), panel: 1 + i as u8, kind: MorphKind::Group(Vec::new()) });
    }
    let mi = app.scene.add_model(d);
    let m = &mut app.scene.models[mi];
    m.edge_width = 5.0;
    for f in [0, 60] {
        m.motion.set_bone_key("首", BoneKey { frame: f, pos: Vec3::ZERO, rot: Quat::from_rotation_x(0.1 + f as f32 * 0.013), curves: [Curve::LINEAR; 4] });
        m.motion.set_morph_key("e0", MorphKey { frame: f, weight: 0.3333 + f as f32 * 0.001 });
    }
    m.with_layers(|layers, _| {
        let mut l = MotionLayer::new("Layer 2", Blend::Additive);
        l.weight = 0.53;
        layers.push(l);
    });
    // a prop scaled past its slider
    let mut p = crate::model::ModelData { name: "Box".into(), is_accessory: true, ..Default::default() };
    p.bones.clear();
    let pi = app.scene.add_model(p);
    app.scene.models[pi].acc_scale = 80.0;
    app.scene.models[pi].acc_opacity = 0.3333;
    // an extra light past its sliders
    let mut l = crate::material::SceneLight::new(crate::material::LightKind::Spot);
    (l.intensity, l.range, l.cone, l.softness) = (30.0, 400.0, 100.0, 0.3333);
    app.scene.lights.push(crate::lightobj::LightObj::new(l));
    // a camera keyed outside the sliders (field of view 2, distance −900)
    app.scene.camera.fov = 2.0;
    app.scene.camera.distance = -900.0;
    let k = app.scene.camera.to_key(0, [Curve::LINEAR; 6]);
    app.scene.camera_motion.set_camera_key(k);
    app.scene.selected = Some(mi);
    // 首: keyed at 0 and 60, so Breakdown has keys to work between
    app.sel_bone = Some(app.scene.models[mi].data.bones.len() - 1);
    app.tween_amount = 0.53;
    app.scene.frame = 30.0;
    // never the owner's own pose library
    app.pose_lib = Some(Vec::new());
    app.scene.update(0.0);
    app
}

/// Everything a user could lose: the unsaved-changes fingerprint, every key, the camera and the
/// undo history's length.
fn state(app: &App) -> (String, String, String, String, usize) {
    let keys: Vec<String> = app.scene.models.iter().map(|m| serde_json::to_string(&(&m.motion, m.layers.iter().map(|l| (&l.motion, l.weight)).collect::<Vec<_>>(), &m.prop_keys)).unwrap()).collect();
    (
        crate::project::fingerprint(&app.scene, &app.graph, &app.grade, &app.render_settings),
        keys.join("|"),
        serde_json::to_string(&app.scene.camera_motion).unwrap(),
        format!("{:?} {}", app.scene.camera, app.scene.camera_edited),
        app.undo.len(),
    )
}

fn draw_inspector(app: &mut App, ctx: &egui::Context, time: f64) {
    draw_inspector_with(app, ctx, time, Vec::new());
}

fn draw_inspector_with(app: &mut App, ctx: &egui::Context, time: f64, events: Vec<egui::Event>) {
    let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(380.0, 2400.0))), events, time: Some(time), ..Default::default() };
    let _ = ctx.run_ui(raw, |ui| {
        egui::CentralPanel::default().show(ui, |ui| app.inspector(ui));
        // what the app does after the panels every frame (the Layers tab's undo needs it)
        app.lock_guard_tick(ui.ctx());
    });
}

/// Draw tab `tab` of `c` for a few frames, then again with every section opened.
fn show_tab(app: &mut App, ctx: &egui::Context, t: &mut f64) {
    for pass in 0..2 {
        for _ in 0..3 {
            *t += 1.0 / 60.0;
            draw_inspector(app, ctx, *t);
        }
        if pass == 0 {
            let ids: Vec<String> = app.fold_ids.values().flatten().cloned().collect();
            for id in ids {
                app.sections_open.insert(id, true);
            }
        }
    }
}

fn select(app: &mut App, c: InspCtx) {
    (app.sel_camera, app.sel_light, app.sel_audio) = (false, None, false);
    match c {
        InspCtx::Bone => {
            app.scene.selected = Some(0);
            app.sel_bone = Some(app.scene.models[0].data.bones.len() - 1);
        }
        InspCtx::Accessory => app.scene.selected = Some(1),
        InspCtx::Camera => app.sel_camera = true,
        InspCtx::Light => app.sel_light = Some(app.scene.lights[0].id),
        _ => app.scene.selected = None,
    }
}

#[test]
fn open_panels_never_change_values_by_themselves() {
    // If this fails, a panel changed something just by being drawn (a slider rounding or
    // cutting a stored value): an undo step every frame, keys written, a camera clamped to the
    // slider's range, or the project marked unsaved.
    let ctx = egui::Context::default();
    let mut app = odd_app(&ctx);
    let mut t = 0.0;
    for c in [InspCtx::Bone, InspCtx::Accessory, InspCtx::Camera, InspCtx::Light, InspCtx::Scene] {
        for &tab in tabs_for(c) {
            select(&mut app, c);
            app.set_insp_tab(c, tab);
            let before = state(&app);
            show_tab(&mut app, &ctx, &mut t);
            let after = state(&app);
            assert!(before.0 == after.0, "{c:?} / {tab:?}: the project changed");
            assert!(before.1 == after.1, "{c:?} / {tab:?}: keys changed");
            assert!(before.2 == after.2 && before.3 == after.3, "{c:?} / {tab:?}: the camera changed: {} → {}", before.3, after.3);
            assert_eq!(before.4, after.4, "{c:?} / {tab:?}: undo steps");
        }
    }
}

#[test]
fn every_whole_percent_of_layer_weight_and_breakdown_stays_put() {
    // If this fails, the Layers tab or the In-between tool rounds a value it shows: a new undo
    // step every frame, or the selected bones keyed again at every frame visited.
    let ctx = egui::Context::default();
    let mut app = odd_app(&ctx);
    let mut t = 0.0;
    app.set_insp_tab(InspCtx::Bone, crate::ui::inspector::InspTab::Layers);
    for p in 0..=100 {
        app.scene.models[0].layers[1].weight = p as f32 / 100.0;
        let before = state(&app);
        show_tab(&mut app, &ctx, &mut t);
        assert!(state(&app) == before, "layer weight {p} %");
        assert_eq!(app.scene.models[0].layers[1].weight, p as f32 / 100.0);
    }
    app.set_insp_tab(InspCtx::Bone, crate::ui::inspector::InspTab::Tools);
    for p in -50..=150 {
        app.tween_amount = p as f32 / 100.0;
        let before = state(&app);
        show_tab(&mut app, &ctx, &mut t);
        assert!(state(&app) == before, "Breakdown {p} %");
        assert_eq!(app.tween_amount, p as f32 / 100.0);
    }
}

#[test]
fn a_layers_weight_moves_in_steps_of_ten_percent() {
    // If this fails, a layer can be set to 37 % or to 0 %, where keys can't be set.
    let ctx = egui::Context::default();
    let mut app = odd_app(&ctx);
    let mut t = 0.0;
    app.set_insp_tab(InspCtx::Bone, crate::ui::inspector::InspTab::Layers);
    show_tab(&mut app, &ctx, &mut t);
    assert_eq!(app.scene.models[0].layers[1].weight, 0.53, "an older project's weight stays until it is changed");
    let press = |p: Pos2, d: bool| egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: d, modifiers: egui::Modifiers::NONE };
    let pct = |app: &App| (app.scene.models[0].layers[1].weight * 1000.0).round() as i32;
    let mut seen = std::collections::BTreeSet::new();
    let mut slider = Rect::NOTHING;
    let boxes: Vec<Rect> = ctx.viewport(|v| v.this_pass.widgets.layers().flat_map(|(_, w)| w.iter()).filter(|w| w.sense.senses_drag() && w.rect.width() < 300.0).map(|w| w.rect).collect());
    for &r in &boxes {
        for s in 0..=42 {
            let p = Pos2::new(r.left() - 5.0 + (r.width() + 10.0) * (s as f32 / 40.0).min(1.0), r.center().y);
            let start = Pos2::new(r.left() + 2.0, p.y);
            t += 1.0 / 60.0;
            let ev = match s {
                0 => vec![egui::Event::PointerMoved(start)],
                1 => vec![press(start, true)],
                42 => vec![press(p, false)],
                _ => vec![egui::Event::PointerMoved(p)],
            };
            let before = pct(&app);
            draw_inspector_with(&mut app, &ctx, t, ev);
            if pct(&app) != before {
                seen.insert(pct(&app));
                slider = r;
            }
        }
    }
    assert_eq!(seen.into_iter().collect::<Vec<_>>(), (1..=10).map(|i| i * 100).collect::<Vec<_>>());
    // the number behind it: dragged, then typed
    let p = boxes.iter().find(|b| (b.center().y - slider.center().y).abs() < 8.0 && b.left() > slider.center().x).unwrap().center();
    for s in 0..=62 {
        t += 1.0 / 60.0;
        let at = Pos2::new(p.x - 2.0 * (s as f32).min(60.0), p.y);
        draw_inspector_with(&mut app, &ctx, t, match s {
            1 => vec![press(at, true)],
            62 => vec![press(at, false)],
            _ => vec![egui::Event::PointerMoved(at)],
        });
        assert_eq!(pct(&app) % 100, 0);
    }
    assert!((100..900).contains(&pct(&app)), "dragging the number did nothing: {}", pct(&app));
    let key = |k: egui::Key, m: egui::Modifiers| egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: m };
    for (text, want) in [("37", 400), ("0", 100), ("250", 1000), ("64", 600)] {
        for ev in [vec![egui::Event::PointerMoved(p)], vec![press(p, true)], vec![press(p, false)], vec![key(egui::Key::A, egui::Modifiers::COMMAND)], vec![egui::Event::Text(text.into())], vec![key(egui::Key::Enter, egui::Modifiers::NONE)], vec![]] {
            t += 0.5;
            draw_inspector_with(&mut app, &ctx, t, ev);
        }
        assert_eq!(pct(&app), want, "typed {text}");
    }
}

#[test]
fn opening_a_panel_with_a_colour_button_leaves_the_colour_alone() {
    // If this fails, a colour button writes its colour back (moved by ~1e-7 through HSV) on
    // every draw, marking the project unsaved just from opening the panel; or a raw egui
    // colour button is back (use theme::color_button).
    let ctx = egui::Context::default();
    let mut app = odd_app(&ctx);
    app.scene.stage.background = [0.075, 0.08, 0.1];
    select(&mut app, InspCtx::Camera);
    app.set_insp_tab(InspCtx::Camera, crate::ui::inspector::InspTab::Stage);
    let before = state(&app).0;
    let mut t = 0.0;
    show_tab(&mut app, &ctx, &mut t);
    assert!(state(&app).0 == before, "the background colour moved: {:?}", app.scene.stage.background);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui");
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "rs") && !p.ends_with("theme.rs") && !p.ends_with("audit_tests.rs") {
            assert!(!std::fs::read_to_string(&p).unwrap().contains("color_edit_button_rgb("), "{} uses a raw egui colour button", p.display());
        }
    }
}

/// 首 keyed on every frame 0..=60 on a straight turn from `a` (Reduce keys can drop most of them).
fn ramp(m: &mut crate::motion::Motion, a: f32) {
    for f in 0..=60 {
        m.set_bone_key("首", BoneKey { frame: f, pos: Vec3::ZERO, rot: Quat::from_rotation_x(a + f as f32 * 0.01), curves: [Curve::LINEAR; 4] });
    }
}

fn wait_for_reduce(app: &mut App, ctx: &egui::Context) {
    for _ in 0..500 {
        if app.reduce_preview(crate::ui::modifiers_ui::ModOwner::Model(0), ctx).is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("the Reduce keys count never finished");
}

#[test]
fn reduce_keys_works_on_the_layer_being_edited() {
    // If this fails, Reduce keys pressed after switching layers writes the motion it counted on
    // the other layer (or keys edited since the count) over the layer being edited.
    let ctx = egui::Context::default();
    let mut app = odd_app(&ctx);
    ramp(&mut app.scene.models[0].motion, 0.1);
    app.scene.models[0].set_active_layer(1);
    ramp(&mut app.scene.models[0].motion, -0.5);
    app.scene.models[0].set_active_layer(0);
    wait_for_reduce(&mut app, &ctx);
    app.scene.models[0].set_active_layer(1);
    app.reduce_keys(crate::ui::modifiers_ui::ModOwner::Model(0));
    let k = &app.scene.models[0].motion.bones["首"];
    assert!(k.len() < 61, "nothing was reduced");
    assert!(k.iter().all(|k| k.rot.angle_between(Quat::from_rotation_x(-0.5 + k.frame as f32 * 0.01)) < 1e-3), "layer 2 got the Base's motion");
    // keys edited without an undo step after the count: the old count isn't applied
    let mut app = odd_app(&ctx);
    ramp(&mut app.scene.models[0].motion, 0.1);
    wait_for_reduce(&mut app, &ctx);
    ramp(&mut app.scene.models[0].motion, 0.7);
    app.reduce_keys(crate::ui::modifiers_ui::ModOwner::Model(0));
    let k = &app.scene.models[0].motion.bones["首"];
    assert!(k.iter().all(|k| k.rot.angle_between(Quat::from_rotation_x(0.7 + k.frame as f32 * 0.01)) < 1e-3), "a stale count was applied");
}

#[test]
fn multiply_and_offset_with_auto_key_keys_the_new_pose() {
    // If this fails, Multiply & offset (Pose) with Auto key on keys the pose from before the
    // change and the bone snaps back.
    let ctx = egui::Context::default();
    let mut app = odd_app(&ctx);
    app.auto_key = true;
    let bi = app.sel_bone.unwrap();
    app.sel_bones = (app.scene.models[0].id, [bi].into());
    app.scene.models[0].pose_edit.insert(bi, (Vec3::ZERO, Quat::from_rotation_x(0.4)));
    app.tool.scope = crate::ui::animtools::Scope::Pose;
    app.tool.rot_mul = 2.0;
    app.transform_selected();
    app.scene.update(0.0);
    let k = app.scene.models[0].motion.bones["首"].iter().find(|k| k.frame == 30).cloned().expect("no key at frame 30");
    assert!(k.rot.angle_between(Quat::from_rotation_x(0.8)) < 1e-3, "keyed {:?}", k.rot.to_axis_angle());
    assert!(app.scene.models[0].bone_pose(bi).1.angle_between(Quat::from_rotation_x(0.8)) < 1e-3, "the pose snapped back");
    assert!(!app.status.contains("Enter"), "{}", app.status);
}

#[test]
fn reverse_plays_the_same_moves_backwards() {
    // If this fails, Tools → Timing → Reverse moves the keys but leaves each easing curve on its
    // key, so the reversed moves ease the wrong way (bones and camera).
    let ctx = egui::Context::default();
    let mut app = odd_app(&ctx);
    let curves = [Curve::EASE_IN, Curve::EASE_OUT, Curve::SHARP, Curve { x1: 10, y1: 90, x2: 120, y2: 30 }];
    let m = &mut app.scene.models[0];
    m.motion.bones.clear();
    for (i, f) in [0u32, 12, 30, 40].into_iter().enumerate() {
        let c = [curves[i], curves[(i + 1) % 4], curves[(i + 2) % 4], curves[(i + 3) % 4]];
        m.motion.set_bone_key("首", BoneKey { frame: f, pos: Vec3::new(f as f32 * 0.1, 0.0, -(f as f32)), rot: Quat::from_rotation_x(i as f32 * 0.9 - 1.0), curves: c });
    }
    app.scene.camera_motion.camera.clear();
    for (i, f) in [0u32, 25, 40].into_iter().enumerate() {
        let mut k = app.scene.camera.to_key(f, [curves[i]; 6]);
        (k.distance, k.fov, k.target.x) = (-30.0 - 20.0 * i as f32, 20.0 + 15.0 * i as f32, i as f32 * 5.0);
        app.scene.camera_motion.set_camera_key(k);
    }
    app.tool.only_selected = false;
    app.tool.with_camera = true;
    let before_m = app.scene.models[0].motion.clone();
    let before_c = app.scene.camera_motion.clone();
    app.reverse_frames(0, 40, "Reversed");
    let (m, c) = (&app.scene.models[0].motion, &app.scene.camera_motion);
    for t in 0..=40 {
        let (p0, r0) = before_m.eval_bone("首", t as f32).unwrap();
        let (p1, r1) = m.eval_bone("首", (40 - t) as f32).unwrap();
        assert!(p0.distance(p1) < 0.05 && r0.angle_between(r1).to_degrees() < 0.5, "bone at frame {t}: {p0:?} {r0:?} vs {p1:?} {r1:?}");
        let (k0, k1) = (before_c.eval_camera(t as f32).unwrap(), c.eval_camera((40 - t) as f32).unwrap());
        assert!((k0.distance - k1.distance).abs() < 0.05 && (k0.fov - k1.fov).abs() < 0.05 && (k0.target.x - k1.target.x).abs() < 0.01, "camera at frame {t}");
    }
}

/// One frame of the app's per-frame checks, with the mouse button down or up.
fn tick(app: &mut App, ctx: &egui::Context, t: &mut f64, down: bool) {
    *t += 1.0 / 60.0;
    let p = Pos2::new(10.0, 10.0);
    let events = vec![egui::Event::PointerMoved(p), egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: down, modifiers: Default::default() }];
    let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))), events, time: Some(*t), ..Default::default() };
    let _ = ctx.run_ui(raw, |ui| app.auto_key_objects(ui.ctx()));
}

#[test]
fn each_extra_light_edit_is_its_own_undo_step() {
    // If this fails, changing an extra light makes no undo step, so Ctrl+Z after it also throws
    // away the thing done before (a bone key), or a slider drag takes several Ctrl+Z, or a
    // deleted light doesn't come back.
    let ctx = egui::Context::default();
    let mut app = odd_app(&ctx);
    let mut t = 0.0;
    tick(&mut app, &ctx, &mut t, false);
    app.checkpoint();
    app.key_selected_now(0);
    let keyed = |app: &App| app.scene.models[0].motion.bones["首"].iter().any(|k| k.frame == 30);
    assert!(keyed(&app));
    tick(&mut app, &ctx, &mut t, false);
    // add a light (a button: one click)
    app.scene.lights.push(crate::lightobj::LightObj::new(crate::material::SceneLight::new(crate::material::LightKind::Point)));
    tick(&mut app, &ctx, &mut t, false);
    // drag its intensity slider over several frames
    for i in 0..5 {
        app.scene.lights[1].light.intensity = 2.0 + i as f32;
        tick(&mut app, &ctx, &mut t, true);
    }
    tick(&mut app, &ctx, &mut t, false);
    // delete the first light
    app.scene.lights.remove(0);
    tick(&mut app, &ctx, &mut t, false);
    tick(&mut app, &ctx, &mut t, false);
    app.do_undo();
    assert_eq!(app.scene.lights.len(), 2, "the deleted light came back");
    assert_eq!(app.scene.lights[1].light.intensity, 6.0);
    app.do_undo();
    assert_eq!(app.scene.lights.len(), 2);
    assert_ne!(app.scene.lights[1].light.intensity, 6.0, "one Ctrl+Z undoes the whole drag");
    app.do_undo();
    assert_eq!(app.scene.lights.len(), 1, "the added light is gone");
    assert!(keyed(&app), "the bone key survived undoing the light edits");
    app.do_undo();
    assert!(!keyed(&app));
}

#[test]
fn moving_the_playhead_over_keyed_light_settings_makes_no_undo_step() {
    // If this fails, the lights changing because their keys play is taken for an edit and every
    // frame change adds an undo step.
    use crate::paramkeys::{Interp, KeyVal, PKey};
    let ctx = egui::Context::default();
    let mut app = odd_app(&ctx);
    app.scene.lights[0].keys.insert("light.intensity".into(), vec![PKey { frame: 0, v: KeyVal::F(1.0), interp: Interp::Linear }, PKey { frame: 60, v: KeyVal::F(9.0), interp: Interp::Linear }]);
    let mut t = 0.0;
    tick(&mut app, &ctx, &mut t, false);
    let n = app.undo.len();
    for f in [10.0, 11.0, 40.0, 5.0] {
        app.scene.user_set_frame(f);
        for _ in 0..3 {
            tick(&mut app, &ctx, &mut t, false);
        }
    }
    assert!((app.scene.lights[0].light.intensity - 1.0 - 8.0 * 5.0 / 60.0).abs() < 1e-3, "the keys played");
    assert_eq!(app.undo.len(), n);
}

/// One frame with key `key` pressed: the shortcuts, then (optionally) a modal question drawn.
fn key_frame(app: &mut App, ctx: &egui::Context, t: &mut f64, key: egui::Key, m: egui::Modifiers, modal: bool) {
    *t += 1.0 / 60.0;
    let events = vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: m }];
    let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))), events, time: Some(*t), ..Default::default() };
    let _ = ctx.run_ui(raw, |ui| {
        app.handle_shortcuts(ui.ctx());
        if modal {
            egui::Modal::new(egui::Id::NULL.with("question")).show(ui.ctx(), |ui| ui.label("Load this motion?"));
        }
    });
}

#[test]
fn shortcuts_leave_open_questions_and_other_pages_alone() {
    // If this fails, Enter in a question (Load motion, bake…) also keys the bone behind it, or
    // Delete / Enter / Alt+R / Alt+G / K / Ctrl+V on the Effects, Color, Render or Graph page
    // edits the animation; or Ctrl+Z / Space stopped working everywhere.
    use crate::app::Workspace;
    use egui::{Key, Modifiers};
    let ctx = egui::Context::default();
    let (alt, cmd) = (Modifiers::ALT, Modifiers::COMMAND);
    let presses = [(Key::Enter, Modifiers::NONE), (Key::Delete, Modifiers::NONE), (Key::Backspace, Modifiers::NONE), (Key::R, alt), (Key::G, alt), (Key::K, Modifiers::NONE), (Key::V, cmd)];
    for (ws, modal) in [(Workspace::Animation, true), (Workspace::Effects, false), (Workspace::Color, false), (Workspace::Render, false), (Workspace::Graph, false)] {
        for &(key, m) in &presses {
            let mut app = odd_app(&ctx);
            let bi = app.sel_bone.unwrap();
            app.sel_bones = (app.scene.models[0].id, [bi].into());
            app.scene.models[0].pose_edit.insert(bi, (Vec3::ZERO, Quat::from_rotation_y(0.7)));
            app.sel_keys = vec![(crate::motion::TrackId::Bone("首".into()), 0)];
            app.copy_keys_or_pose();
            app.ws = ws;
            let mut t = 0.0;
            key_frame(&mut app, &ctx, &mut t, Key::F12, Modifiers::NONE, modal);
            let (before, auto) = (state(&app), app.auto_key);
            let pose = app.scene.models[0].pose_edit.clone();
            key_frame(&mut app, &ctx, &mut t, key, m, modal);
            let after = state(&app);
            assert!(before.1 == after.1 && before.4 == after.4 && auto == app.auto_key && pose == app.scene.models[0].pose_edit, "{ws:?} (question open: {modal}): {m:?}+{key:?} edited the animation");
        }
    }
    // undo, play and the page keys still work on another page
    let mut app = odd_app(&ctx);
    app.checkpoint();
    app.ws = Workspace::Graph;
    let mut t = 0.0;
    key_frame(&mut app, &ctx, &mut t, Key::Z, cmd, false);
    assert!(app.undo.is_empty(), "Ctrl+Z on the Graph page");
    key_frame(&mut app, &ctx, &mut t, Key::Space, Modifiers::NONE, false);
    assert!(app.scene.playing, "Space on the Graph page");
    key_frame(&mut app, &ctx, &mut t, Key::F1, Modifiers::NONE, false);
    assert!(app.ws == Workspace::Animation, "F1");
}

/// Undo steps one mouse drag on a slider makes when `begins` decides where they start: the
/// press at `from` (0..1 along the slider), then moves to `to`, then the release.
fn slider_drag_steps(begins: impl Fn(&egui::Ui, &egui::Response) -> bool, from: f32, to: f32) -> usize {
    let ctx = egui::Context::default();
    let (mut v, mut steps, mut t, mut rect) = (50.0f32, 0, 0.0, Rect::NOTHING);
    let mut frame = |events: Vec<egui::Event>, v: &mut f32, steps: &mut usize, rect: &mut Rect| {
        t += 1.0 / 60.0;
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 100.0))), events, time: Some(t), ..Default::default() };
        let _ = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let r = ui.add(crate::ui::theme::slider(v, 0.0..=100.0));
                *rect = r.rect;
                if begins(ui, &r) {
                    *steps += 1;
                }
            });
        });
    };
    frame(vec![], &mut v, &mut steps, &mut rect);
    // the handle's track: the slider minus its value box
    let r0 = rect;
    let track = |x: f32| Pos2::new(r0.left() + 8.0 + x * (ui_slider_width() - 16.0), r0.center().y);
    let ev = |p: Pos2, b: Option<bool>| {
        let mut e = vec![egui::Event::PointerMoved(p)];
        if let Some(d) = b {
            e.push(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: d, modifiers: Default::default() });
        }
        e
    };
    frame(ev(track(from), None), &mut v, &mut steps, &mut rect);
    frame(ev(track(from), Some(true)), &mut v, &mut steps, &mut rect);
    for i in 1..=4 {
        frame(ev(track(from + (to - from) * i as f32 / 4.0), None), &mut v, &mut steps, &mut rect);
    }
    frame(ev(track(to), Some(false)), &mut v, &mut steps, &mut rect);
    frame(vec![], &mut v, &mut steps, &mut rect);
    assert!((v - 100.0 * to).abs() < 3.0, "the drag didn't move the slider: {v}");
    steps
}

fn ui_slider_width() -> f32 {
    egui::Style::default().spacing.slider_width
}

#[test]
fn a_slider_drag_makes_one_undo_step_wherever_it_starts() {
    // If this fails, the edit_begins helper Breakdown, layer weight, Hands and the expressions
    // use makes 0 steps when the handle is grabbed exactly (Ctrl+Z can't undo the drag) or 2
    // when the press starts away from the handle.
    assert_eq!(slider_drag_steps(crate::ui::theme::edit_begins, 0.5, 0.8), 1, "grabbing the handle exactly");
    assert_eq!(slider_drag_steps(crate::ui::theme::edit_begins, 0.2, 0.7), 1, "starting away from the handle");
    for (file, src) in [("animtools.rs", include_str!("animtools.rs")), ("layers_ui.rs", include_str!("layers_ui.rs"))] {
        assert!(!src.contains(&["drag_started() ||", " !r.dragged()"].concat()) && !src.contains(&["s.drag_started() ||", " (s.changed()"].concat()), "{file} has its own drag test again");
    }
}


#[test]
fn renaming_a_pose_ends_with_enter_esc_or_a_click_elsewhere() {
    // If this fails, the pose library's Rename field takes the keyboard back every frame:
    // Enter, Esc and clicking elsewhere do nothing and shortcuts stop working.
    use crate::poselib::PoseEntry;
    use crate::ui::inspector::InspTab;
    let dir = std::env::temp_dir().join(format!("hanabi-rename-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("Body")).unwrap();
    let ctx = egui::Context::default();
    let mut app = odd_app(&ctx);
    select(&mut app, InspCtx::Bone);
    app.set_insp_tab(InspCtx::Bone, InspTab::PoseLib);
    let mut t = 0.0;
    let key = |k: egui::Key| vec![egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }];
    let click = |down| vec![egui::Event::PointerMoved(Pos2::new(370.0, 2390.0)), egui::Event::PointerButton { pos: Pos2::new(370.0, 2390.0), button: egui::PointerButton::Primary, pressed: down, modifiers: Default::default() }];
    for (how, events, renamed) in [("Enter", vec![key(egui::Key::Enter)], true), ("Esc", vec![key(egui::Key::Escape)], false), ("a click elsewhere", vec![click(true), click(false)], true)] {
        let path = dir.join("Body").join("Old.vpd");
        std::fs::write(&path, "{}").unwrap();
        let e = PoseEntry { path: path.clone(), name: "Old".into(), category: "Body".into() };
        app.pose_lib = Some(vec![e.clone()]);
        app.pose_rename = Some((e, "New".into()));
        for _ in 0..3 {
            t += 1.0 / 60.0;
            draw_inspector(&mut app, &ctx, t);
        }
        assert!(ctx.egui_wants_keyboard_input(), "{how}: the field has the keyboard while open");
        for ev in events {
            t += 1.0 / 60.0;
            draw_inspector_with(&mut app, &ctx, t, ev);
        }
        for _ in 0..2 {
            t += 1.0 / 60.0;
            draw_inspector(&mut app, &ctx, t);
        }
        assert!(app.pose_rename.is_none(), "{how}: the field is still open");
        assert!(!ctx.egui_wants_keyboard_input(), "{how}: the field kept the keyboard");
        assert_eq!(dir.join("Body").join("New.vpd").exists(), renamed, "{how}: renamed");
        assert_eq!(path.exists(), !renamed, "{how}");
        let _ = std::fs::remove_file(dir.join("Body").join("New.vpd"));
        app.pose_lib = Some(Vec::new());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn timing_tools_move_self_shadow_keys_and_every_unlocked_layer() {
    // If this fails, Insert / Delete / Stretch / Reverse frames leave the self-shadow keys or the
    // other motion layers behind (out of step with the dance), move a locked layer, or with
    // "Selected bones" on move more than the active layer.
    use crate::layers::{Blend, MotionLayer};
    use crate::motion::ShadowKey;
    let ctx = egui::Context::default();
    let setup = || {
        let mut app = odd_app(&ctx);
        app.scene.models[0].with_layers(|layers, _| layers.push(MotionLayer::new("Locked", Blend::Additive)));
        for li in 1..=2 {
            let m = app.scene.models[0].layer_motion_mut(li);
            m.set_bone_key("首", BoneKey { frame: 40, pos: Vec3::ZERO, rot: Quat::IDENTITY, curves: [Curve::LINEAR; 4] });
        }
        app.scene.models[0].layers[2].lock = true;
        app.scene.camera_motion.shadow = vec![ShadowKey { frame: 40, mode: 1, distance: 0.5 }];
        app.tool.with_camera = true;
        app
    };
    let frames = |app: &App, li: usize| app.scene.models[0].layer_motion(li).track_frames(&crate::motion::TrackId::Bone("首".into()));
    let mut app = setup();
    app.tool.only_selected = false;
    app.retime("Inserted", |f| Some(if f >= 20 { f + 5 } else { f }));
    assert_eq!(app.scene.camera_motion.shadow[0].frame, 45, "self-shadow key");
    assert_eq!(frames(&app, 0), vec![0, 65], "base");
    assert_eq!(frames(&app, 1), vec![45], "the other unlocked layer");
    assert_eq!(frames(&app, 2), vec![40], "the locked layer stays");
    assert!(app.status.contains("2 layers"), "{}", app.status);
    // Selected bones on: the active layer only
    let mut app = setup();
    app.tool.only_selected = true;
    let bi = app.sel_bone.unwrap();
    app.sel_bones = (app.scene.models[0].id, [bi].into());
    app.retime("Inserted", |f| Some(if f >= 20 { f + 5 } else { f }));
    assert_eq!((frames(&app, 0), frames(&app, 1)), (vec![0, 65], vec![40]));
}

#[test]
fn previous_next_key_drops_an_unkeyed_pose_like_any_playhead_move() {
    // If this fails, ◆ Previous / Next key moves the playhead without dropping the pose that
    // wasn't keyed, so it shows up on another frame.
    let ctx = egui::Context::default();
    let mut app = odd_app(&ctx);
    let bi = app.sel_bone.unwrap();
    app.scene.models[0].pose_edit.insert(bi, (Vec3::ZERO, Quat::from_rotation_y(1.0)));
    app.go_to_frame(60);
    app.scene.update(0.0);
    assert!(app.scene.models[0].pose_edit.is_empty(), "the unkeyed pose came along");
    assert_eq!(app.scene.frame, 60.0);
}

#[test]
fn a_curve_handle_dragged_across_the_other_stays_the_one_grabbed() {
    // If this fails, dragging one handle of the Interpolation editor past the other switches to
    // moving the other one halfway through the drag.
    let ctx = egui::Context::default();
    let mut curves = [Curve::LINEAR];
    let (mut sel, mut link, mut t, mut rect) = (0usize, false, 0.0, Rect::NOTHING);
    let mut frame = |events: Vec<egui::Event>, curves: &mut [Curve; 1], rect: &mut Rect| {
        t += 1.0 / 60.0;
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 400.0))), events, time: Some(t), ..Default::default() };
        let _ = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let _ = crate::ui::anim::curve_edit(ui, "test", "", curves, &["All"], &mut sel, &mut link, "", "");
                // the curve area: the widget that senses drags
                *rect = ui.ctx().viewport(|v| v.this_pass.widgets.layers().flat_map(|(_, w)| w.iter()).filter(|w| w.sense.senses_drag()).map(|w| w.rect).max_by(|a, b| a.area().total_cmp(&b.area())).unwrap_or(Rect::NOTHING));
            });
        });
    };
    frame(vec![], &mut curves, &mut rect);
    let r0 = rect;
    let at = |x: f32, y: f32| Pos2::new(r0.left() + x * r0.width(), r0.bottom() - y * r0.height());
    let ev = |p: Pos2, b: Option<bool>| {
        let mut e = vec![egui::Event::PointerMoved(p)];
        if let Some(d) = b {
            e.push(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: d, modifiers: Default::default() });
        }
        e
    };
    let (a, b) = ((20.0 / 127.0, 20.0 / 127.0), (0.95, 0.95));
    frame(ev(at(a.0, a.1), None), &mut curves, &mut rect);
    frame(ev(at(a.0, a.1), Some(true)), &mut curves, &mut rect);
    for i in 1..=10 {
        let k = i as f32 / 10.0;
        frame(ev(at(a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k), None), &mut curves, &mut rect);
    }
    frame(ev(at(b.0, b.1), Some(false)), &mut curves, &mut rect);
    let c = curves[0];
    assert!((c.x2, c.y2) == (107, 107), "the second handle moved: {c:?}");
    assert!(c.x1 > 115 && c.y1 > 115, "the first handle stopped on the way: {c:?}");
}

#[test]
fn scrubbing_in_a_curves_view_counts_as_scrubbing() {
    // If this fails, dragging empty space in a Curves view to move the playhead isn't treated
    // as scrubbing, so physics settles on every jump (slow) there.
    let ctx = egui::Context::default();
    let mut app = odd_app(&ctx);
    assert!(!app.timeline_scrubbing());
    app.tl.curve_scrub = true;
    assert!(app.timeline_scrubbing());
}

/// Every value the view's picture could come from, broadly (more than the picture needs).
fn picture_inputs(app: &App) -> String {
    let w: Vec<Vec<f32>> = app.scene.models.iter().map(|m| m.morph_weights.clone()).collect();
    format!("{}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{w:?}|{}", crate::project::fingerprint(&app.scene, &app.graph, &app.grade, &app.render_settings), app.scene.stage, app.scene.light, app.grade, app.prefs, app.scene.camera, app.mat_hidden, state(app).1)
}

fn sig(app: &App) -> crate::refine::Sig {
    app.refine_sig(320, 180, false, None)
}

#[test]
fn every_slider_and_number_in_the_panels_restarts_the_view_on_every_step_of_a_drag() {
    // If this fails, dragging that setting leaves the view showing an old refined picture for
    // part of the drag: the refinement check didn't see the value change. The view's picture
    // is compared by value (app.rs refine_sig), not by clicks.
    let ctx = egui::Context::default();
    let mut app = odd_app(&ctx);
    app.scene.stage.physics = false;
    let mut t = 0.0;
    let mut moved = 0;
    for c in [InspCtx::Scene, InspCtx::Bone, InspCtx::Accessory, InspCtx::Camera, InspCtx::Light] {
        for &tab in tabs_for(c) {
            select(&mut app, c);
            app.set_insp_tab(c, tab);
            show_tab(&mut app, &ctx, &mut t);
            let drags: Vec<Rect> = ctx.viewport(|v| v.this_pass.widgets.layers().flat_map(|(_, w)| w.iter()).filter(|w| w.sense.senses_drag() && w.enabled && w.rect.height() < 40.0 && w.rect.width() < 340.0).map(|w| w.rect).collect());
            for r in drags {
                let a = r.center();
                t += 1.0;
                draw_inspector_with(&mut app, &ctx, t, vec![egui::Event::PointerMoved(a)]);
                t += 1.0 / 60.0;
                draw_inspector_with(&mut app, &ctx, t, vec![egui::Event::PointerButton { pos: a, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE }]);
                let mut p = a;
                for step in 1..=4 {
                    let (before, s0) = (picture_inputs(&app), sig(&app));
                    p.x += 4.0;
                    t += 1.0 / 60.0;
                    draw_inspector_with(&mut app, &ctx, t, vec![egui::Event::PointerMoved(p)]);
                    app.scene.evaluate();
                    if picture_inputs(&app) != before {
                        moved += 1;
                        assert!(!sig(&app).same(&s0), "{c:?} / {tab:?}: the widget at {a:?} changed a setting on drag step {step} but the view's check saw no change");
                    }
                }
                t += 1.0 / 60.0;
                draw_inspector_with(&mut app, &ctx, t, vec![egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE }]);
            }
        }
    }
    // If this fails, the drags reached no settings (the panels moved): the test checked nothing.
    assert!(moved > 100, "only {moved} drag steps changed a setting");
}

#[test]
fn holding_a_button_with_nothing_changing_draws_no_new_picture() {
    // If this fails, pressing and holding the mouse on the interface makes the view draw again
    // every update (the old rule restarted on any click), costing frames for nothing.
    let ctx = egui::Context::default();
    let mut app = odd_app(&ctx);
    app.scene.stage.physics = false;
    let mut t = 0.0;
    select(&mut app, InspCtx::Scene);
    show_tab(&mut app, &ctx, &mut t);
    app.scene.evaluate();
    let t0 = std::time::Instant::now();
    let at = |ms: u64| t0 + std::time::Duration::from_millis(ms);
    let mut r = crate::refine::Refine::default();
    assert_eq!(r.step(at(0), sig(&app), false, false, false, 4), crate::refine::Step::Sample(0));
    for (i, k) in (1..4).enumerate() {
        assert_eq!(r.step(at(200 + i as u64), sig(&app), false, false, false, 4), crate::refine::Step::Sample(k));
    }
    // a press on an empty part of the panel, held for a while, then let go
    let p = Pos2::new(370.0, 2390.0);
    let mut evs = vec![vec![egui::Event::PointerMoved(p)], vec![egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE }]];
    evs.extend((0..20).map(|_| Vec::new()));
    evs.push(vec![egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE }]);
    for (i, ev) in evs.into_iter().enumerate() {
        t += 1.0 / 60.0;
        draw_inspector_with(&mut app, &ctx, t, ev);
        app.scene.evaluate();
        assert_eq!(r.step(at(300 + i as u64 * 16), sig(&app), false, false, false, 4), crate::refine::Step::Keep, "update {i} of the hold drew a picture");
    }
}

#[test]
fn settings_changed_without_a_panel_still_restart_the_view_on_every_step() {
    // If this fails, that change (from a key, undo, the AI connection, a file that loaded,
    // another page) leaves an old refined picture in the view.
    let ctx = egui::Context::default();
    let mut app = odd_app(&ctx);
    app.scene.stage.physics = false;
    app.scene.evaluate();
    type Change = fn(&mut App, f32);
    let changes: &[(&str, Change)] = &[
        ("before / after split position", |a, v| a.grade.split_pos = 0.3 + v * 0.01),
        ("before / after split on", |a, _| a.grade.split_compare = !a.grade.split_compare),
        ("an expression weight", |a, v| a.scene.models[0].morph_weights[1] = 0.1 + v * 0.01),
        ("background colour", |a, v| a.scene.stage.background[0] = v * 0.01),
        ("grid strength (preferences)", |a, v| a.prefs.grid_strength = 0.2 + v * 0.01),
        ("onion skin on", |a, _| a.onion = !a.onion),
        ("hidden part", |a, v| _ = a.mat_hidden.insert((a.scene.models[0].id, v as usize))),
        ("tinted part", |a, v| a.mat_tint = vec![(a.scene.models[0].id, v as usize)]),
        ("picked part", |a, v| a.mesh_tint = Some((a.scene.models[0].id, 0, vec![v as u32]))),
        ("undo or redo", |a, _| a.edit_rev += 1),
        ("selected bone", |a, v| a.sel_bone = Some(v as usize)),
        ("main light direction", |a, v| a.scene.light.direction.x = v * 0.01),
        ("a light's strength", |a, v| a.scene.lights[0].light.intensity = 1.0 + v),
        ("an effect on / off", |a, _| a.graph.nodes[0].enabled = !a.graph.nodes[0].enabled),
        ("exposure", |a, v| a.grade.exposure = v * 0.01),
        ("shadow distance", |a, v| a.scene.stage.shadow_distance = 50.0 + v),
        ("prop position", |a, v| a.scene.models[1].acc_pos.x = v * 0.01),
        ("a model added (a dropped or loaded file)", |a, _| _ = a.scene.add_model(crate::model::ModelData { name: "Box".into(), is_accessory: true, ..Default::default() })),
    ];
    for (name, change) in changes {
        for step in 1..=4 {
            let s0 = sig(&app);
            change(&mut app, step as f32);
            assert!(!sig(&app).same(&s0), "{name}: step {step} of the change wasn't seen");
        }
    }
}

#[test]
#[ignore]
fn view_check_cost_on_a_real_project() {
    // If this fails, the project in HS_UNDO_PROJECT didn't open. Prints what the view's
    // by-value check costs per update (it runs once per drawn view).
    let Ok(p) = std::env::var("HS_UNDO_PROJECT") else { return };
    let ctx = egui::Context::default();
    let mut app = crate::selftest_tlperf::headless_app(&ctx);
    app.load_project(std::path::Path::new(&p)).unwrap();
    app.scene.evaluate();
    let n = 500;
    let t0 = std::time::Instant::now();
    for _ in 0..n {
        std::hint::black_box(sig(&app));
    }
    let per = t0.elapsed().as_secs_f64() * 1e6 / n as f64;
    let t1 = std::time::Instant::now();
    for _ in 0..n {
        std::hint::black_box(crate::project::fingerprint(&app.scene, &app.graph, &app.grade, &app.render_settings));
    }
    let fp = t1.elapsed().as_secs_f64() * 1e6 / n as f64;
    println!("view check {per:.0} µs per update (of which the saved-settings fingerprint {fp:.0} µs), {} bone points", sig(&app).points.len());
}

#[test]
fn an_edit_of_only_a_locked_layer_is_put_back_and_leaves_no_undo_step() {
    // If this fails, Delete on a locked layer's keys leaves an undo step that undoes nothing
    // (Ctrl+Z seems to do nothing), or the locked keys are gone.
    use crate::motion::{BoneKey, Curve, TrackId};
    let ctx = egui::Context::default();
    let mut app = crate::ui::autokey_tests::pose_app(&ctx);
    app.scene.models[0].with_layers(|layers, active| {
        layers.push(crate::layers::MotionLayer::new("L2", crate::layers::Blend::Override));
        *active = 1;
    });
    let k = BoneKey { frame: 50, pos: glam::Vec3::ZERO, rot: glam::Quat::from_rotation_z(0.3), curves: [Curve::LINEAR; 4] };
    app.scene.models[0].motion.set_bone_key("左腕", k);
    app.scene.models[0].layers[1].lock = true;
    app.lock_guard_tick(&ctx);
    let before = app.undo.len();
    app.sel_keys = vec![(TrackId::Bone("左腕".into()), 50)];
    app.delete_selected_keys();
    app.lock_guard_tick(&ctx);
    assert_eq!(app.scene.models[0].motion.bones["左腕"].len(), 1, "the locked key is back");
    assert_eq!(app.undo.len(), before, "an undo step that undoes nothing");
}
