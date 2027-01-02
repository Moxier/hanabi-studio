//! Timeline speed with dense motions (mocap-like: a key on every frame of every track), and
//! checks that clicking, dragging and selecting keys in the timeline still work. Both drive the
//! real timeline panel with a plain egui context and no window.
#![cfg_attr(not(test), allow(dead_code))]

use crate::app::{App, Args};
use crate::layers::{Blend, MotionLayer};
use crate::model::{Bone, DisplayFrame, ModelData, Morph, MorphKind};
use crate::motion::{BoneKey, Curve, Motion, MorphKey, TrackId};
use egui::{pos2, vec2, Event, Modifiers, PointerButton, Pos2, Rect, Vec2};
use glam::{Quat, Vec3};

/// The size the timeline panel is drawn at, in points.
pub const PANEL: Vec2 = vec2(1600.0, 360.0);

/// An app with no window and nothing in it.
pub fn headless_app(ctx: &egui::Context) -> App {
    let args = Args {
        screenshot: None,
        mcp_stdio: false,
        mcp_port: Some(0),
        workspace: None,
        files: Vec::new(),
        preset: None,
        no_demo: true,
        sample: true,
        home: false,
        frame: None,
        show: None,
        quit_after: None,
        layout_width: None,
        test_input: None,
    };
    let mut app = App::headless(ctx, args);
    app.scene.models.clear();
    app.scene.selected = None;
    // the default panel tabs, sections and Show settings, whatever this computer's saved
    // ui-state says (a test must not depend on the last tab someone used)
    app.apply_ui_state(&crate::uistate::UiState::default());
    // the timeline's own defaults, whatever the saved preferences say
    app.tl = Default::default();
    app.edits_restart();
    app
}

/// Draw the timeline once (filling the panel), with these input events.
pub struct Driver {
    pub ctx: egui::Context,
    pub time: f64,
    /// The panel's size (`PANEL` unless a test narrows it).
    pub size: Vec2,
}

impl Driver {
    pub fn new() -> Self {
        Self { ctx: egui::Context::default(), time: 0.0, size: PANEL }
    }

    pub fn frame(&mut self, app: &mut App, events: Vec<Event>, modifiers: Modifiers) -> egui::FullOutput {
        self.time += 1.0 / 60.0;
        let mut ev = vec![Event::ModifiersChanged(modifiers)];
        ev.extend(events);
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)), events: ev, time: Some(self.time), ..Default::default() };
        self.ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| app.timeline(ui));
        })
    }

    /// Draw and tessellate (what a real frame costs, short of the GPU).
    pub fn timed_frame(&mut self, app: &mut App) -> f64 {
        let t = std::time::Instant::now();
        let out = self.frame(app, Vec::new(), Modifiers::NONE);
        let _ = self.ctx.tessellate(out.shapes, out.pixels_per_point);
        t.elapsed().as_secs_f64() * 1000.0
    }

    pub fn idle(&mut self, app: &mut App, n: usize) {
        for _ in 0..n {
            self.frame(app, Vec::new(), Modifiers::NONE);
        }
    }

    pub fn move_to(&mut self, app: &mut App, p: Pos2, m: Modifiers) {
        self.frame(app, vec![Event::PointerMoved(p)], m);
    }

    pub fn press(&mut self, app: &mut App, p: Pos2, down: bool, m: Modifiers) {
        self.frame(app, vec![Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: down, modifiers: m }], m);
    }

    pub fn click(&mut self, app: &mut App, p: Pos2, m: Modifiers) {
        self.move_to(app, p, m);
        self.press(app, p, true, m);
        self.press(app, p, false, m);
        // far enough apart that two clicks never make a double-click
        self.time += 1.0;
        self.idle(app, 1);
    }

    pub fn drag(&mut self, app: &mut App, a: Pos2, b: Pos2, m: Modifiers) {
        self.move_to(app, a, m);
        self.press(app, a, true, m);
        for i in 1..=6 {
            let p = a + (b - a) * (i as f32 / 6.0);
            self.move_to(app, p, m);
        }
        self.press(app, b, false, m);
        self.time += 1.0;
        self.idle(app, 1);
    }
}

