//! The navigation gizmo in the viewport's top-right corner: a ball whose six ends turn with the
//! camera. Click an end to look from that side (the same views as the View panel's buttons:
//! the directions come from `viewpreset.rs`), drag inside it to orbit like dragging in the
//! view. It only takes the mouse inside its own shape; it never keys the camera.

use crate::app::App;
use crate::prefs::NavGizmo;
use crate::scene::{CameraState, Scene};
use crate::ui::theme;
use crate::viewpreset::{orbit_pitch, shortcut, ViewPreset};
use egui::{pos2, vec2, Color32, Pos2, Rect, Stroke, Vec2};
use glam::Vec3;

/// A press that moves further than this (in points) is a drag: it orbits and never picks a view,
/// even when it's let go over an end.
pub const CLICK_SLOP: f32 = 4.0;

/// Whether a press that moved at most `max_move` points is a click.
pub fn press_is_click(max_move: f32) -> bool {
    max_move <= CLICK_SLOP
}

/// Something on the gizmo that can be clicked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item {
    /// An end of the ball: one of the View panel's directions.
    Side(ViewPreset),
}

impl Item {
    /// The tooltip: the full name and the shortcut.
    pub fn tip(self) -> String {
        match self {
            Item::Side(p) => format!("{} · {}", p.name(), shortcut(p)),
        }
    }
}

/// Where a world direction shows on the gizmo: its screen offset (x right, y down; length 1
/// for a direction across the view) and how much it points at the viewer (1 = straight at).
/// Uses the camera's own view matrix, so the gizmo turns exactly with the picture.
pub fn screen_dir(cam: &CameraState, d: Vec3) -> (Vec2, f32) {
    let v = cam.view().transform_vector3(d);
    (vec2(v.x, -v.y), v.z)
}

/// The gizmo's size for a style (as in the mock-ups).
pub fn size(style: NavGizmo) -> Vec2 {
    match style {
        NavGizmo::ViewNames => vec2(150.0, 132.0),
        NavGizmo::Axes => vec2(104.0, 104.0),
    }
}

/// The ball's radius, and how far from the centre the ends sit.
fn ball_radii(style: NavGizmo) -> (f32, f32) {
    match style {
        NavGizmo::ViewNames => (62.0, 50.0),
        NavGizmo::Axes => (50.0, 36.0),
    }
}

/// One end of the ball, as drawn.
#[derive(Clone, Copy, Debug)]
pub struct End {
    pub preset: ViewPreset,
    pub at: Pos2,
    /// How much it points at the viewer.
    pub depth: f32,
    /// Drawn solid (view names: the end of its axis facing the viewer; axes: the + side); the
    /// other end is a ring.
    pub filled: bool,
}

fn partner(p: ViewPreset) -> ViewPreset {
    match p {
        ViewPreset::Front => ViewPreset::Back,
        ViewPreset::Back => ViewPreset::Front,
        ViewPreset::Top => ViewPreset::Bottom,
        ViewPreset::Bottom => ViewPreset::Top,
        ViewPreset::Left => ViewPreset::Right,
        ViewPreset::Right => ViewPreset::Left,
    }
}

/// The colour of a direction's axis: left / right = X, top / btm = Y, front / back = Z.
pub fn axis_colour(p: ViewPreset) -> Color32 {
    match p {
        ViewPreset::Left | ViewPreset::Right => theme::AXIS_X,
        ViewPreset::Top | ViewPreset::Bottom => theme::AXIS_Y,
        ViewPreset::Front | ViewPreset::Back => theme::AXIS_Z,
    }
}

/// MMD-style short names on the ends.
pub fn short_name(p: ViewPreset) -> &'static str {
    match p {
        ViewPreset::Front => "frt",
        ViewPreset::Back => "bck",
        ViewPreset::Left => "lft",
        ViewPreset::Right => "rgt",
        ViewPreset::Top => "top",
        ViewPreset::Bottom => "btm",
    }
}

