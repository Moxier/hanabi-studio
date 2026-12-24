//! Picking bones in the view, Enter, and Paste mirrored (BRIEF-bone-picking-and-mirror), driven
//! through the real view and panels with no window.

use super::autokey_tests::{pointer, view_frame_with};
use crate::app::{App, GizmoMode};
use crate::model::Bone;
use egui::Pos2;
use glam::Vec3;

/// Where a world point is in the test view (1280×720, x −12..12, y −1..17).
fn px(p: Vec3) -> Pos2 {
    Pos2::new((p.x + 12.0) / 24.0 * 1280.0, (1.0 - (p.y + 1.0) / 18.0) * 720.0)
}

/// A selected bone 中心 at (0, 12) (moves and turns) with `dots` around it.
fn crowd_app(ctx: &egui::Context, dots: &[Vec3]) -> App {
    let mut app = crate::selftest_tlperf::headless_app(ctx);
    let mut d = crate::model::ModelData::default();
    d.bones.push(Bone::new("中心", Vec3::new(0.0, 12.0, 0.0), -1));
    d.bones[0].movable = true;
    for (k, p) in dots.iter().enumerate() {
        d.bones.push(Bone::new(&format!("b{k}"), *p, 0));
    }
    let mi = app.scene.add_model(d);
    app.scene.selected = Some(mi);
    app.scene.update(0.0);
    select(&mut app, 0);
    app
}

fn select(app: &mut App, b: usize) {
    app.sel_bone = Some(b);
    app.sel_bones = (app.scene.models[0].id, [b].into());
}

/// One click (press and release on the spot), with `mesh` as the surface's bone there.
fn click(app: &mut App, ctx: &egui::Context, t: &mut f64, at: Pos2, mesh: Option<usize>) {
    for ev in [pointer(at, None), pointer(at, Some(true)), pointer(at, Some(false)), Vec::new()] {
        *t += 1.0 / 60.0;
        view_frame_with(app, ctx, *t, ev, mesh);
    }
}

/// Dots 16–80 px round (0, 12), every 15°.
fn ring_of_dots() -> Vec<Vec3> {
    let mut v = Vec::new();
    for (k, r) in [0.3f32, 0.6, 0.9, 1.2, 1.5].into_iter().enumerate() {
        for a in 0..24 {
            let a = (a as f32 * 15.0 + k as f32 * 7.0).to_radians();
            v.push(Vec3::new(r * a.cos(), 12.0 + r * a.sin(), 0.0));
        }
    }
    v
}

#[test]
fn a_click_on_a_bone_dot_under_the_gizmo_selects_it() {
    // If this fails, the rotate or move gizmo's rings, arrows or squares swallow clicks on the
    // bone dots under them: a click must select, only a drag uses the gizmo.
    let ctx = egui::Context::default();
    let dots = ring_of_dots();
    for mode in [GizmoMode::Rotate, GizmoMode::Move] {
        let mut app = crowd_app(&ctx, &dots);
        app.gizmo = mode;
        let mut t = 0.0;
        let mut missed = Vec::new();
        for (k, p) in dots.iter().enumerate() {
            select(&mut app, 0);
            click(&mut app, &ctx, &mut t, px(*p), None);
            if app.sel_bone != Some(k + 1) {
                missed.push(k);
            }
        }
        assert!(missed.is_empty(), "{mode:?}: {} of {} dots can't be clicked", missed.len(), dots.len());
    }
}

/// The point `px` pixels from 中心's dot at 45° up-right (the rotate gizmo's Z ring is a circle
/// of the gizmo's radius there; the X and Y rings are the straight lines through the centre).
fn diag(app: &App, px_out: f32) -> Pos2 {
    let _ = app;
    px(Vec3::new(0.0, 12.0, 0.0)) + egui::vec2(1.0, -1.0).normalized() * px_out
}

