//! The navigation gizmo in the viewport's top-right corner: a ball whose six ends (or a cube
//! whose faces, edges and corners) turn with the camera. Click one to look from that side (the same views as the View panel's buttons:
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
    /// An end of the ball or a face of the cube: one of the View panel's directions.
    Side(ViewPreset),
    /// An edge or corner of the cube: the view from in between (x, y, z each −1, 0 or 1).
    Dir([i8; 3]),
}

impl Item {
    /// The tooltip: the full name and the shortcut.
    pub fn tip(self) -> String {
        match self {
            Item::Side(p) => format!("{} · {}", p.name(), shortcut(p)),
            Item::Dir(d) => format!("{} · in between", dir_name(d)),
        }
    }
}

/// A cube direction's name, e.g. "front-top-left" (the model's left, as on the View panel).
pub fn dir_name(d: [i8; 3]) -> String {
    let mut parts = Vec::new();
    match d[2] {
        -1 => parts.push("front"),
        1 => parts.push("back"),
        _ => {}
    }
    match d[1] {
        1 => parts.push("top"),
        -1 => parts.push("bottom"),
        _ => {}
    }
    match d[0] {
        1 => parts.push("left"),
        -1 => parts.push("right"),
        _ => {}
    }
    parts.join("-")
}

fn dir_vec(d: [i8; 3]) -> Vec3 {
    Vec3::new(d[0] as f32, d[1] as f32, d[2] as f32)
}

/// The item for a cube direction: a face is the View panel's preset for that side.
pub fn item_for(d: [i8; 3]) -> Item {
    let v = dir_vec(d);
    match ViewPreset::ALL.into_iter().find(|p| p.side() == v) {
        Some(p) => Item::Side(p),
        None => Item::Dir(d),
    }
}

/// Where a world direction shows on the gizmo: its screen offset (x right, y down; length 1
/// for a direction across the view) and how much it points at the viewer (1 = straight at).
/// Uses the camera's own view matrix, so the gizmo turns exactly with the picture.
pub fn screen_dir(cam: &CameraState, d: Vec3) -> (Vec2, f32) {
    let v = cam.view().transform_vector3(d);
    (vec2(v.x, -v.y), v.z)
}

/// The gizmo's size for a style (as in the mock-ups at 100%) times `k`.
pub fn size(style: NavGizmo, k: f32) -> Vec2 {
    k * match style {
        NavGizmo::ViewNames => vec2(150.0, 132.0),
        NavGizmo::Axes => vec2(104.0, 104.0),
        NavGizmo::Cube => vec2(120.0, 124.0),
    }
}

/// The "Gizmo size" preference's range (60–150%).
pub const SIZE_MIN: f32 = 0.6;
pub const SIZE_MAX: f32 = 1.5;

/// The scale for a "Gizmo size" preference (kept in its range; a broken value is 100%).
pub fn scale(pref: f32) -> f32 {
    if pref.is_finite() { pref.clamp(SIZE_MIN, SIZE_MAX) } else { 1.0 }
}

/// The gizmo's centre in its box (the cube sits a little high, over its ring).
fn center_in(style: NavGizmo, r: Rect, k: f32) -> Pos2 {
    match style {
        NavGizmo::Cube => r.min + vec2(60.0, 58.0) * k,
        _ => r.center(),
    }
}

/// The ball's radius, and how far from the centre the ends sit.
fn ball_radii(style: NavGizmo, k: f32) -> (f32, f32) {
    let (r, reach) = match style {
        NavGizmo::ViewNames => (62.0, 50.0),
        NavGizmo::Axes => (50.0, 36.0),
        NavGizmo::Cube => (0.0, 0.0),
    };
    (r * k, reach * k)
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
    /// The gizmo's scale (its size preference).
    pub k: f32,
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
pub fn ball_ends(cam: &CameraState, style: NavGizmo, center: Pos2, k: f32) -> Vec<End> {
    let (_, reach) = ball_radii(style, k);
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
            End { preset: p, at: center + off * reach, depth: d, filled, k }
        })
        .collect();
    v.sort_by(|a, b| a.depth.total_cmp(&b.depth));
    v
}

/// The box an end is drawn in: a pill (view names) or a disc (axes).
fn end_rect(style: NavGizmo, e: &End) -> Rect {
    match style {
        NavGizmo::Axes => Rect::from_center_size(e.at, Vec2::splat(if e.filled { 20.0 } else { 14.0 } * e.k)),
        // the view-names pills (the cube has no ends)
        _ => {
            let s = if e.filled { vec2(42.0, 18.0) } else { vec2(36.0, 17.0) };
            Rect::from_center_size(e.at, s * e.k)
        }
    }
}

/// Whether `p` is on an end (with a point to spare).
fn on_end(style: NavGizmo, e: &End, p: Pos2) -> bool {
    let r = end_rect(style, e);
    match style {
        NavGizmo::Axes => p.distance(e.at) <= r.width() * 0.5 + 1.0,
        _ => {
            // a pill: within half its height of the line through its middle
            let h = r.height() * 0.5;
            let x = p.x.clamp(r.left() + h, r.right() - h);
            p.distance(pos2(x, r.center().y)) <= h + 1.0
        }
    }
}

/// The parts of an end that take clicks: rectangles inside its pill or disc.
fn end_areas(style: NavGizmo, e: &End) -> [Rect; 2] {
    let r = end_rect(style, e);
    match style {
        NavGizmo::Axes => {
            let rad = r.width() * 0.5;
            [Rect::from_center_size(e.at, Vec2::splat(rad * std::f32::consts::SQRT_2)), Rect::from_center_size(e.at, vec2(rad * 1.8, rad * 0.8))]
        }
        _ => [r.shrink2(vec2(r.height() * 0.5, 0.0)), r.shrink(r.height() * 0.15)],
    }
}

/// Height of the strips the click area is made of.
const STRIP: f32 = 3.0;

/// Where a horizontal line at `y` crosses a convex outline: its left and right ends.
fn x_extent(poly: &[Pos2], y: f32) -> Option<(f32, f32)> {
    let mut lo = f32::INFINITY;
    let mut hi = f32::NEG_INFINITY;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if (a.y - b.y).abs() < 1e-6 || y < a.y.min(b.y) || y > a.y.max(b.y) {
            continue;
        }
        let x = a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y);
        lo = lo.min(x);
        hi = hi.max(x);
    }
    (lo < hi).then_some((lo, hi))
}

