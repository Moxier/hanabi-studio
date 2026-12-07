//! View presets like MMD's View panel: look at the model from the front, back, top, bottom,
//! its left or its right, or jump to where the animation's camera is at the playhead. They turn
//! the one camera the animation uses (there is no separate work view), keep its target point,
//! distance and perspective, and never add, change or delete camera keys.

use crate::scene::{CameraState, Scene};
use glam::Vec3;
use std::f32::consts::FRAC_PI_2;

/// A direction to look at the model from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ViewPreset {
    /// At the model's face (the view a model is first loaded with).
    Front,
    Back,
    /// From above, looking down.
    Top,
    /// From below, looking up.
    Bottom,
    /// From the model's own left side (the side of its left arm, 左腕).
    Left,
    /// From the model's own right side.
    Right,
}

impl ViewPreset {
    pub const ALL: [ViewPreset; 6] = [ViewPreset::Front, ViewPreset::Back, ViewPreset::Top, ViewPreset::Left, ViewPreset::Right, ViewPreset::Bottom];

    pub fn name(self) -> &'static str {
        match self {
            ViewPreset::Front => "front",
            ViewPreset::Back => "back",
            ViewPreset::Top => "top",
            ViewPreset::Bottom => "bottom",
            ViewPreset::Left => "left",
            ViewPreset::Right => "right",
        }
    }

    /// The camera rotation (MMD's camera angles, in radians) that looks from this side.
    /// MMD models face −Z (towards a camera with no rotation) and their left side is +X.
    pub fn rot(self) -> Vec3 {
        match self {
            ViewPreset::Front => Vec3::ZERO,
            ViewPreset::Back => Vec3::new(0.0, std::f32::consts::PI, 0.0),
            ViewPreset::Top => Vec3::new(-FRAC_PI_2, 0.0, 0.0),
            ViewPreset::Bottom => Vec3::new(FRAC_PI_2, 0.0, 0.0),
            ViewPreset::Left => Vec3::new(0.0, FRAC_PI_2, 0.0),
            ViewPreset::Right => Vec3::new(0.0, -FRAC_PI_2, 0.0),
        }
    }

    /// Where the camera sits as seen from the target (a unit direction).
    pub fn side(self) -> Vec3 {
        match self {
            ViewPreset::Front => Vec3::NEG_Z,
            ViewPreset::Back => Vec3::Z,
            ViewPreset::Top => Vec3::Y,
            ViewPreset::Bottom => Vec3::NEG_Y,
            ViewPreset::Left => Vec3::X,
            ViewPreset::Right => Vec3::NEG_X,
        }
    }
}

/// A view by name ("front", "back", "top", "bottom" or "btm", "left", "right"); `None` for
/// "camera" is handled by the caller. The error says what the names are.
pub fn parse(name: &str) -> Result<ViewPreset, String> {
    let n = name.trim().to_lowercase();
    ViewPreset::ALL
        .into_iter()
        .find(|p| p.name() == n || (n == "btm" && *p == ViewPreset::Bottom))
        .ok_or_else(|| format!("Unknown view “{name}”: use front, back, top, bottom (or btm), left, right or camera"))
}

/// Turn the camera to look from a side, keeping its target, distance and perspective (and
/// levelling it: no roll).
pub fn turn(cam: &mut CameraState, p: ViewPreset) {
    cam.rot = p.rot();
}

/// The camera rotation that looks from the direction `d` (where the camera sits as seen from
/// the target, as in `ViewPreset::side`), level (no roll). For the in-between views of the
/// view cube; straight up or down gives the Top / Bottom presets' rotation.
pub fn rot_for_side(d: Vec3) -> Vec3 {
    let d = d.normalize_or_zero();
    if d == Vec3::ZERO {
        return Vec3::ZERO;
    }
    if d.x.abs() < 1e-6 && d.z.abs() < 1e-6 {
        return if d.y > 0.0 { ViewPreset::Top.rot() } else { ViewPreset::Bottom.rot() };
    }
    Vec3::new(-d.y.clamp(-1.0, 1.0).asin(), d.x.atan2(-d.z), 0.0)
}

/// The shortcut key of each view (as on the View panel's buttons).
pub fn shortcut(p: ViewPreset) -> &'static str {
    match p {
        ViewPreset::Front => "1",
        ViewPreset::Back => "2",
        ViewPreset::Top => "3",
        ViewPreset::Left => "4",
        ViewPreset::Right => "5",
        ViewPreset::Bottom => "6",
    }
}

/// The View panel's button rows for a gizmo style: the six directions leave it when the
/// gizmo's ball has MMD's view names (they're on the ball then).
pub fn panel_rows(style: crate::prefs::NavGizmo) -> Vec<Vec<&'static str>> {
    match style {
        crate::prefs::NavGizmo::ViewNames => vec![vec!["camera", "track"]],
        _ => vec![vec!["front", "back", "top", "camera"], vec!["left", "right", "btm", "track"]],
    }
}

impl Scene {
    /// A view preset: like a mouse orbit, a camera that has keys is then "moved, not keyed"
    /// (its keys don't change).
    pub fn set_view(&mut self, p: ViewPreset) {
        turn(&mut self.camera, p);
        if !self.camera_motion.camera.is_empty() {
            self.camera_edited = true;
        }
    }

