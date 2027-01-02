//! The shared screen: modes, panels, Home, the timeline's states and what a click may do.

use crate::app::{App, FxTab, Workspace};
use crate::ui::shell::{view_pointer, TlView};
use egui::{pos2, vec2, Key, Modifiers, Pos2, Rect};

const WIN: egui::Vec2 = vec2(1600.0, 940.0);

fn demo(ctx: &egui::Context) -> App {
    crate::ui::theme::apply(ctx);
    let mut app = crate::selftest_tlperf::headless_app(ctx);
    let i = app.scene.add_model(crate::demo::mannequin());
    app.scene.models[i].motion = crate::demo::dance();
    app.scene.selected = Some(i);
    app.scene.play_end = 240;
    app.edits_restart();
    // (no graphics in a test: its message window would sit over the page)
    app.render_error = None;
    app
}

/// Draw the whole window `n` times.
fn draw(app: &mut App, ctx: &egui::Context, t: &mut f64, n: usize, size: egui::Vec2, events: Vec<egui::Event>) {
    let mut ef = eframe::Frame::_new_kittest();
    let mut events = Some(events);
    for _ in 0..n {
        *t += 1.0 / 60.0;
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(*t), events: events.take().unwrap_or_default(), ..Default::default() };
        let _ = ctx.run_ui(raw, |ui| eframe::App::ui(app, ui, &mut ef));
    }
}

fn key(k: Key, m: Modifiers) -> Vec<egui::Event> {
    vec![egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: m }]
}

/// Move to `p`, press and let go, each in its own frame.
fn press(app: &mut App, ctx: &egui::Context, t: &mut f64, p: Pos2) {
    let b = |pressed| vec![egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE }];
    for e in [vec![egui::Event::PointerMoved(p)], b(true), b(false)] {
        draw(app, ctx, t, 1, WIN, e);
    }
}

fn camera_key(distance: f32) -> crate::motion::CameraKey {
    use crate::motion::{CameraKey, Curve};
    CameraKey { frame: 0, target: glam::Vec3::new(0.0, 10.0, 0.0), rot: glam::Vec3::ZERO, distance, fov: 30.0, ortho: false, curves: [Curve::LINEAR; 6] }
}

#[test]
fn japanese_names_show_in_both_weights() {
    // If this fails, a Japanese group or model name turns into boxes where the text is bold.
    use egui::FontFamily;
    let f = crate::ui::theme::font_definitions();
    let (normal, bold) = (&f.families[&FontFamily::Proportional], &f.families[&FontFamily::Name("semibold".into())]);
    assert_eq!((normal[0].as_str(), bold[0].as_str()), ("inter", "inter-semibold"));
    assert_eq!(bold[1..], normal[..], "the same fallbacks, in the same order");
}

#[test]
fn a_dropdown_and_a_panel_button_are_26_high() {
    // If this fails, buttons and dropdowns in one row have different heights and the rows jump.
    let ctx = egui::Context::default();
    crate::ui::theme::apply(&ctx);
    let mut h = (0.0, 0.0, 0.0);
    for _ in 0..3 {
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            let c = crate::ui::theme::combo("test_combo", "Same as scene").show_ui(ui, |_| {}).response.rect.height();
            let b = crate::ui::theme::button(ui, "Load…").rect.height();
            let plain = ui.button("Load…").rect.height();
            h = (c, b, plain);
        });
    }
    assert_eq!((h.0, h.1), (26.0, 26.0), "combo and panel button (egui's own: {})", h.2);
}