#[test]
fn a_drag_starting_on_a_ring_still_turns_the_bone_even_over_a_dot() {
    // If this fails, a drag that starts on a gizmo handle selects the dot under it instead of
    // turning the selected bone.
    let ctx = egui::Context::default();
    let r = crate::prefs::gizmo_radius(crate::prefs::Preferences::default().gizmo_size);
    let on_ring = Vec3::new(0.0, 12.0, 0.0) + Vec3::new(1.0, 1.0, 0.0).normalize() * r / (1280.0 / 24.0);
    let mut app = crowd_app(&ctx, &[on_ring]);
    app.gizmo = GizmoMode::Rotate;
    let a = diag(&app, r);
    let before = app.scene.models[0].bone_pose(0).1;
    let mut t = 0.0;
    for ev in [pointer(a, None), pointer(a, Some(true))] {
        t += 1.0 / 60.0;
        view_frame_with(&mut app, &ctx, t, ev, None);
    }
    for i in 1..=10 {
        t += 1.0 / 60.0;
        view_frame_with(&mut app, &ctx, t, pointer(a + egui::vec2(-3.0 * i as f32, -3.0 * i as f32 + 0.2 * (i * i) as f32), None), None);
    }
    t += 1.0 / 60.0;
    view_frame_with(&mut app, &ctx, t, pointer(a + egui::vec2(-30.0, -10.0), Some(false)), None);
    assert_eq!(app.sel_bone, Some(0), "the drag picked the dot");
    assert!(app.scene.models[0].bone_pose(0).1.angle_between(before) > 0.05, "the drag didn't turn the bone");
}

#[test]
fn a_click_on_the_surface_right_on_a_ring_keeps_the_selection() {
    // If this fails, a small slip onto a gizmo ring changes the selection to the body part
    // under it (On mesh picking), or a click a little further from the ring doesn't pick it.
    let ctx = egui::Context::default();
    let r = crate::prefs::gizmo_radius(crate::prefs::Preferences::default().gizmo_size);
    let mut app = crowd_app(&ctx, &[Vec3::new(-8.0, 2.0, 0.0)]);
    app.gizmo = GizmoMode::Rotate;
    let mut t = 0.0;
    let slip = diag(&app, r + 2.0);
    click(&mut app, &ctx, &mut t, slip, Some(1));
    assert_eq!(app.sel_bone, Some(0), "2 px from the ring changed the selection");
    let off = diag(&app, r + 7.0);
    click(&mut app, &ctx, &mut t, off, Some(1));
    assert_eq!(app.sel_bone, Some(1), "7 px from the ring didn't pick the surface");
}

#[test]
fn clicking_the_same_spot_again_selects_the_next_bone_underneath() {
    // If this fails, two or more bones on one spot can't all be reached by clicking there, the
    // order isn't nearest first, moving the mouse / camera / playhead or Ctrl+click steps on, or
    // the hover label and status don't say which of how many.
    let ctx = egui::Context::default();
    let spot = Vec3::new(-6.0, 4.0, 0.0);
    let mut app = crowd_app(&ctx, &[spot, spot + Vec3::new(0.02, 0.0, 0.0), spot + Vec3::new(0.05, 0.0, 0.0)]);
    let at = px(spot);
    let mut t = 0.0;
    let mut got = Vec::new();
    for _ in 0..4 {
        click(&mut app, &ctx, &mut t, at, None);
        got.push(app.sel_bone.unwrap());
    }
    assert_eq!(got, vec![1, 2, 3, 1], "each click at the spot takes the next one, nearest first, then starts over");
    assert!(app.status.contains("1 of 3"), "{}", app.status);
    // the label shows what the next click picks
    assert_eq!(app.bone_hover_label.as_deref(), Some("b1 · 2/3"), "bone 2 (named b1) is next");
    // moving away and back starts over
    click(&mut app, &ctx, &mut t, at + egui::vec2(30.0, 0.0), None);
    select(&mut app, 0);
    click(&mut app, &ctx, &mut t, at, None);
    assert_eq!(app.sel_bone, Some(1));
    // the playhead moving starts over
    app.scene.user_set_frame(10.0);
    click(&mut app, &ctx, &mut t, at, None);
    assert_eq!(app.sel_bone, Some(1), "after the playhead moved");
    // a selection made elsewhere starts over
    click(&mut app, &ctx, &mut t, at, None);
    assert_eq!(app.sel_bone, Some(2));
    select(&mut app, 0);
    click(&mut app, &ctx, &mut t, at, None);
    assert_eq!(app.sel_bone, Some(1), "after selecting elsewhere");
    // Ctrl+click adds the nearest and doesn't step
    select(&mut app, 0);
    for _ in 0..2 {
        for ev in [pointer(at, None), ctrl_press(at, true), ctrl_press(at, false), vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)]] {
            t += 1.0 / 60.0;
            view_frame_with(&mut app, &ctx, t, ev, None);
        }
    }
    assert!(app.sel_bones.1.contains(&0) && !app.sel_bones.1.contains(&1) && !app.sel_bones.1.contains(&2), "two Ctrl+clicks toggle the nearest on and off: {:?}", app.sel_bones.1);
}