    /// Look from any direction (the view cube's edges and corners), the same way as a preset.
    pub fn set_view_dir(&mut self, d: Vec3) {
        self.camera.rot = rot_for_side(d);
        if !self.camera_motion.camera.is_empty() {
            self.camera_edited = true;
        }
    }

    /// The camera button: the view goes to where the animation's camera is at the playhead
    /// (with its modifiers, as playback shows it). False when there is no camera motion.
    pub fn view_from_camera_motion(&mut self) -> bool {
        let Some(mut k) = self.camera_motion.eval_camera(self.frame) else { return false };
        if let Some(d) = self.cam_mod_cache.delta(self.frame) {
            crate::modifiers::apply_camera(&mut k, &d);
        }
        self.camera = CameraState::from_key(&k);
        self.camera_edited = false;
        true
    }
}

/// The old game-style limit for orbiting up and down (about 88.8°).
pub const PITCH_LIMIT: f32 = 1.55;

/// The camera's up/down angle after an orbit step of `delta`. With `limit`, it stops at
/// ±88.8° as before; without, it turns freely over the top and under the floor (kept between
/// −180° and 180°, which is the same view, so nothing jumps).
pub fn orbit_pitch(x: f32, delta: f32, limit: bool) -> f32 {
    let v = x + delta;
    if limit {
        v.clamp(-PITCH_LIMIT, PITCH_LIMIT)
    } else if v.is_finite() {
        (v + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
    } else {
        x
    }
}

/// For following "the model": each bone's share of the mesh it moves (from the vertices' skin
/// weights), so the followed point is the average of the bones weighted by how much body they
/// carry. Bones moved by physics (hair, skirt…) are left out so the view doesn't shake with
/// them, and bones that move no vertices (IK targets, helpers) count for nothing. The shares
/// add up to 1; empty when no bone qualifies.
pub fn body_weights(d: &crate::model::ModelData, physics: &[bool]) -> Vec<(usize, f32)> {
    let mut w = vec![0.0f64; d.bones.len()];
    for v in &d.vertices {
        for k in 0..4 {
            let b = v.bones[k];
            if b >= 0 && (b as usize) < w.len() && v.weights[k] > 0.0 {
                w[b as usize] += v.weights[k] as f64;
            }
        }
    }
    for (i, x) in w.iter_mut().enumerate() {
        if physics.get(i).copied().unwrap_or(false) {
            *x = 0.0;
        }
    }
    let total: f64 = w.iter().sum();
    if total <= 0.0 {
        return Vec::new();
    }
    w.iter().enumerate().filter(|(_, x)| **x > 0.0).map(|(i, x)| (i, (*x / total) as f32)).collect()
}

/// The head and the two ankles, by the standard names (頭, 左足首, 右足首, or the demo's
/// head, ankle_L, ankle_R).
fn head_and_ankles(d: &crate::model::ModelData) -> Option<(usize, usize, usize)> {
    [("頭", "左足首", "右足首"), ("head", "ankle_L", "ankle_R")].iter().find_map(|(h, l, r)| Some((d.bone_index(h)?, d.bone_index(l)?, d.bone_index(r)?)))
}

/// Where "the model" is: halfway between its head and its ankles, which is around the hips
/// and doesn't move with the arms, hair, skirt or props. A model without those standard bones
/// uses its bones averaged by `body_weights`, and one without any of that its first bone with
/// no parent.
pub fn model_point(m: &crate::scene::ModelInstance) -> Option<Vec3> {
    let pos = |b: usize| m.bone_world(b).w_axis.truncate();
    let p = if let Some((h, l, r)) = head_and_ankles(&m.data) {
        (pos(h) + (pos(l) + pos(r)) * 0.5) * 0.5
    } else if m.body_weights.is_empty() {
        let root = m.data.bones.iter().position(|b| b.parent < 0)?;
        m.bone_world(root).w_axis.truncate()
    } else {
        m.body_weights.iter().fold(Vec3::ZERO, |acc, &(b, w)| acc + m.bone_world(b).w_axis.truncate() * w)
    };
    p.is_finite().then_some(p)
}

/// What the view follows: a model, or one bone of a model (by the model's id, so a deleted and
/// re-added model counts as something new).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FollowWhat {
    Model(u64),
    Bone(u64, usize),
}

/// What is being followed and where it was at the last step (`last` is None while there was
/// nothing to follow).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FollowAnchor {
    pub what: Option<FollowWhat>,
    pub last: Option<Vec3>,
}

/// What to follow now and where it is: with `follow_bone`, the bone `bone` (the one selected
/// last); with `follow_model`, the model. Only one of them is on at a time (see
/// `toggle_follow`). None when there's nothing to follow (no model, a deleted model or bone,
/// no bone selected, nothing ticked).
pub fn follow_point(scene: &Scene, model: Option<usize>, bone: Option<usize>, follow_model: bool, follow_bone: bool) -> Option<(FollowWhat, Vec3)> {
    let m = scene.models.get(model?)?;
    let nb = m.data.bones.len();
    if follow_bone {
        let b = bone.filter(|&b| b < nb)?;
        let p = m.bone_world(b).w_axis.truncate();
        p.is_finite().then_some((FollowWhat::Bone(m.id, b), p))
    } else if follow_model {
        Some((FollowWhat::Model(m.id), model_point(m)?))
    } else {
        None
    }
}