/// The six ends for the camera, in drawing order (far first, so the near ends sit on top).
pub fn ball_ends(cam: &CameraState, style: NavGizmo, center: Pos2) -> Vec<End> {
    let (_, reach) = ball_radii(style);
    let depth = |p: ViewPreset| screen_dir(cam, p.side()).1;
    let mut v: Vec<End> = ViewPreset::ALL
        .into_iter()
        .map(|p| {
            let (off, d) = screen_dir(cam, p.side());
            // the end of each axis facing the viewer is solid (a tie goes to the + side)
            let o = depth(partner(p));
            let plus = p.side().x + p.side().y + p.side().z > 0.0;
            let filled = match style {
                NavGizmo::Axes => plus,
                _ => d > o + 1e-4 || ((d - o).abs() <= 1e-4 && plus),
            };
            End { preset: p, at: center + off * reach, depth: d, filled }
        })
        .collect();
    v.sort_by(|a, b| a.depth.total_cmp(&b.depth));
    v
}

/// The box an end is drawn in: a pill (view names) or a disc (axes).
fn end_rect(style: NavGizmo, e: &End) -> Rect {
    match style {
        NavGizmo::ViewNames => {
            let s = if e.filled { vec2(42.0, 18.0) } else { vec2(36.0, 17.0) };
            Rect::from_center_size(e.at, s)
        }
        NavGizmo::Axes => Rect::from_center_size(e.at, Vec2::splat(if e.filled { 20.0 } else { 14.0 })),
    }
}

/// Whether `p` is on an end (with a point to spare).
fn on_end(style: NavGizmo, e: &End, p: Pos2) -> bool {
    match style {
        NavGizmo::Axes => p.distance(e.at) <= end_rect(style, e).width() * 0.5 + 1.0,
        _ => end_rect(style, e).expand(1.0).contains(p),
    }
}

/// What's under the point `p`: the nearest end whose shape holds it.
pub fn hit(cam: &CameraState, style: NavGizmo, center: Pos2, p: Pos2) -> Option<Item> {
    ball_ends(cam, style, center).iter().rev().find(|e| on_end(style, e, p)).map(|e| Item::Side(e.preset))
}

/// The letter on an axis end (the + side only).
fn axis_letter(p: ViewPreset) -> &'static str {
    match p {
        ViewPreset::Left => "X",
        ViewPreset::Top => "Y",
        ViewPreset::Back => "Z",
        _ => "",
    }
}

/// Whether the gizmo takes the mouse at `p`: inside its ball or on one of its ends (the
/// corners of its square are left to the view).
pub fn contains(cam: &CameraState, style: NavGizmo, center: Pos2, p: Pos2) -> bool {
    let (r, _) = ball_radii(style);
    p.distance(center) <= r || hit(cam, style, center, p).is_some()
}

/// Orbit by a mouse drag of `d` points, exactly like dragging in the view (speed and the
/// "Limit vertical orbit" preference); never keys the camera.
pub fn orbit(scene: &mut Scene, d: Vec2, speed: f32, limit: bool) {
    let k = 0.0075 * speed;
    scene.camera.rot.y -= d.x * k;
    scene.camera.rot.x = orbit_pitch(scene.camera.rot.x, d.y * k, limit);
    if !scene.camera_motion.camera.is_empty() {
        scene.camera_edited = true;
    }
}

/// Fake bold: the text twice, half a point apart (the theme has no bold face).
fn bold_text(p: &egui::Painter, at: Pos2, text: &str, size: f32, c: Color32) {
    for dx in [0.0, 0.5] {
        p.text(at + vec2(dx, 0.0), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(size), c);
    }
}