#[test]
fn going_to_render_and_back_leaves_the_free_view_where_it_was() {
    // If this fails, a look at the Render mode's output preview drops the view you had.
    let ctx = egui::Context::default();
    let mut app = demo(&ctx);
    let mut t = 0.0;
    app.scene.camera_motion.set_camera_key(camera_key(-40.0));
    draw(&mut app, &ctx, &mut t, 2, WIN, vec![]);
    app.scene.camera.distance = -17.0;
    app.scene.camera_edited = true;
    let mine = app.scene.camera.clone();
    for ws in [Workspace::Effects, Workspace::Color, Workspace::Animation] {
        app.go_mode(ws);
        draw(&mut app, &ctx, &mut t, 2, WIN, vec![]);
        assert_eq!(app.scene.camera, mine, "{ws:?} moved the view");
    }
    app.go_mode(Workspace::Render);
    draw(&mut app, &ctx, &mut t, 2, WIN, vec![]);
    assert_eq!(app.scene.camera.distance, -40.0, "the output preview shows the camera keys");
    app.render_free = true;
    draw(&mut app, &ctx, &mut t, 2, WIN, vec![]);
    assert_eq!(app.scene.camera, mine, "Free view is the view you had");
    app.render_free = false;
    draw(&mut app, &ctx, &mut t, 2, WIN, vec![]);
    app.go_mode(Workspace::Animation);
    draw(&mut app, &ctx, &mut t, 2, WIN, vec![]);
    assert_eq!(app.scene.camera, mine);
    assert!(app.scene.camera_edited);
}

#[test]
fn turning_the_output_preview_switches_to_the_free_view() {
    // If this fails, turning the Render view is lost (it snaps back to the camera keys) or it
    // changes the camera keys the video uses.
    let ctx = egui::Context::default();
    let mut app = demo(&ctx);
    let mut t = 0.0;
    app.scene.camera_motion.set_camera_key(camera_key(-40.0));
    let keys = app.scene.camera_motion.camera.clone();
    app.go_mode(Workspace::Render);
    draw(&mut app, &ctx, &mut t, 3, WIN, vec![]);
    assert!(app.output_preview());
    let on_keys = app.scene.camera.clone();
    let view = app.viewport_rect;
    assert!(view.width() > 100.0, "the view is on screen: {view:?}");
    let (a, b) = (view.center(), view.center() + vec2(80.0, 30.0));
    let right = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: Modifiers::NONE };
    for e in [vec![egui::Event::PointerMoved(a)], vec![right(a, true)], vec![egui::Event::PointerMoved(a + vec2(20.0, 8.0))], vec![egui::Event::PointerMoved(b)], vec![right(b, false)]] {
        draw(&mut app, &ctx, &mut t, 1, WIN, e);
    }
    draw(&mut app, &ctx, &mut t, 2, WIN, vec![]);
    assert!(app.render_free, "turning the preview goes to Free view");
    assert_ne!(app.scene.camera.rot, on_keys.rot, "the turn is kept");
    assert_eq!(app.scene.camera.distance, on_keys.distance, "it starts from the picture that was on screen");
    assert_eq!(app.scene.camera_motion.camera, keys, "the camera keys are unchanged");
}

#[test]
fn nothing_under_the_floating_bar_reacts_to_the_mouse() {
    // If this fails, a bone hidden behind the bar lights up (and can be picked) through it.
    let ctx = egui::Context::default();
    let mut got = Vec::new();
    for (i, at) in [pos2(300.0, 30.0), pos2(300.0, 300.0)].into_iter().enumerate() {
        for k in 0..2 {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 400.0))), time: Some((i * 2 + k) as f64 / 60.0), events: vec![egui::Event::PointerMoved(at)], ..Default::default() };
            let mut p = None;
            let _ = ctx.run_ui(raw, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    egui::Area::new(egui::Id::NULL.with("bar")).fixed_pos(pos2(200.0, 10.0)).show(ui.ctx(), |ui| ui.allocate_exact_size(vec2(200.0, 34.0), egui::Sense::click()));
                    p = view_pointer(ui);
                });
            });
            if k == 1 {
                got.push(p);
            }
        }
    }
    assert_eq!(got, vec![None, Some(pos2(300.0, 300.0))]);
}

#[test]
fn home_keeps_the_project_and_asks_before_it_lets_go_of_unsaved_work() {
    // If this fails, going Home asks (it loses nothing), or New, Open, Sample or a recent
    // project throws unsaved work away without asking.
    let ctx = egui::Context::default();
    let mut app = demo(&ctx);
    let mut t = 0.0;
    app.mark_saved();
    app.scene.stage.show_floor = !app.scene.stage.show_floor;
    app.render_settings.width = 1234;
    app.run_confirmed(crate::ui::home::ConfirmAction::GoHome);
    assert!(app.home && app.confirm.is_none());
    assert_eq!(app.scene.models.len(), 1, "the project stays open");
    // "New project": the first card
    draw(&mut app, &ctx, &mut t, 2, WIN, vec![]);
    press(&mut app, &ctx, &mut t, pos2(200.0, 71.0));
    assert!(app.confirm.is_some(), "New project asks first");
    assert_eq!(app.scene.models.len(), 1);
    app.confirm = None;
    app.go_mode(Workspace::Animation);
    assert!(!app.home && app.scene.models.len() == 1);
}