/// One follow step. The view's target moves by how far the followed point moved since the
/// last step, so a pan, orbit or zoom by the person stays as an offset (like MMD). It goes
/// onto the point only when following starts or turns to something else. With nothing to
/// follow it stays still; when the same thing comes back, following goes on from there
/// without a jump.
pub fn follow_step(target: &mut Vec3, anchor: &mut FollowAnchor, now: Option<(FollowWhat, Vec3)>) {
    let Some((what, p)) = now else {
        anchor.last = None;
        return;
    };
    if anchor.what != Some(what) {
        *target = p;
    } else if let Some(last) = anchor.last {
        let moved = p - last;
        if moved.is_finite() {
            *target += moved;
        }
    }
    *anchor = FollowAnchor { what: Some(what), last: Some(p) };
}

/// Tick or untick model / bone follow: only one at a time (ticking one unticks the other;
/// both off is fine).
pub fn toggle_follow(follow_model: &mut bool, follow_bone: &mut bool, model: bool) {
    let (on, other) = if model { (follow_model, follow_bone) } else { (follow_bone, follow_model) };
    *on = !*on;
    if *on {
        *other = false;
    }
}

/// The view settings the AI tool can change (kept by the app, never in the project).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViewFlags {
    pub track: bool,
    pub follow_model: bool,
    pub follow_bone: bool,
}

/// The `set_view` AI tool: `view` (a preset name or "camera"), `track`, `follow_model`,
/// `follow_bone`, all optional. Returns the view as it is now; a wrong name or a camera view
/// without camera motion is an error a person can read.
pub fn set_view_cmd(scene: &mut Scene, flags: &mut ViewFlags, a: &serde_json::Value) -> Result<serde_json::Value, String> {
    let flag = |k: &str| -> Result<Option<bool>, String> {
        match a.get(k) {
            None | Some(serde_json::Value::Null) => Ok(None),
            Some(v) => v.as_bool().map(Some).ok_or_else(|| format!("{k} must be true or false")),
        }
    };
    let (t, fm, fb) = (flag("track")?, flag("follow_model")?, flag("follow_bone")?);
    if fm == Some(true) && fb == Some(true) {
        return Err("Follow one thing at a time: set follow_model or follow_bone to true, not both".into());
    }
    let mut view = None;
    if let Some(v) = a.get("view").filter(|v| !v.is_null()) {
        let name = v.as_str().ok_or("view must be a name: front, back, top, bottom (or btm), left, right or camera")?;
        if name.trim().eq_ignore_ascii_case("camera") {
            if !scene.view_from_camera_motion() {
                return Err("There is no camera motion to go to (load or key one first)".into());
            }
            view = Some("camera".to_string());
        } else {
            let p = parse(name)?;
            scene.set_view(p);
            view = Some(p.name().to_string());
        }
    }
    if let Some(v) = t {
        flags.track = v;
    }
    // one at a time: turning one on turns the other off
    if let Some(v) = fm {
        flags.follow_model = v;
        if v {
            flags.follow_bone = false;
        }
    }
    if let Some(v) = fb {
        flags.follow_bone = v;
        if v {
            flags.follow_model = false;
        }
    }
    let c = &scene.camera;
    Ok(serde_json::json!({
        "view": view,
        "camera": { "target": [c.target.x, c.target.y, c.target.z], "rotation_degrees": [c.rot.x.to_degrees(), c.rot.y.to_degrees(), c.rot.z.to_degrees()], "distance": c.distance },
        "camera_keys_unchanged": true,
        "track": flags.track, "follow_model": flags.follow_model, "follow_bone": flags.follow_bone,
    }))
}

impl crate::app::App {
    /// The View panel in the bottom-right corner of the viewport, laid out like MMD's:
    /// front · back · top · camera / left · right · btm · track / [ ] model [ ] bone. Its
    /// header folds it away.
    /// The View panel's size: four buttons wide (two with the view-names gizmo), a row of
    /// buttons per row plus the model / bone row; just its header when folded.
    pub fn view_panel_size(&self) -> egui::Vec2 {
        let (bw, bh, gap) = (46.0, 19.0, 3.0);
        let rows = panel_rows(self.prefs.nav_gizmo);
        let cols = rows.iter().map(|r| r.len()).max().unwrap_or(2).max(2) as f32;
        let w = (bw * cols + gap * (cols - 1.0) + 12.0).max(122.0);
        let h = if self.view_panel_open { 16.0 + (bh + gap) * (rows.len() as f32 + 1.0) + 10.0 } else { 20.0 };
        egui::vec2(w, h)
    }