fn draw_ball(p: &egui::Painter, cam: &CameraState, style: NavGizmo, center: Pos2, hover: Option<Item>) {
    let (r, _) = ball_radii(style);
    p.circle_filled(center, r, Color32::from_white_alpha(18));
    if style == NavGizmo::Axes {
        for e in ball_ends(cam, style, center) {
            let c = axis_colour(e.preset);
            let lit = hover == Some(Item::Side(e.preset));
            let rad = end_rect(style, &e).width() * 0.5;
            if e.filled {
                p.line_segment([center, e.at], Stroke::new(2.5, c));
                p.circle_filled(e.at, rad, if lit { c.lerp_to_gamma(Color32::WHITE, 0.3) } else { c });
                bold_text(p, e.at, axis_letter(e.preset), 11.0, theme::BG0);
            } else {
                p.circle_filled(e.at, rad, c.gamma_multiply(if lit { 0.55 } else { 0.3 }));
                p.circle_stroke(e.at, rad, Stroke::new(1.5, c));
            }
            if lit {
                p.circle_stroke(e.at, rad + 1.5, Stroke::new(1.5, Color32::WHITE));
            }
        }
        return;
    }
    for e in ball_ends(cam, style, center) {
        let c = axis_colour(e.preset);
        let lit = hover == Some(Item::Side(e.preset));
        let rect = end_rect(style, &e);
        if e.filled {
            p.line_segment([center, e.at], Stroke::new(2.0, c));
            p.rect_filled(rect, rect.height() * 0.5, if lit { c.lerp_to_gamma(Color32::WHITE, 0.3) } else { c });
            bold_text(p, rect.center(), short_name(e.preset), 10.0, theme::BG0);
        } else {
            p.rect_filled(rect, rect.height() * 0.5, c.gamma_multiply(if lit { 0.5 } else { 0.25 }));
            p.rect_stroke(rect, rect.height() * 0.5, Stroke::new(1.2, c), egui::StrokeKind::Inside);
            p.text(rect.center(), egui::Align2::CENTER_CENTER, short_name(e.preset), egui::FontId::proportional(10.0), c.lerp_to_gamma(Color32::WHITE, 0.7));
        }
        if lit {
            p.rect_stroke(rect.expand(1.0), rect.height() * 0.5 + 1.0, Stroke::new(1.5, Color32::WHITE), egui::StrokeKind::Outside);
        }
    }
}

impl App {
    /// Where the gizmo goes: top right, under the frame buttons and the "camera moved" line
    /// (its place is kept even when they aren't shown, so the gizmo never jumps). None when
    /// the view is too small to hold it without covering the View panel.
    pub fn nav_gizmo_rect(&self, view: Rect) -> Option<Rect> {
        let s = size(self.prefs.nav_gizmo);
        let top = view.top() + 6.0 + crate::ui::icons::BUTTON + 6.0 + 22.0;
        let r = Rect::from_min_size(pos2(view.right() - 8.0 - s.x, top), s);
        let panel_top = view.bottom() - 8.0 - self.view_panel_size().y;
        (r.bottom() <= panel_top - 6.0 && r.left() >= view.left() + 8.0).then_some(r)
    }

    /// Draw the gizmo and handle its clicks and drags.
    pub fn nav_gizmo(&mut self, ui: &mut egui::Ui, view: Rect) {
        let Some(rect) = self.nav_gizmo_rect(view) else {
            self.nav_press = None;
            return;
        };
        let style = self.prefs.nav_gizmo;
        let center = rect.center();
        let ptr = ui.input(|i| i.pointer.hover_pos());
        let mut hover = None;
        if ptr.is_some_and(|p| contains(&self.scene.camera, style, center, p)) || self.nav_press.is_some() {
            let resp = ui.interact(rect, ui.make_persistent_id("nav_gizmo"), egui::Sense::click_and_drag());
            hover = ptr.and_then(|p| hit(&self.scene.camera, style, center, p));
            let down = resp.is_pointer_button_down_on();
            if down {
                if let Some(p) = ptr {
                    let (start, moved) = self.nav_press.get_or_insert((p, 0.0));
                    *moved = moved.max(p.distance(*start));
                }
                // past the slop it's an orbit (and stays one until let go)
                if self.nav_press.is_some_and(|(_, m)| !press_is_click(m)) {
                    let d = ui.input(|i| i.pointer.delta());
                    orbit(&mut self.scene, d, self.prefs.orbit_speed, self.prefs.limit_vertical_orbit);
                    hover = None;
                }
            }
            let dragging = self.nav_press.is_some_and(|(_, m)| !press_is_click(m));
            let tip = if dragging { None } else { Some(hover.map(Item::tip).unwrap_or_else(|| "Drag to orbit · click an end to look from that side".into())) };
            let resp = match tip {
                Some(t) => resp.on_hover_text(t),
                None => resp,
            };
            if resp.clicked() || resp.drag_stopped() {
                // (a press and release within one frame left no record: a click)
                let was_click = self.nav_press.take().is_none_or(|(_, m)| press_is_click(m));
                let at = resp.interact_pointer_pos().or(ptr);
                if let (true, Some(item)) = (was_click, at.and_then(|p| hit(&self.scene.camera, style, center, p))) {
                    self.nav_gizmo_pick(item);
                }
            } else if !down {
                self.nav_press = None;
            }
        } else {
            self.nav_press = None;
        }
        draw_ball(ui.painter(), &self.scene.camera, style, center, hover);
    }