#[test]
fn home_and_a_running_render_ignore_keys_that_change_the_scene() {
    // If this fails, Space plays (or Delete deletes in) a scene nobody can see behind Home, or a
    // key moves the playhead under a render.
    let ctx = egui::Context::default();
    for rendering in [false, true] {
        let mut app = demo(&ctx);
        let mut t = 0.0;
        app.sel_keys = vec![(crate::motion::TrackId::Bone("center".into()), 0)];
        app.scene.frame = 40.0;
        let dir = std::env::temp_dir().join(format!("hanabi_shell_{}", std::process::id()));
        if rendering {
            app.render_settings.format = crate::export::OutFormat::PngSequence;
            app.render_settings.path = dir.clone();
            app.start_render_job();
            assert!(app.job.is_some());
        } else {
            app.home = true;
        }
        let keys = app.scene.models[0].motion.key_count();
        let f = app.scene.frame;
        for (k, m) in [(Key::Space, Modifiers::NONE), (Key::Delete, Modifiers::NONE), (Key::ArrowRight, Modifiers::NONE), (Key::Home, Modifiers::NONE), (Key::A, Modifiers::NONE), (Key::K, Modifiers::NONE), (Key::V, Modifiers::COMMAND)] {
            let auto = app.auto_key;
            draw(&mut app, &ctx, &mut t, 1, WIN, key(k, m));
            assert!(!app.scene.playing && app.scene.frame == f && app.scene.models[0].motion.key_count() == keys && app.auto_key == auto, "{k:?} (rendering: {rendering})");
        }
        draw(&mut app, &ctx, &mut t, 1, WIN, key(Key::F3, Modifiers::NONE));
        assert!(!app.home && app.ws == Workspace::Color, "the mode keys always work");
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn changing_mode_never_moves_the_view_sideways() {
    // If this fails, a panel grew with its contents (or a mode has its own widths), so the
    // picture jumps when you change mode.
    let ctx = egui::Context::default();
    let mut app = demo(&ctx);
    let mut t = 0.0;
    app.graph.append_before_output(crate::effects::NodeKind::Particles);
    app.graph.append_before_output(crate::effects::NodeKind::Bloom);
    let mut seen = Vec::new();
    for (ws, tab) in [(Workspace::Animation, FxTab::Materials), (Workspace::Effects, FxTab::Materials), (Workspace::Effects, FxTab::Stage), (Workspace::Effects, FxTab::Screen), (Workspace::Color, FxTab::Stage), (Workspace::Render, FxTab::Stage)] {
        app.ws = ws;
        app.fx_tab = tab;
        app.render_free = true;
        draw(&mut app, &ctx, &mut t, 4, WIN, vec![]);
        seen.push((ws, tab, app.viewport_rect));
    }
    for (ws, _, r) in &seen {
        assert_eq!((r.left(), r.top()), (366.0, 35.0), "{ws:?}: {r:?}");
    }
    assert_eq!(seen[0].2.right(), 1279.0);
    assert_eq!(seen[1].2.right(), 1279.0);
}

#[test]
fn delete_reaches_the_timelines_keys_in_every_mode_only_after_a_click_in_it() {
    // If this fails, Delete in Look, Color or Render removes dance keys you weren't looking at,
    // or does nothing to keys you just picked in the timeline there.
    for ws in [Workspace::Effects, Workspace::Color, Workspace::Render] {
        for clicked in [false, true] {
            let ctx = egui::Context::default();
            let mut app = demo(&ctx);
            let mut t = 0.0;
            app.ws = ws;
            app.set_tl_state(TlView::Full);
            draw(&mut app, &ctx, &mut t, 3, WIN, vec![]);
            let keys = app.scene.models[0].motion.key_count();
            let at = if clicked { pos2(900.0, 905.0) } else { pos2(1000.0, 400.0) };
            press(&mut app, &ctx, &mut t, at);
            app.sel_keys = vec![(crate::motion::TrackId::Bone("center".into()), 0)];
            draw(&mut app, &ctx, &mut t, 1, WIN, key(Key::Delete, Modifiers::NONE));
            let now = app.scene.models[0].motion.key_count();
            assert_eq!(now, if clicked { keys - 1 } else { keys }, "{ws:?}, clicked in the timeline: {clicked}");
        }
    }
}

#[test]
fn the_short_timeline_lists_the_camera_and_keyed_settings_only() {
    // If this fails, Look and Render show bone rows again (or lose the camera's row).
    let ctx = egui::Context::default();
    let mut app = demo(&ctx);
    app.ws = Workspace::Effects;
    assert_eq!(app.tl_state(), TlView::Short);
    assert_eq!(app.timeline_tracks(), vec![crate::motion::TrackId::Camera]);
    app.ws = Workspace::Animation;
    assert!(app.timeline_tracks().len() > 5);
}

fn with_song(app: &mut App) {
    let info = crate::formats::wav::Audio { duration: 8.0, sample_rate: 44100, channels: 1, peaks: vec![0.5; 800] };
    app.scene.audio = Some(crate::scene::AudioTrack { path: "song.wav".into(), info, offset_frames: 0, volume: 0.8, muted: false });
}

#[test]
fn the_timeline_keeps_its_height_in_every_state() {
    // If this fails, the timeline grows a little every frame (its parts don't add up to the
    // panel), or a song makes it taller and moves the view.
    for song in [false, true] {
        for (ws, v, want) in [(Workspace::Animation, TlView::Full, 265.0), (Workspace::Effects, TlView::Short, 160.0), (Workspace::Color, TlView::Folded, 31.0)] {
            let ctx = egui::Context::default();
            let mut app = demo(&ctx);
            if song {
                with_song(&mut app);
            }
            app.ws = ws;
            app.set_tl_state(v);
            let mut t = 0.0;
            let mut seen = Vec::new();
            for _ in 0..8 {
                draw(&mut app, &ctx, &mut t, 1, WIN, vec![]);
                seen.push(app.viewport_rect.bottom());
            }
            let dock = if ws == Workspace::Color { 201.0 } else { 0.0 };
            assert!(seen.iter().all(|y| *y == 917.0 - want - dock), "{ws:?} {v:?}, song {song}: {seen:?}");
        }
    }
}

#[test]
fn the_left_panel_and_timeline_states_are_remembered_and_old_files_start_normal() {
    // If this fails, a hidden left panel or a folded timeline comes back open after a restart,
    // or an older ui-state.json (without these) opens with the panel hidden or odd states.
    use crate::uistate::UiState;
    let old: UiState = serde_json::from_str(r#"{"version":1}"#).unwrap();
    assert!(old.left_open && old.tl_views.is_empty());
    let ctx = egui::Context::default();
    let mut app = demo(&ctx);
    app.left_open = false;
    app.ws = Workspace::Effects;
    app.set_tl_state(TlView::Folded);
    app.ws = Workspace::Animation;
    app.set_tl_state(TlView::Short);
    // a word it doesn't know is ignored
    app.tl_views.insert("color".into(), "sideways".into());
    let saved: UiState = serde_json::from_str(&serde_json::to_string(&app.capture_ui_state()).unwrap()).unwrap();
    let mut back = demo(&ctx);
    back.apply_ui_state(&saved);
    assert!(!back.left_open);
    for (ws, v) in [(Workspace::Effects, TlView::Folded), (Workspace::Animation, TlView::Short), (Workspace::Color, TlView::Folded), (Workspace::Render, TlView::Short)] {
        back.ws = ws;
        assert_eq!(back.tl_state(), v, "{ws:?}");
    }
    // back to a mode's first state: nothing of it is kept
    back.ws = Workspace::Animation;
    back.set_tl_state(TlView::Full);
    assert!(!back.tl_views.contains_key("animate"));
}

/// The floating bar over a view `w` points wide: the buttons on it, and the ones in its ⋯ menu.
fn bar_buttons(w: f32) -> (Vec<Rect>, Vec<Rect>) {
    let ctx = egui::Context::default();
    let mut app = demo(&ctx);
    let view = Rect::from_min_size(Pos2::ZERO, vec2(w, 400.0));
    let mut t = 0.0;
    let mut frame = |app: &mut App, events: Vec<egui::Event>| {
        t += 1.0 / 60.0;
        let raw = egui::RawInput { screen_rect: Some(view), events, time: Some(t), ..Default::default() };
        let _ = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| app.view_bar_floating(ui, view));
        });
        ctx.viewport(|v| v.prev_pass.widgets.layers().flat_map(|(l, w)| w.iter().filter(|x| x.sense.senses_click() && x.rect.height() == 26.0).map(|x| (l.order, x.rect)).collect::<Vec<_>>()).collect::<Vec<_>>())
    };
    frame(&mut app, vec![]);
    let all = frame(&mut app, vec![]);
    let bar: Vec<Rect> = all.iter().filter(|(o, _)| *o == egui::Order::Middle).map(|x| x.1).collect();
    let mut menu = Vec::new();
    if bar.len() < 13 {
        let p = bar.iter().max_by(|a, b| a.right().total_cmp(&b.right())).unwrap().center();
        let b = |pressed| vec![egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE }];
        frame(&mut app, vec![egui::Event::PointerMoved(p)]);
        frame(&mut app, b(true));
        frame(&mut app, b(false));
        menu = frame(&mut app, vec![]).into_iter().filter(|(o, _)| *o != egui::Order::Middle && *o != egui::Order::Background).map(|x| x.1).collect();
    }
    (bar, menu)
}