    pub fn view_panel(&mut self, ui: &mut egui::Ui, view: egui::Rect) {
        use crate::ui::theme;
        use egui::{pos2, vec2, Color32, Rect, RichText};
        let (bw, bh, gap) = (46.0, 19.0, 3.0);
        let egui::Vec2 { x: w, y: h } = self.view_panel_size();
        let r = Rect::from_min_size(pos2(view.right() - 8.0 - w, view.bottom() - 8.0 - h), vec2(w, h));
        ui.painter().rect_filled(r, theme::RADIUS, Color32::from_black_alpha(150));
        let applies = self.track_applies();
        let mut act: Option<&str> = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(r.shrink2(vec2(6.0, 3.0))).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
            ui.spacing_mut().item_spacing = vec2(gap, gap);
            let head = ui.horizontal(|ui| {
                let chev = if self.view_panel_open { crate::ui::icons::CHEVRON_DOWN } else { crate::ui::icons::CHEVRON_RIGHT };
                ui.add(crate::ui::icons::img(chev, 11.0, theme::TEXT_DIM));
                ui.label(RichText::new("View").size(11.0).color(theme::TEXT_DIM));
            });
            let hr = ui.interact(head.response.rect.with_max_x(r.right() - 6.0), ui.make_persistent_id("view_panel_head"), egui::Sense::click());
            if hr.on_hover_text(if self.view_panel_open { "Fold the View panel" } else { "Open the View panel: front, back, top, left, right, bottom, camera, track" }).clicked() {
                act = Some("fold");
            }
            if !self.view_panel_open {
                return;
            }
            let btn = |ui: &mut egui::Ui, label: &str, on: bool, enabled: bool, tip: &str| -> bool {
                let text = RichText::new(label).size(11.0).color(if on { Color32::WHITE } else { Color32::from_gray(215) });
                let b = egui::Button::new(text).fill(if on { theme::ACCENT.linear_multiply(0.45) } else { theme::BG3 }).corner_radius(4.0).min_size(vec2(bw, bh));
                ui.add_enabled(enabled, b).on_hover_text(tip).on_disabled_hover_text(tip).clicked()
            };
            for row in panel_rows(self.prefs.nav_gizmo) {
                ui.horizontal(|ui| {
                    for name in row {
                        let hit = match name {
                            "camera" => btn(ui, "camera", false, !self.scene.camera_motion.camera.is_empty(), "Go to the animation camera at this frame · 0"),
                            "track" => {
                                let tip = if applies { "Track: the view follows the camera keys while a model is selected · C" } else { "Track works while a model is selected" };
                                btn(ui, "track", self.track && applies, applies, tip)
                            }
                            _ => {
                                let tip = match name {
                                    "front" => "Look at the model's face",
                                    "back" => "Look at the model's back",
                                    "top" => "Look down from above",
                                    "left" => "Look from the model's left side",
                                    "right" => "Look from the model's right side",
                                    _ => "Look up from below",
                                };
                                let key = parse(name).map(shortcut).unwrap_or("");
                                btn(ui, name, false, true, &format!("{tip} · {key}"))
                            }
                        };
                        if hit {
                            act = Some(name);
                        }
                    }
                });
            }
            ui.horizontal(|ui| {
                let why = "Works on the Animation page while the view isn't following the camera keys (track off, or no camera keys)";
                ui.add_enabled_ui(self.follow_available(), |ui| {
                    let mut fm = self.follow_model;
                    if ui.checkbox(&mut fm, RichText::new("model").size(11.0)).on_hover_text("The view's centre follows the model's master bone (全ての親 or センター)").on_disabled_hover_text(why).changed() {
                        act = Some("model");
                    }
                    let mut fb = self.follow_bone;
                    if ui.checkbox(&mut fb, RichText::new("bone").size(11.0)).on_hover_text("The view's centre follows the bone you selected last").on_disabled_hover_text(why).changed() {
                        act = Some("bone");
                    }
                });
            });
        });
        match act {
            Some("fold") => self.view_panel_open = !self.view_panel_open,
            Some("camera") => self.view_to_camera(),
            Some("track") => self.toggle_track(),
            Some("model") => {
                self.follow_anchor = FollowAnchor::default();
                toggle_follow(&mut self.follow_model, &mut self.follow_bone, true);
                self.set_status(if self.follow_model { "The view follows the model" } else { "The view stops following the model" });
            }
            Some("bone") => {
                self.follow_anchor = FollowAnchor::default();
                toggle_follow(&mut self.follow_model, &mut self.follow_bone, false);
                self.set_status(if self.follow_bone { "The view follows the selected bone" } else { "The view stops following the bone" });
            }
            Some(name) => {
                if let Ok(p) = parse(name) {
                    self.apply_view_preset(p);
                }
            }
            None => {}
        }
    }


    /// model / bone follow: after the scene updates, the view's target moves onto the followed
    /// bone (the angle and distance stay). Only while a model is selected on the Animation
    /// page; never keys the camera.
    pub fn apply_view_follow(&mut self) {
        if !(self.follow_model || self.follow_bone) {
            self.follow_anchor = FollowAnchor::default();
            return;
        }
        if !self.follow_available() {
            // paused: the view is following the camera keys (track on, or the camera with keys)
            self.follow_anchor.last = None;
            return;
        }
        let now = follow_point(&self.scene, self.anim_model(), self.sel_bone, self.follow_model, self.follow_bone);
        follow_step(&mut self.scene.camera.target, &mut self.follow_anchor, now);
    }

    /// model / bone follow works on the Animation page while the view isn't following the
    /// camera keys (track on, or the camera selected with camera keys): then they're greyed.
    pub fn follow_available(&self) -> bool {
        let follows_keys = self.scene.camera_follows_motion && !self.scene.camera_motion.camera.is_empty() && !self.scene.view_free;
        !self.home && self.ws == crate::app::Workspace::Animation && !follows_keys
    }

    /// A view button, shortcut or AI call: look from a side.
    pub fn apply_view_preset(&mut self, p: ViewPreset) {
        self.scene.set_view(p);
        let note = if self.scene.camera_edited { " · the camera's keys are unchanged" } else { "" };
        self.set_status(format!("View: {}{note}", p.name()));
    }

    /// The camera button: the view goes to the animation camera at the playhead.
    pub fn view_to_camera(&mut self) {
        if self.scene.view_from_camera_motion() {
            self.set_status(format!("View: the animation camera at frame {:.0}", self.scene.frame));
        } else {
            self.set_error("There is no camera motion to go to (load or key one first)");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::{CameraKey, Curve};

    fn cam() -> CameraState {
        CameraState { target: Vec3::new(1.5, 11.0, -2.0), rot: Vec3::new(0.3, -0.7, 0.2), distance: -37.0, fov: 25.0, ortho: true }
    }

    // If this fails, a view button looks from the wrong side (front shows the back, left shows
    // the right…), or moves the target, changes the distance or the perspective.
    #[test]
    fn every_preset_looks_from_its_side_and_keeps_target_and_distance() {
        for p in ViewPreset::ALL {
            let mut c = cam();
            turn(&mut c, p);
            let side = (c.eye() - c.target).normalize();
            assert!(side.is_finite(), "{}: broken numbers", p.name());
            assert!((side - p.side()).length() < 1e-5, "{}: the camera sits at {side:?}, expected {:?}", p.name(), p.side());
            assert_eq!(c.target, cam().target, "{}: the target stays", p.name());
            assert_eq!(c.distance, cam().distance, "{}: the distance stays", p.name());
            assert_eq!((c.fov, c.ortho), (25.0, true), "{}: the lens stays", p.name());
            assert!(c.view().is_finite(), "{}: the view has broken numbers", p.name());
        }
    }

    // If this fails, "front" no longer matches the view a model is first loaded with.
    #[test]
    fn front_is_the_view_a_model_loads_with() {
        assert_eq!(ViewPreset::Front.rot(), CameraState::default().rot);
    }

    // If this fails, pressing a view button changes the animation's camera keys (it must only
    // move the view, like a mouse orbit).
    #[test]
    fn a_preset_never_changes_camera_keys() {
        let mut scene = Scene::new();
        for (f, d) in [(0u32, -40.0f32), (30, -25.0)] {
            scene.camera_motion.set_camera_key(CameraKey { frame: f, target: Vec3::new(0.0, 10.0, 0.0), rot: Vec3::new(0.1, 0.4, 0.0), distance: d, fov: 30.0, ortho: false, curves: [Curve::LINEAR; 6] });
        }
        let before = serde_json::to_value(&scene.camera_motion).unwrap();
        for p in ViewPreset::ALL {
            scene.set_view(p);
            assert!(scene.camera_edited, "{}: like an orbit, the camera is 'moved, not keyed'", p.name());
        }
        assert_eq!(serde_json::to_value(&scene.camera_motion).unwrap(), before);
    }

    // If this fails, the camera button doesn't land on the animation camera at the playhead.
    #[test]
    fn camera_button_lands_on_the_camera_motion_at_the_playhead() {
        let mut scene = Scene::new();
        for (f, d, y) in [(0u32, -40.0f32, 0.0f32), (30, -20.0, 1.0)] {
            scene.camera_motion.set_camera_key(CameraKey { frame: f, target: Vec3::new(0.0, 10.0, 0.0), rot: Vec3::new(0.0, y, 0.0), distance: d, fov: 30.0, ortho: false, curves: [Curve::LINEAR; 6] });
        }
        scene.set_frame(15.0);
        scene.set_view(ViewPreset::Top);
        assert!(scene.view_from_camera_motion());
        let k = scene.camera_motion.eval_camera(15.0).unwrap();
        assert_eq!(scene.camera, CameraState::from_key(&k));
        assert!(!scene.camera_edited);
        assert!(!Scene::new().view_from_camera_motion(), "no camera motion: nothing to go to");
    }

    // If this fails, a view name from a script or the AI isn't understood, or a wrong one gives
    // a message a person can't act on.
    #[test]
    fn view_names_are_understood_and_a_wrong_one_explains() {
        for p in ViewPreset::ALL {
            assert_eq!(parse(p.name()), Ok(p));
            assert_eq!(parse(&p.name().to_uppercase()), Ok(p));
        }
        assert_eq!(parse("btm"), Ok(ViewPreset::Bottom));
        let e = parse("sideways").unwrap_err();
        assert!(e.contains("sideways") && e.contains("front") && e.contains("camera"), "{e}");
    }

    // If this fails, the game-style orbit limit (Preferences → Viewport) no longer stops at
    // the old ±88.8°.
    #[test]
    fn orbit_limit_on_stops_at_the_old_angle() {
        let mut x = 0.0;
        for _ in 0..100 {
            x = orbit_pitch(x, 0.05, true);
        }
        assert_eq!(x, PITCH_LIMIT);
        for _ in 0..200 {
            x = orbit_pitch(x, -0.05, true);
        }
        assert_eq!(x, -PITCH_LIMIT);
    }

    // If this fails, orbiting freely over the top (the default, like MMD) jumps, flips or
    // gives broken numbers: each small mouse step must move the camera a small step.
    #[test]
    fn orbit_limit_off_goes_over_the_top_and_back_smoothly() {
        let mut c = CameraState::default();
        let step = 0.02;
        for dir in [1.0f32, -1.0] {
            for _ in 0..800 {
                let before = c.eye();
                let up_before = c.rotation() * Vec3::Y;
                c.rot.x = orbit_pitch(c.rot.x, step * dir, false);
                assert!(c.rot.x.is_finite() && c.view().is_finite(), "broken numbers at {}", c.rot.x);
                let moved = c.eye().distance(before);
                let arc = c.distance.abs() * step;
                assert!(moved <= arc * 1.01, "the camera jumped: {moved} for a {arc} step");
                assert!((c.rotation() * Vec3::Y).angle_between(up_before) <= step * 1.01, "the view flipped");
                assert!(c.rot.x.abs() <= std::f32::consts::PI + 1e-6);
            }
        }
    }

    /// A scene with a camera motion that moves every frame.
    fn moving_camera() -> Scene {
        let mut scene = Scene::new();
        for (f, d, y) in [(0u32, -40.0f32, 0.0f32), (60, -20.0, 1.5)] {
            scene.camera_motion.set_camera_key(CameraKey { frame: f, target: Vec3::new(0.0, 10.0, 0.0), rot: Vec3::new(0.0, y, 0.0), distance: d, fov: 30.0, ortho: false, curves: [Curve::LINEAR; 6] });
        }
        scene
    }

    // If this fails, with track off and a model selected (free view, like MMD) the camera keys
    // still pull the view around while playing or scrubbing.
    #[test]
    fn free_view_is_not_moved_by_the_camera_keys() {
        let mut scene = moving_camera();
        scene.view_free = true;
        scene.set_view(ViewPreset::Left);
        let mine = scene.camera.clone();
        for f in [5.0, 20.0, 41.0, 59.0] {
            scene.set_frame(f);
            scene.evaluate();
            assert_eq!(scene.camera, mine, "frame {f}: the view stays where the person put it");
        }
    }

    // If this fails, with track on (or the camera selected) the view no longer follows the
    // camera keys, frame by frame.
    #[test]
    fn following_view_moves_with_the_camera_keys() {
        let mut scene = moving_camera();
        scene.view_free = false;
        for f in [5.0f32, 20.0, 41.0, 59.0] {
            scene.set_frame(f);
            scene.evaluate();
            assert_eq!(scene.camera, CameraState::from_key(&scene.camera_motion.eval_camera(f).unwrap()), "frame {f}");
        }
        // turning the free view off again goes back onto the keys at the next update
        scene.view_free = true;
        scene.set_view(ViewPreset::Top);
        scene.set_frame(30.0);
        scene.view_free = false;
        scene.evaluate();
        assert_eq!(scene.camera, CameraState::from_key(&scene.camera_motion.eval_camera(30.0).unwrap()));
    }

    /// The demo mannequin dancing (no third-party files).
    fn dancer() -> Scene {
        let mut scene = Scene::new();
        scene.models.clear();
        let i = scene.add_model(crate::demo::mannequin());
        scene.models[i].motion = crate::demo::dance();
        scene
    }

    // If this fails, "model" follow sits somewhere odd (the feet, the head, the world's
    // centre) instead of around the body's middle (halfway between head and ankles).
    #[test]
    fn model_follow_point_is_near_the_body_centre() {
        let mut scene = dancer();
        scene.set_frame(0.0);
        scene.evaluate();
        let m = &scene.models[0];
        let p = model_point(m).unwrap();
        let ys: Vec<f32> = (0..m.data.bones.len()).map(|b| m.bone_world(b).w_axis.y).collect();
        let (lo, hi) = (ys.iter().cloned().fold(f32::MAX, f32::min), ys.iter().cloned().fold(f32::MIN, f32::max));
        let h = (p.y - lo) / (hi - lo);
        assert!((0.25..=0.75).contains(&h), "at {:.0}% of the height (feet 0 %, head 100 %)", h * 100.0);
        let total: f32 = m.body_weights.iter().map(|w| w.1).sum();
        assert!((total - 1.0).abs() < 1e-4);
    }

    // If this fails, "model" follow shakes with the hair and skirt: only physics bones moving
    // must not move the point.
    #[test]
    fn model_follow_point_ignores_physics_bones() {
        let mut scene = dancer();
        scene.set_frame(10.0);
        scene.evaluate();
        let before = model_point(&scene.models[0]).unwrap();
        let m = &mut scene.models[0];
        let phys: Vec<usize> = (0..m.data.bones.len()).filter(|&i| m.physics_bones[i]).collect();
        assert!(!phys.is_empty(), "the mannequin has physics bones");
        assert!(m.body_weights.iter().all(|(b, _)| !m.physics_bones[*b]), "they carry no weight");
        let d = m.data.clone();
        for &b in &phys {
            m.skel.states[b].anim_rot = glam::Quat::from_rotation_z(1.2);
        }
        m.skel.update(&d, false);
        m.skel.update(&d, true);
        assert!(model_point(&scene.models[0]).unwrap().distance(before) < 1e-4, "the point stays");
    }

    /// The wrist bone of the demo mannequin.
    fn wrist(scene: &Scene) -> usize {
        scene.models[0].data.bones.iter().position(|b| b.name.contains("wrist") || b.name.contains("手首")).unwrap_or(3)
    }

    // If this fails, following a bone locks it to the centre of the screen: after the person
    // pans, the offset must stay the same while the dance plays (like MMD).
    #[test]
    fn follow_keeps_the_persons_pan_as_an_offset() {
        let mut scene = dancer();
        let w = wrist(&scene);
        let mut anchor = FollowAnchor::default();
        let (rot, dist) = (scene.camera.rot, scene.camera.distance);
        scene.set_frame(0.0);
        scene.evaluate();
        let first = follow_point(&scene, Some(0), Some(w), false, true);
        follow_step(&mut scene.camera.target, &mut anchor, first);
        let pan = Vec3::new(3.0, -1.5, 0.5);
        scene.camera.target += pan;
        for f in [6.0f32, 18.0, 31.0, 47.0] {
            scene.set_frame(f);
            scene.evaluate();
            let now = follow_point(&scene, Some(0), Some(w), false, true);
            follow_step(&mut scene.camera.target, &mut anchor, now);
            let off = scene.camera.target - now.unwrap().1;
            assert!((off - pan).length() < 1e-4, "frame {f}: offset {off:?}, expected {pan:?}");
            assert_eq!((scene.camera.rot, scene.camera.distance), (rot, dist), "the angle and distance stay");
        }
    }

    // If this fails, switching follow on doesn't bring the followed point to the view's
    // centre first (offset 0), or following something else doesn't move onto it.
    #[test]
    fn follow_starts_on_the_point_and_moves_onto_a_new_one() {
        let scene = dancer();
        let w = wrist(&scene);
        let mut target = Vec3::new(50.0, 50.0, 50.0);
        let mut anchor = FollowAnchor::default();
        let now = follow_point(&scene, Some(0), Some(w), false, true).unwrap();
        follow_step(&mut target, &mut anchor, Some(now));
        assert_eq!(target, now.1, "switching on: onto the point");
        target += Vec3::X;
        let other = follow_point(&scene, Some(0), Some(1), false, true).unwrap();
        follow_step(&mut target, &mut anchor, Some(other));
        assert_eq!(target, other.1, "another bone: onto its point");
    }

    // If this fails, following crashes, jumps or sends the view to the world's centre when the
    // followed model or bone is gone or nothing is selected, or jumps when it comes back.
    #[test]
    fn follow_with_nothing_to_follow_stays_and_comes_back_without_a_jump() {
        let mut scene = dancer();
        let w = wrist(&scene);
        assert_eq!(follow_point(&scene, None, None, true, true), None, "nothing selected");
        assert_eq!(follow_point(&scene, Some(7), Some(2), true, true), None, "the model was deleted");
        assert_eq!(follow_point(&scene, Some(0), Some(999), false, true), None, "the bone is gone");
        assert_eq!(follow_point(&scene, Some(0), None, false, true), None, "no bone selected");
        let mut anchor = FollowAnchor::default();
        let mut target = Vec3::ZERO;
        follow_step(&mut target, &mut anchor, follow_point(&scene, Some(0), Some(w), false, true));
        target += Vec3::new(2.0, 0.0, 0.0);
        let held = target;
        follow_step(&mut target, &mut anchor, None);
        assert_eq!(target, held, "nothing to follow: the view stays");
        scene.set_frame(30.0);
        scene.evaluate();
        follow_step(&mut target, &mut anchor, follow_point(&scene, Some(0), Some(w), false, true));
        assert_eq!(target, held, "the same bone comes back: no jump");
        assert!(target.is_finite());
        // and then it follows again: the next frame moves the view as far as the bone moves
        let p30 = follow_point(&scene, Some(0), Some(w), false, true).unwrap().1;
        scene.set_frame(31.0);
        scene.evaluate();
        let now = follow_point(&scene, Some(0), Some(w), false, true);
        let t0 = target;
        follow_step(&mut target, &mut anchor, now);
        assert!(((target - t0) - (now.unwrap().1 - p30)).length() < 1e-4, "and then follows again");
    }

    // If this fails, the AI / QA tool set_view doesn't give every view, or changes the camera
    // keys.
    #[test]
    fn set_view_tool_gives_every_view() {
        let mut scene = moving_camera();
        let keys = serde_json::to_value(&scene.camera_motion).unwrap();
        let mut flags = ViewFlags::default();
        for p in ViewPreset::ALL {
            let out = set_view_cmd(&mut scene, &mut flags, &serde_json::json!({"view": p.name()})).expect("works");
            assert_eq!(out["view"], p.name());
            assert_eq!(scene.camera.rot, p.rot());
        }
        set_view_cmd(&mut scene, &mut flags, &serde_json::json!({"view": "btm"})).unwrap();
        assert_eq!(scene.camera.rot, ViewPreset::Bottom.rot());
        scene.set_frame(20.0);
        set_view_cmd(&mut scene, &mut flags, &serde_json::json!({"view": "camera"})).unwrap();
        assert_eq!(scene.camera, CameraState::from_key(&scene.camera_motion.eval_camera(20.0).unwrap()));
        assert_eq!(serde_json::to_value(&scene.camera_motion).unwrap(), keys, "the camera keys never change");
    }

    // If this fails, a wrong view name (or a camera view with no camera motion) from the AI
    // or a script gives a confusing answer instead of saying what to use.
    #[test]
    fn set_view_tool_explains_mistakes() {
        let mut flags = ViewFlags::default();
        let e = set_view_cmd(&mut moving_camera(), &mut flags, &serde_json::json!({"view": "upside"})).unwrap_err();
        assert!(e.contains("upside") && e.contains("front") && e.contains("camera"), "{e}");
        let e = set_view_cmd(&mut Scene::new(), &mut flags, &serde_json::json!({"view": "camera"})).unwrap_err();
        assert!(e.contains("no camera motion"), "{e}");
        let e = set_view_cmd(&mut Scene::new(), &mut flags, &serde_json::json!({"track": "yes"})).unwrap_err();
        assert!(e.contains("true or false"), "{e}");
    }

    // If this fails, the tool doesn't switch track, model follow or bone follow.
    #[test]
    fn set_view_tool_sets_track_and_follow() {
        let mut flags = ViewFlags::default();
        let mut scene = Scene::new();
        let out = set_view_cmd(&mut scene, &mut flags, &serde_json::json!({"track": true, "follow_model": true})).unwrap();
        assert_eq!(flags, ViewFlags { track: true, follow_model: true, follow_bone: false });
        assert_eq!(out["view"], serde_json::Value::Null, "no view given: the direction stays");
        set_view_cmd(&mut scene, &mut flags, &serde_json::json!({"follow_bone": true})).unwrap();
        assert_eq!(flags, ViewFlags { track: true, follow_model: false, follow_bone: true }, "one at a time: bone on turns model off");
        set_view_cmd(&mut scene, &mut flags, &serde_json::json!({"track": false})).unwrap();
        assert_eq!(flags, ViewFlags { track: false, follow_model: false, follow_bone: true }, "only what's given changes");
    }

    // If this fails, model and bone follow can both be on at once (in the panel or through
    // the AI tool); only one may be on, and asking for both says so.
    #[test]
    fn model_and_bone_follow_are_one_at_a_time() {
        let (mut fm, mut fb) = (false, false);
        toggle_follow(&mut fm, &mut fb, true);
        assert_eq!((fm, fb), (true, false));
        toggle_follow(&mut fm, &mut fb, false);
        assert_eq!((fm, fb), (false, true), "ticking bone unticks model");
        toggle_follow(&mut fm, &mut fb, false);
        assert_eq!((fm, fb), (false, false), "both off is fine");
        let mut flags = ViewFlags::default();
        let e = set_view_cmd(&mut Scene::new(), &mut flags, &serde_json::json!({"follow_model": true, "follow_bone": true})).unwrap_err();
        assert!(e.contains("not both"), "{e}");
        assert_eq!(flags, ViewFlags::default(), "nothing changed");
    }

    // If this fails, "model" follow moves when only the arms move (raising the arms must not
    // move the view).
    #[test]
    fn model_follow_point_ignores_the_arms() {
        let mut scene = dancer();
        scene.set_frame(0.0);
        scene.evaluate();
        let before = model_point(&scene.models[0]).unwrap();
        let m = &mut scene.models[0];
        let arms: Vec<usize> = (0..m.data.bones.len()).filter(|&i| m.data.bones[i].name.starts_with("arm") || m.data.bones[i].name.starts_with("shoulder")).collect();
        assert!(!arms.is_empty());
        let d = m.data.clone();
        for &b in &arms {
            m.skel.states[b].anim_rot = glam::Quat::from_rotation_z(1.4);
        }
        m.skel.update(&d, false);
        m.skel.update(&d, true);
        assert!(model_point(&scene.models[0]).unwrap().distance(before) < 1e-4);
    }

    // If this fails, a model without the standard head / ankle bones has no "model" follow
    // point (it must fall back to its bones averaged by how much body they move).
    #[test]
    fn model_follow_point_without_standard_names_still_works() {
        let mut d = crate::demo::mannequin();
        for b in &mut d.bones {
            b.name = format!("x{}", b.name);
        }
        let m = crate::scene::ModelInstance::new(1, d);
        let p = model_point(&m).expect("a point");
        assert!(p.is_finite());
    }
}