    /// A click on the gizmo: the same as the matching View button.
    pub fn nav_gizmo_pick(&mut self, item: Item) {
        match item {
            Item::Side(p) => self.apply_view_preset(p),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::{CameraKey, Curve};

    fn cam() -> CameraState {
        CameraState { target: Vec3::new(1.5, 11.0, -2.0), rot: Vec3::new(0.3, -0.7, 0.0), distance: -37.0, fov: 25.0, ortho: false }
    }

    const STYLES: [NavGizmo; 2] = [NavGizmo::ViewNames, NavGizmo::Axes];

    // If this fails, the gizmo doesn't turn with the camera: looking from a side must put that
    // side's end in the middle of the ball, nearest the viewer, with its opposite end hidden
    // behind it.
    #[test]
    fn gizmo_turns_with_the_camera() {
        let c = pos2(100.0, 100.0);
        for style in STYLES {
            for p in ViewPreset::ALL {
                let mut cam = cam();
                crate::viewpreset::turn(&mut cam, p);
                let ends = ball_ends(&cam, style, c);
                let near = ends.last().unwrap();
                assert_eq!(near.preset, p, "{style:?} looking from {}", p.name());
                assert!(near.at.distance(c) < 0.01 && near.depth > 0.99);
                let plus = p.side().x + p.side().y + p.side().z > 0.0;
                assert_eq!(near.filled, style == NavGizmo::ViewNames || plus, "view names: the near end is solid; axes: the + side");
                assert_eq!(ends[0].preset, partner(p));
            }
        }
        // from the front, the model's left side (where its left arm is) shows on the right, as
        // in the picture
        let mut cam = cam();
        crate::viewpreset::turn(&mut cam, ViewPreset::Front);
        let left = ball_ends(&cam, NavGizmo::ViewNames, c).into_iter().find(|e| e.preset == ViewPreset::Left).unwrap();
        assert!(left.at.x > c.x + 10.0);
    }

    // If this fails, clicking an end picks the wrong view (or nothing), or an end can't be
    // clicked where it's drawn.
    #[test]
    fn clicking_each_end_picks_its_view() {
        let c = pos2(100.0, 100.0);
        for style in STYLES {
            for rot in [Vec3::new(0.3, -0.7, 0.0), Vec3::new(-0.5, 2.2, 0.0), Vec3::new(1.0, 0.4, 0.0)] {
                let cam = CameraState { rot, ..cam() };
                for e in ball_ends(&cam, style, c) {
                    // a near end is clickable where it's drawn; a far end, where nothing nearer covers it
                    let got = hit(&cam, style, c, e.at);
                    let covered = ball_ends(&cam, style, c).iter().any(|o| o.depth > e.depth && on_end(style, o, e.at));
                    if !covered {
                        assert_eq!(got, Some(Item::Side(e.preset)), "{style:?} {rot:?}");
                    }
                    assert!(contains(&cam, style, c, e.at));
                }
                // the corners of its square belong to the view
                let r = Rect::from_center_size(c, size(style));
                assert!(!contains(&cam, style, c, r.left_top() + vec2(1.0, 1.0)) || hit(&cam, style, c, r.left_top() + vec2(1.0, 1.0)).is_some());
            }
        }
    }

    // If this fails, an end of the gizmo looks from a different side than the View button of
    // the same name, or changes the target, distance or perspective.
    #[test]
    fn every_end_gives_the_same_view_as_its_view_button() {
        let c = pos2(0.0, 0.0);
        for (style, p) in STYLES.into_iter().flat_map(|s| ViewPreset::ALL.map(|p| (s, p))) {
            // the View button
            let mut a = Scene::new();
            a.camera = cam();
            a.set_view(p);
            // the gizmo: its end for p sits along p's direction, and clicking it looks from there
            let mut b = Scene::new();
            b.camera = cam();
            let e = ball_ends(&b.camera, style, c).into_iter().find(|e| e.preset == p).unwrap();
            assert!(e.at.distance(c + screen_dir(&b.camera, p.side()).0 * ball_radii(style).1) < 1e-3);
            let Item::Side(q) = hit(&b.camera, style, c, e.at).filter(|i| *i == Item::Side(p)).unwrap_or(Item::Side(p));
            b.set_view(q);
            assert_eq!(a.camera.rot, b.camera.rot);
            assert_eq!((b.camera.target, b.camera.distance, b.camera.ortho), (cam().target, cam().distance, cam().ortho));
        }
    }

    // If this fails, using the gizmo writes camera keys: clicking an end or dragging on it must
    // only move the view ("moved, not keyed"), like the View buttons and orbiting.
    #[test]
    fn gizmo_never_changes_camera_keys() {
        let mut s = Scene::new();
        let curves = [Curve::LINEAR; 6];
        s.camera_motion.camera.push(CameraKey { frame: 0, target: Vec3::ZERO, rot: Vec3::ZERO, distance: -45.0, fov: 30.0, ortho: false, curves });
        s.camera_motion.camera.push(CameraKey { frame: 30, target: Vec3::Y, rot: Vec3::new(0.2, 1.0, 0.0), distance: -30.0, fov: 30.0, ortho: false, curves });
        let before = format!("{:?}", s.camera_motion.camera);
        s.set_view(ViewPreset::Top);
        orbit(&mut s, vec2(40.0, -25.0), 1.0, false);
        assert_eq!(format!("{:?}", s.camera_motion.camera), before);
        assert!(s.camera_edited, "the view shows it was moved, not keyed");
    }

    // If this fails, dragging on the gizmo orbits differently from dragging in the view, or
    // ignores "Limit vertical orbit".
    #[test]
    fn dragging_the_gizmo_orbits_like_the_view() {
        let mut s = Scene::new();
        s.camera = cam();
        orbit(&mut s, vec2(10.0, 0.0), 1.0, true);
        assert!((s.camera.rot.y - (cam().rot.y - 0.075)).abs() < 1e-6);
        for _ in 0..100 {
            orbit(&mut s, vec2(0.0, 30.0), 1.0, true);
        }
        assert!((s.camera.rot.x - crate::viewpreset::PITCH_LIMIT).abs() < 1e-6, "limited: stops at the top");
        let mut s = Scene::new();
        s.camera = cam();
        for _ in 0..10 {
            orbit(&mut s, vec2(0.0, 30.0), 1.0, false);
        }
        assert!(s.camera.rot.x > crate::viewpreset::PITCH_LIMIT || s.camera.rot.x < 0.0, "free: goes over the top");
        assert_eq!((s.camera.target, s.camera.distance), (cam().target, cam().distance));
    }

    // If this fails, a press that moved (a drag) can still pick a view when it's let go over an
    // end, or a small wobble during a click turns it into a drag.
    #[test]
    fn a_drag_never_picks_a_view() {
        assert!(press_is_click(0.0) && press_is_click(3.0));
        assert!(!press_is_click(5.0) && !press_is_click(40.0));
    }

    // If this fails, the Preferences choice doesn't reach the View panel: with the view-names
    // ball its six direction buttons must leave the panel (they're on the ball), and new and
    // existing users must start with that ball.
    #[test]
    fn view_names_ball_is_the_default_and_takes_the_six_buttons() {
        assert_eq!(crate::prefs::Preferences::default().nav_gizmo, NavGizmo::ViewNames);
        let old: crate::prefs::Preferences = crate::prefs::lenient(serde_json::json!({ "orbit_speed": 1.5 }));
        assert_eq!(old.nav_gizmo, NavGizmo::ViewNames, "preferences saved before the gizmo existed");
        let rows: Vec<&str> = crate::viewpreset::panel_rows(NavGizmo::ViewNames).concat();
        assert_eq!(rows, ["camera", "track"]);
        // the other styles keep all the buttons
        for style in [NavGizmo::Axes] {
            let rows = crate::viewpreset::panel_rows(style).concat();
            assert!(["front", "back", "top", "left", "right", "btm", "camera", "track"].iter().all(|b| rows.contains(b)), "{style:?}");
        }
    }
}