/// Where frame `f` of row `row` (0 = the first row) is on screen.
pub fn key_pos(app: &App, row: usize, f: u32) -> Pos2 {
    let [top, pitch, keys_left] = app.tl.rows_geom;
    pos2(keys_left + (f as f32 - app.tl.scroll) * app.tl.px_per_frame, top + row as f32 * pitch + 11.0)
}

/// A model with `bones` bones in groups of 20 and `morphs` expressions in one group.
pub fn model(bones: usize, morphs: usize) -> ModelData {
    let mut d = ModelData { name: "Dense".into(), ..Default::default() };
    for i in 0..bones {
        d.bones.push(Bone::new(&format!("bone{i:03}"), Vec3::new(0.0, i as f32 * 0.01, 0.0), i as i32 - 1));
    }
    for i in 0..morphs {
        d.morphs.push(Morph { name: format!("morph{i:02}"), name_en: String::new(), panel: 4, kind: MorphKind::Group(Vec::new()) });
    }
    for (g, c) in (0..bones).collect::<Vec<_>>().chunks(20).enumerate() {
        d.frames.push(DisplayFrame { name: format!("Group {g}"), special: false, items: c.iter().map(|&i| (false, i as i32)).collect() });
    }
    if morphs > 0 {
        d.frames.push(DisplayFrame { name: "Expressions".into(), special: false, items: (0..morphs).map(|i| (true, i as i32)).collect() });
    }
    d
}

/// A key on every listed frame of every bone and expression.
pub fn motion(data: &ModelData, frames: impl Iterator<Item = u32> + Clone, seed: f32) -> Motion {
    let mut m = Motion::default();
    for b in &data.bones {
        m.bones.insert(b.name.clone(), frames.clone().map(|f| BoneKey { frame: f, pos: Vec3::ZERO, rot: Quat::from_rotation_y(f as f32 * 0.01 + seed), curves: [Curve::LINEAR; 4] }).collect());
    }
    for mo in &data.morphs {
        m.morphs.insert(mo.name.clone(), frames.clone().map(|f| MorphKey { frame: f, weight: ((f as f32 * 0.05 + seed).sin() * 0.5 + 0.5) }).collect());
    }
    m
}

/// Timings of the dense case, in ms per frame (draw + tessellate).
pub struct Timings {
    pub keys: usize,
    pub default_zoom: f64,
    pub zoomed_out: f64,
    pub folded: f64,
}

/// 200 bone tracks + 60 expression tracks, a key on every one of 6000 frames, in 2 layers, 500
/// keys selected; the timeline drawn for 100 frames of playback at the default zoom, fully
/// zoomed out, and with the model folded into one row.
pub fn measure() -> Timings {
    let mut d = Driver::new();
    let mut app = headless_app(&d.ctx);
    let data = model(200, 60);
    let base = motion(&data, 0..6000, 0.0);
    let extra = motion(&data, 0..6000, 0.5);
    let mi = app.scene.add_model(data);
    app.scene.models[mi].motion = base;
    app.scene.models[mi].with_layers(|layers, _| {
        let mut l = MotionLayer::new("Layer 2", Blend::Additive);
        l.motion = extra;
        layers.push(l);
    });
    let keys: usize = (0..2).map(|l| app.scene.models[mi].layer_motion(l).key_count()).sum();
    app.tl.show_other_layers = true;
    app.tl.collapsed.clear();
    // 500 keys: 10 bones × 50 frames, in view
    app.sel_keys = (0..10).flat_map(|b| (100..150).map(move |f| (TrackId::Bone(format!("bone{b:03}")), f))).collect();
    let mut run = |app: &mut App, ppf: f32, select: Option<usize>| -> f64 {
        app.scene.selected = select;
        app.tl.px_per_frame = ppf;
        app.tl.scroll = 0.0;
        app.scene.frame = 100.0;
        app.scene.playing = true;
        // warm up (fonts, caches)
        for _ in 0..5 {
            d.timed_frame(app);
        }
        let mut total = 0.0;
        for _ in 0..100 {
            app.scene.frame += 1.0;
            total += d.timed_frame(app);
        }
        app.scene.playing = false;
        total / 100.0
    };
    let default_zoom = run(&mut app, 6.0, Some(mi));
    let zoomed_out = run(&mut app, 0.6, Some(mi));
    let folded = run(&mut app, 6.0, None);
    Timings { keys, default_zoom, zoomed_out, folded }
}