fn ctrl_press(p: Pos2, down: bool) -> Vec<egui::Event> {
    vec![egui::Event::ModifiersChanged(egui::Modifiers::COMMAND), egui::Event::PointerMoved(p), egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: down, modifiers: egui::Modifiers::COMMAND }]
}

#[test]
fn of_the_bones_on_one_spot_those_in_the_timeline_come_first() {
    // If this fails, a click on a spot with several bones picks a bone that has no timeline row
    // before one that has, just because it is a pixel nearer.
    let ctx = egui::Context::default();
    let mut app = crate::selftest_tlperf::headless_app(&ctx);
    let mut d = crate::model::ModelData::default();
    let spot = Vec3::new(-6.0, 4.0, 0.0);
    d.bones.push(Bone::new("near", spot, -1));
    d.bones.push(Bone::new("grouped", spot + Vec3::new(0.04, 0.0, 0.0), -1));
    d.frames.push(crate::model::DisplayFrame { name: "Body".into(), special: false, items: vec![(false, 1)] });
    let mi = app.scene.add_model(d);
    app.scene.selected = Some(mi);
    app.scene.update(0.0);
    let mut t = 0.0;
    click(&mut app, &ctx, &mut t, px(spot), None);
    assert_eq!(app.sel_bone, Some(1));
    click(&mut app, &ctx, &mut t, px(spot), None);
    assert_eq!(app.sel_bone, Some(0));
}

#[test]
fn a_bone_in_no_display_group_gets_a_timeline_row_once_selected_or_keyed() {
    // If this fails, a bone outside every display group can be selected and keyed with Enter
    // but no row or key ever shows in the timeline, so Enter looks like it did nothing; or the
    // "Bones not in the timeline" switch doesn't hide them in the view.
    use crate::motion::TrackId;
    let ctx = egui::Context::default();
    let mut app = crate::selftest_tlperf::headless_app(&ctx);
    let mut d = crate::model::ModelData::default();
    d.bones.push(Bone::new("grouped", Vec3::new(-6.0, 4.0, 0.0), -1));
    d.bones.push(Bone::new("loner", Vec3::new(6.0, 4.0, 0.0), -1));
    d.frames.push(crate::model::DisplayFrame { name: "Body".into(), special: false, items: vec![(false, 0)] });
    let mi = app.scene.add_model(d);
    app.scene.selected = Some(mi);
    app.scene.frame = 12.0;
    app.scene.update(0.0);
    let mut t = 0.0;
    click(&mut app, &ctx, &mut t, px(Vec3::new(6.0, 4.0, 0.0)), None);
    assert_eq!(app.sel_bone, Some(1), "the loner can be picked");
    let loner = TrackId::Bone("loner".into());
    assert!(app.timeline_tracks().contains(&loner), "selected: no row");
    app.register_selected();
    assert!(app.scene.models[0].motion.bone_key_at("loner", 12));
    select(&mut app, 0);
    assert!(app.timeline_tracks().contains(&loner), "keyed: no row");
    // the switch off: an unselected, unkeyed loner can't be clicked
    app.scene.stage.show_other_bones = false;
    app.scene.models[0].motion.bones.clear();
    click(&mut app, &ctx, &mut t, px(Vec3::new(6.0, 4.0, 0.0)), None);
    assert_ne!(app.sel_bone, Some(1), "hidden but clickable");
}