#[test]
fn the_floating_bar_loses_no_tool_in_a_narrow_view() {
    // If this fails, a small window hides a view tool instead of putting it in the ⋯ menu, or
    // the bar runs out of the view.
    for w in [913.0, 452.0, 451.0, 395.0, 394.0, 330.0, 313.0, 240.0] {
        let (bar, menu) = bar_buttons(w);
        let on = if menu.is_empty() { bar.len() } else { bar.len() - 1 };
        assert_eq!(on + menu.len(), 13, "view {w}");
        assert!(bar.iter().all(|r| r.left() >= 8.0 && r.right() <= w - 8.0), "view {w}: {bar:?}");
    }
}

#[test]
fn a_render_asks_before_it_replaces_a_file() {
    // If this fails, one click on Render (in any mode) writes over the last video.
    let ctx = egui::Context::default();
    let mut app = demo(&ctx);
    let dir = std::env::temp_dir().join(format!("hanabi_ask_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("dance.mp4");
    std::fs::write(&f, b"the last video").unwrap();
    app.render_settings.path = f.clone();
    app.ask_render();
    assert!(app.job.is_none(), "nothing started yet");
    let c = app.confirm.clone().expect("it asks");
    assert!(c.message.contains("dance.mp4"));
    assert_eq!(c.other.unwrap().0, "Keep both");
    assert_eq!(std::fs::read(&f).unwrap(), b"the last video");
    use crate::export::next_free;
    assert_eq!(next_free(&f), dir.join("dance 2.mp4"));
    std::fs::write(dir.join("dance 2.mp4"), b"").unwrap();
    assert_eq!(next_free(&f), dir.join("dance 3.mp4"));
    assert_eq!(next_free(&dir.join("dance 2.mp4")), dir.join("dance 3.mp4"));
    assert_eq!(next_free(&dir.join("my.song v1.5.mp4")), dir.join("my.song v1.5 2.mp4"));
    let _ = std::fs::remove_dir_all(dir);
}

/// Every text drawn in one frame, with where it is.
fn texts(app: &mut App, ctx: &egui::Context, t: &mut f64) -> Vec<(String, Rect)> {
    fn walk(s: &egui::Shape, out: &mut Vec<(String, Rect)>) {
        match s {
            egui::Shape::Text(x) => out.push((x.galley.text().to_string(), x.visual_bounding_rect())),
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut ef = eframe::Frame::_new_kittest();
    *t += 1.0 / 60.0;
    let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, WIN)), time: Some(*t), ..Default::default() };
    let o = ctx.run_ui(raw, |ui| eframe::App::ui(app, ui, &mut ef));
    let mut out = vec![];
    o.shapes.iter().for_each(|c| walk(&c.shape, &mut out));
    out
}

fn text_rect(all: &[(String, Rect)], s: &str) -> Option<Rect> {
    all.iter().find(|(x, _)| x == s).map(|x| x.1)
}

#[test]
fn the_follow_menu_keeps_one_size_and_stays_in_the_window() {
    // If this fails, the Follow menu grows every frame, or opens far from its button.
    let ctx = egui::Context::default();
    let (mut app, mut t) = (demo(&ctx), 0.0);
    app.ws = Workspace::Animation;
    draw(&mut app, &ctx, &mut t, 4, WIN, vec![]);
    // Follow is the bar's last button
    let bar = app.view_bar_rect;
    press(&mut app, &ctx, &mut t, pos2(bar.right() - 4.0 - 13.0, bar.center().y));
    draw(&mut app, &ctx, &mut t, 2, WIN, vec![]);
    let rows = |app: &mut App, t: &mut f64| {
        let all = texts(app, &ctx, t);
        ["Follow the model", "Follow the bone", "Follow the camera keys  (C)", "Reset view"].map(|s| text_rect(&all, s).unwrap_or_else(|| panic!("no row {s}")))
    };
    let first = rows(&mut app, &mut t);
    draw(&mut app, &ctx, &mut t, 10, WIN, vec![]);
    let later = rows(&mut app, &mut t);
    for (a, b) in first.iter().zip(&later) {
        assert!((a.min - b.min).length() < 0.5, "a row moved: {a:?} {b:?}");
        assert!((b.left() - bar.right()).abs() < 260.0 && b.top() - bar.bottom() < 160.0, "close to its button: {b:?}");
    }
    press(&mut app, &ctx, &mut t, later[0].center());
    assert!(app.follow_model && !app.follow_bone);
    press(&mut app, &ctx, &mut t, later[1].center());
    assert!(!app.follow_model && app.follow_bone, "one at a time");
}

#[test]
fn the_fps_number_never_moves_the_buttons_beside_it() {
    // If this fails, Render and Quality jump sideways when the fps number gains or loses a digit.
    let ctx = egui::Context::default();
    let (mut app, mut t) = (demo(&ctx), 0.0);
    app.ws = Workspace::Animation;
    draw(&mut app, &ctx, &mut t, 3, WIN, vec![]);
    let mut at = vec![];
    for fps in [139.0, 82.0, 9.0] {
        app.fps_shown = Some(fps);
        let all = texts(&mut app, &ctx, &mut t);
        // (the top bar's button, not the rail's item)
        at.push(all.iter().find(|(s, r)| s == "Render" && r.top() < 40.0).expect("the Render button").1);
        assert!(all.iter().any(|(s, _)| s.trim() == format!("{fps:.0} fps")), "the number is drawn");
    }
    assert!(at.iter().all(|r| (r.left() - at[0].left()).abs() < 0.1), "{at:?}");
}

#[test]
fn a_hidden_left_panel_shows_the_button_that_brings_it_back() {
    // If this fails, hiding the left panel leaves no visible way to get it back.
    let ctx = egui::Context::default();
    let (mut app, mut t) = (demo(&ctx), 0.0);
    for ws in [Workspace::Animation, Workspace::Effects, Workspace::Color, Workspace::Render] {
        app.go_mode(ws);
        app.left_open = false;
        draw(&mut app, &ctx, &mut t, 4, WIN, vec![]);
        let b = ctx.memory(|m| m.area_rect(egui::Id::NULL.with("show_left_panel"))).unwrap_or_else(|| panic!("{ws:?}: no button"));
        assert!(b.left() < 90.0 && b.top() < 80.0, "{ws:?}: beside the rail, at the top: {b:?}");
        assert!(!b.intersects(app.view_bar_rect), "{ws:?}: clear of the bar");
        for (s, r) in texts(&mut app, &ctx, &mut t) {
            assert!(!r.intersects(b), "{ws:?}: \"{s}\" under the button");
        }
        press(&mut app, &ctx, &mut t, b.center());
        assert!(app.left_open, "{ws:?}: a click brings the panel back");
    }
}

#[test]
fn the_node_graph_has_a_way_back_to_look() {
    // If this fails, the node graph is a dead end again: nothing on it says how to leave.
    let ctx = egui::Context::default();
    let (mut app, mut t) = (demo(&ctx), 0.0);
    app.go_mode(Workspace::Graph);
    draw(&mut app, &ctx, &mut t, 4, WIN, vec![]);
    let all = texts(&mut app, &ctx, &mut t);
    let b = text_rect(&all, "Back to Look").expect("the button");
    assert!(b.top() < 90.0 && b.left() < 200.0, "at the top left: {b:?}");
    press(&mut app, &ctx, &mut t, b.center());
    assert!(app.ws == Workspace::Effects);
    // F5 goes there and back
    for want in [Workspace::Graph, Workspace::Effects] {
        draw(&mut app, &ctx, &mut t, 1, WIN, key(Key::F5, Modifiers::NONE));
        assert!(app.ws == want);
    }
}

#[test]
fn nothing_replaces_the_project_while_a_render_runs() {
    // If this fails, a new or opened project during a render leaves the render running on
    // another scene (or an empty one).
    use crate::ui::home::{ConfirmAction as A, WAIT_FOR_RENDER};
    let ctx = egui::Context::default();
    let (mut app, mut t) = (demo(&ctx), 0.0);
    let models = app.scene.models.len();
    assert!(models > 0);
    app.still_job = Some((std::env::temp_dir().join("hanabi_busy.png"), 64, 64, 0, 16));
    let mut frame = eframe::Frame::_new_kittest();
    for a in [A::NewProject, A::OpenSample, A::NewWithModel("x.pmx".into()), A::OpenProject("x.hproj".into())] {
        app.guard_unsaved(a.clone(), "Go");
        app.run_confirmed(a);
        assert_eq!(app.scene.models.len(), models);
        assert!(app.confirm.is_none(), "no question either");
    }
    assert_eq!(app.tool("new_project", &serde_json::json!({"discard_unsaved": true}), &mut frame).unwrap_err(), WAIT_FOR_RENDER);
    #[derive(Debug)]
    struct Dropped(std::path::PathBuf);
    impl egui::DroppedFile for Dropped {
        fn path(&self) -> &std::path::Path {
            &self.0
        }
        fn bytes(&self) -> Result<Vec<u8>, String> {
            Err("not read".into())
        }
    }
    let raw = |t: f64| egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, WIN)), time: Some(t), dropped_files: vec![std::sync::Arc::new(Dropped("x.hproj".into()))], ..Default::default() };
    t += 1.0 / 60.0;
    let _ = ctx.run_ui(raw(t), |ui| eframe::App::ui(&mut app, ui, &mut frame));
    assert_eq!(app.scene.models.len(), models);
    assert!(app.status_err && app.status == WAIT_FOR_RENDER, "{}", app.status);
    assert!(app.still_job.is_some(), "the render goes on");
}

#[test]
fn saving_from_the_output_preview_keeps_the_free_view() {
    // If this fails, a project saved (or autosaved) in Render's output preview reopens at the
    // camera keys' view instead of the view you had turned.
    let ctx = egui::Context::default();
    let (mut app, mut t) = (demo(&ctx), 0.0);
    app.scene.camera_motion.set_camera_key(camera_key(-40.0));
    draw(&mut app, &ctx, &mut t, 2, WIN, vec![]);
    app.scene.camera.distance = -77.0;
    app.scene.camera_edited = true;
    app.go_mode(Workspace::Render);
    draw(&mut app, &ctx, &mut t, 2, WIN, vec![]);
    assert_eq!(app.scene.camera.distance, -40.0, "the output preview shows the camera keys");
    let f = std::env::temp_dir().join(format!("hanabi_preview_save_{}.hproj", std::process::id()));
    app.save_project_to(&f).unwrap();
    assert_eq!(app.scene.camera.distance, -40.0, "the preview still shows the keys");
    let mut back = demo(&ctx);
    back.load_project(&f).unwrap();
    assert_eq!(back.scene.camera.distance, -77.0, "the file has the free view");
    let _ = std::fs::remove_file(&f);
}