/// Target: under 2 ms per frame, so playback holds 60 fps with room to spare.
pub const TARGET_MS: f64 = 2.0;

pub fn run() -> i32 {
    let t = measure();
    let worst = t.default_zoom.max(t.zoomed_out).max(t.folded);
    let ok = worst < TARGET_MS;
    println!(
        "{}  timeline with a dense motion ({:.1}M keys, 2 layers, 500 selected): {:.2} ms per frame at the default zoom · {:.2} ms zoomed out · {:.2} ms with the model folded (target under {TARGET_MS} ms)",
        if ok { "ok   " } else { "SLOW " },
        t.keys as f64 / 1e6,
        t.default_zoom,
        t.zoomed_out,
        t.folded
    );
    i32::from(!ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small model selected in the timeline: one group row then bone000..bone002, keys at 0,
    /// 10, 20, 30 on every bone. Returns the app and its driver, drawn once.
    fn small() -> (Driver, App) {
        let mut d = Driver::new();
        let mut app = headless_app(&d.ctx);
        let data = model(3, 0);
        let mo = motion(&data, [0u32, 10, 20, 30].into_iter(), 0.0);
        let mi = app.scene.add_model(data);
        app.scene.models[mi].motion = mo;
        app.scene.selected = Some(mi);
        app.tl.follow = false;
        d.idle(&mut app, 3);
        (d, app)
    }

    fn bone(i: usize) -> TrackId {
        TrackId::Bone(format!("bone{i:03}"))
    }

    fn sorted(mut v: Vec<(TrackId, u32)>) -> Vec<(TrackId, u32)> {
        v.sort_by(|a, b| format!("{:?}", a).cmp(&format!("{:?}", b)));
        v
    }

    #[test]
    fn clicking_keys_in_the_timeline_selects_them_and_shift_click_adds() {
        // If this fails, clicking a key no longer picks it (or Shift no longer adds to the
        // selection, or a click on a group row no longer picks the key on all its tracks).
        let (mut d, mut app) = small();
        let p = key_pos(&app, 2, 10);
        d.click(&mut app, p, Modifiers::NONE);
        assert_eq!(app.sel_keys, vec![(bone(1), 10)], "a click picks the key under the pointer");
        let p = key_pos(&app, 3, 20);
        d.click(&mut app, p, Modifiers::SHIFT);
        assert_eq!(sorted(app.sel_keys.clone()), sorted(vec![(bone(1), 10), (bone(2), 20)]), "Shift adds");
        let p = key_pos(&app, 0, 30);
        d.click(&mut app, p, Modifiers::NONE);
        assert_eq!(sorted(app.sel_keys.clone()), sorted(vec![(bone(0), 30), (bone(1), 30), (bone(2), 30)]), "the group row picks all its tracks");
        // an empty spot clears the selection and moves the playhead there
        let p = key_pos(&app, 1, 15);
        d.click(&mut app, p, Modifiers::NONE);
        assert!(app.sel_keys.is_empty(), "an empty spot clears the selection");
        assert_eq!(app.scene.frame.round() as u32, 15, "and moves the playhead there");
    }

    #[test]
    fn a_key_added_while_posing_shows_up_on_the_group_row_at_once() {
        // If this fails, the group rows' cached key lists aren't rebuilt when a key is added
        // without an undo step (auto-key while dragging a bone), so the new key is missing there.
        let (mut d, mut app) = small();
        let mi = app.scene.selected.unwrap();
        let k = app.scene.models[mi].motion.bones["bone000"][0].clone();
        app.scene.models[mi].motion.set_bone_key("bone000", crate::motion::BoneKey { frame: 5, ..k });
        d.idle(&mut app, 1);
        let p = key_pos(&app, 0, 5);
        d.click(&mut app, p, Modifiers::NONE);
        assert!(app.sel_keys.iter().any(|k| k == &(bone(0), 5)), "the group row has the new key: {:?}", app.sel_keys);
    }

    #[test]
    fn dragging_keys_moves_them_and_alt_drag_copies_them() {
        // If this fails, dragging a key in the timeline doesn't move it by the frames dragged,
        // or Alt+drag doesn't leave the original and drop a copy.
        let (mut d, mut app) = small();
        app.tl.snap = false;
        let a = key_pos(&app, 1, 10);
        let b = key_pos(&app, 1, 15);
        d.drag(&mut app, a, b, Modifiers::NONE);
        let mi = app.scene.selected.unwrap();
        let frames = app.scene.models[mi].motion.track_frames(&bone(0));
        assert_eq!(frames, vec![0, 15, 20, 30], "moved from 10 to 15");
        assert_eq!(app.sel_keys, vec![(bone(0), 15)], "the moved key stays selected");
        let a = key_pos(&app, 2, 20);
        let b = key_pos(&app, 2, 25);
        d.drag(&mut app, a, b, Modifiers::ALT);
        let frames = app.scene.models[mi].motion.track_frames(&bone(1));
        assert_eq!(frames, vec![0, 10, 20, 25, 30], "Alt+drag keeps the original and adds a copy");
    }

    #[test]
    fn dragging_keys_left_stops_at_frame_0_and_keeps_their_spacing() {
        // If this fails, keys dragged (or Alt+dragged) left past frame 0 pile up on frame 0 and
        // merge, losing keys; or the preview shows them further left than they will land.
        for alt in [false, true] {
            let (mut d, mut app) = small();
            app.tl.snap = false;
            let mi = app.scene.selected.unwrap();
            let v = &mut app.scene.models[mi].motion.bones.get_mut("bone000").unwrap();
            let k = v[0].clone();
            **v = [5, 10, 15].into_iter().map(|f| crate::motion::BoneKey { frame: f, ..k.clone() }).collect();
            app.sel_keys = [5, 10, 15].into_iter().map(|f| (bone(0), f)).collect();
            d.idle(&mut app, 1);
            let m = if alt { Modifiers::ALT } else { Modifiers::NONE };
            let (a, b) = (key_pos(&app, 1, 10), key_pos(&app, 1, 10) - vec2(12.0 * app.tl.px_per_frame, 0.0));
            d.move_to(&mut app, a, m);
            d.press(&mut app, a, true, m);
            for i in 1..=6 {
                d.move_to(&mut app, a + (b - a) * (i as f32 / 6.0), m);
            }
            assert_eq!(app.tl.drag_delta, -5, "the preview stops the first key at frame 0");
            d.press(&mut app, b, false, m);
            d.idle(&mut app, 1);
            let want = if alt { vec![0, 5, 10, 15] } else { vec![0, 5, 10] };
            assert_eq!(app.scene.models[mi].motion.track_frames(&bone(0)), want, "alt: {alt}");
        }
    }

    #[test]
    fn clicking_a_props_row_or_key_keeps_the_prop_selected() {
        // If this fails, clicking a prop's Placement row (or a key on it) in the timeline
        // selects the camera instead and the prop's rows disappear.
        let (mut d, mut app) = small();
        let p = ModelData { name: "Box".into(), is_accessory: true, ..Default::default() };
        let pi = app.scene.add_model(p);
        for f in [0u32, 10, 20] {
            let m = &app.scene.models[pi];
            let k = crate::attach::PropKey { frame: f, pos: m.acc_pos, rot: m.acc_rot, scale: m.acc_scale, opacity: m.acc_opacity, visible: true };
            app.scene.models[pi].prop_keys.push(k);
        }
        app.scene.selected = Some(pi);
        d.idle(&mut app, 3);
        let id = app.scene.models[pi].id;
        // its group row and its Placement row: the rows whose key at frame 10 is the prop's
        let mut found = false;
        for row in 0..12 {
            (app.scene.selected, app.sel_camera) = (Some(pi), false);
            d.idle(&mut app, 1);
            let p = key_pos(&app, row, 10);
            d.click(&mut app, p, Modifiers::NONE);
            if app.sel_keys.contains(&(TrackId::Prop(id), 10)) {
                found = true;
                assert!(!app.sel_camera && app.scene.selected == Some(pi), "row {row}: the prop stays selected");
            }
        }
        assert!(found, "no row has the prop's key");
    }

    #[test]
    fn dragging_on_an_empty_part_of_a_row_box_selects_its_keys() {
        // If this fails, a box drag across a row no longer picks the keys inside it.
        let (mut d, mut app) = small();
        let a = key_pos(&app, 1, 5);
        let b = key_pos(&app, 1, 25);
        d.drag(&mut app, a, b, Modifiers::NONE);
        assert_eq!(sorted(app.sel_keys.clone()), sorted(vec![(bone(0), 10), (bone(0), 20)]));
    }

    #[test]
    fn a_box_dragged_down_across_rows_selects_the_keys_of_every_row_it_covers() {
        // If this fails, a box drag only picks the keys of the row it began on again (or picks
        // rows above or below the box).
        let (mut d, mut app) = small();
        let a = key_pos(&app, 2, 5);
        let b = key_pos(&app, 3, 25);
        d.drag(&mut app, a, b, Modifiers::NONE);
        let want: Vec<_> = [1, 2].iter().flat_map(|&i| [(bone(i), 10), (bone(i), 20)]).collect();
        assert_eq!(sorted(app.sel_keys.clone()), sorted(want), "rows 2 and 3 (bone001, bone002), frames 10 and 20");
        // upwards from the last bone into the group row: the group picks all its bones
        let a = key_pos(&app, 3, 35);
        let b = key_pos(&app, 0, 25);
        d.drag(&mut app, a, b, Modifiers::NONE);
        assert_eq!(sorted(app.sel_keys.clone()), sorted((0..3).map(|i| (bone(i), 30)).collect()));
    }

    #[test]
    fn shift_box_adds_keys_ctrl_box_removes_them_and_esc_cancels() {
        // If this fails, a box drag with Shift / Ctrl replaces the selection instead of adding
        // to it / taking keys out, or Esc mid-drag still changes the selection.
        let (mut d, mut app) = small();
        app.sel_keys = vec![(bone(0), 0)];
        let (a, b) = (key_pos(&app, 1, 15), key_pos(&app, 2, 25));
        d.drag(&mut app, a, b, Modifiers::SHIFT);
        assert_eq!(sorted(app.sel_keys.clone()), sorted(vec![(bone(0), 0), (bone(0), 20), (bone(1), 20)]), "Shift adds");
        let (a, b) = (key_pos(&app, 1, 15), key_pos(&app, 1, 25));
        d.drag(&mut app, a, b, Modifiers::COMMAND);
        assert_eq!(sorted(app.sel_keys.clone()), sorted(vec![(bone(0), 0), (bone(1), 20)]), "Ctrl takes out");
        // Esc while dragging: the box goes and the selection stays
        let before = app.sel_keys.clone();
        let (a, b) = (key_pos(&app, 1, 5), key_pos(&app, 3, 35));
        d.move_to(&mut app, a, Modifiers::NONE);
        d.press(&mut app, a, true, Modifiers::NONE);
        d.move_to(&mut app, b, Modifiers::NONE);
        d.move_to(&mut app, b + vec2(2.0, 0.0), Modifiers::NONE);
        assert!(app.tl.box_start.is_some(), "the box is being dragged");
        let esc = Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
        d.frame(&mut app, vec![esc], Modifiers::NONE);
        assert!(app.tl.box_start.is_none(), "Esc drops the box");
        d.press(&mut app, b, false, Modifiers::NONE);
        d.idle(&mut app, 1);
        assert_eq!(app.sel_keys, before, "and the selection is as it was");
    }

    #[test]
    fn a_box_held_past_the_edges_scrolls_and_keeps_its_start_on_the_first_frame_and_row() {
        // If this fails, a box drag can't grow past the visible rows or frames, or its start
        // slides with the scrolling and picks the wrong keys.
        let mut d = Driver::new();
        let mut app = headless_app(&d.ctx);
        let data = model(60, 0);
        let mo = motion(&data, (0..2000).step_by(10), 0.0);
        let mi = app.scene.add_model(data);
        app.scene.models[mi].motion = mo;
        app.scene.selected = Some(mi);
        app.tl.follow = false;
        d.idle(&mut app, 3);
        // start on bone000 (row 1) at frame 5, then hold past the bottom-right corner
        let a = key_pos(&app, 1, 5);
        d.move_to(&mut app, a, Modifiers::NONE);
        d.press(&mut app, a, true, Modifiers::NONE);
        let corner = pos2(PANEL.x + 40.0, PANEL.y + 40.0);
        for _ in 0..90 {
            d.move_to(&mut app, corner, Modifiers::NONE);
        }
        assert!(app.tl.scroll > 100.0, "the frames scrolled: {}", app.tl.scroll);
        d.press(&mut app, corner, false, Modifiers::NONE);
        d.idle(&mut app, 1);
        let first = app.sel_keys.iter().map(|k| k.1).min();
        assert_eq!(first, Some(10), "the box still starts at frame 5 (first key 10)");
        assert!(app.sel_keys.iter().any(|k| k.0 == bone(0)), "and on bone000's row, scrolled out of sight");
        let last_bone = app.sel_keys.iter().filter_map(|k| match &k.0 {
            TrackId::Bone(n) => n[4..].parse::<usize>().ok(),
            _ => None,
        });
        assert!(last_bone.max().unwrap_or(0) > 20, "rows below the first view are picked too");
        assert!(app.sel_keys.iter().map(|k| k.1).max().unwrap_or(0) > 300, "and frames right of it");
    }

    /// The clickable widgets drawn on top (menus and dropdowns, not their own backgrounds), per
    /// layer, top row first.
    fn popup_widgets(d: &Driver) -> Vec<(egui::LayerId, Vec<Rect>)> {
        d.ctx.viewport(|v| {
            let w = &v.prev_pass.widgets;
            let mut out: Vec<(egui::LayerId, Vec<Rect>)> = w
                .layers()
                .filter(|(l, _)| l.order != egui::Order::Background && l.order != egui::Order::Middle)
                .map(|(l, ws)| {
                    let mut r: Vec<Rect> = ws.iter().filter(|x| x.sense.senses_click() && x.rect.width() > 4.0 && x.rect.height() < 40.0).map(|x| x.rect).collect();
                    r.sort_by(|a, b| ((a.center().y / 8.0).round(), a.left()).partial_cmp(&((b.center().y / 8.0).round(), b.left())).unwrap());
                    r.dedup();
                    (*l, r)
                })
                .filter(|(_, r)| !r.is_empty())
                .collect();
            out.sort_by_key(|(l, _)| l.id.value());
            out
        })
    }

    #[test]
    fn the_narrow_timelines_more_menu_stays_open_while_its_dropdowns_are_used() {
        // If this fails, the ⋯ menu above a narrow timeline (e.g. with the right panel at full
        // height) closes as soon as its speed dropdown is clicked, so it can't be used.
        let (mut d, mut app) = small();
        d.size = vec2(1100.0, 360.0);
        d.idle(&mut app, 3);
        // the ⋯ button: left of the fold chevron, the right-most button of the top bar
        let more = d.ctx.viewport(|v| {
            let mut bar: Vec<egui::Rect> = v.prev_pass.widgets.layers().filter(|(l, _)| l.order == egui::Order::Background).flat_map(|(_, ws)| ws.iter()).filter(|x| x.sense.senses_click() && x.rect.top() < 30.0).map(|x| x.rect).collect();
            bar.sort_by(|a, b| b.right().total_cmp(&a.right()));
            bar.get(1).copied()
        });
        d.click(&mut app, more.expect("the ⋯ button").center(), Modifiers::NONE);
        let menu = popup_widgets(&d);
        assert_eq!(menu.len(), 1, "the ⋯ menu opened: {menu:?}");
        // its first row: loop, follow, speed dropdown, play WAV with frame
        let speed = menu[0].1[2];
        d.click(&mut app, speed.center(), Modifiers::NONE);
        let open = popup_widgets(&d);
        assert_eq!(open.len(), 2, "the menu stays and the speed list opens: {open:?}");
        // the speed list (the layer that isn't the menu): 0.25×, 0.5×, 1×
        let list = open.iter().find(|(l, _)| *l != menu[0].0).unwrap().1.clone();
        d.click(&mut app, list[1].center(), Modifiers::NONE);
        assert_eq!(app.scene.speed, 0.5, "0.5× picked");
        assert_eq!(popup_widgets(&d).len(), 1, "the ⋯ menu is still open for the next change");
        // a click outside it closes it
        d.click(&mut app, pos2(300.0, 250.0), Modifiers::NONE);
        assert!(popup_widgets(&d).is_empty(), "a click elsewhere closes the menu");
        assert!(!app.tl.more_open);
    }

    #[test]
    fn a_box_leaves_out_the_tracks_show_hides() {
        // If this fails, a box over a group also picks keys of bones Show → Tracks hides.
        let (mut d, mut app) = small();
        app.sel_bone = Some(1);
        app.tl.tracks = crate::app::TrackFilter::Selected;
        d.idle(&mut app, 2);
        // rows now: the group, then bone001 only
        let a = key_pos(&app, 0, 5);
        let b = key_pos(&app, 1, 25);
        d.drag(&mut app, a, b, Modifiers::NONE);
        assert_eq!(sorted(app.sel_keys.clone()), sorted(vec![(bone(1), 10), (bone(1), 20)]));
    }

    #[test]
    fn keys_still_get_picked_when_the_timeline_is_zoomed_far_out() {
        // If this fails, the zoomed-out drawing (runs of keys as bars) broke clicking a key.
        let (mut d, mut app) = small();
        app.tl.px_per_frame = 0.6;
        d.idle(&mut app, 2);
        let p = key_pos(&app, 3, 30);
        d.click(&mut app, p, Modifiers::NONE);
        assert_eq!(app.sel_keys, vec![(bone(2), 30)]);
    }

    #[test]
    fn dragging_an_end_of_the_selection_bar_scales_the_selected_keys() {
        // If this fails, the scale preview / scale drag on the ruler stopped working.
        let (mut d, mut app) = small();
        let mi = app.scene.selected.unwrap();
        app.sel_keys = vec![(bone(0), 10), (bone(0), 20)];
        app.scene.frame = 10.0;
        d.idle(&mut app, 2);
        // the right end handle sits just right of frame 20 on the ruler, a little above the rows
        let y = app.tl.rows_geom[0] - 6.0;
        let x = key_pos(&app, 0, 20).x + 3.0;
        let to = key_pos(&app, 0, 40).x;
        d.drag(&mut app, pos2(x, y), pos2(to, y), Modifiers::NONE);
        let frames = app.scene.models[mi].motion.track_frames(&bone(0));
        assert_eq!(frames, vec![0, 10, 30, 40], "20 → 40: three times as far from the playhead at 10");
    }

    #[test]
    fn a_playhead_drag_from_the_ruler_follows_the_pointer_anywhere_until_release() {
        // If this fails, the playhead stops following the mouse once it leaves the ruler, or
        // dragging past the right edge no longer scrolls the timeline.
        let (mut d, mut app) = small();
        let y = app.tl.rows_geom[0] - 10.0;
        let start = key_pos(&app, 0, 10);
        d.move_to(&mut app, pos2(start.x, y), Modifiers::NONE);
        d.press(&mut app, pos2(start.x, y), true, Modifiers::NONE);
        // far above the timeline, at frame 20's x
        let x20 = key_pos(&app, 0, 20).x;
        for k in 1..=4 {
            d.move_to(&mut app, pos2(x20, y - 100.0 * k as f32), Modifiers::NONE);
        }
        assert_eq!(app.scene.frame.round() as u32, 20, "the playhead follows the pointer above the timeline");
        // past the right edge: the view scrolls and the playhead stays at its right edge
        let before = app.tl.scroll;
        for _ in 0..30 {
            d.move_to(&mut app, pos2(d.size.x + 80.0, y - 300.0), Modifiers::NONE);
        }
        assert!(app.tl.scroll > before + 5.0, "the timeline scrolls on ({before} → {})", app.tl.scroll);
        let right_edge_frame = app.tl.scroll + (d.size.x - app.tl.rows_geom[2]) / app.tl.px_per_frame;
        assert!((app.scene.frame - right_edge_frame).abs() <= 1.5, "playhead {} at the right edge {right_edge_frame}", app.scene.frame);
        d.press(&mut app, pos2(d.size.x + 80.0, y - 300.0), false, Modifiers::NONE);
        assert!(!app.tl.ruler_scrub, "letting go ends the scrub");
        // a press that doesn't start on the ruler never scrubs
        let f = app.scene.frame;
        d.drag(&mut app, pos2(start.x, y - 200.0), pos2(start.x + 50.0, y - 200.0), Modifiers::NONE);
        assert_eq!(app.scene.frame, f, "a drag that starts off the ruler doesn't move the playhead");
    }

    #[test]
    #[ignore]
    fn timeline_timings_with_a_dense_motion() {
        // Not a check: prints the timings (cargo test --release -- --ignored --nocapture).
        let t = measure();
        println!("default {:.2} ms · zoomed out {:.2} ms · folded {:.2} ms ({} keys)", t.default_zoom, t.zoomed_out, t.folded, t.keys);
    }
}