/// One frame of the app's shortcuts, then the Pose tab (360×900), like the real order.
fn pose_step(app: &mut App, ctx: &egui::Context, t: &mut f64, events: Vec<egui::Event>) {
    *t += 1.0 / 60.0;
    let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(360.0, 900.0))), events, time: Some(*t), ..Default::default() };
    let _ = ctx.run_ui(raw, |ui| {
        app.handle_shortcuts(ui.ctx());
        egui::CentralPanel::default().show(ui, |ui| app.pose_tab(ui, 0));
    });
}

fn key(k: egui::Key, m: egui::Modifiers) -> Vec<egui::Event> {
    vec![egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: m }]
}

#[test]
fn enter_after_typing_a_pose_number_says_the_next_enter_keys_it() {
    // If this fails, typing a value in the Pose tab and pressing Enter changes the pose but
    // says nothing, so it looks as if Enter didn't key it (the second Enter does), or the
    // second Enter no longer keys it, or with Auto key on it isn't keyed at once.
    for auto in [false, true] {
        let ctx = egui::Context::default();
        let mut app = super::autokey_tests::pose_app(&ctx);
        app.auto_key = auto;
        select(&mut app, 3);
        let mut t = 0.0;
        pose_step(&mut app, &ctx, &mut t, Vec::new());
        pose_step(&mut app, &ctx, &mut t, Vec::new());
        // the rotation row's fields, left to right: X, Y, Z
        let mut fields: Vec<egui::Rect> = ctx.viewport(|v| v.prev_pass.widgets.layers().flat_map(|(_, w)| w.iter()).filter(|w| w.sense.senses_drag() && w.rect.width() < 120.0).map(|w| w.rect).collect());
        fields.sort_by(|a, b| a.top().total_cmp(&b.top()).then(a.left().total_cmp(&b.left())));
        let z = fields[2].center();
        pose_step(&mut app, &ctx, &mut t, pointer(z, Some(true)));
        pose_step(&mut app, &ctx, &mut t, pointer(z, Some(false)));
        pose_step(&mut app, &ctx, &mut t, key(egui::Key::A, egui::Modifiers::COMMAND));
        for ch in ["-", "3", "0"] {
            pose_step(&mut app, &ctx, &mut t, vec![egui::Event::Text(ch.into())]);
        }
        pose_step(&mut app, &ctx, &mut t, key(egui::Key::Enter, egui::Modifiers::NONE));
        pose_step(&mut app, &ctx, &mut t, Vec::new());
        let z_now = crate::motion::euler_deg(app.scene.models[0].bone_pose(3).1).z;
        assert!((z_now + 30.0).abs() < 0.01, "the pose: {z_now}");
        let keyed = |app: &App| app.scene.models[0].motion.bone_key_at("首", 30);
        if auto {
            assert!(keyed(&app) && !app.status.contains("press Enter"), "Auto key: “{}”", app.status);
            continue;
        }
        assert!(!keyed(&app));
        assert_eq!(app.status, "Rotation Z −30 · press Enter to key it");
        pose_step(&mut app, &ctx, &mut t, key(egui::Key::Enter, egui::Modifiers::NONE));
        assert!(keyed(&app), "the second Enter didn't key it");
    }
}