/// The cube's outline on the gizmo: a convex polygon round the corners of its drawn faces.
fn cube_outline(cam: &CameraState, center: Pos2, k: f32) -> Vec<Pos2> {
    // the corners of the faces that are drawn (a sliver left out takes no clicks)
    let mut pts: Vec<Pos2> = visible_faces(cam).into_iter().flat_map(|(f, _)| face_quad(cam, center, f, k)).collect();
    pts.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let cross = |o: Pos2, a: Pos2, b: Pos2| (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
    let mut hull: Vec<Pos2> = Vec::new();
    for pass in 0..2 {
        let start = hull.len();
        let it: Box<dyn Iterator<Item = &Pos2>> = if pass == 0 { Box::new(pts.iter()) } else { Box::new(pts.iter().rev()) };
        for &p in it {
            while hull.len() >= start + 2 && cross(hull[hull.len() - 2], hull[hull.len() - 1], p) <= 0.0 {
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
    }
    hull
}

/// The gizmo's click area: thin strips that stay inside its shape, plus its ends (egui takes
/// clicks by rectangles, so the corners of the gizmo's box stay with the view). The count never
/// changes for a style, so a press keeps the same strip while the camera turns; unused strips
/// are empty.
pub fn click_areas(cam: &CameraState, style: NavGizmo, center: Pos2, k: f32) -> Vec<Rect> {
    let band = |reach: f32, extent: &dyn Fn(f32) -> Option<(f32, f32)>| -> Vec<Rect> {
        let n = (2.0 * reach / STRIP).ceil() as usize;
        (0..n)
            .map(|i| {
                let y0 = -reach + i as f32 * STRIP;
                let y1 = (y0 + STRIP).min(reach);
                match (extent(y0), extent(y1)) {
                    (Some(a), Some(b)) if a.0.max(b.0) < a.1.min(b.1) => Rect::from_min_max(pos2(a.0.max(b.0), center.y + y0), pos2(a.1.min(b.1), center.y + y1)),
                    _ => Rect::NOTHING,
                }
            })
            .collect()
    };
    match style {
        NavGizmo::Cube => {
            let outline = cube_outline(cam, center, k);
            band(CUBE_HALF * k * 3f32.sqrt(), &|y| x_extent(&outline, center.y + y))
        }
        _ => {
            let (r, _) = ball_radii(style, k);
            let mut v = band(r, &|y| (y.abs() <= r).then(|| (center.x - (r * r - y * y).max(0.0).sqrt(), center.x + (r * r - y * y).max(0.0).sqrt())));
            for e in ball_ends(cam, style, center, k) {
                v.extend(end_areas(style, &e));
            }
            v
        }
    }
}

/// What a drag on the gizmo does, by mouse button: the same as anywhere in the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragKind {
    /// The left button: a click picks a view, a drag orbits.
    Gizmo,
    Orbit,
    Pan,
}

pub fn drag_kind(button: egui::PointerButton, shift: bool, alt: bool) -> Option<DragKind> {
    use egui::PointerButton as B;
    match button {
        B::Middle => Some(DragKind::Pan),
        B::Secondary if shift => Some(DragKind::Pan),
        B::Secondary => Some(DragKind::Orbit),
        B::Primary if alt => Some(DragKind::Orbit),
        B::Primary => Some(DragKind::Gizmo),
        _ => None,
    }
}

/// Whether letting go of a press picks the view under the mouse: only a left click that
/// didn't move (a right or middle release never does).
pub fn release_picks(button: egui::PointerButton, moved: f32) -> bool {
    button == egui::PointerButton::Primary && press_is_click(moved)
}

/// The camera distance after a mouse-wheel turn of `scroll` points (the view's zoom).
pub fn zoomed(distance: f32, scroll: f32, speed: f32, invert: bool) -> f32 {
    let dir = if invert { -1.0 } else { 1.0 };
    (distance * (-scroll * 0.0015 * speed * dir).exp()).clamp(-3000.0, -0.5)
}

/// Pan by a mouse drag of `d` points in a view `h` points tall (middle drag, Shift + right drag).
pub fn pan(scene: &mut Scene, d: Vec2, h: f32, speed: f32) {
    let c = &scene.camera;
    let scale = c.distance.abs().max(1.0) * 2.0 * (c.fov.to_radians() * 0.5).tan() / h.max(1.0);
    let inv = c.view().inverse();
    let right = inv.transform_vector3(Vec3::X).normalize_or_zero();
    let up = inv.transform_vector3(Vec3::Y).normalize_or_zero();
    let d = d * speed;
    scene.camera.target += (-right * d.x + up * d.y) * scale;
    if !scene.camera_motion.camera.is_empty() {
        scene.camera_edited = true;
    }
}

/// Where things sit in the view's corners (top left: the frame number, drawn by the view).
pub struct Corners {
    /// Bottom left: the navigation gizmo (always drawn, at a fixed place).
    pub gizmo: Rect,
    /// Bottom right: the frame-mode buttons (full view / show render area / render area only).
    pub frame_mode: Rect,
    /// Where "Output W×H" ends: just left of the frame-mode buttons, on their line.
    pub output_at: Pos2,
    /// Top right: where the "camera moved (not keyed)" line starts.
    pub note_top: f32,
}

pub fn corners(view: Rect, style: NavGizmo, k: f32) -> Corners {
    use crate::ui::icons::BUTTON;
    let s = size(style, k);
    let w = BUTTON * 3.0 + 4.0;
    let frame_mode = Rect::from_min_size(pos2(view.right() - 8.0 - w, view.bottom() - 6.0 - BUTTON), vec2(w, BUTTON));
    Corners {
        gizmo: Rect::from_min_size(pos2(view.left() + 8.0, view.bottom() - 8.0 - s.y), s),
        frame_mode,
        output_at: pos2(frame_mode.left() - 8.0, frame_mode.center().y),
        note_top: view.top() + 6.0,
    }
}

/// What's under the point `p`: the nearest end whose shape holds it, or the cube's face, edge
/// or corner there.
pub fn hit(cam: &CameraState, style: NavGizmo, center: Pos2, p: Pos2, k: f32) -> Option<Item> {
    if style == NavGizmo::Cube {
        return cube_hit(cam, center, p, k).map(item_for);
    }
    ball_ends(cam, style, center, k).iter().rev().find(|e| on_end(style, e, p)).map(|e| Item::Side(e.preset))
}

/// Half the cube's edge, in points (it's about 72 wide seen from a corner, as in the mock-up).
const CUBE_HALF: f32 = 26.0;
/// Where a face's middle ends and its edge strips begin (from −1 to 1 across the face).
const CUBE_EDGE: f32 = 0.5;

/// A face of the cube: its outward direction and the two directions across it.
fn cube_faces() -> [([i8; 3], [i8; 3], [i8; 3]); 6] {
    [
        ([1, 0, 0], [0, 0, 1], [0, 1, 0]),
        ([-1, 0, 0], [0, 0, 1], [0, 1, 0]),
        ([0, 1, 0], [1, 0, 0], [0, 0, 1]),
        ([0, -1, 0], [1, 0, 0], [0, 0, 1]),
        ([0, 0, 1], [1, 0, 0], [0, 1, 0]),
        ([0, 0, -1], [1, 0, 0], [0, 1, 0]),
    ]
}

/// A point on the cube (in cube units, −1…1 on each axis) on the gizmo.
fn cube_point(cam: &CameraState, center: Pos2, v: Vec3, k: f32) -> Pos2 {
    center + screen_dir(cam, v * CUBE_HALF * k).0
}

/// The direction of the part of a face at (a, b) across it: the face itself in the middle,
/// an edge in the strips along its sides, a corner in its corners.
fn cell_dir(n: [i8; 3], u: [i8; 3], v: [i8; 3], a: f32, b: f32) -> [i8; 3] {
    let s = |x: f32| if x > CUBE_EDGE { 1 } else if x < -CUBE_EDGE { -1 } else { 0 };
    let (sa, sb) = (s(a), s(b));
    [n[0] + u[0] * sa + v[0] * sb, n[1] + u[1] * sa + v[1] * sb, n[2] + u[2] * sa + v[2] * sb]
}

/// The faces facing the viewer, with how much they face it.
/// A face turned further from the viewer than this is a thin sliver: it's neither drawn nor
/// clicked (from straight in front, the sides would otherwise show as stretched lines).
pub const MIN_FACING: f32 = 0.1;

/// The faces facing the viewer enough to be drawn and clicked, with how much they face it.
fn visible_faces(cam: &CameraState) -> Vec<(([i8; 3], [i8; 3], [i8; 3]), f32)> {
    cube_faces().into_iter().map(|f| (f, screen_dir(cam, dir_vec(f.0)).1)).filter(|(_, d)| *d > MIN_FACING).collect()
}

/// A face's four corners on the gizmo.
fn face_quad(cam: &CameraState, center: Pos2, (n, u, v): ([i8; 3], [i8; 3], [i8; 3]), k: f32) -> Vec<Pos2> {
    let at = |a: f32, b: f32| cube_point(cam, center, dir_vec(n) + dir_vec(u) * a + dir_vec(v) * b, k);
    vec![at(-1.0, -1.0), at(1.0, -1.0), at(1.0, 1.0), at(-1.0, 1.0)]
}

/// Whether a label of `text` size fits on a face whole: the face is wider than the text across
/// its middle and taller than it (otherwise the label is hidden, never squeezed or cut).
pub fn label_fits(quad: &[Pos2], text: Vec2) -> bool {
    let mid = quad.iter().fold(Vec2::ZERO, |a, p| a + p.to_vec2()) / quad.len() as f32;
    let across = x_extent(quad, mid.y).map_or(0.0, |(a, b)| b - a);
    let swapped: Vec<Pos2> = quad.iter().map(|p| pos2(p.y, p.x)).collect();
    let down = x_extent(&swapped, mid.x).map_or(0.0, |(a, b)| b - a);
    across >= text.x + 6.0 && down >= text.y + 2.0
}

/// The cube's face, edge or corner under `p` (as a direction).
pub fn cube_hit(cam: &CameraState, center: Pos2, p: Pos2, k: f32) -> Option<[i8; 3]> {
    let mut best: Option<([i8; 3], f32)> = None;
    for ((n, u, v), facing) in visible_faces(cam) {
        let mid = cube_point(cam, center, dir_vec(n), k);
        let pu = screen_dir(cam, dir_vec(u) * CUBE_HALF * k).0;
        let pv = screen_dir(cam, dir_vec(v) * CUBE_HALF * k).0;
        let det = pu.x * pv.y - pu.y * pv.x;
        if det.abs() < 1e-4 {
            continue;
        }
        let q = p - mid;
        let a = (q.x * pv.y - q.y * pv.x) / det;
        let b = (pu.x * q.y - pu.y * q.x) / det;
        if a.abs() <= 1.0 && b.abs() <= 1.0 && best.is_none_or(|(_, f)| facing > f) {
            best = Some((cell_dir(n, u, v, a, b), facing));
        }
    }
    best.map(|(d, _)| d)
}

fn face_label(n: [i8; 3]) -> &'static str {
    match n {
        [0, 0, -1] => "FRONT",
        [0, 0, 1] => "BACK",
        [1, 0, 0] => "LEFT",
        [-1, 0, 0] => "RIGHT",
        [0, 1, 0] => "TOP",
        _ => "BOTTOM",
    }
}

fn draw_cube(p: &egui::Painter, cam: &CameraState, center: Pos2, hover: Option<[i8; 3]>, k: f32) {
    // (no ring under it: at a level view it was only a flat line)
    let edge = Stroke::new(k.max(0.8), Color32::from_rgb(90, 95, 112));
    for ((n, u, v), facing) in visible_faces(cam) {
        let at = |a: f32, b: f32| cube_point(cam, center, dir_vec(n) + dir_vec(u) * a + dir_vec(v) * b, k);
        let quad = |a0: f32, b0: f32, a1: f32, b1: f32| vec![at(a0, b0), at(a1, b0), at(a1, b1), at(a0, b1)];
        let top = n[1] != 0;
        let fill = if top { Color32::from_rgb(58, 62, 75) } else { Color32::from_rgb(44, 47, 57) };
        p.add(egui::Shape::convex_polygon(quad(-1.0, -1.0, 1.0, 1.0), fill, Stroke::NONE));
        // the hovered face, edge or corner lights up (its cells on every face it touches)
        let cuts = [-1.0, -CUBE_EDGE, CUBE_EDGE, 1.0];
        let mut lit_face = false;
        for i in 0..3 {
            for j in 0..3 {
                let (a0, a1, b0, b1) = (cuts[i], cuts[i + 1], cuts[j], cuts[j + 1]);
                let d = cell_dir(n, u, v, (a0 + a1) * 0.5, (b0 + b1) * 0.5);
                if hover == Some(d) {
                    p.add(egui::Shape::convex_polygon(quad(a0, b0, a1, b1), theme::ACCENT.gamma_multiply(0.45), Stroke::new(1.5 * k, theme::ACCENT)));
                    lit_face |= d == n;
                }
            }
        }
        p.add(egui::Shape::closed_line(quad(-1.0, -1.0, 1.0, 1.0), edge));
        // the label only when the whole word fits on the face as it shows now
        let c = if lit_face { Color32::WHITE } else if top { Color32::from_rgb(225, 228, 236) } else { Color32::from_rgb(200, 204, 214) };
        let text = p.layout_no_wrap(face_label(n).to_string(), egui::FontId::proportional(9.0 * k), c).size();
        if label_fits(&quad(-1.0, -1.0, 1.0, 1.0), text) {
            bold_text(p, at(0.0, 0.0), face_label(n), 9.0 * k, c.gamma_multiply((facing / 0.35).clamp(0.4, 1.0)));
        }
    }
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

/// The gizmo's exact shape: inside its ball or on one of its ends, or on the cube (the corners
/// of its box are the view's). Its click areas stay inside this.
#[cfg(test)]
pub fn contains(cam: &CameraState, style: NavGizmo, center: Pos2, p: Pos2, k: f32) -> bool {
    if style == NavGizmo::Cube {
        return x_extent(&cube_outline(cam, center, k), p.y).is_some_and(|(a, b)| p.x >= a && p.x <= b);
    }
    let (r, _) = ball_radii(style, k);
    p.distance(center) <= r || hit(cam, style, center, p, k).is_some()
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

fn draw_ball(p: &egui::Painter, cam: &CameraState, style: NavGizmo, center: Pos2, hover: Option<Item>, k: f32) {
    let (r, _) = ball_radii(style, k);
    p.circle_filled(center, r, Color32::from_white_alpha(18));
    if style == NavGizmo::Axes {
        for e in ball_ends(cam, style, center, k) {
            let c = axis_colour(e.preset);
            let lit = hover == Some(Item::Side(e.preset));
            let rad = end_rect(style, &e).width() * 0.5;
            if e.filled {
                p.line_segment([center, e.at], Stroke::new(2.5 * k, c));
                p.circle_filled(e.at, rad, if lit { c.lerp_to_gamma(Color32::WHITE, 0.3) } else { c });
                bold_text(p, e.at, axis_letter(e.preset), 11.0 * k, theme::BG0);
            } else {
                p.circle_filled(e.at, rad, c.gamma_multiply(if lit { 0.55 } else { 0.3 }));
                p.circle_stroke(e.at, rad, Stroke::new(1.5 * k, c));
            }
            if lit {
                p.circle_stroke(e.at, rad + 1.5 * k, Stroke::new(1.5 * k, Color32::WHITE));
            }
        }
        return;
    }
    for e in ball_ends(cam, style, center, k) {
        let c = axis_colour(e.preset);
        let lit = hover == Some(Item::Side(e.preset));
        let rect = end_rect(style, &e);
        if e.filled {
            p.line_segment([center, e.at], Stroke::new(2.0 * k, c));
            p.rect_filled(rect, rect.height() * 0.5, if lit { c.lerp_to_gamma(Color32::WHITE, 0.3) } else { c });
            bold_text(p, rect.center(), short_name(e.preset), 10.0 * k, theme::BG0);
        } else {
            p.rect_filled(rect, rect.height() * 0.5, c.gamma_multiply(if lit { 0.5 } else { 0.25 }));
            p.rect_stroke(rect, rect.height() * 0.5, Stroke::new(1.2 * k, c), egui::StrokeKind::Inside);
            p.text(rect.center(), egui::Align2::CENTER_CENTER, short_name(e.preset), egui::FontId::proportional(10.0 * k), c.lerp_to_gamma(Color32::WHITE, 0.7));
        }
        if lit {
            p.rect_stroke(rect.expand(k), rect.height() * 0.5 + k, Stroke::new(1.5 * k, Color32::WHITE), egui::StrokeKind::Outside);
        }
    }
}

impl App {
    /// Zoom the view by a mouse-wheel turn (in the view or over the gizmo).
    pub fn zoom_view(&mut self, scroll: f32) {
        self.scene.camera.distance = zoomed(self.scene.camera.distance, scroll, self.prefs.zoom_speed, self.prefs.invert_zoom);
        if !self.scene.camera_motion.camera.is_empty() {
            self.scene.camera_edited = true;
        }
    }

    /// Pan the view by a drag of `d` points in a view `h` points tall.
    pub fn pan_view(&mut self, d: Vec2, h: f32) {
        pan(&mut self.scene, d, h, self.prefs.pan_speed);
    }

    /// Draw the gizmo and handle the mouse on it. Its click area is there every frame (so even
    /// a quick click lands on it and never selects in the view); the left button picks a view
    /// or orbits, the middle and right buttons and the wheel work as anywhere in the view.
    pub fn nav_gizmo(&mut self, ui: &mut egui::Ui, view: Rect, view_h: f32) {
        use egui::PointerButton as B;
        let style = self.prefs.nav_gizmo;
        let k = scale(self.prefs.nav_gizmo_size);
        let center = center_in(style, corners(view, style, k).gizmo, k);
        let ptr = ui.input(|i| i.pointer.hover_pos());
        let base = ui.make_persistent_id("nav_gizmo");
        let areas = click_areas(&self.scene.camera, style, center, k);
        let resps: Vec<egui::Response> = areas.iter().enumerate().map(|(i, r)| ui.interact(*r, base.with(i), egui::Sense::click_and_drag())).collect();
        let hovered = resps.iter().any(|r| r.hovered());
        let (shift, alt, primary_down, delta, scroll) = ui.input(|i| (i.modifiers.shift, i.modifiers.alt, i.pointer.primary_down(), i.pointer.delta(), i.smooth_scroll_delta.y));
        // middle and right drags: pan and orbit, as in the view
        for b in [B::Middle, B::Secondary] {
            if let Some(r) = resps.iter().find(|r| r.dragged_by(b)) {
                match drag_kind(b, shift, alt) {
                    Some(DragKind::Pan) => self.pan_view(r.drag_delta(), view_h),
                    Some(DragKind::Orbit) => orbit(&mut self.scene, r.drag_delta(), self.prefs.orbit_speed, self.prefs.limit_vertical_orbit),
                    _ => {}
                }
            }
        }
        // the left button: a click picks, a press that moves orbits
        let left_down = primary_down && resps.iter().any(|r| r.is_pointer_button_down_on());
        if left_down {
            if let Some(p) = ptr {
                let (start, moved) = self.nav_press.get_or_insert((p, 0.0));
                *moved = moved.max(p.distance(*start));
            }
            if self.nav_press.is_some_and(|(_, m)| !press_is_click(m)) {
                orbit(&mut self.scene, delta, self.prefs.orbit_speed, self.prefs.limit_vertical_orbit);
            }
        }
        let released = resps.iter().any(|r| r.clicked() || r.drag_stopped_by(B::Primary));
        if released {
            // (a press and release within one frame left no record: a click)
            let moved = self.nav_press.take().map_or(0.0, |(_, m)| m);
            if release_picks(B::Primary, moved) {
                if let Some(item) = ptr.and_then(|p| hit(&self.scene.camera, style, center, p, k)) {
                    self.nav_gizmo_pick(item);
                }
            }
        } else if !left_down {
            self.nav_press = None;
        }
        // the wheel zooms, as in the view
        if hovered && scroll.abs() > 0.0 {
            self.zoom_view(scroll);
        }
        let busy = self.nav_press.is_some_and(|(_, m)| !press_is_click(m)) || resps.iter().any(|r| r.dragged());
        self.nav_hovered = hovered || left_down || busy;
        let hover = if hovered && !busy { ptr.and_then(|p| hit(&self.scene.camera, style, center, p, k)) } else { None };
        if !busy {
            if let Some(r) = resps.into_iter().find(|r| r.hovered()) {
                r.on_hover_text_at_pointer(hover.map(Item::tip).unwrap_or_else(|| "Drag to orbit · click to look from that side".into()));
            }
        }
        match style {
            NavGizmo::Cube => draw_cube(ui.painter(), &self.scene.camera, center, hover.map(|h| match h {
                Item::Side(p) => {
                    let s = p.side();
                    [s.x as i8, s.y as i8, s.z as i8]
                }
                Item::Dir(d) => d,
            }), k),
            _ => draw_ball(ui.painter(), &self.scene.camera, style, center, hover, k),
        }
    }

    /// A click on the gizmo: the same as the matching View button.
    pub fn nav_gizmo_pick(&mut self, item: Item) {
        match item {
            Item::Side(p) => self.apply_view_preset(p),
            Item::Dir(d) => {
                self.scene.set_view_dir(dir_vec(d));
                let note = if self.scene.camera_edited { " · the camera's keys are unchanged" } else { "" };
                self.set_status(format!("View: {}{note}", dir_name(d)));
            }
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
                let ends = ball_ends(&cam, style, c, 1.0);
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
        let left = ball_ends(&cam, NavGizmo::ViewNames, c, 1.0).into_iter().find(|e| e.preset == ViewPreset::Left).unwrap();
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
                for e in ball_ends(&cam, style, c, 1.0) {
                    // a near end is clickable where it's drawn; a far end, where nothing nearer covers it
                    let got = hit(&cam, style, c, e.at, 1.0);
                    let covered = ball_ends(&cam, style, c, 1.0).iter().any(|o| o.depth > e.depth && on_end(style, o, e.at));
                    if !covered {
                        assert_eq!(got, Some(Item::Side(e.preset)), "{style:?} {rot:?}");
                    }
                    assert!(contains(&cam, style, c, e.at, 1.0));
                }
                // the corners of its box belong to the view
                let r = Rect::from_center_size(c, size(style, 1.0));
                for k in [r.left_top(), r.right_top(), r.left_bottom(), r.right_bottom()] {
                    let k = k + (c - k).normalized() * 2.0;
                    assert!(!contains(&cam, style, c, k, 1.0), "{style:?}: a corner of the box is taken");
                    assert!(!click_areas(&cam, style, c, 1.0).iter().any(|a| a.contains(k)), "{style:?}: a corner takes clicks");
                }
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
            let e = ball_ends(&b.camera, style, c, 1.0).into_iter().find(|e| e.preset == p).unwrap();
            assert!(e.at.distance(c + screen_dir(&b.camera, p.side()).0 * ball_radii(style, 1.0).1) < 1e-3);
            // (an end covered by a nearer one can't be clicked there: nothing to compare)
            if ball_ends(&b.camera, style, c, 1.0).iter().any(|o| o.depth > e.depth && on_end(style, o, e.at)) {
                continue;
            }
            let Some(Item::Side(q)) = hit(&b.camera, style, c, e.at, 1.0) else { panic!("{style:?}: nothing to click at {}", p.name()) };
            assert_eq!(q, p, "{style:?}");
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

    // If this fails, the view cube doesn't turn with the camera: looking from a side must show
    // that face straight on in the middle, and clicking its middle must pick that side.
    #[test]
    fn cube_turns_with_the_camera() {
        let c = pos2(60.0, 58.0);
        for p in ViewPreset::ALL {
            let mut cam = cam();
            crate::viewpreset::turn(&mut cam, p);
            let s = p.side();
            let n = [s.x as i8, s.y as i8, s.z as i8];
            let faces = visible_faces(&cam);
            assert_eq!(faces.len(), 1, "only {} shows", p.name());
            assert_eq!(faces[0].0 .0, n);
            assert!(faces[0].1 > 0.99);
            assert_eq!(hit(&cam, NavGizmo::Cube, c, c, 1.0), Some(Item::Side(p)));
        }
    }

    // If this fails, a click on the cube picks a different face, edge or corner from the one
    // under the mouse (or one of the 26 can't be reached), or the cube takes clicks outside it.
    #[test]
    fn clicking_the_cube_picks_the_part_under_the_mouse() {
        let c = pos2(60.0, 58.0);
        let mut seen = std::collections::BTreeSet::new();
        for rot in [Vec3::new(-0.5, 0.7, 0.0), Vec3::new(0.6, -2.3, 0.0), Vec3::new(-0.4, 2.5, 0.0), Vec3::new(0.5, -0.6, 0.0)] {
            let cam = CameraState { rot, ..cam() };
            assert_eq!(visible_faces(&cam).len(), 3);
            for ((n, u, v), _) in visible_faces(&cam) {
                for a in [-0.75, 0.0, 0.75] {
                    for b in [-0.75, 0.0, 0.75] {
                        let at = cube_point(&cam, c, dir_vec(n) + dir_vec(u) * a + dir_vec(v) * b, 1.0);
                        let want = cell_dir(n, u, v, a, b);
                        assert_eq!(cube_hit(&cam, c, at, 1.0), Some(want), "{rot:?} {}", dir_name(want));
                        assert!(contains(&cam, NavGizmo::Cube, c, at, 1.0));
                        seen.insert(want);
                    }
                }
            }
            // beside the cube: the view's
            assert!(!contains(&cam, NavGizmo::Cube, c, c + vec2(58.0, -55.0), 1.0));
        }
        assert_eq!(seen.len(), 26, "every face, edge and corner can be clicked");
    }

    // If this fails, a face of the cube looks from a different side than the View button of the
    // same name.
    #[test]
    fn every_cube_face_gives_the_same_view_as_its_view_button() {
        for ((n, _, _), _) in cube_faces().map(|f| (f, 0.0)) {
            let Item::Side(p) = item_for(n) else { panic!("{n:?} is a face") };
            assert_eq!(p.side(), dir_vec(n));
            assert_eq!(face_label(n).to_lowercase(), p.name());
        }
    }

    // If this fails, an edge or corner of the cube doesn't look from in between its faces (45°
    // for an edge), moves the target, changes the distance, tilts the view or gives NaN.
    #[test]
    fn cube_edges_and_corners_give_the_in_between_views() {
        let mut count = 0;
        for x in -1i8..=1 {
            for y in -1i8..=1 {
                for z in -1i8..=1 {
                    if x == 0 && y == 0 && z == 0 {
                        continue;
                    }
                    let d = [x, y, z];
                    let mut s = Scene::new();
                    s.camera = cam();
                    s.set_view_dir(dir_vec(d));
                    let r = s.camera.rot;
                    assert!(r.is_finite() && r.z == 0.0, "{} {r:?}", dir_name(d));
                    let eye = (s.camera.eye() - s.camera.target).normalize();
                    assert!(eye.distance(dir_vec(d).normalize()) < 1e-4, "{}: {eye:?}", dir_name(d));
                    assert_eq!((s.camera.target, s.camera.distance), (cam().target, cam().distance));
                    if let Item::Side(p) = item_for(d) {
                        // a face: the same picture as the preset
                        let mut b = Scene::new();
                        b.camera = cam();
                        b.set_view(p);
                        assert!(b.camera.eye().distance(s.camera.eye()) < 1e-3, "{}", p.name());
                    }
                    count += 1;
                }
            }
        }
        assert_eq!(count, 26);
        // an edge between two sides is at 45°
        let mut s = Scene::new();
        s.camera = cam();
        s.set_view_dir(dir_vec([0, 1, -1]));
        assert!((s.camera.rot.x + std::f32::consts::FRAC_PI_4).abs() < 1e-5 && s.camera.rot.y.abs() < 1e-6, "front-top looks down at 45°");
    }

    // If this fails, an edge or corner of the cube writes camera keys.
    #[test]
    fn cube_in_between_views_never_change_camera_keys() {
        let mut s = Scene::new();
        s.camera_motion.camera.push(CameraKey { frame: 0, target: Vec3::ZERO, rot: Vec3::ZERO, distance: -45.0, fov: 30.0, ortho: false, curves: [Curve::LINEAR; 6] });
        let before = format!("{:?}", s.camera_motion.camera);
        s.set_view_dir(dir_vec([1, 1, -1]));
        assert_eq!(format!("{:?}", s.camera_motion.camera), before);
        assert!(s.camera_edited);
    }

    // If this fails, the gizmo takes clicks outside its shape (in the corners of its box, which
    // belong to the view) or misses clicks inside it, so a quick click could reach the view.
    #[test]
    fn click_area_stays_inside_the_shape_and_covers_it() {
        let c = pos2(200.0, 200.0);
        for style in [NavGizmo::ViewNames, NavGizmo::Axes, NavGizmo::Cube] {
            let mut counts = Vec::new();
            for rot in [Vec3::ZERO, Vec3::new(0.3, -0.7, 0.0), Vec3::new(-0.5, 2.2, 0.0), Vec3::new(1.2, 0.4, 0.0)] {
                let cam = CameraState { rot, ..cam() };
                let areas = click_areas(&cam, style, c, 1.0);
                counts.push(areas.len());
                for a in areas.iter().filter(|a| a.is_positive()) {
                    for k in [a.left_top(), a.right_top(), a.left_bottom(), a.right_bottom()] {
                        let k = k + (a.center() - k) * 0.02;
                        assert!(contains(&cam, style, c, k, 1.0), "{style:?} {rot:?}: {a:?} reaches outside");
                    }
                }
                // every point well inside the shape takes clicks
                let box_ = Rect::from_center_size(c, size(style, 1.0) * 1.2);
                let mut y = box_.top();
                while y < box_.bottom() {
                    let mut x = box_.left();
                    while x < box_.right() {
                        let p = pos2(x, y);
                        let deep = [vec2(0.0, 0.0), vec2(4.0, 0.0), vec2(-4.0, 0.0), vec2(0.0, 4.0), vec2(0.0, -4.0)].iter().all(|d| contains(&cam, style, c, p + *d, 1.0));
                        if deep {
                            assert!(areas.iter().any(|a| a.contains(p)), "{style:?} {rot:?}: {p:?} doesn't take clicks");
                        }
                        x += 2.0;
                    }
                    y += 2.0;
                }
            }
            assert!(counts.windows(2).all(|w| w[0] == w[1]), "{style:?}: the number of areas must not change while the camera turns");
        }
    }

    // If this fails, the gizmo's mouse buttons differ from the view's: left picks a view or
    // orbits, middle (and Shift + right) pans, right orbits, and only a left click that didn't
    // move picks a view.
    #[test]
    fn only_a_left_click_picks_and_other_buttons_navigate_as_in_the_view() {
        use egui::PointerButton as B;
        assert_eq!(drag_kind(B::Primary, false, false), Some(DragKind::Gizmo));
        assert_eq!(drag_kind(B::Primary, false, true), Some(DragKind::Orbit));
        assert_eq!(drag_kind(B::Middle, false, false), Some(DragKind::Pan));
        assert_eq!(drag_kind(B::Secondary, false, false), Some(DragKind::Orbit));
        assert_eq!(drag_kind(B::Secondary, true, false), Some(DragKind::Pan));
        assert!(release_picks(B::Primary, 0.0) && release_picks(B::Primary, 3.0));
        for b in [B::Secondary, B::Middle] {
            assert!(!release_picks(b, 0.0), "{b:?} release never picks");
        }
        assert!(!release_picks(B::Primary, 10.0), "a drag never picks");
        // panning moves the target only, by the view's rule
        let mut s = Scene::new();
        s.camera = cam();
        pan(&mut s, vec2(30.0, 0.0), 600.0, 1.0);
        assert!(s.camera.target != cam().target && s.camera.rot == cam().rot && s.camera.distance == cam().distance);
    }

    // If this fails, the mouse wheel over the gizmo zooms differently from the view (or not at
    // all), or zooms through the target.
    #[test]
    fn wheel_zooms_like_the_view() {
        let d = zoomed(-40.0, 100.0, 1.0, false);
        assert!((d - (-40.0 * (-0.15f32).exp())).abs() < 1e-4, "wheel up comes closer");
        assert!(zoomed(-40.0, 100.0, 1.0, true) < -40.0, "inverted: goes away");
        assert_eq!(zoomed(-1.0, 1e6, 1.0, false), -0.5, "never through the target");
    }


    // If this fails, the gizmo moves, disappears in a small view, or covers the frame-mode
    // buttons or the "Output W×H" line: the gizmo has the bottom left, the frame-mode buttons
    // the bottom right with "Output" just left of them, the "camera moved" line the top right.
    #[test]
    fn viewport_corners_hold_the_gizmo_and_the_moved_controls() {
        for style in [NavGizmo::ViewNames, NavGizmo::Axes, NavGizmo::Cube] {
            for view in [Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 700.0)), Rect::from_min_size(pos2(10.0, 20.0), vec2(160.0, 90.0))] {
                let k = corners(view, style, 1.0);
                assert_eq!(k.gizmo.size(), size(style, 1.0), "always its full size");
                assert_eq!((k.gizmo.left(), k.gizmo.bottom()), (view.left() + 8.0, view.bottom() - 8.0), "bottom left");
                assert_eq!((k.frame_mode.right(), k.frame_mode.bottom()), (view.right() - 8.0, view.bottom() - 6.0), "bottom right");
                assert!(k.output_at.x <= k.frame_mode.left() && (k.output_at.y - k.frame_mode.center().y).abs() < 0.01);
                assert_eq!(k.note_top, view.top() + 6.0);
            }
            // in a normal view nothing overlaps, and "Output 3840×2160" fits between them
            let view = Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 700.0));
            let k = corners(view, style, 1.0);
            assert!(!k.gizmo.intersects(k.frame_mode));
            assert!(k.output_at.x - 120.0 > k.gizmo.right(), "{style:?}: Output would run into the gizmo");
        }
    }

    // If this fails, a view control went missing from the bar above the view, or its tooltip
    // lost its name or shortcut.
    #[test]
    fn view_controls_are_on_the_bar_above_the_view() {
        use crate::viewpreset::ViewBarItem as V;
        assert_eq!(V::ALL, [V::Camera, V::FollowModel, V::FollowBone, V::Track]);
        assert!(V::Camera.tip().starts_with("Go to camera · 0"));
        assert!(V::FollowModel.tip().starts_with("Follow model"));
        assert!(V::FollowBone.tip().starts_with("Follow bone"));
        assert!(V::Track.tip().starts_with("Track · C"));
        // the shortcuts list still has the view keys and the gizmo
        let keys: Vec<&str> = crate::app::SHORTCUTS.iter().map(|(k, _)| *k).collect();
        for k in ["1 / 2 / 3", "4 / 5 / 6", "0", "C"] {
            assert!(keys.contains(&k), "{k}");
        }
        assert!(keys.iter().any(|k| k.starts_with("Gizmo")));
    }

    // If this fails, the old View panel or the old little X/Y/Z axis indicator came back: the
    // gizmo replaces both (only one direction indicator in the view).
    #[test]
    fn view_panel_and_old_axis_indicator_are_gone() {
        let viewport = include_str!("viewport.rs");
        let presets = include_str!("../viewpreset.rs");
        assert!(!presets.contains(concat!("fn view_", "panel(")), "the View panel is drawn again");
        assert!(!viewport.contains(concat!("self.view_", "panel(")));
        assert!(!viewport.contains(concat!("// axis ", "indicator")) && !viewport.contains(concat!("(Vec3::X, theme::AXIS_X, ", "\"X\")")), "the old axis indicator is drawn again");
        assert_eq!(viewport.matches("self.nav_gizmo(").count(), 1, "one gizmo");
    }

    // If this fails, the "Gizmo size" preference scales the picture and the click area apart
    // (clicks would land beside what's drawn), or lets the size leave 60–150%.
    #[test]
    fn gizmo_size_scales_drawing_and_click_area_together() {
        assert_eq!(crate::prefs::Preferences::default().nav_gizmo_size, 1.0, "100% by default");
        assert_eq!((scale(0.1), scale(9.0), scale(f32::NAN)), (SIZE_MIN, SIZE_MAX, 1.0));
        let c = pos2(300.0, 300.0);
        for style in [NavGizmo::ViewNames, NavGizmo::Axes, NavGizmo::Cube] {
            for k in [SIZE_MIN, 1.25, SIZE_MAX] {
                assert!((size(style, k) - size(style, 1.0) * k).length() < 1e-3);
                let view = Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 700.0));
                assert!((corners(view, style, k).gizmo.size() - size(style, k)).length() < 1e-3);
                for rot in [Vec3::new(0.3, -0.7, 0.0), Vec3::new(-0.5, 2.2, 0.0)] {
                    let cam = CameraState { rot, ..cam() };
                    if style == NavGizmo::Cube {
                        let a = cube_point(&cam, c, Vec3::ONE, 1.0);
                        let b = cube_point(&cam, c, Vec3::ONE, k);
                        assert!((b - c - (a - c) * k).length() < 1e-3);
                        // every visible face's middle picks the same face at any size
                        for ((n, _, _), _) in visible_faces(&cam) {
                            let at = cube_point(&cam, c, dir_vec(n), k);
                            assert_eq!(cube_hit(&cam, c, at, k), Some(n));
                        }
                    } else {
                        let one = ball_ends(&cam, style, c, 1.0);
                        let big = ball_ends(&cam, style, c, k);
                        for (a, b) in one.iter().zip(&big) {
                            assert_eq!(a.preset, b.preset);
                            assert!((b.at - c - (a.at - c) * k).length() < 1e-3);
                            assert!((end_rect(style, b).size() - end_rect(style, a).size() * k).length() < 1e-3);
                            let covered = big.iter().any(|o| o.depth > b.depth && on_end(style, o, b.at));
                            if !covered {
                                assert_eq!(hit(&cam, style, c, b.at, k), Some(Item::Side(b.preset)), "{style:?} at {k}");
                            }
                        }
                    }
                    // the click area stays inside the scaled shape and covers it
                    let areas = click_areas(&cam, style, c, k);
                    for a in areas.iter().filter(|a| a.is_positive()) {
                        for q in [a.left_top(), a.right_top(), a.left_bottom(), a.right_bottom()] {
                            let q = q + (a.center() - q) * 0.02;
                            assert!(contains(&cam, style, c, q, k), "{style:?} at {k}: {a:?} reaches outside");
                        }
                    }
                    let box_ = Rect::from_center_size(c, size(style, k) * 1.2);
                    let mut y = box_.top();
                    while y < box_.bottom() {
                        let mut x = box_.left();
                        while x < box_.right() {
                            let p = pos2(x, y);
                            let deep = [vec2(0.0, 0.0), vec2(4.0, 0.0), vec2(-4.0, 0.0), vec2(0.0, 4.0), vec2(0.0, -4.0)].iter().all(|d| contains(&cam, style, c, p + *d, k));
                            if deep {
                                assert!(areas.iter().any(|a| a.contains(p)), "{style:?} at {k}: {p:?} doesn't take clicks");
                            }
                            x += 3.0;
                        }
                        y += 3.0;
                    }
                }
            }
        }
    }

    // If this fails, a cube face seen almost edge-on (looking nearly straight at FRONT, the
    // sides and top) is drawn as a thin stretched sliver or can be clicked: it must be left out.
    #[test]
    fn edge_on_cube_faces_are_neither_drawn_nor_hit() {
        let c = pos2(60.0, 58.0);
        // a little to the side of straight-on front: the right side faces the viewer only slightly
        let cam = CameraState { rot: Vec3::new(0.0, -0.06, 0.0), ..cam() };
        let faces = visible_faces(&cam);
        assert_eq!(faces.iter().map(|f| f.0 .0).collect::<Vec<_>>(), vec![[0, 0, -1]], "only FRONT is drawn");
        // where the sliver would be: no side is picked there, and the gizmo leaves it to the view
        let side = [-1i8, 0, 0];
        let facing = screen_dir(&cam, dir_vec(side)).1;
        assert!(facing > 0.0 && facing < MIN_FACING, "the right side is just turned to the viewer ({facing})");
        let sliver = cube_point(&cam, c, Vec3::new(-1.0, 0.0, 0.0), 1.0);
        let front_edge = cube_point(&cam, c, Vec3::new(-1.0, 0.0, -1.0), 1.0);
        let mid = pos2((sliver.x + front_edge.x) * 0.5, sliver.y);
        assert!(cube_hit(&cam, c, mid, 1.0).is_none_or(|d| d[2] == -1), "a sliver is never picked");
        assert!(!contains(&cam, NavGizmo::Cube, c, pos2(sliver.x.min(front_edge.x) - 0.5, sliver.y), 1.0));
        // turned well round, the side is a normal face again
        let turned = CameraState { rot: Vec3::new(0.0, -0.6, 0.0), ..super::tests::cam() };
        assert_eq!(visible_faces(&turned).len(), 2);
    }

    // If this fails, a face label is drawn on a face too narrow for the whole word (squeezed or
    // cut, like "RIGH"), or hidden on a face that has room.
    #[test]
    fn cube_labels_show_only_when_the_whole_word_fits() {
        let text = vec2(28.0, 11.0); // "FRONT" / "RIGHT" at 9 pt, about
        let full = [pos2(0.0, 0.0), pos2(52.0, 0.0), pos2(52.0, 52.0), pos2(0.0, 52.0)];
        let thin = [pos2(0.0, 0.0), pos2(8.0, 0.0), pos2(8.0, 52.0), pos2(0.0, 52.0)];
        let flat = [pos2(0.0, 0.0), pos2(52.0, 0.0), pos2(52.0, 9.0), pos2(0.0, 9.0)];
        assert!(label_fits(&full, text));
        assert!(!label_fits(&thin, text) && !label_fits(&flat, text));
        // a face seen from a corner (a slanted diamond) still has room
        let cam = CameraState { rot: Vec3::new(-0.6, 0.78, 0.0), ..cam() };
        for (f, _) in visible_faces(&cam) {
            assert!(label_fits(&face_quad(&cam, pos2(60.0, 58.0), f, 1.0), text), "{:?}", f.0);
        }
    }

    // If this fails, a press that moved (a drag) can still pick a view when it's let go over an
    // end, or a small wobble during a click turns it into a drag.
    #[test]
    fn a_drag_never_picks_a_view() {
        assert!(press_is_click(0.0) && press_is_click(3.0));
        assert!(!press_is_click(5.0) && !press_is_click(40.0));
    }

    // If this fails, new or existing users don't start with the view-names ball.
    #[test]
    fn view_names_ball_is_the_default() {
        assert_eq!(crate::prefs::Preferences::default().nav_gizmo, NavGizmo::ViewNames);
        let old: crate::prefs::Preferences = crate::prefs::lenient(serde_json::json!({ "orbit_speed": 1.5 }));
        assert_eq!(old.nav_gizmo, NavGizmo::ViewNames, "preferences saved before the gizmo existed");
    }
}
