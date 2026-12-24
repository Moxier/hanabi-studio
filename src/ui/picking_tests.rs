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