#[test]
fn paste_mirrored_puts_the_copied_bones_on_the_other_side_only() {
    // If this fails, Copy pose with a bone selected copies the whole body again (so Paste
    // mirrored swaps every left and right bone instead of copying one arm to the other side),
    // touches other bones, makes more than one undo step, or Copy with nothing selected no
    // longer copies the whole pose.
    use glam::Quat;
    for auto in [false, true] {
        let ctx = egui::Context::default();
        let mut app = super::autokey_tests::pose_app(&ctx);
        app.auto_key = auto;
        let left = Quat::from_rotation_z(-30f32.to_radians());
        app.scene.models[0].pose_edit.insert(1, (Vec3::ZERO, left));
        let others = |app: &App| [0, 3].map(|b| app.scene.models[0].bone_pose(b));
        let before = others(&app);
        select(&mut app, 1);
        app.copy_keys_or_pose();
        assert_eq!(app.status, "Copied 左腕");
        let undo = app.undo.len();
        app.paste_keys_or_pose(true);
        app.scene.update(0.0);
        let m = &app.scene.models[0];
        let right = crate::tools::mirror_rt(Vec3::ZERO, left).1;
        // angle_between in f32 reads ~4e-4 rad for equal turns
        assert!(m.bone_pose(1).1.angle_between(left) < 2e-3, "auto {auto}: the left arm changed");
        assert!(m.bone_pose(2).1.angle_between(right) < 2e-3, "auto {auto}: the right arm isn't the mirror");
        assert!((crate::motion::euler_deg(m.bone_pose(2).1).z - 30.0).abs() < 0.01, "right Z +30");
        assert!(others(&app) == before, "auto {auto}: other bones changed");
        assert_eq!(app.undo.len(), undo + 1, "auto {auto}: undo steps");
        assert_eq!(app.scene.models[0].motion.bone_key_at("右腕", 30), auto, "auto {auto}: keyed");
    }
    // nothing selected: the whole pose, swapped, as before
    let ctx = egui::Context::default();
    let mut app = super::autokey_tests::pose_app(&ctx);
    let left = Quat::from_rotation_z(-30f32.to_radians());
    app.scene.models[0].pose_edit.insert(1, (Vec3::ZERO, left));
    (app.sel_bone, app.sel_bones) = (None, (app.scene.models[0].id, Default::default()));
    app.copy_keys_or_pose();
    assert_eq!(app.status, "Copied the whole pose");
    app.paste_keys_or_pose(true);
    app.scene.update(0.0);
    assert!(app.scene.models[0].bone_pose(2).1.angle_between(crate::tools::mirror_rt(Vec3::ZERO, left).1) < 2e-3);
    assert!(app.scene.models[0].bone_pose(1).1.angle_between(left) > 0.1, "the whole pose swaps sides");
}

#[test]
fn pasting_mirrored_onto_a_model_without_the_other_side_changes_nothing_and_says_so() {
    // If this fails, Paste mirrored onto a model that has no bone for the other side makes an
    // empty undo step or says it pasted.
    let ctx = egui::Context::default();
    let mut app = crate::selftest_tlperf::headless_app(&ctx);
    let mut d = crate::model::ModelData::default();
    d.bones.push(Bone::new("センター", Vec3::new(0.0, 8.0, 0.0), -1));
    d.bones.push(Bone::new("左腕", Vec3::new(1.0, 12.0, 0.0), 0));
    let mi = app.scene.add_model(d);
    app.scene.selected = Some(mi);
    app.scene.update(0.0);
    select(&mut app, 1);
    app.scene.models[0].pose_edit.insert(1, (Vec3::ZERO, glam::Quat::from_rotation_z(0.5)));
    app.copy_keys_or_pose();
    let undo = app.undo.len();
    app.paste_keys_or_pose(true);
    assert_eq!(app.undo.len(), undo, "an undo step for nothing");
    assert!(app.status.contains("右腕"), "{}", app.status);
}

#[test]
fn opening_or_starting_a_project_empties_the_copied_pose() {
    // If this fails, a pose copied in one project can still be pasted after New project or
    // opening another one.
    for (src, f) in [(include_str!("home.rs"), "fn new_project"), (include_str!("../app.rs"), "fn load_project(")] {
        let at = src.find(f).unwrap_or_else(|| panic!("{f} is gone"));
        let body = &src[at..at + src[at..].find("\n    }\n").unwrap()];
        assert!(body.contains("pose_clip = None"), "{f} keeps the copied pose");
    }
}
