//! Timeline: transport controls, dope sheet with keyframe selection/moving, audio waveform.

use crate::app::App;
use crate::motion::{Curve, TrackId};
use crate::ui::theme;
use egui::{pos2, vec2, Color32, Rect, RichText, Sense, Stroke};

/// Key frames of timeline rows, kept between frames and built again only when what they come
/// from changes (dense motions have a key on every frame of hundreds of tracks).
#[derive(Default)]
pub struct KeyCache {
    /// row key → (what it was built from, sorted frames without repeats)
    rows: std::collections::HashMap<u64, (u64, Vec<u32>)>,
}

impl KeyCache {
    /// The frames for `key`, built by `build` unless `sig` says the stored ones are current.
    fn get(&mut self, key: u64, sig: u64, build: impl FnOnce() -> Vec<u32>) -> &[u32] {
        if self.rows.len() > 4096 {
            self.rows.clear();
        }
        let e = self.rows.entry(key).or_insert_with(|| (sig.wrapping_add(1), Vec::new()));
        if e.0 != sig {
            *e = (sig, build());
        }
        &e.1
    }
}

fn hash_of(v: impl std::hash::Hash) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

/// How many keys a track has and its first and last frame: with the edit counter, enough to
/// tell that a cached list of frames is out of date.
fn track_shape(mo: &crate::motion::Motion, t: &TrackId) -> (usize, u32, u32) {
    fn s<T>(v: &[T], f: impl Fn(&T) -> u32) -> (usize, u32, u32) {
        (v.len(), v.first().map(&f).unwrap_or(0), v.last().map(&f).unwrap_or(0))
    }
    match t {
        TrackId::Bone(n) => mo.bones.get(n).map(|v| s(v, |k| k.frame)).unwrap_or_default(),
        TrackId::Morph(n) => mo.morphs.get(n).map(|v| s(v, |k| k.frame)).unwrap_or_default(),
        TrackId::Camera => s(&mo.camera, |k| k.frame),
        TrackId::Light => s(&mo.light, |k| k.frame),
        TrackId::Shadow => s(&mo.shadow, |k| k.frame),
        TrackId::Attach(..) | TrackId::Prop(_) | TrackId::FxParam(..) | TrackId::LightParam(..) => (0, 0, 0),
    }
}

/// Every frame in `lists` once, sorted (a bit per frame when the frames are not too far out).
fn union_frames<'a>(lists: impl Iterator<Item = &'a [u32]> + Clone) -> Vec<u32> {
    let max = lists.clone().filter_map(|l| l.last()).max().copied();
    let Some(max) = max else { return Vec::new() };
    if max < 4_000_000 {
        let mut bits = vec![0u64; max as usize / 64 + 1];
        for l in lists {
            for &f in l {
                bits[f as usize / 64] |= 1 << (f % 64);
            }
        }
        let mut out = Vec::new();
        for (w, &b) in bits.iter().enumerate() {
            let mut b = b;
            while b != 0 {
                let i = b.trailing_zeros();
                out.push(w as u32 * 64 + i);
                b &= b - 1;
            }
        }
        out
    } else {
        let mut v: Vec<u32> = lists.flat_map(|l| l.iter().copied()).collect();
        v.sort_unstable();
        v.dedup();
        v
    }
}

/// Is a key at frame `f` on one of a row's tracks selected? `row_sel` holds, for the row's
/// tracks that have selected keys, (track, its selected keys as (frame, index in `keys`) sorted).
fn sel_at(row_sel: &[(&TrackId, &[(u32, usize)])], keys: &[(TrackId, u32)], f: u32) -> bool {
    row_sel.iter().any(|(t, v)| {
        let s = v.partition_point(|e| e.0 < f);
        v[s..].iter().take_while(|e| e.0 == f).any(|e| keys.get(e.1).is_some_and(|k| &k.0 == *t))
    })
}

/// Where a box drag over the keys began, in timeline terms (a frame, and how far down the list
/// of rows), so the start stays put while the rows or the frames scroll under the mouse.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxAnchor {
    pub frame: f32,
    pub depth: f32,
}

/// The rows area's screen position: x = `keys_left` + (frame − `scroll`) × `ppf`, and the first
/// row's top edge at `top` (above the visible area once the rows are scrolled down).
#[derive(Clone, Copy, Debug)]
struct RowsView {
    keys_left: f32,
    scroll: f32,
    ppf: f32,
    top: f32,
}

impl RowsView {
    fn anchor(&self, p: egui::Pos2) -> BoxAnchor {
        BoxAnchor { frame: self.scroll + (p.x - self.keys_left) / self.ppf, depth: p.y - self.top }
    }
    fn screen(&self, a: BoxAnchor) -> egui::Pos2 {
        pos2(self.keys_left + (a.frame - self.scroll) * self.ppf, self.top + a.depth)
    }
}

/// The rows a box from depth `d0` to `d1` touches, when row `i` covers `i × pitch` to
/// `i × pitch + row_h` (a box only grazing the gap between two rows touches neither).
fn rows_in_box(d0: f32, d1: f32, pitch: f32, row_h: f32, n: usize) -> std::ops::Range<usize> {
    let (lo, hi) = (d0.min(d1), d0.max(d1));
    let first = (((lo - row_h) / pitch).floor() + 1.0).max(0.0) as usize;
    let end = ((hi / pitch).ceil().max(0.0) as usize).min(n);
    first.min(end)..end
}

/// The keys of the rows `rows` (each row's tracks: a group row lists its children's) from frame
/// `a` to `b`, each once. `frames_in(track, from, to)` gives a track's key frames in [from, to].
fn keys_in_box(rows: &[&[TrackId]], a: f32, b: f32, mut frames_in: impl FnMut(&TrackId, u32, u32) -> Vec<u32>) -> Vec<(TrackId, u32)> {
    let (lo, hi) = (a.min(b), a.max(b));
    if hi < 0.0 {
        return Vec::new();
    }
    let (from, to) = (lo.max(0.0).ceil() as u32, hi.floor() as u32);
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for t in rows.iter().flat_map(|r| r.iter()) {
        if from > to || !seen.insert(t) {
            continue;
        }
        out.extend(frames_in(t, from, to).into_iter().map(|f| (t.clone(), f)));
    }
    out
}

/// How far from an edge of the keys area a box drag starts scrolling, in points.
const EDGE: f32 = 24.0;

/// How much a box drag at `mp` scrolls the keys area `area` this frame (`dt` seconds), in
/// points: right / down positive. Nothing in the middle; from `EDGE` inside an edge it speeds up
/// to 20 points a frame at 60 fps when `EDGE` or more past it.
fn edge_scroll(area: Rect, mp: egui::Pos2, dt: f32) -> (f32, f32) {
    let speed = |inside_lo: f32, inside_hi: f32| -> f32 {
        let lo = (inside_lo / EDGE).clamp(0.0, 2.0);
        let hi = (inside_hi / EDGE).clamp(0.0, 2.0);
        (hi - lo) * 600.0 * dt
    };
    // how far into the edge band (or past the edge) the mouse is on each side
    let dx = speed(area.left() + EDGE - mp.x, mp.x - (area.right() - EDGE));
    let dy = speed(area.top() + EDGE - mp.y, mp.y - (area.bottom() - EDGE));
    (dx, dy)
}

/// What a box drag does with the keys it covers: no key held replaces the selection, Shift
/// adds them, Ctrl (Cmd on a Mac) takes them out.
#[derive(Clone, Copy, Debug, PartialEq)]
enum BoxMode {
    Replace,
    Add,
    Remove,
}

impl BoxMode {
    fn of(m: egui::Modifiers) -> Self {
        if m.command {
            BoxMode::Remove
        } else if m.shift {
            BoxMode::Add
        } else {
            BoxMode::Replace
        }
    }
}

/// The selection after a box drag over the keys `picked`.
fn box_selection(sel: &[(TrackId, u32)], picked: Vec<(TrackId, u32)>, mode: BoxMode) -> Vec<(TrackId, u32)> {
    match mode {
        BoxMode::Replace => picked,
        BoxMode::Add => {
            let had: std::collections::HashSet<_> = sel.iter().collect();
            let new: Vec<_> = picked.into_iter().filter(|k| !had.contains(k)).collect();
            sel.iter().cloned().chain(new).collect()
        }
        BoxMode::Remove => {
            let out: std::collections::HashSet<_> = picked.into_iter().collect();
            sel.iter().filter(|k| !out.contains(*k)).cloned().collect()
        }
    }
}

/// A row's key diamonds as two meshes: the dark outlines, then the fills over them (one shape
/// each instead of one per key). Edges get a one-pixel soft rim, like egui's own shapes.
struct Diamonds {
    edge: egui::Mesh,
    fill: egui::Mesh,
    /// half a pixel across a 45° edge, in points
    feather: f32,
}

impl Diamonds {
    fn new(pixels_per_point: f32) -> Self {
        Self { edge: egui::Mesh::default(), fill: egui::Mesh::default(), feather: std::f32::consts::FRAC_1_SQRT_2 / pixels_per_point.max(0.1) }
    }

    fn add_to(mesh: &mut egui::Mesh, c: egui::Pos2, r: f32, col: Color32, feather: f32) {
        let base = mesh.vertices.len() as u32;
        let dirs = [vec2(0.0, -1.0), vec2(1.0, 0.0), vec2(0.0, 1.0), vec2(-1.0, 0.0)];
        let ri = (r - feather).max(0.0);
        let ro = r + feather;
        for d in dirs {
            mesh.colored_vertex(c + d * ri, col);
        }
        for d in dirs {
            mesh.colored_vertex(c + d * ro, Color32::TRANSPARENT);
        }
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);
        for i in 0..4 {
            let j = (i + 1) % 4;
            mesh.add_triangle(base + i, base + j, base + 4 + i);
            mesh.add_triangle(base + j, base + 4 + j, base + 4 + i);
        }
    }

    /// A diamond of radius `s` filled with `col`, with a 1-point dark outline (as the shapes had).
    fn add(&mut self, c: egui::Pos2, s: f32, col: Color32) {
        let half = std::f32::consts::FRAC_1_SQRT_2 * 0.5;
        Self::add_to(&mut self.edge, c, s + half, theme::KEY_EDGE, self.feather);
        Self::add_to(&mut self.fill, c, s - half, col, self.feather);
    }

    /// A diamond with no outline.
    fn add_plain(&mut self, c: egui::Pos2, s: f32, col: Color32) {
        Self::add_to(&mut self.fill, c, s, col, self.feather);
    }

    fn paint(self, p: &egui::Painter) {
        if !self.edge.is_empty() {
            p.add(egui::Shape::mesh(self.edge));
        }
        if !self.fill.is_empty() {
            p.add(egui::Shape::mesh(self.fill));
        }
    }
}

const LABEL_W: f32 = 244.0;
const ROW_H: f32 = 22.0;
/// Height of the marker strip at the top of the ruler.
const LANE_H: f32 = 14.0;

/// The timeline group of bones in none of the model's display groups.
const OTHER_BONES: &str = "Other bones";

enum Row {
    /// A folding header. `key` names it for Show → always show / hide; `model` marks a folded
    /// summary of a model that isn't selected (its keys all in one row; click to select it).
    Group { id: String, key: String, label: String, tracks: Vec<TrackId>, model: Option<usize> },
    Track { id: TrackId, label: String },
}

/// A row's tracks (a group row: all its children's, folded or not).
fn row_tracks(row: &Row) -> &[TrackId] {
    match row {
        Row::Group { tracks, .. } => tracks,
        Row::Track { id, .. } => std::slice::from_ref(id),
    }
}

/// "1 key selected" / "2 keys selected".
fn keys_selected(n: usize) -> String {
    format!("{n} {} selected", if n == 1 { "key" } else { "keys" })
}

/// What the timeline's right-click menu asked for (applied after the rows are drawn).
enum MenuAct {
    Copy,
    Paste(bool),
    Delete,
    Curve(&'static str, Curve),
    /// One camera channel (0 X … 5 FOV) of the selected camera keys.
    CameraCurve(usize, &'static str, Curve),
    SelectTrack(Vec<TrackId>),
    SelectFrame(u32),
    /// (layer, keep a copy in this layer)
    ToLayer(usize, bool),
    /// How the selected effect and light keys go on to their next key.
    Interp(crate::paramkeys::Interp),
}

impl App {
    /// Set the interpolation curve of every selected key that has one (bone and camera keys).
    fn set_selected_keys_curve(&mut self, name: &str, c: Curve) {
        if self.sel_keys.is_empty() {
            return;
        }
        self.checkpoint();
        let mut n = 0;
        for (t, f) in self.sel_keys.clone() {
            match &t {
                TrackId::Bone(b) => {
                    if let Some(k) = self.scene.selected.and_then(|mi| self.scene.models[mi].motion.bones.get_mut(b)).and_then(|v| v.iter_mut().find(|k| k.frame == f)) {
                        k.curves = [c; 4];
                        n += 1;
                    }
                }
                TrackId::Camera => {
                    if let Some(k) = self.scene.camera_motion.camera.iter_mut().find(|k| k.frame == f) {
                        k.curves = [c; 6];
                        n += 1;
                    }
                }
                _ => {}
            }
        }
        if n == 0 {
            self.set_status("Expression and light keys have no curve; nothing changed");
        } else {
            self.set_status(format!("Curve “{name}” set on {n} key(s)"));
        }
    }

    fn timeline_menu(&mut self, ui: &mut egui::Ui, act: &mut Option<MenuAct>) {
        if let Some((key, label)) = self.tl.ctx_group.clone() {
            let always = self.tl.always_groups.contains(&key);
            if ui.add(egui::Button::selectable(always, "Always show this")).on_hover_text(format!("Show “{label}” whatever Show's mode says")).clicked() {
                if always {
                    self.tl.always_groups.remove(&key);
                } else {
                    self.tl.always_groups.insert(key.clone());
                    self.tl.hidden_groups.remove(&key);
                }
                ui.close();
            }
            if theme::button(ui, "Hide this").on_hover_text(format!("Hide “{label}” (Show lists it to bring it back)")).clicked() {
                self.tl.hidden_groups.insert(key.clone());
                self.tl.always_groups.remove(&key);
                self.set_status(format!("Hid “{label}” · Show → Set by hand brings it back"));
                ui.close();
            }
            return;
        }
        let Some((tracks, frame)) = self.tl.ctx_target.clone() else {
            ui.close();
            return;
        };
        let has_sel = !self.sel_keys.is_empty();
        let can_paste = !self.key_clip.is_empty();
        ui.label(RichText::new(keys_selected(self.sel_keys.len())).size(theme::TEXT_SM).color(theme::TEXT_DIM));
        if ui.add_enabled(has_sel, egui::Button::new("Copy").min_size(theme::BUTTON_MIN).shortcut_text("Ctrl+C")).on_hover_text("Copy the selected keys · Ctrl+C").clicked() {
            *act = Some(MenuAct::Copy);
        }
        let cur = self.scene.frame.round() as u32;
        if ui.add_enabled(can_paste, egui::Button::new("Paste at playhead").min_size(theme::BUTTON_MIN).shortcut_text("Ctrl+V")).on_hover_text(format!("Paste the copied keys at frame {cur} · Ctrl+V")).clicked() {
            *act = Some(MenuAct::Paste(false));
        }
        if ui.add_enabled(can_paste, egui::Button::new("Paste mirrored").min_size(theme::BUTTON_MIN).shortcut_text("Ctrl+Shift+V")).on_hover_text("Paste with left and right swapped · Ctrl+Shift+V").clicked() {
            *act = Some(MenuAct::Paste(true));
        }
        if ui.add_enabled(has_sel, egui::Button::new("Delete").min_size(theme::BUTTON_MIN).shortcut_text("Del")).on_hover_text("Delete the selected keys · Del").clicked() {
            *act = Some(MenuAct::Delete);
        }
        // keys of the active layer to another layer of the selected model
        let layer_names: Vec<(usize, String)> = self.scene.selected.and_then(|mi| self.scene.models.get(mi)).filter(|m| m.layered()).map(|m| m.layers.iter().enumerate().filter(|(i, _)| *i != m.active_layer).map(|(i, l)| (i, l.name.clone())).collect()).unwrap_or_default();
        let model_keys = self.sel_keys.iter().any(|k| matches!(k.0, TrackId::Bone(_) | TrackId::Morph(_)));
        if !layer_names.is_empty() {
            ui.add_enabled_ui(has_sel && model_keys, |ui| {
                ui.menu_button("Move to layer", |ui| {
                    for (i, n) in &layer_names {
                        if ui.button(n).clicked() {
                            *act = Some(MenuAct::ToLayer(*i, false));
                            ui.close();
                        }
                    }
                })
                .response
                .on_hover_text("Move the selected keys to another layer, as they are");
                ui.menu_button("Copy to layer", |ui| {
                    for (i, n) in &layer_names {
                        if ui.button(n).clicked() {
                            *act = Some(MenuAct::ToLayer(*i, true));
                            ui.close();
                        }
                    }
                })
                .response
                .on_hover_text("Copy the selected keys to another layer, as they are");
            });
        }
        ui.add_enabled_ui(has_sel, |ui| {
            ui.menu_button("Set curve", |ui| {
                ui.set_min_width(170.0);
                for (n, c) in Curve::presets() {
                    let clicked = crate::ui::anim::curve_choice(ui, c, false, n).on_hover_text(format!("Give the selected keys the “{n}” curve")).clicked();
                    if clicked {
                        *act = Some(MenuAct::Curve(n, c));
                        ui.close();
                    }
                }
            })
            .response
            .on_hover_text("Interpolation curve of the selected bone and camera keys, all channels");
            // camera keys: one channel at a time, on many keys at once
            let cam = self.sel_keys.iter().any(|k| k.0 == TrackId::Camera);
            if cam {
                ui.menu_button("Set curve for…", |ui| {
                    for (ch, cn) in crate::ui::anim::CAMERA_CHANNELS.iter().enumerate() {
                        ui.menu_button(*cn, |ui| {
                            ui.set_min_width(170.0);
                            for (n, c) in Curve::presets() {
                                if crate::ui::anim::curve_choice(ui, c, false, n).on_hover_text(format!("Give the {cn} channel of the selected camera keys the “{n}” curve")).clicked() {
                                    *act = Some(MenuAct::CameraCurve(ch, n, c));
                                    ui.close();
                                }
                            }
                        });
                    }
                })
                .response
                .on_hover_text("Set one channel's curve on the selected camera keys");
            }
        });
        // effect and light keys: Linear / Ease / Step
        if self.sel_keys.iter().any(|k| crate::ui::paramtracks::param_of(&k.0).is_some()) {
            let cur = self.selected_param_interp();
            ui.menu_button("Interpolation", |ui| {
                for ip in crate::paramkeys::Interp::ALL {
                    if ui.radio(cur == Some(ip), ip.label()).clicked() {
                        *act = Some(MenuAct::Interp(ip));
                        ui.close();
                    }
                }
            })
            .response
            .on_hover_text("How the selected effect and light keys go on to the next key: Linear, Ease (slow in and out) or Step (hold, then jump — for blinking)");
        }
        ui.separator();
        let what = if tracks.len() == 1 { "this track" } else { "this group" };
        if theme::button(ui, format!("Select all keys on {what}")).on_hover_text("Every key in this row · A selects all bones").clicked() {
            *act = Some(MenuAct::SelectTrack(tracks));
        }
        if theme::button(ui, format!("Select all keys at frame {frame}")).on_hover_text("Every track's key at this frame").clicked() {
            *act = Some(MenuAct::SelectFrame(frame));
        }
    }

    fn track_frames(&self, t: &TrackId) -> Vec<u32> {
        match t {
            TrackId::Camera | TrackId::Light | TrackId::Shadow => self.scene.camera_motion.track_frames(t),
            TrackId::Attach(..) | TrackId::Prop(_) => self.scene.obj_track_frames(t),
            TrackId::FxParam(..) | TrackId::LightParam(..) => self.param_track_frames(t),
            _ => self.scene.selected.and_then(|mi| self.scene.models.get(mi)).map(|m| m.motion.track_frames(t)).unwrap_or_default(),
        }
    }

    /// Key frames of a track that fall inside [from, to] (binary search).
    fn track_frames_in(&self, t: &TrackId, from: u32, to: u32) -> Vec<u32> {
        let mut v = Vec::new();
        self.track_frames_into(t, from, to, &mut v);
        v
    }

    /// Add a track's key frames inside [from, to] to `out`, read straight from the keys.
    fn track_frames_into(&self, t: &TrackId, from: u32, to: u32, out: &mut Vec<u32>) {
        match t {
            TrackId::Attach(..) | TrackId::Prop(_) => out.extend(self.scene.obj_track_frames(t).into_iter().filter(|f| *f >= from && *f <= to)),
            TrackId::FxParam(..) | TrackId::LightParam(..) => {
                if let Some(v) = self.param_track_keys(t) {
                    let a = v.partition_point(|k| k.frame < from);
                    out.extend(v[a..].iter().map(|k| k.frame).take_while(|f| *f <= to));
                }
            }
            _ => {
                if let Some(mo) = self.track_motion(t) {
                    out.extend(mo.key_frames(t).within(from, to).iter());
                }
            }
        }
    }

    /// Is a group folded? With nothing selected Camera & light starts folded (a click opens it).
    fn is_folded(&self, id: &str) -> bool {
        let nothing = self.tl_model().is_none() && !self.sel_camera;
        self.tl.collapsed.contains(id) != (nothing && id == "stage")
    }

    /// Does a track pass Show → Tracks?
    fn track_passes(&self, keyed: bool, selected: bool) -> bool {
        use crate::app::TrackFilter::*;
        match self.tl.tracks {
            All => true,
            Keyed => keyed,
            Selected => selected,
            KeyedSelected => keyed || selected,
        }
    }

    /// The selected model whose tracks the timeline shows (not a prop, not with the camera or
    /// song selected).
    pub fn tl_model(&self) -> Option<usize> {
        self.scene.selected.filter(|&i| i < self.scene.models.len() && !self.scene.models[i].is_accessory() && !self.sel_camera && !self.sel_audio)
    }

    /// Something with keys is hidden by Show (for the dot on its icon).
    fn show_hides_something(&self, rows: &[Row]) -> bool {
        let shown = |k: &str| rows.iter().any(|r| matches!(r, Row::Group { key, .. } if key == k || key.starts_with(&format!("{k}/"))));
        let cm = &self.scene.camera_motion;
        if (!cm.camera.is_empty() || !cm.light.is_empty() || !cm.shadow.is_empty()) && !shown("stage") {
            return true;
        }
        if self.scene.audio.is_some() && !self.tl.show_audio {
            return true;
        }
        if !self.tl.show_morphs && self.tl_model().is_some_and(|mi| self.scene.models[mi].motion.morphs.values().any(|v| !v.is_empty())) {
            return true;
        }
        self.scene.models.iter().filter(|m| !m.is_accessory() && m.key_count_all() > 0).any(|m| !shown(&format!("m:{}", m.name())))
    }

    /// The bone and other tracks the timeline lists now (for tests).
    #[cfg(test)]
    pub(crate) fn timeline_tracks(&self) -> Vec<TrackId> {
        self.shown_rows().into_iter().filter_map(|r| if let Row::Track { id, .. } = r { Some(id) } else { None }).collect()
    }

    /// The rows the timeline shows now (the short timeline has fewer).
    fn shown_rows(&self) -> Vec<Row> {
        if self.tl_state() == crate::ui::shell::TlView::Short {
            self.short_rows()
        } else {
            self.build_rows()
        }
    }

    /// The short timeline's rows: the camera, then every keyed light or effect setting, flat.
    fn short_rows(&self) -> Vec<Row> {
        let cm = &self.scene.camera_motion;
        let mut rows = vec![Row::Track { id: TrackId::Camera, label: "Camera".into() }];
        if !cm.light.is_empty() {
            rows.push(Row::Track { id: TrackId::Light, label: "Light".into() });
        }
        if !cm.shadow.is_empty() {
            rows.push(Row::Track { id: TrackId::Shadow, label: "Self shadow".into() });
        }
        let (fx, lights) = self.param_rows();
        for t in fx.into_iter().chain(lights) {
            let label = self.param_track_label(&t);
            rows.push(Row::Track { id: t, label });
        }
        rows
    }

    fn build_rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        let everything = self.tl.show_mode == crate::app::ShowMode::Everything;
        let sel_model = self.tl_model();
        let nothing = sel_model.is_none() && !self.sel_camera;
        let hidden = |k: &str| self.tl.hidden_groups.contains(k);
        let always = |k: &str| self.tl.always_groups.contains(k);
        let folded = |id: &str| self.is_folded(id);
        // Camera & light
        let cm = &self.scene.camera_motion;
        let cam_on = !hidden("stage") && (everything || self.sel_camera || nothing || self.tl.always_camera || always("stage"));
        if cam_on {
            let stage: Vec<(TrackId, &str)> = [(TrackId::Camera, "Camera", !cm.camera.is_empty()), (TrackId::Light, "Light", !cm.light.is_empty()), (TrackId::Shadow, "Self shadow", !cm.shadow.is_empty())]
                .into_iter()
                .filter(|(_, _, keyed)| self.track_passes(*keyed, self.sel_camera))
                .map(|(t, l, _)| (t, l))
                .collect();
            let cam_id = "stage".to_string();
            if !stage.is_empty() {
                rows.push(Row::Group { id: cam_id.clone(), key: cam_id.clone(), label: "Camera & light".into(), tracks: stage.iter().map(|t| t.0.clone()).collect(), model: None });
                if !folded(&cam_id) {
                    for (t, l) in stage {
                        rows.push(Row::Track { id: t, label: l.into() });
                    }
                }
            }
        }
        // keyed effect and light settings: shown whenever there are keys (unless hidden)
        let (fx, lights) = self.param_rows();
        for (gid, label, tracks) in [("effects", "Effects", fx), ("lights", "Lights", lights)] {
            if tracks.is_empty() || hidden(gid) {
                continue;
            }
            rows.push(Row::Group { id: gid.into(), key: gid.into(), label: label.into(), tracks: tracks.clone(), model: None });
            if !self.tl.collapsed.contains(gid) {
                for t in tracks {
                    let label = self.param_track_label(&t);
                    rows.push(Row::Track { id: t, label });
                }
            }
        }
        for (mi, m) in self.scene.models.iter().enumerate().filter(|(_, m)| !m.is_accessory()) {
            let mkey = format!("m:{}", m.name());
            if hidden(&mkey) {
                continue;
            }
            if Some(mi) != sel_model {
                // other models: one folded row each
                if everything || nothing || always(&mkey) {
                    let id = format!("model/{}", m.id);
                    rows.push(Row::Group { id, key: mkey, label: m.name().to_string(), tracks: Vec::new(), model: Some(mi) });
                }
                continue;
            }
            // the display groups' bones, then a last "Other bones" group for bones in none of
            // them (Enter keys those too; without it their keys never showed)
            let grouped = m.data.bones_in_groups();
            let other: Vec<usize> = (0..m.data.bones.len()).filter(|&i| !grouped[i]).collect();
            let groups = m.data.frames.iter().enumerate().map(|(fi, fr)| {
                // expressions get their own groups below
                let bones: Vec<usize> = fr.items.iter().filter(|(is_morph, i)| !is_morph && *i >= 0).map(|&(_, i)| i as usize).collect();
                (fi.to_string(), fr.name.as_str(), bones)
            });
            for (gsuffix, gname, bones) in groups.chain(std::iter::once(("other".to_string(), OTHER_BONES, other))) {
                let gkey = format!("{mkey}/{gname}");
                if hidden(&gkey) {
                    continue;
                }
                let tracks: Vec<(TrackId, String)> = bones
                    .into_iter()
                    .filter_map(|i| {
                        let b = m.data.bones.get(i)?;
                        let keyed = if self.tl.show_other_layers { m.bone_keyed_any(&b.name) } else { m.motion.bones.get(&b.name).is_some_and(|v| !v.is_empty()) };
                        if !self.scene.stage.show_physics_bones && m.physics_bones.get(i).copied().unwrap_or(false) && !m.motion.bones.contains_key(&b.name) {
                            return None;
                        }
                        let revealed = self.tl.reveal.is_some_and(|r| r.0 == m.id && r.1 == i) && self.is_bone_selected(mi, i);
                        if !always(&gkey) && !revealed && !self.track_passes(keyed, self.is_bone_selected(mi, i)) {
                            return None;
                        }
                        Some((TrackId::Bone(b.name.clone()), b.name.clone()))
                    })
                    .collect();
                if tracks.is_empty() {
                    continue;
                }
                let gid = format!("{}/{gsuffix}", m.id);
                rows.push(Row::Group { id: gid.clone(), key: gkey, label: gname.to_string(), tracks: tracks.iter().map(|t| t.0.clone()).collect(), model: None });
                if !self.tl.collapsed.contains(&gid) {
                    for (t, l) in tracks {
                        rows.push(Row::Track { id: t, label: l });
                    }
                }
            }
            if self.tl.show_morphs {
                self.morph_rows(&mut rows, mi);
            }
            // its attach keys, under it
            self.attach_rows(&mut rows, mi);
        }
        // a selected prop: its placement keys and attach keys
        if let Some(pi) = self.scene.selected.filter(|&i| i < self.scene.models.len() && self.scene.models[i].is_accessory() && !self.sel_camera && !self.sel_audio) {
            let m = &self.scene.models[pi];
            let key = format!("p:{}", m.name());
            if !hidden(&key) {
                let gid = format!("prop/{}", m.id);
                let mut tracks = vec![TrackId::Prop(m.id)];
                tracks.extend(m.attach_tracks.iter().map(|t| TrackId::Attach(m.id, t.bone)));
                rows.push(Row::Group { id: gid.clone(), key, label: m.name().to_string(), tracks, model: None });
                if !self.tl.collapsed.contains(&gid) {
                    rows.push(Row::Track { id: TrackId::Prop(m.id), label: "Placement · opacity · visible".into() });
                    for t in &m.attach_tracks {
                        rows.push(Row::Track { id: TrackId::Attach(m.id, t.bone), label: "Attach".into() });
                    }
                }
            }
        }
        rows
    }

    /// Model `mi`'s expression rows, grouped like the Expressions tab (a name shared by
    /// several expressions is one track: keys are stored by name).
    fn morph_rows(&self, rows: &mut Vec<Row>, mi: usize) {
        let m = &self.scene.models[mi];
        let mut seen = std::collections::HashSet::new();
        for (panel, title) in crate::ui::anim::MORPH_PANELS {
            let gkey = format!("m:{}/Expressions · {title}", m.name());
            if self.tl.hidden_groups.contains(&gkey) {
                continue;
            }
            let always = self.tl.always_groups.contains(&gkey);
            let tracks: Vec<TrackId> = m
                .data
                .morphs
                .iter()
                .enumerate()
                .filter(|(_, mo)| mo.panel == panel)
                .filter(|(i, mo)| always || self.track_passes(m.motion.morphs.get(&mo.name).is_some_and(|v| !v.is_empty()), self.sel_morph == Some(*i)))
                .filter(|(_, mo)| seen.insert(mo.name.as_str()))
                .map(|(_, mo)| TrackId::Morph(mo.name.clone()))
                .collect();
            if tracks.is_empty() {
                continue;
            }
            let gid = format!("{}/morphs/{panel}", m.id);
            rows.push(Row::Group { id: gid.clone(), key: gkey, label: format!("Expressions · {title}"), tracks: tracks.clone(), model: None });
            if !self.tl.collapsed.contains(&gid) {
                for t in tracks {
                    let TrackId::Morph(name) = &t else { continue };
                    let label = name.clone();
                    rows.push(Row::Track { id: t, label });
                }
            }
        }
    }

    /// The "Attach" rows of model `mi` (one per attach track: the whole model, or a bone).
    fn attach_rows(&self, rows: &mut Vec<Row>, mi: usize) {
        let m = &self.scene.models[mi];
        if m.attach_tracks.is_empty() {
            return;
        }
        let gid = format!("{}/attach", m.id);
        let tracks: Vec<TrackId> = m.attach_tracks.iter().map(|t| TrackId::Attach(m.id, t.bone)).collect();
        rows.push(Row::Group { id: gid.clone(), key: format!("m:{}/Attach", m.name()), label: "Attach".into(), tracks, model: None });
        if !self.tl.collapsed.contains(&gid) {
            for t in &m.attach_tracks {
                let label = match t.bone {
                    None => "Attach · whole model".to_string(),
                    Some(b) => format!("Attach · {}", crate::ui::bonepick::bone_label(&m.data, b)),
                };
                rows.push(Row::Track { id: TrackId::Attach(m.id, t.bone), label });
            }
        }
    }

    /// The motion a track row's keys come from: the camera's, or the selected model's active
    /// layer (None for attach and prop keys, which live on the object).
    fn track_motion(&self, t: &TrackId) -> Option<&crate::motion::Motion> {
        match t {
            TrackId::Camera | TrackId::Light | TrackId::Shadow => Some(&self.scene.camera_motion),
            TrackId::Attach(..) | TrackId::Prop(_) | TrackId::FxParam(..) | TrackId::LightParam(..) => None,
            _ => self.scene.selected.and_then(|mi| self.scene.models.get(mi)).map(|m| &m.motion),
        }
    }

    /// What a cached list for these tracks of the selected model depends on.
    fn tracks_sig(&self, tracks: &[TrackId]) -> Option<u64> {
        let m = self.scene.selected.and_then(|mi| self.scene.models.get(mi));
        let mut shapes = Vec::with_capacity(tracks.len());
        for t in tracks {
            shapes.push(track_shape(self.track_motion(t)?, t));
        }
        Some(hash_of((self.edit_rev, m.map(|m| (m.id, m.active_layer, m.layers.len())), shapes)))
    }

    /// All key frames of a group row's tracks (cached; None when a track isn't a motion track).
    fn group_frames<'c>(&self, cache: &'c mut KeyCache, tracks: &[TrackId]) -> Option<&'c [u32]> {
        let sig = self.tracks_sig(tracks)?;
        let key = hash_of((0u8, tracks));
        Some(cache.get(key, sig, || {
            let lists: Vec<Vec<u32>> = tracks.iter().map(|t| self.track_motion(t).map(|mo| mo.track_frames(t)).unwrap_or_default()).collect();
            union_frames(lists.iter().map(|v| v.as_slice()))
        }))
    }

    /// Key frames of a model that isn't selected (every layer, every track; cached).
    fn model_frames<'c>(&self, cache: &'c mut KeyCache, mi: usize) -> &'c [u32] {
        let m = &self.scene.models[mi];
        let mut shapes: Vec<(usize, u32, u32)> = Vec::new();
        for li in 0..m.layers.len() {
            let mo = m.layer_motion(li);
            shapes.extend(mo.bones.values().map(|v| (v.len(), v.first().map(|k| k.frame).unwrap_or(0), v.last().map(|k| k.frame).unwrap_or(0))));
            shapes.extend(mo.morphs.values().map(|v| (v.len(), v.first().map(|k| k.frame).unwrap_or(0), v.last().map(|k| k.frame).unwrap_or(0))));
            shapes.push((usize::MAX, 0, 0));
        }
        let sig = hash_of((self.edit_rev, m.active_layer, shapes));
        cache.get(hash_of((1u8, m.id)), sig, || {
            let mut lists: Vec<Vec<u32>> = Vec::new();
            for li in 0..m.layers.len() {
                let mo = m.layer_motion(li);
                lists.extend(mo.bones.values().map(|v| v.iter().map(|k| k.frame).collect()));
                lists.extend(mo.morphs.values().map(|v| v.iter().map(|k| k.frame).collect()));
            }
            union_frames(lists.iter().map(|v| v.as_slice()))
        })
    }

    /// The other layers' key frames of these tracks of the selected model (cached).
    fn other_layer_frames<'c>(&self, cache: &'c mut KeyCache, tracks: &[TrackId]) -> &'c [u32] {
        let Some(m) = self.scene.selected.and_then(|mi| self.scene.models.get(mi)) else { return &[] };
        let others = || (0..m.layers.len()).filter(|&li| li != m.active_layer);
        let model_tracks = || tracks.iter().filter(|t| matches!(t, TrackId::Bone(_) | TrackId::Morph(_)));
        let shapes: Vec<(usize, u32, u32)> = others().flat_map(|li| model_tracks().map(move |t| track_shape(m.layer_motion(li), t))).collect();
        let sig = hash_of((self.edit_rev, m.id, m.active_layer, m.layers.len(), shapes));
        cache.get(hash_of((2u8, m.id, tracks)), sig, || {
            let lists: Vec<Vec<u32>> = others().flat_map(|li| model_tracks().map(move |t| m.layer_motion(li).track_frames(t))).collect();
            union_frames(lists.iter().map(|v| v.as_slice()))
        })
    }

    /// The Show menu: which models, camera, audio, markers and tracks the timeline shows.
    fn show_menu(&mut self, ui: &mut egui::Ui) {
        use crate::app::{ShowMode, TrackFilter};
        ui.set_min_width(220.0);
        ui.label(RichText::new("Mode").size(theme::TEXT_SM).color(theme::TEXT_DIM));
        ui.radio_value(&mut self.tl.show_mode, ShowMode::Follow, "Follow selection").on_hover_text("The selected model's tracks, or Camera & light when the camera is selected");
        ui.radio_value(&mut self.tl.show_mode, ShowMode::Everything, "Everything").on_hover_text("Camera & light and every model");
        ui.separator();
        ui.label(RichText::new("Always show").size(theme::TEXT_SM).color(theme::TEXT_DIM));
        ui.checkbox(&mut self.tl.always_camera, "Camera & light");
        ui.checkbox(&mut self.tl.show_audio, "Audio waveform");
        ui.checkbox(&mut self.tl.show_markers, "Marker lane");
        ui.checkbox(&mut self.tl.show_morphs, "Expressions").on_hover_text("The selected model's expression tracks, grouped like the Expressions tab (Tracks below still applies)");
        ui.separator();
        ui.label(RichText::new("Tracks").size(theme::TEXT_SM).color(theme::TEXT_DIM));
        ui.radio_value(&mut self.tl.tracks, TrackFilter::All, "All tracks");
        ui.radio_value(&mut self.tl.tracks, TrackFilter::Keyed, "Keyed");
        ui.radio_value(&mut self.tl.tracks, TrackFilter::Selected, "Selected");
        ui.radio_value(&mut self.tl.tracks, TrackFilter::KeyedSelected, "Keyed + selected").on_hover_text("A selected bone gets its row even without keys, so it can be keyed");
        if !self.tl.always_groups.is_empty() || !self.tl.hidden_groups.is_empty() {
            ui.separator();
            ui.label(RichText::new("Set by hand").size(theme::TEXT_SM).color(theme::TEXT_DIM));
            let mut drop: Option<String> = None;
            for (k, what) in self.tl.always_groups.iter().map(|k| (k, "always shown")).chain(self.tl.hidden_groups.iter().map(|k| (k, "hidden"))) {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{} · {what}", group_label(k))).size(theme::TEXT_SM));
                    if ui.small_button("Undo").on_hover_text("Back to the Show settings above").clicked() {
                        drop = Some(k.clone());
                    }
                });
            }
            if let Some(k) = drop {
                self.tl.always_groups.remove(&k);
                self.tl.hidden_groups.remove(&k);
            }
        }
    }

    pub fn timeline(&mut self, ui: &mut egui::Ui) {
        let t0 = std::time::Instant::now();
        self.timeline_draw(ui);
        let ms = t0.elapsed().as_secs_f32() * 1000.0;
        self.tl.draw_ms = if self.tl.draw_ms <= 0.0 { ms } else { self.tl.draw_ms * 0.9 + ms * 0.1 };
    }

    fn timeline_draw(&mut self, ui: &mut egui::Ui) {
        ui.set_min_size(ui.available_size());
        // 36 px: the 26 px buttons in the middle
        ui.add_space(5.0);
        self.transport(ui);
        let full = ui.available_rect_before_wrap();
        let keys_left = full.left() + LABEL_W;
        let ppf = self.tl.px_per_frame;
        let keys_w = (full.right() - keys_left).max(10.0);
        let visible_frames = keys_w / ppf;
        // Follow the playhead: while playing, page forward; when the frame is changed any other way
        // (frame box, arrow keys, jump to key, AI tools), bring it to the middle of the view.
        let frame_changed = (self.scene.frame - self.tl.last_frame).abs() > 0.01;
        if self.tl.follow && frame_changed && self.tl.drag_from.is_none() && !self.tl.ruler_scrub {
            let x = (self.scene.frame - self.tl.scroll) * ppf;
            if self.scene.playing {
                if x > keys_w * 0.9 || x < 0.0 {
                    self.tl.scroll = (self.scene.frame - visible_frames * 0.1).max(0.0);
                }
            } else if x > keys_w * 0.95 || x < keys_w * 0.02 {
                self.tl.scroll = (self.scene.frame - visible_frames * 0.5).max(0.0);
            }
        }
        self.tl.last_frame = self.scene.frame;
        // zoom (Ctrl+wheel, around the mouse) / pan (Shift+wheel or sideways wheel)
        if ui.rect_contains_pointer(full) {
            let (scroll, mods, hover) = ui.input(|i| (i.smooth_scroll_delta, i.modifiers, i.pointer.hover_pos()));
            if mods.command && (scroll.y != 0.0 || scroll.x != 0.0) {
                let d = if scroll.y != 0.0 { scroll.y } else { scroll.x };
                let anchor_x = hover.map(|p| p.x.max(keys_left)).unwrap_or(keys_left);
                let anchor_f = (anchor_x - keys_left) / ppf + self.tl.scroll;
                self.tl.px_per_frame = (self.tl.px_per_frame * (d * 0.003).exp()).clamp(0.6, 40.0);
                self.tl.scroll = (anchor_f - (anchor_x - keys_left) / self.tl.px_per_frame).max(0.0);
            } else if scroll.x != 0.0 {
                self.tl.scroll = (self.tl.scroll - scroll.x / ppf).max(0.0);
            }
        }
        let ppf = self.tl.px_per_frame;
        let scroll = self.tl.scroll;
        let fx = move |f: f32| keys_left + (f - scroll) * ppf;
        let xf = move |x: f32| ((x - keys_left) / ppf + scroll).max(0.0);

        // Ruler
        // the marker strip only when there are markers (and Show → Marker lane is on)
        let lane_h = if self.tl.show_markers && !self.scene.markers.is_empty() { LANE_H } else { 0.0 };
        let (ruler, rresp) = ui.allocate_exact_size(vec2(full.width(), 22.0 + lane_h), Sense::click_and_drag());
        let p = ui.painter_at(ruler);
        p.rect_filled(ruler, 0.0, theme::BG0);
        // The top strip of the ruler holds the markers; frame numbers sit below it.
        let lane = Rect::from_min_max(ruler.min, pos2(ruler.right(), ruler.top() + lane_h));
        let ruler_keys = Rect::from_min_max(pos2(keys_left, ruler.top()), ruler.max);
        p.line_segment([pos2(keys_left, lane.bottom()), pos2(ruler.right(), lane.bottom())], Stroke::new(1.0, theme::BG2));
        let step = if ppf >= 12.0 { 5 } else if ppf >= 5.0 { 10 } else if ppf >= 2.0 { 30 } else { 60 };
        let first = (scroll as i32 / step) * step;
        let mut f = first;
        while fx(f as f32) < ruler.right() {
            let x = fx(f as f32);
            if x >= keys_left {
                p.line_segment([pos2(x, ruler.bottom() - 7.0), pos2(x, ruler.bottom())], Stroke::new(1.0, theme::TEXT_DIM));
                p.text(pos2(x + 2.0, lane.bottom() + 3.0), egui::Align2::LEFT_TOP, f.to_string(), egui::FontId::monospace(theme::TEXT_XS), theme::TEXT_DIM);
            }
            f += step;
        }
        // Beat grid: (x, is a bar line) for every beat in view, drawn on the ruler and the rows.
        let mut grid: Vec<(f32, bool)> = Vec::new();
        if let Some(len) = self.beat_len() {
            let show_beats = len * ppf >= 5.0;
            let show_bars = len * 4.0 * ppf >= 6.0;
            if show_bars {
                // the same lines from the first bar on: a far-away first beat never ends the loop
                let off = self.scene.beat_offset.rem_euclid(len * 4.0);
                let mut k = ((scroll - off) / len).floor() as i64 - 1;
                loop {
                    let fr = off + k as f32 * len;
                    let x = fx(fr);
                    if x > ruler.right() {
                        break;
                    }
                    let bar = k.rem_euclid(4) == 0;
                    if x >= keys_left && fr >= 0.0 && (bar || show_beats) {
                        grid.push((x, bar));
                    }
                    k += 1;
                }
            }
            for &(x, bar) in &grid {
                let h = if bar { 9.0 } else { 5.0 };
                p.line_segment([pos2(x, ruler.bottom() - h), pos2(x, ruler.bottom())], Stroke::new(1.0, theme::ACCENT2.linear_multiply(if bar { 0.9 } else { 0.5 })));
            }
        }
        // play range shading
        let (rs, re) = (fx(self.scene.play_start as f32).max(keys_left), fx(self.scene.play_end as f32).max(keys_left));
        p.rect_filled(Rect::from_min_max(pos2(rs, ruler.bottom() - 3.0), pos2(re, ruler.bottom())), 0.0, theme::ACCENT2.linear_multiply(0.5));
        // Markers: a flag and its name in the top strip. Click jumps there, double-click renames,
        // right-click for more.
        let mut marker_lines: Vec<f32> = Vec::new();
        {
            let n = self.scene.markers.len();
            let mut jump: Option<u32> = None;
            let mut delete: Option<usize> = None;
            for i in 0..n {
                let (mf, name) = (self.scene.markers[i].frame, self.scene.markers[i].name.clone());
                let x = fx(mf as f32);
                let next_x = self.scene.markers.get(i + 1).map(|m| fx(m.frame as f32)).unwrap_or(f32::MAX);
                if x > ruler.right() || next_x < keys_left {
                    continue;
                }
                marker_lines.push(x);
                let col = theme::KEY;
                if x >= keys_left {
                    p.add(egui::Shape::convex_polygon(vec![pos2(x, lane.top() + 1.0), pos2(x + 8.0, lane.top() + 4.5), pos2(x, lane.top() + 8.0)], col, Stroke::NONE));
                    p.line_segment([pos2(x, lane.top() + 1.0), pos2(x, ruler.bottom())], Stroke::new(1.0, col));
                }
                // The name gets the room up to the next marker.
                let room = Rect::from_min_max(pos2((x + 10.0).max(keys_left), lane.top()), pos2((next_x - 3.0).min(ruler.right()), lane.bottom()));
                let mut tw = 0.0;
                if room.width() > 8.0 {
                    let g = ui.painter().layout_no_wrap(name.clone(), egui::FontId::proportional(theme::TEXT_XS), col);
                    tw = g.size().x.min(room.width());
                    ui.painter_at(room).galley(pos2(x + 10.0, lane.center().y - g.size().y * 0.5), g, col);
                }
                let hit = Rect::from_min_max(pos2(x - 3.0, lane.top()), pos2(x + 10.0 + tw, lane.bottom())).intersect(ruler_keys);
                if hit.width() <= 0.0 {
                    continue;
                }
                let r = ui
                    .interact(hit, ui.scope_id().with(("tl_marker", i)), Sense::click())
                    .on_hover_text(format!("Marker “{name}” at frame {mf} · double-click: rename · right-click: more"));
                if r.double_clicked() {
                    self.tl.marker_edit = Some((i, name.clone()));
                } else if r.clicked() {
                    jump = Some(mf);
                }
                r.context_menu(|ui| {
                    if ui.button("Go to marker").on_hover_text("Move the playhead here (click the flag)").clicked() {
                        jump = Some(mf);
                    }
                    if ui.button("Rename…").on_hover_text("Change the name (double-click the flag)").clicked() {
                        self.tl.marker_edit = Some((i, name.clone()));
                    }
                    if ui.button("Delete marker").on_hover_text("Remove it · Ctrl+Z brings it back").clicked() {
                        delete = Some(i);
                    }
                });
            }
            if let Some(f) = jump {
                self.scene.user_set_frame(f as f32);
            }
            if let Some(i) = delete {
                self.checkpoint();
                let m = self.scene.markers.remove(i);
                self.set_status(format!("Deleted marker “{}”", m.name));
            }
        }
        // The rows, worked out once per frame (the Show dot uses them too).
        let rows = self.shown_rows();
        // Corner above the track names: Show, Curves and the layer chip on the left; ⋯ (markers,
        // beat grid) at the right end, laid out first so nothing overlaps it.
        {
            use crate::ui::icons;
            let hr = Rect::from_min_size(pos2(full.left() + 4.0, ruler.center().y - icons::BUTTON * 0.5), vec2(LABEL_W - 8.0, icons::BUTTON));
            // a detached child, so it doesn't move the timeline's layout cursor
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(hr).layout(egui::Layout::right_to_left(egui::Align::Center)));
            let ui = &mut c;
            ui.spacing_mut().item_spacing.x = theme::SP_2;
            let beats_on = self.scene.bpm > 0.5;
            let more_tip = if beats_on {
                let v = format!("{:.2}", self.scene.bpm);
                format!("More: add marker, beat grid ({} BPM, on)", v.trim_end_matches('0').trim_end_matches('.'))
            } else {
                "More: add marker, beat grid".to_string()
            };
            let more = icons::icon_button(ui, icons::MORE, &more_tip, false);
            if beats_on {
                ui.painter().circle_filled(more.rect.right_top() + vec2(-5.0, 5.0), 3.0, theme::ACCENT);
            }
            egui::Popup::menu(&more).show(|ui| {
                let tint = ui.visuals().text_color();
                if ui.add(egui::Button::new((icons::img(icons::MARKER_ADD, 15.0, tint), "Add marker at the playhead")).shortcut_text("M")).clicked() {
                    self.add_marker();
                    ui.close();
                }
                let bt = if beats_on { "Beat grid… (on)" } else { "Beat grid…" };
                if ui.add(egui::Button::selectable(self.tl.beats_open || beats_on, (icons::img(icons::BEATS, 15.0, tint), bt))).on_hover_text("Tempo, first beat and snapping").clicked() {
                    self.tl.beats_open = !self.tl.beats_open;
                    ui.close();
                }
            });
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let dot = self.show_hides_something(&rows);
                let r = icons::icon_button(ui, icons::SHOW, if dot { "Show: what the timeline shows · some tracks with keys are hidden" } else { "Show: what the timeline shows" }, false);
                if dot {
                    ui.painter().circle_filled(r.rect.right_top() + vec2(-5.0, 5.0), 3.0, theme::ACCENT);
                }
                egui::Popup::menu(&r).show(|ui| self.show_menu(ui));
                // one toggle: curves on, dope sheet off
                let mut curves = self.tl.curves;
                let was = curves;
                if icons::icon_toggle(ui, &mut curves, icons::MODE_CURVES, if was { "Curves view: the selected bones' values over time · click for the dope sheet" } else { "Dope sheet (keys per track) · click for the curves view" }).changed() {
                    self.tl.curves = curves;
                    self.tl.curve_drag = None;
                    self.tl.curve_frozen = None;
                }
                ui.add_space(theme::SP_1);
                // the chip gets what's left
                let room = ui.available_width() - 4.0;
                self.layer_chip(ui, room);
            });
        }
        // A press on the ruler's frames moves the playhead; a drag that started there keeps
        // following the pointer wherever it goes until the button is let go.
        if rresp.drag_started() || rresp.clicked() {
            self.tl.ruler_scrub = ui.input(|i| i.pointer.press_origin()).is_some_and(|p| ruler_keys.contains(p));
        }
        if self.tl.ruler_scrub && (rresp.clicked() || rresp.dragged()) {
            if let Some(mp) = rresp.interact_pointer_pos() {
                // past either edge: scroll that way, faster the further out
                let over = if mp.x < keys_left { mp.x - keys_left } else { (mp.x - ruler.right()).max(0.0) };
                if over != 0.0 && rresp.dragged() {
                    let dt = ui.input(|i| i.stable_dt).min(0.1);
                    self.tl.scroll = (self.tl.scroll + over.clamp(-150.0, 150.0) * 10.0 * dt / ppf).max(0.0);
                    ui.ctx().request_repaint();
                }
                let x = mp.x.clamp(keys_left, ruler.right());
                self.scene.user_set_frame(((x - keys_left) / ppf + self.tl.scroll).max(0.0).round());
            }
        }
        if rresp.drag_stopped() || rresp.clicked() {
            self.tl.ruler_scrub = false;
        }

        // Selection bar on the ruler: spans the selected keys; drag either end to scale their
        // timing around the playhead (or around the other end when the playhead sits on this one).
        let cur = self.scene.frame.round() as u32;
        let sel_span = {
            let lo = self.sel_keys.iter().map(|k| k.1).min();
            let hi = self.sel_keys.iter().map(|k| k.1).max();
            lo.zip(hi).filter(|(a, b)| b > a)
        };
        if let Some((lo, hi)) = sel_span {
            let factor = self.tl.scale_drag.map(|d| d.2).unwrap_or(1.0);
            let piv = self.tl.scale_drag.map(|d| d.0 as f32).unwrap_or(0.0);
            let sc = |f: u32| if self.tl.scale_drag.is_some() { (piv + (f as f32 - piv) * factor).round().max(0.0) } else { f as f32 };
            let (x0, x1) = (fx(sc(lo)), fx(sc(hi)));
            let band = Rect::from_min_max(pos2(x0, ruler.bottom() - 6.0), pos2(x1, ruler.bottom() - 1.0)).intersect(ruler_keys);
            if band.width() > 0.0 {
                p.rect_filled(band, theme::R_SM, theme::ACCENT.linear_multiply(0.45));
            }
            for (right, x, edge) in [(false, x0, lo), (true, x1, hi)] {
                let hr = Rect::from_min_max(pos2(if right { x } else { x - 7.0 }, lane.bottom() + 1.0), pos2(if right { x + 7.0 } else { x }, ruler.bottom()));
                if !ruler_keys.intersects(hr) {
                    continue;
                }
                let resp = ui
                    .interact(hr, ui.scope_id().with(("tl_scale_edge", right)), Sense::drag())
                    .on_hover_text("Drag to scale the selected keys' timing around the playhead · Alt+S")
                    .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
                let hot = resp.hovered() || resp.dragged();
                p.rect_filled(hr, theme::R_SM, if hot { theme::ACCENT } else { theme::ACCENT.linear_multiply(0.7) });
                if resp.drag_started() {
                    // Pivot: the playhead, unless it sits on this edge; then the other end.
                    let other = if right { lo } else { hi };
                    let pivot = if (cur as f32 - edge as f32).abs() < 1.0 { other } else { cur };
                    self.tl.scale_drag = Some((pivot, edge as f32, 1.0));
                }
                if resp.dragged() {
                    if let (Some((pivot, e0, _)), Some(mp)) = (self.tl.scale_drag, ui.input(|i| i.pointer.hover_pos())) {
                        let span = e0 - pivot as f32;
                        let factor = if span.abs() < 0.5 { 1.0 } else { ((xf(mp.x) - pivot as f32) / span).max(0.02) };
                        self.tl.scale_drag = Some((pivot, e0, factor));
                        p.text(pos2(mp.x, ruler.top()), egui::Align2::CENTER_TOP, format!("{:.0} %", factor * 100.0), egui::FontId::proportional(theme::TEXT_XS), theme::TEXT_HI);
                    }
                }
                if resp.drag_stopped() {
                    if let Some((pivot, _, factor)) = self.tl.scale_drag.take() {
                        self.scale_selected_keys(pivot, factor);
                    }
                }
            }
            if let Some((pivot, _, _)) = self.tl.scale_drag {
                let x = fx(pivot as f32);
                if x >= keys_left {
                    p.line_segment([pos2(x, ruler.top()), pos2(x, ruler.bottom())], Stroke::new(1.0, theme::TEXT_HI));
                }
            }
        } else {
            self.tl.scale_drag = None;
        }
        let scale_preview = self.tl.scale_drag.map(|(piv, _, s)| move |f: u32| (piv as f32 + (f as f32 - piv as f32) * s).round().max(0.0));


        // Rows
        let audio_shown = self.scene.audio.is_some() && self.tl.show_audio;
        let audio_h = if audio_shown { 34.0 } else { 0.0 };
        // Rows + audio strip must add up to exactly the space left, or the panel grows every frame.
        let sp = ui.spacing().item_spacing.y;
        let audio_total = if audio_shown { audio_h - 4.0 + sp } else { 0.0 };
        const BAR_H: f32 = 12.0;
        let rows_h = (ui.available_height() - audio_total - (BAR_H + sp) - 1.0).max(20.0);
        let mut click_frame: Option<f32> = None;
        let mut toggle_group: Option<String> = None;
        let mut pick_model: Option<usize> = None;
        let mut select: Option<(Vec<(TrackId, u32)>, bool)> = None;
        // a box drag let go: the keys it covered and what to do with them
        let mut boxed: Option<(Vec<(TrackId, u32)>, BoxMode)> = None;
        let mut drag_end: Option<i32> = None;
        let mut select_track: Option<TrackId> = None;
        let mut menu_act: Option<MenuAct> = None;
        // Holding Alt while dragging keys duplicates them instead of moving (checked live).
        let dup_drag = ui.input(|i| i.modifiers.alt);
        // Only the keys in view are fetched and drawn; selection lookups use a set.
        let vis_from = xf(keys_left - 8.0).floor().max(0.0) as u32;
        let vis_to = xf(full.right() + 8.0).ceil() as u32 + 1;
        // the selected keys per track (by the track's hash, checked against the key itself),
        // sorted by frame: a row tests its keys with a binary search, nothing is copied
        let mut sel_by_track: std::collections::HashMap<u64, Vec<(u32, usize)>> = std::collections::HashMap::new();
        for (i, (t, f)) in self.sel_keys.iter().enumerate() {
            sel_by_track.entry(hash_of(t)).or_default().push((*f, i));
        }
        for v in sel_by_track.values_mut() {
            v.sort_unstable();
        }
        // a key grabbed to drag becomes the selection once the rows are drawn
        let mut drag_sel: Option<Vec<(TrackId, u32)>> = None;
        let rows_top = ui.cursor().top();
        let (mut cache, mut cache_others) = std::mem::take(&mut self.tl.key_cache);
        let mut buf = std::mem::take(&mut self.tl.frame_buf);
        self.tl.rows_geom = [rows_top, ROW_H + sp, keys_left];
        // Esc drops a box drag and keeps the selection as it was (before the rows: egui ends the
        // drag on Esc, and a row seeing its drag end would apply the box); no new box until the
        // mouse button is let go
        if self.tl.box_start.is_some() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.tl.box_start = None;
            self.tl.box_cancelled = true;
            self.set_status("Box select cancelled");
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.tl.box_cancelled = false;
        }
        if self.tl.curves {
            self.curves_view(ui, rows_h, full, keys_left, ppf, scroll, &grid, &marker_lines);
        } else {
        egui::ScrollArea::vertical().id_salt("tl_rows").max_height(rows_h).min_scrolled_height(0.0).auto_shrink([false, false]).show(ui, |ui| {
            if rows.is_empty() {
                theme::empty_state(ui, crate::ui::icons::BONE, "Nothing to show · pick a bone, or change what Show shows", None);
            }
            // the expression the Expressions tab asked for (or its group, or the first one)
            let morph_target = self.tl.reveal_morph.take().and_then(|(id, i)| {
                let m = self.scene.models.iter().find(|m| m.id == id)?;
                let mo = i.and_then(|i| m.data.morphs.get(i));
                let group = format!("{id}/morphs/{}", mo.map(|x| x.panel.to_string()).unwrap_or_default());
                let row = mo.and_then(|mo| rows.iter().position(|r| matches!(r, Row::Track { id: TrackId::Morph(n), .. } if *n == mo.name)));
                row.or_else(|| rows.iter().position(|r| matches!(r, Row::Group { id, .. } if id.starts_with(&group))))
            });
            // the first row's place: turns the box drag's start into timeline terms and back
            let mut view: Option<RowsView> = None;
            for (ri, row) in rows.iter().enumerate() {
                let (rect, resp) = ui.allocate_exact_size(vec2(full.width(), ROW_H), Sense::click_and_drag());
                let view = *view.get_or_insert(RowsView { keys_left, scroll, ppf, top: rect.top() });
                // a bone just picked in the view: bring its row into sight once
                if let (Some((id, b, true)), Row::Track { id: TrackId::Bone(n), .. }) = (self.tl.reveal, row) {
                    if self.scene.models.iter().any(|m| m.id == id && m.data.bones.get(b).is_some_and(|x| &x.name == n)) {
                        ui.scroll_to_rect(rect, Some(egui::Align::Center));
                        self.tl.reveal = Some((id, b, false));
                    }
                }
                if morph_target == Some(ri) {
                    ui.scroll_to_rect(rect, Some(egui::Align::Center));
                }
                // a row scrolled out of view costs nothing (unless a drag that began on it is
                // still going, so its end is still handled)
                if !ui.is_rect_visible(rect) && !resp.dragged() && !resp.drag_stopped() && !resp.is_pointer_button_down_on() {
                    continue;
                }
                let p = ui.painter_at(rect);
                let is_group = matches!(row, Row::Group { .. });
                let bg = if is_group { theme::BG3 } else if ri % 2 == 0 { theme::BG1 } else { theme::BG2 };
                p.rect_filled(rect, 0.0, bg);
                let label_rect = Rect::from_min_max(rect.min, pos2(keys_left, rect.bottom()));
                let key_rect = Rect::from_min_max(pos2(keys_left, rect.top()), rect.max);
                // beat lines and markers behind the keys
                {
                    let pg = ui.painter_at(key_rect);
                    for &(x, bar) in &grid {
                        pg.line_segment([pos2(x, rect.top()), pos2(x, rect.bottom())], Stroke::new(1.0, theme::ACCENT2.linear_multiply(if bar { 0.22 } else { 0.09 })));
                    }
                    for &x in &marker_lines {
                        pg.line_segment([pos2(x, rect.top()), pos2(x, rect.bottom())], Stroke::new(1.0, theme::KEY.linear_multiply(0.35)));
                    }
                }
                // (label, tracks, selected, leading icon, indent)
                let (label, tracks, selected_row, lead, indent): (&str, &[TrackId], bool, _, f32) = match row {
                    Row::Group { id, label, tracks, model, .. } => {
                        let ch = if model.is_some() {
                            crate::ui::icons::MODEL
                        } else if self.is_folded(id) {
                            crate::ui::icons::CHEVRON_RIGHT
                        } else {
                            crate::ui::icons::CHEVRON_DOWN
                        };
                        (label.as_str(), tracks.as_slice(), false, ch, 0.0)
                    }
                    Row::Track { id, label } => {
                        let sel = match id {
                            TrackId::Bone(n) => self.scene.selected.and_then(|mi| self.scene.models[mi].data.bone_index(n).map(|b| self.is_bone_selected(mi, b))).unwrap_or(false),
                            TrackId::Camera | TrackId::Light | TrackId::Shadow => self.sel_camera,
                            TrackId::Morph(n) => self.sel_morph.and_then(|mo| self.scene.selected.map(|mi| self.scene.models[mi].data.morphs.get(mo).map(|m| &m.name == n).unwrap_or(false))).unwrap_or(false),
                            TrackId::Attach(..) | TrackId::Prop(_) => false,
                            TrackId::FxParam(..) => false,
                            TrackId::LightParam(id, _) => self.sel_light == Some(*id),
                        };
                        let kind = match id {
                            TrackId::Camera => crate::ui::icons::CAMERA,
                            TrackId::Light => crate::ui::icons::LIGHT,
                            TrackId::Shadow => crate::ui::icons::SHADOW,
                            TrackId::Bone(_) => crate::ui::icons::BONE,
                            TrackId::Morph(_) => crate::ui::icons::MORPH,
                            TrackId::Attach(..) => crate::ui::icons::FOLLOW,
                            TrackId::Prop(_) => crate::ui::icons::STAGE,
                            TrackId::FxParam(..) => crate::ui::icons::FX,
                            TrackId::LightParam(..) => crate::ui::icons::LIGHT,
                        };
                        (label.as_str(), std::slice::from_ref(id), sel, kind, 14.0)
                    }
                };
                if selected_row {
                    p.rect_filled(label_rect, 0.0, theme::ACCENT.linear_multiply(0.25));
                }
                {
                    // chevron (groups) or a dim type icon (tracks), then the name; children indented
                    let ix = label_rect.left() + 6.0 + indent;
                    let ir = Rect::from_min_size(pos2(ix, rect.top()), vec2(14.0, rect.height()));
                    crate::ui::icons::paint(ui, lead, ir, 14.0, if is_group { theme::TEXT_SOFT } else { theme::TEXT_DIM });
                    let pl = ui.painter_at(label_rect);
                    // a long name (Japanese bone names often are) is cut, the whole name on hover
                    let font = if is_group { egui::FontId::proportional(theme::TEXT_MD) } else { egui::FontId::proportional(theme::TEXT_SM) };
                    let col = if is_group { theme::TEXT_HI } else { theme::TEXT_SOFT };
                    let room = label_rect.right() - ir.right() - 12.0;
                    let mut shown = label.to_string();
                    let mut cut = false;
                    while pl.layout_no_wrap(shown.clone(), font.clone(), col).size().x > room && shown.chars().count() > 2 {
                        let n = shown.trim_end_matches('…').chars().count();
                        shown = format!("{}…", label.chars().take(n - 1).collect::<String>());
                        cut = true;
                    }
                    pl.text(pos2(ir.right() + 6.0, rect.center().y), egui::Align2::LEFT_CENTER, shown, font, col);
                    if cut {
                        ui.interact(label_rect, ui.scope_id().with(("tl_label", ri)), Sense::hover()).on_hover_text(label);
                    }
                }
                p.line_segment([pos2(keys_left, rect.top()), pos2(keys_left, rect.bottom())], Stroke::new(1.0, theme::BG3));
                // keys: the ones in view (group and model rows from their cached lists)
                let visible = |all: &'_ [u32]| -> std::ops::Range<usize> { all.partition_point(|&f| f < vis_from)..all.partition_point(|&f| f <= vis_to) };
                let cached: Option<&[u32]> = match row {
                    Row::Group { model: Some(mi), .. } => Some(self.model_frames(&mut cache, *mi)),
                    Row::Group { .. } if tracks.len() > 1 => self.group_frames(&mut cache, tracks),
                    _ => None,
                };
                let frames: &[u32] = match cached {
                    Some(all) => &all[visible(all)],
                    None => {
                        // one buffer for every row, kept between frames
                        buf.clear();
                        for t in tracks {
                            self.track_frames_into(t, vis_from, vis_to, &mut buf);
                        }
                        if tracks.len() > 1 {
                            buf.sort_unstable();
                            buf.dedup();
                        }
                        &buf
                    }
                };
                let mut row_sel: Vec<(&TrackId, &[(u32, usize)])> = Vec::new();
                if !sel_by_track.is_empty() {
                    for t in tracks {
                        if let Some(v) = sel_by_track.get(&hash_of(t)) {
                            row_sel.push((t, v));
                        }
                    }
                }
                let pk = ui.painter_at(key_rect);
                let mut dia = Diamonds::new(ui.ctx().pixels_per_point());
                let mut ghosts: Vec<egui::Shape> = Vec::new();
                let mut last_x = f32::MIN;
                // Zoomed far out, keys a few pixels apart are drawn as one thin bar per run
                // (selected keys keep their diamonds, over the bars). Attach keys are few and name
                // their target, so they stay diamonds.
                let bars = ppf < 1.5 && !matches!(tracks, [TrackId::Attach(..)]);
                let mut sel_dia = Diamonds::new(ui.ctx().pixels_per_point());
                let mut run: Option<(f32, f32, u32)> = None;
                let cy = rect.center().y;
                let run_col = if is_group { theme::KEY.linear_multiply(0.6) } else { theme::KEY };
                let run_s = if is_group { 4.0 } else { 5.0 };
                let flush = |dia: &mut Diamonds, (a, b, n): (f32, f32, u32)| {
                    if n >= 2 {
                        let h = run_s * 0.6;
                        let r = Rect::from_min_max(pos2(a - 1.5, cy - h), pos2(b + 1.5, cy + h));
                        dia.edge.add_colored_rect(r.expand(0.5), theme::KEY_EDGE);
                        dia.fill.add_colored_rect(r, run_col);
                    } else {
                        dia.add(pos2(a, cy), run_s, run_col);
                    }
                };
                for &f in frames {
                    let is_sel = !row_sel.is_empty() && sel_at(&row_sel, &self.sel_keys, f);
                    // While an edge of the selection is dragged, selected keys preview their new place.
                    let x = match (&scale_preview, is_sel) {
                        (Some(sc), true) => fx(sc(f)),
                        _ => fx(f as f32),
                    };
                    if x < keys_left - 6.0 || x > rect.right() + 6.0 {
                        continue;
                    }
                    if bars && !is_sel {
                        match run.as_mut() {
                            Some(r) if x - r.1 < 3.0 => {
                                r.1 = x;
                                r.2 += 1;
                            }
                            _ => {
                                if let Some(r) = run.take() {
                                    flush(&mut dia, r);
                                }
                                run = Some((x, x, 1));
                            }
                        }
                        continue;
                    }
                    let dia = if bars { &mut sel_dia } else { &mut dia };
                    // when zoomed out, keys closer than a few pixels are drawn once
                    if !is_sel && x - last_x < 3.0 {
                        continue;
                    }
                    last_x = x;
                    let dragging = is_sel && self.tl.drag_from.is_some();
                    let shift = if dragging { self.tl.drag_delta as f32 * ppf } else { 0.0 };
                    let s = if is_group { 4.0 } else { 5.0 };
                    let diamond = |c: egui::Pos2| vec![c + vec2(0.0, -s), c + vec2(s, 0.0), c + vec2(0.0, s), c + vec2(-s, 0.0)];
                    if dragging && dup_drag {
                        // Alt+drag: the original stays put and a copy follows the mouse.
                        let c = pos2(x, rect.center().y);
                        dia.add(c, s, theme::KEY);
                        let g = pos2(x + shift, rect.center().y);
                        // (over the row's diamonds, painted after them)
                        ghosts.push(egui::Shape::convex_polygon(diamond(g), theme::ACCENT.linear_multiply(0.55), Stroke::new(1.5, theme::ACCENT)));
                        if shift != 0.0 {
                            pk.text(g + vec2(s + 2.0, -s - 1.0), egui::Align2::LEFT_BOTTOM, "+", egui::FontId::proportional(theme::TEXT_XS), theme::ACCENT);
                        }
                        continue;
                    }
                    let c = pos2(x + shift, rect.center().y);
                    let col = if is_sel { theme::ACCENT } else if is_group { theme::KEY.linear_multiply(0.6) } else { theme::KEY };
                    dia.add(c, s, col);
                    // an attach key names what it follows from here (when there's room)
                    if let (false, [TrackId::Attach(id, b)]) = (is_group, tracks) {
                        let next = frames.iter().find(|&&g| g > f).map(|&g| fx(g as f32)).unwrap_or(f32::MAX);
                        if next - x > 44.0 {
                            let to = self.scene.model_by_id(*id).and_then(|i| self.scene.models[i].attach_tracks.iter().find(|t| t.bone == *b)).and_then(|t| t.keys.iter().find(|k| k.frame == f)).map(|k| k.to);
                            if let Some(to) = to {
                                let name = match to.and_then(|(pid, bi)| self.scene.model_by_id(pid).map(|i| (i, bi))) {
                                    Some((i, bi)) => format!("{} · {}", self.scene.models[i].name(), crate::physparts::friendly_bone(&self.scene.models[i].data.bones.get(bi).map(|b| b.name.clone()).unwrap_or_default())),
                                    None => "Ground".into(),
                                };
                                let room = (next - x - 14.0).min(rect.right() - c.x - 10.0);
                                let font = egui::FontId::proportional(theme::TEXT_XS);
                                let mut shown = name.clone();
                                while pk.layout_no_wrap(shown.clone(), font.clone(), theme::TEXT_HI).size().x > room && shown.chars().count() > 3 {
                                    let n = shown.trim_end_matches('…').chars().count();
                                    shown = format!("{}…", name.chars().take(n - 1).collect::<String>());
                                }
                                pk.text(c + vec2(s + 4.0, 0.0), egui::Align2::LEFT_CENTER, shown, font, theme::TEXT);
                            }
                        }
                    }
                }
                // the other layers' keys, small and dim (Layers panel → show other layers)
                if self.tl.show_other_layers {
                    if self.scene.selected.and_then(|mi| self.scene.models.get(mi)).is_some_and(|m| m.layered()) {
                        let all = self.other_layer_frames(&mut cache_others, tracks);
                        let others = &all[visible(all)];
                        let mut last = f32::MIN;
                        for &f in others {
                            let x = fx(f as f32);
                            if x - last < 3.0 || x < keys_left - 4.0 || x > rect.right() + 4.0 {
                                continue;
                            }
                            last = x;
                            let c = pos2(x, rect.center().y + 5.0);
                            dia.add_plain(c, 2.5, theme::TEXT_DIM.linear_multiply(0.7));
                        }
                    }
                }
                if let Some(r) = run.take() {
                    flush(&mut dia, r);
                }
                dia.paint(&pk);
                sel_dia.paint(&pk);
                pk.extend(ghosts);
                // interaction
                let mp = resp.interact_pointer_pos();
                if resp.clicked() {
                    if let Some(mp) = mp {
                        if label_rect.contains(mp) {
                            match row {
                                Row::Group { model: Some(mi), .. } => pick_model = Some(*mi),
                                Row::Group { id, .. } => toggle_group = Some(id.clone()),
                                Row::Track { id, .. } => select_track = Some(id.clone()),
                            }
                        } else {
                            let hit = frames.iter().copied().filter(|&f| (fx(f as f32) - mp.x).abs() < 6.0).min_by_key(|&f| ((fx(f as f32) - mp.x).abs() * 10.0) as i32);
                            let add = ui.input(|i| i.modifiers.shift || i.modifiers.command);
                            match hit {
                                Some(f) => select = Some((tracks.iter().map(|t| (t.clone(), f)).collect(), add)),
                                None => {
                                    click_frame = Some(xf(mp.x).round());
                                    if !add {
                                        select = Some((vec![], false));
                                    }
                                }
                            }
                            // the key's track becomes the inspector's (not when adding to a selection)
                            if let Row::Track { id, .. } = row {
                                if !(add && hit.is_some()) {
                                    select_track = Some(id.clone());
                                }
                            }
                        }
                    }
                }
                // Right-click: a key not yet selected becomes the selection, then the menu opens.
                if resp.secondary_clicked() {
                    // on a group's name: always show / hide it
                    self.tl.ctx_group = match (row, mp) {
                        (Row::Group { key, label, .. }, Some(p)) if label_rect.contains(p) => Some((key.clone(), label.clone())),
                        _ => None,
                    };
                    if let Some(mp) = mp {
                        let on_keys = key_rect.contains(mp);
                        let hit = if on_keys { frames.iter().copied().filter(|&f| (fx(f as f32) - mp.x).abs() < 6.0).min_by_key(|&f| ((fx(f as f32) - mp.x).abs() * 10.0) as i32) } else { None };
                        if let Some(f) = hit {
                            if !sel_at(&row_sel, &self.sel_keys, f) {
                                select = Some((tracks.iter().map(|t| (t.clone(), f)).collect(), false));
                            }
                        }
                        let f = hit.unwrap_or(if on_keys { xf(mp.x).round() as u32 } else { cur });
                        self.tl.ctx_target = Some((tracks.to_vec(), f));
                    }
                }
                resp.context_menu(|ui| self.timeline_menu(ui, &mut menu_act));
                if resp.double_clicked() {
                    if let Some(mp) = mp {
                        click_frame = Some(xf(mp.x).round());
                    }
                }
                if resp.drag_started_by(egui::PointerButton::Primary) {
                    if let Some(mp) = ui.input(|i| i.pointer.press_origin()) {
                        if key_rect.contains(mp) {
                            let hit = frames.iter().copied().find(|&f| (fx(f as f32) - mp.x).abs() < 6.0);
                            match hit {
                                Some(f) => {
                                    if !sel_at(&row_sel, &self.sel_keys, f) {
                                        drag_sel = Some(tracks.iter().map(|t| (t.clone(), f)).collect());
                                    }
                                    self.tl.drag_from = Some((mp.x, f));
                                    self.tl.drag_delta = 0;
                                }
                                None if !self.tl.box_cancelled => self.tl.box_start = Some(view.anchor(mp)),
                                None => {}
                            }
                        }
                    }
                }
                if resp.dragged() {
                    if let (Some((x0, f0)), Some(mp)) = (self.tl.drag_from, ui.input(|i| i.pointer.hover_pos())) {
                        let raw = (mp.x - x0) / ppf;
                        self.tl.drag_delta = raw.round() as i32;
                        // Snap the grabbed key to a nearby marker or beat (Shift turns it off).
                        self.tl.snap_line = None;
                        if self.tl.snap && !ui.input(|i| i.modifiers.shift) {
                            if let Some(s) = self.snap_frame(f0 as f32 + raw, (8.0 / ppf).max(0.5)) {
                                self.tl.drag_delta = s as i32 - f0 as i32;
                                self.tl.snap_line = Some(s);
                            }
                        }
                        // the earliest selected key stops at frame 0, so keys keep their spacing
                        let first = self.sel_keys.iter().map(|k| k.1).chain(drag_sel.iter().flatten().map(|k| k.1)).min().unwrap_or(f0);
                        self.tl.drag_delta = self.tl.drag_delta.max(-(first.min(f0) as i32));
                    }
                }
                if resp.drag_stopped() {
                    if self.tl.drag_from.is_some() {
                        drag_end = Some(self.tl.drag_delta);
                    }
                    self.tl.snap_line = None;
                    // the box: every shown row it touches (the rows list leaves out what Show hides),
                    // keys collected once, here
                    if let (Some(b0), Some(mp)) = (self.tl.box_start.take(), ui.input(|i| i.pointer.latest_pos())) {
                        let b1 = view.anchor(mp);
                        let touched: Vec<&[TrackId]> = rows[rows_in_box(b0.depth, b1.depth, ROW_H + sp, ROW_H, rows.len())].iter().map(row_tracks).collect();
                        let picked = keys_in_box(&touched, b0.frame, b1.frame, |t, a, b| self.track_frames_in(t, a, b));
                        boxed = Some((picked, BoxMode::of(ui.input(|i| i.modifiers))));
                    }
                }
            }
            // the box drag: one rectangle from where it began to the mouse, over the keys of every row
            let clip = ui.clip_rect();
            if let Some(b0) = self.tl.box_start {
                match (view, ui.input(|i| i.pointer.latest_pos())) {
                    (Some(v), Some(mp)) if ui.input(|i| i.pointer.primary_down()) => {
                        let keys_clip = Rect::from_min_max(pos2(keys_left, clip.top()), clip.max);
                        ui.painter_at(keys_clip).rect_filled(Rect::from_two_pos(v.screen(b0), mp), 0.0, theme::ACCENT2.linear_multiply(0.15));
                        // near or past an edge of the keys: scroll that way, faster the further out
                        let dt = ui.input(|i| i.stable_dt).min(0.1);
                        let (dx, dy) = edge_scroll(keys_clip, mp, dt);
                        if dy != 0.0 {
                            ui.scroll_with_delta_animation(vec2(0.0, -dy), egui::style::ScrollAnimation::none());
                        }
                        if dx != 0.0 {
                            self.tl.scroll = (self.tl.scroll + dx / ppf).max(0.0);
                        }
                        if dx != 0.0 || dy != 0.0 {
                            ui.ctx().request_repaint();
                        }
                    }
                    // the row the drag began on is gone: drop the box
                    _ => self.tl.box_start = None,
                }
            }
            // playhead over rows
            let x = fx(self.scene.frame);
            if x >= keys_left {
                ui.painter_at(clip).line_segment([pos2(x, clip.top()), pos2(x, clip.bottom())], Stroke::new(1.5, theme::ACCENT));
            }
            // the marker or beat the dragged keys snapped to
            if let (Some(s), Some(_)) = (self.tl.snap_line, self.tl.drag_from) {
                let x = fx(s as f32);
                if x >= keys_left {
                    ui.painter_at(clip).line_segment([pos2(x, clip.top()), pos2(x, clip.bottom())], Stroke::new(2.0, theme::KEY));
                }
            }
        });
        }
        self.tl.key_cache = (cache, cache_others);
        self.tl.frame_buf = buf;
        if let Some(k) = drag_sel {
            self.sel_keys = k;
        }
        // playhead on ruler
        let x = fx(self.scene.frame);
        if x >= keys_left {
            let p = ui.painter_at(ruler);
            p.add(egui::Shape::convex_polygon(vec![pos2(x - 6.0, lane.bottom()), pos2(x + 6.0, lane.bottom()), pos2(x, lane.bottom() + 9.0)], theme::ACCENT, Stroke::NONE));
            p.line_segment([pos2(x, ruler.top()), pos2(x, ruler.bottom())], Stroke::new(1.5, theme::ACCENT));
            let g = p.layout_no_wrap(format!("{cur}"), egui::FontId::monospace(theme::TEXT_XS), theme::ACCENT);
            let tp = pos2(x + 4.0, lane.bottom() + 2.0);
            p.rect_filled(Rect::from_min_size(tp, g.size() + vec2(6.0, 1.0)), 2.0, theme::BG0);
            p.galley(tp + vec2(3.0, 0.5), g, theme::ACCENT);
        }
        // audio waveform
        // editing a layer that isn't the Base: an accent outline round the keys, so it's never missed
        if self.tl_model().map(|mi| self.scene.models[mi].active_layer > 0).unwrap_or(false) {
            let r = Rect::from_min_max(pos2(keys_left + 1.0, rows_top + 1.0), pos2(full.right() - 1.0, rows_top + rows_h - 1.0));
            ui.painter().rect_stroke(r, theme::R_SM, Stroke::new(2.0, theme::ACCENT), egui::StrokeKind::Inside);
        }
        if let Some(a) = self.scene.audio.as_ref().filter(|_| audio_shown) {
            let (r, aresp) = ui.allocate_exact_size(vec2(full.width(), audio_h - 4.0), Sense::click_and_drag());
            let p = ui.painter_at(r);
            p.rect_filled(r, 0.0, theme::BG0);
            crate::ui::icons::paint(ui, crate::ui::icons::AUDIO, Rect::from_min_size(pos2(r.left() + 6.0, r.top()), vec2(14.0, r.height())), 14.0, theme::ACCENT2);
            p.text(r.left_center() + vec2(26.0, 0.0), egui::Align2::LEFT_CENTER, "Audio", egui::FontId::proportional(theme::TEXT_SM), theme::ACCENT2);
            let fps = self.scene.fps;
            let kr = Rect::from_min_max(pos2(keys_left, r.top()), r.max);
            let pa = ui.painter_at(kr);
            let mut x = keys_left;
            while x < r.right() {
                let f = xf(x) - a.offset_frames as f32;
                let idx = (f / fps * 100.0) as isize;
                if idx >= 0 && (idx as usize) < a.info.peaks.len() {
                    let v = a.info.peaks[idx as usize] * (r.height() * 0.48);
                    pa.line_segment([pos2(x, r.center().y - v), pos2(x, r.center().y + v)], Stroke::new(1.0, theme::ACCENT2.linear_multiply(0.8)));
                }
                x += 1.5;
            }
            if aresp.clicked() {
                if let Some(mp) = aresp.interact_pointer_pos() {
                    click_frame = Some(xf(mp.x).round());
                }
            }
        }

        // Horizontal scroll bar
        {
            let visible = keys_w / ppf;
            let total = (self.scene.end_frame().max(self.scene.play_end) as f32 + visible * 0.25).max(self.tl.scroll + visible).max(visible);
            let (bar, bresp) = ui.allocate_exact_size(vec2(full.width(), BAR_H), Sense::click_and_drag());
            let track = Rect::from_min_max(pos2(keys_left, bar.top() + 2.0), pos2(bar.right() - 4.0, bar.bottom() - 2.0));
            let p = ui.painter_at(bar);
            p.rect_filled(track, theme::R_SM, theme::BG0);
            let tw = track.width();
            let thumb_w = (visible / total * tw).clamp(24.0, tw);
            let thumb_x = track.left() + (self.tl.scroll / (total - visible).max(1.0)) * (tw - thumb_w);
            let thumb = Rect::from_min_size(pos2(thumb_x.min(track.right() - thumb_w), track.top()), vec2(thumb_w, track.height()));
            let hot = bresp.hovered() || self.tl.bar_drag.is_some();
            p.rect_filled(thumb, theme::R_SM, if hot { theme::SCROLL_THUMB_HOT } else { theme::SCROLL_THUMB });
            // markers on the bar: yellow ticks, the name on hover
            let hover = bresp.hover_pos();
            let mut near: Option<(f32, String)> = None;
            for m in &self.scene.markers {
                let mx = track.left() + m.frame as f32 / total * tw;
                if mx < track.left() - 1.0 || mx > track.right() + 1.0 {
                    continue;
                }
                p.line_segment([pos2(mx, bar.top()), pos2(mx, bar.bottom())], Stroke::new(2.0, theme::KEY));
                if let Some(h) = hover {
                    let d = (h.x - mx).abs();
                    if d < 5.0 && near.as_ref().map(|n| d < n.0).unwrap_or(true) {
                        near = Some((d, format!("Marker “{}” at frame {}", m.name, m.frame)));
                    }
                }
            }
            let bresp = match near {
                Some((_, t)) => bresp.on_hover_text(t),
                None => bresp,
            };
            // playhead marker on the bar
            let px = track.left() + self.scene.frame / total * tw;
            p.line_segment([pos2(px, track.top()), pos2(px, track.bottom())], Stroke::new(2.0, theme::ACCENT));
            // Preferences → Show timings: how long the timeline takes to draw
            let timing = if self.prefs.show_timings { format!(" · timeline {:.2} ms", self.tl.draw_ms) } else { String::new() };
            p.text(pos2(full.left() + 8.0, bar.center().y), egui::Align2::LEFT_CENTER, format!("frames {:.0}–{:.0} · {}{timing}", self.tl.scroll, self.tl.scroll + visible, keys_selected(self.sel_keys.len())), egui::FontId::proportional(theme::TEXT_XS), theme::TEXT_DIM);
            let per_px = (total - visible).max(1.0) / (tw - thumb_w).max(1.0);
            if bresp.drag_started() {
                if let Some(mp) = bresp.interact_pointer_pos() {
                    if thumb.contains(mp) {
                        self.tl.bar_drag = Some((mp.x, self.tl.scroll));
                    } else if track.contains(mp) {
                        // jump so the thumb is centred under the pointer
                        self.tl.scroll = (((mp.x - track.left() - thumb_w * 0.5) * per_px).max(0.0)).min((total - visible).max(0.0));
                        self.tl.bar_drag = Some((mp.x, self.tl.scroll));
                    }
                }
            }
            if let (Some((x0, s0)), Some(mp)) = (self.tl.bar_drag, bresp.interact_pointer_pos()) {
                if bresp.dragged() {
                    self.tl.scroll = (s0 + (mp.x - x0) * per_px).clamp(0.0, (total - visible).max(0.0));
                }
            }
            if bresp.drag_stopped() {
                self.tl.bar_drag = None;
            }
            if bresp.clicked() {
                if let Some(mp) = bresp.interact_pointer_pos() {
                    if track.contains(mp) && !thumb.contains(mp) {
                        self.tl.scroll = (((mp.x - track.left() - thumb_w * 0.5) * per_px).max(0.0)).min((total - visible).max(0.0));
                    }
                }
            }
        }

        // Apply deferred actions
        if let Some(g) = toggle_group {
            if !self.tl.collapsed.remove(&g) {
                self.tl.collapsed.insert(g);
            }
        }
        if let Some(mi) = pick_model {
            self.scene.selected = Some(mi);
            self.sel_camera = false;
            self.sel_audio = false;
            self.sel_bone = None;
            self.sel_keys.clear();
            let n = self.scene.models[mi].name().to_string();
            self.set_status(format!("Selected {n}"));
        }
        if let Some(t) = select_track {
            match t {
                TrackId::Bone(n) => {
                    self.sel_camera = false;
                    if let Some(b) = self.scene.selected.and_then(|mi| self.scene.models[mi].data.bone_index(&n)) {
                        let mods = ui.input(|i| i.modifiers);
                        self.click_bone(b, mods);
                    }
                }
                TrackId::Morph(n) => {
                    self.sel_camera = false;
                    if let Some(mi) = self.scene.selected {
                        self.sel_morph = self.scene.models[mi].data.morph_index(&n);
                        self.sel_bone = None;
                    }
                }
                TrackId::LightParam(id, _) => self.select_light(id),
                TrackId::FxParam(..) => {}
                // a prop's or object's own rows keep (or select) it
                TrackId::Prop(id) | TrackId::Attach(id, _) => {
                    if let Some(mi) = self.scene.model_by_id(id) {
                        self.scene.selected = Some(mi);
                    }
                    (self.sel_camera, self.sel_audio, self.sel_light) = (false, false, None);
                }
                TrackId::Camera | TrackId::Light | TrackId::Shadow => {
                    self.sel_camera = true;
                    self.sel_audio = false;
                }
            }
        }
        if let Some((keys, add)) = select {
            // the key clicked becomes the active one (if it ends up selected)
            let clicked = keys.first().cloned();
            if add {
                for k in keys {
                    if let Some(i) = self.sel_keys.iter().position(|x| *x == k) {
                        self.sel_keys.remove(i);
                    } else {
                        self.sel_keys.push(k);
                    }
                }
            } else {
                self.sel_keys = keys;
            }
            if let Some(k) = clicked.filter(|k| self.sel_keys.contains(k)) {
                self.active_key = Some(k);
            }
        }
        if let Some((picked, mode)) = boxed {
            let first = picked.first().cloned();
            self.sel_keys = box_selection(&self.sel_keys, picked, mode);
            if let Some(k) = first.filter(|_| mode != BoxMode::Remove) {
                self.active_key = Some(k);
            }
        }
        if let Some(f) = click_frame {
            self.scene.user_set_frame(f);
        }
        match menu_act {
            Some(MenuAct::Copy) => self.copy_keys_or_pose(),
            Some(MenuAct::Paste(m)) => self.paste_keys_or_pose(m),
            Some(MenuAct::Delete) => self.delete_selected_keys(),
            Some(MenuAct::Curve(n, c)) => self.set_selected_keys_curve(n, c),
            Some(MenuAct::CameraCurve(ch, n, c)) => {
                let frames: Vec<u32> = self.sel_keys.iter().filter(|k| k.0 == TrackId::Camera).map(|k| k.1).collect();
                if !frames.is_empty() && ch < 6 {
                    self.checkpoint();
                    let mut count = 0;
                    for k in self.scene.camera_motion.camera.iter_mut().filter(|k| frames.contains(&k.frame)) {
                        k.curves[ch] = c;
                        count += 1;
                    }
                    self.set_status(format!("{} curve “{n}” set on {count} camera key(s)", crate::ui::anim::CAMERA_CHANNELS[ch]));
                }
            }
            Some(MenuAct::ToLayer(li, keep)) => self.selected_keys_to_layer(li, keep),
            Some(MenuAct::Interp(ip)) => {
                self.set_selected_param_interp(ip);
            }
            Some(MenuAct::SelectTrack(tracks)) => {
                self.sel_keys = tracks.iter().flat_map(|t| self.track_frames(t).into_iter().map(move |f| (t.clone(), f))).collect();
                self.set_status(format!("Selected {} key(s) on the row", self.sel_keys.len()));
            }
            Some(MenuAct::SelectFrame(f)) => {
                let mut seen = std::collections::HashSet::new();
                let mut keys = Vec::new();
                for r in self.shown_rows() {
                    // (the short timeline has only flat rows)
                    let tracks = match r {
                        Row::Group { tracks, .. } => tracks,
                        Row::Track { id, .. } => vec![id],
                    };
                    {
                        for t in tracks {
                            if seen.insert(t.clone()) && self.track_frames_in(&t, f, f).contains(&f) {
                                keys.push((t, f));
                            }
                        }
                    }
                }
                self.set_status(format!("Selected {} key(s) at frame {f}", keys.len()));
                self.sel_keys = keys;
            }
            None => {}
        }
        if let Some(delta) = drag_end {
            self.tl.drag_from = None;
            self.tl.drag_delta = 0;
            self.move_selected_keys(delta, dup_drag);
        }
        self.scale_keys_window(&ui.ctx().clone(), pos2(full.center().x, full.top() - 34.0));
        self.marker_windows(&ui.ctx().clone(), pos2(full.center().x, full.top() - 34.0));
    }

    /// Move (or with `dup` copy) the selected keys by `delta` frames, one undo step; says how many
    /// other keys they replaced.
    pub fn move_selected_keys(&mut self, delta: i32, dup: bool) {
        let delta = delta.max(-(self.sel_keys.iter().map(|k| k.1).min().unwrap_or(0) as i32));
        if delta != 0 && !self.sel_keys.is_empty() {
            self.checkpoint();
            let mut keys = self.sel_keys.clone();
            let picked: std::collections::HashSet<_> = keys.iter().collect();
            let over = keys.iter().filter(|(t, f)| {
                let to = (t.clone(), (*f as i64 + delta as i64) as u32);
                self.key_exists(&to) && (dup || !picked.contains(&to))
            }).count();
            drop(picked);
            keys.sort_by_key(|k| k.1);
            // Work from the far end so no key is overwritten before it has been handled.
            if delta > 0 {
                keys.reverse();
            }
            let mut moved = Vec::new();
            for (t, f) in keys {
                let to = (f as i64 + delta as i64).max(0) as u32;
                if to == f {
                    moved.push((t, f));
                    continue;
                }
                match &t {
                    TrackId::Camera | TrackId::Light | TrackId::Shadow => {
                        if dup {
                            self.scene.camera_motion.copy_key(&t, f, to);
                        } else {
                            self.scene.camera_motion.move_key(&t, f, to)
                        }
                    }
                    TrackId::Attach(..) | TrackId::Prop(_) => {
                        self.scene.obj_key_op(&t, f, Some(to), dup);
                    }
                    TrackId::FxParam(..) | TrackId::LightParam(..) => {
                        self.param_key_op(&t, f, Some(to), dup);
                    }
                    _ => {
                        if let Some(mi) = self.scene.selected {
                            if dup {
                                self.scene.models[mi].motion.copy_key(&t, f, to);
                            } else {
                                self.scene.models[mi].motion.move_key(&t, f, to);
                            }
                        }
                    }
                }
                moved.push((t, to));
            }
            let n = moved.len();
            if let Some((at, af)) = self.active_key.clone() {
                let to = (af as i64 + delta as i64).max(0) as u32;
                if moved.contains(&(at.clone(), to)) {
                    self.active_key = Some((at, to));
                }
            }
            self.sel_keys = moved;
            let extra = if over > 0 { format!(" ({over} key(s) there were replaced)") } else { String::new() };
            if dup {
                self.set_status(format!("Duplicated {n} key(s), {delta:+} frame(s) away{extra}"));
            } else {
                self.set_status(format!("Moved keys by {delta} frame(s){extra}"));
            }
        }
    }

    /// M: add a marker at the playhead (or rename the one already there).
    pub fn add_marker(&mut self) {
        let f = self.scene.frame.round().max(0.0) as u32;
        if let Some(i) = self.scene.markers.iter().position(|m| m.frame == f) {
            self.tl.marker_edit = Some((i, self.scene.markers[i].name.clone()));
            return;
        }
        self.checkpoint();
        let name = format!("Marker {}", self.scene.markers.len() + 1);
        let i = self.scene.markers.partition_point(|m| m.frame < f);
        self.scene.markers.insert(i, crate::scene::Marker { frame: f, name: name.clone() });
        self.set_status(format!("Added “{name}” at frame {f}. Double-click it on the ruler to rename it."));
    }

    /// Frames between two beats, when the beat grid is on.
    fn beat_len(&self) -> Option<f32> {
        (self.scene.bpm > 0.5).then(|| self.scene.fps * 60.0 / self.scene.bpm)
    }

    /// The marker or beat nearest to `target` (in frames), if it is within `tol` frames.
    pub fn snap_frame(&self, target: f32, tol: f32) -> Option<u32> {
        let mut best: Option<(f32, u32)> = None;
        let mut consider = |f: f32| {
            let d = (f - target).abs();
            if d <= tol && f >= 0.0 && best.map(|b| d < b.0).unwrap_or(true) {
                best = Some((d, f.round() as u32));
            }
        };
        for m in &self.scene.markers {
            consider(m.frame as f32);
        }
        if let Some(len) = self.beat_len() {
            let k = ((target - self.scene.beat_offset) / len).round();
            consider(self.scene.beat_offset + k * len);
        }
        best.map(|b| b.1)
    }

    /// The "Rename marker" and "Beat grid" boxes.
    fn marker_windows(&mut self, ctx: &egui::Context, anchor: egui::Pos2) {
        if let Some((i, mut text)) = self.tl.marker_edit.take() {
            if i < self.scene.markers.len() {
                let mut keep = true;
                let mut apply = false;
                let mut delete = false;
                let frame = self.scene.markers[i].frame;
                egui::Window::new("Rename marker").collapsible(false).resizable(false).pivot(egui::Align2::CENTER_BOTTOM).default_pos(anchor).show(ctx, |ui| {
                    ui.label(RichText::new(format!("Marker at frame {frame}")).color(theme::TEXT_DIM));
                    let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(220.0));
                    if !r.has_focus() && !r.lost_focus() {
                        r.request_focus();
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        apply = true;
                    }
                    ui.horizontal(|ui| {
                        if theme::main_button(ui, crate::ui::icons::CHECK, "OK", Some("Enter"), "Save the name · Enter").clicked() {
                            apply = true;
                        }
                        if theme::action_button(ui, crate::ui::icons::CLOSE, "Cancel", "Keep the old name · Esc").clicked() {
                            keep = false;
                        }
                        if theme::action_button(ui, crate::ui::icons::TRASH, "Delete marker", "Remove this marker · Ctrl+Z brings it back").clicked() {
                            delete = true;
                        }
                    });
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        keep = false;
                    }
                });
                if apply {
                    let name = text.trim().to_string();
                    if !name.is_empty() && name != self.scene.markers[i].name {
                        self.checkpoint();
                        self.scene.markers[i].name = name.clone();
                        self.set_status(format!("Renamed the marker to “{name}”"));
                    }
                } else if delete {
                    self.checkpoint();
                    let m = self.scene.markers.remove(i);
                    self.set_status(format!("Deleted marker “{}”", m.name));
                } else if keep {
                    self.tl.marker_edit = Some((i, text));
                }
            }
        }
        if self.tl.beats_open {
            let mut open = true;
            let has_song = self.scene.audio.is_some();
            egui::Window::new("Beat grid").open(&mut open).collapsible(false).resizable(false).pivot(egui::Align2::CENTER_BOTTOM).default_pos(anchor).show(ctx, |ui| {
                theme::hint(ui, "Draws a line on every beat of the song, so keys can be placed on the beat.");
                egui::Grid::new("beats").num_columns(2).spacing(vec2(8.0, 6.0)).show(ui, |ui| {
                    ui.label("Tempo");
                    let mut bpm = self.scene.bpm;
                    let r = ui.add(egui::DragValue::new(&mut bpm).range(0.0..=400.0).speed(0.1).max_decimals(2).suffix(" BPM")).on_hover_text("Beats per minute of the song; 0 turns the grid off.");
                    if r.drag_started() || r.gained_focus() {
                        self.checkpoint();
                    }
                    if r.changed() {
                        self.scene.bpm = bpm;
                    }
                    ui.end_row();
                    ui.label("First beat at");
                    let mut off = self.scene.beat_offset;
                    let r = ui.add(egui::DragValue::new(&mut off).range(-100_000.0..=100_000.0).speed(0.1).max_decimals(2).prefix("frame ")).on_hover_text("The frame where a beat falls, for example the first drum hit.");
                    if r.drag_started() || r.gained_focus() {
                        self.checkpoint();
                    }
                    if r.changed() {
                        self.scene.beat_offset = off;
                    }
                    ui.end_row();
                });
                ui.horizontal(|ui| {
                    if theme::action_button(ui, crate::ui::icons::BEATS, "Beat here", "A beat falls on the playhead's frame").clicked() {
                        self.checkpoint();
                        self.scene.beat_offset = self.scene.frame.round();
                    }
                    let tip = if has_song { "The first beat is where the song starts" } else { "Add a song first" };
                    if ui.add_enabled_ui(has_song, |ui| theme::action_button(ui, crate::ui::icons::AUDIO, "At song start", tip)).inner.clicked() {
                        self.checkpoint();
                        self.scene.beat_offset = self.scene.audio.as_ref().map(|a| a.offset_frames as f32).unwrap_or(0.0);
                    }
                    let on = self.scene.bpm > 0.0;
                    let tip = if on { "Hide the beat lines (BPM 0)" } else { "The beat lines are already off" };
                    if ui.add_enabled_ui(on, |ui| theme::action_button(ui, crate::ui::icons::CLOSE, "Turn off", tip)).inner.clicked() {
                        self.checkpoint();
                        self.scene.bpm = 0.0;
                    }
                });
                ui.checkbox(&mut self.tl.snap, "Snap dragged keys to markers and beats").on_hover_text("Hold Shift while dragging to turn snapping off for that drag");
                if let Some(len) = self.beat_len() {
                    ui.label(RichText::new(format!("One beat = {len:.2} frames · one bar (4 beats) = {:.1} frames", len * 4.0)).size(theme::TEXT_SM).color(theme::TEXT_DIM));
                }
            });
            self.tl.beats_open = open;
        }
    }

    /// The small "Scale keys" box opened with Alt+S or the ↔ button.
    fn scale_keys_window(&mut self, ctx: &egui::Context, anchor: egui::Pos2) {
        if !self.tl.scale_open {
            return;
        }
        let mut open = true;
        let mut apply = false;
        let cur = self.scene.frame.round() as u32;
        let n = self.sel_keys.len();
        egui::Window::new("Scale keys")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .pivot(egui::Align2::CENTER_BOTTOM)
            .default_pos(anchor)
            .show(ctx, |ui| {
                if n == 0 {
                    ui.label(RichText::new("No keys selected · select some in the timeline").color(theme::TEXT_DIM)).on_hover_text("Click, Shift+click or drag a box over keys");
                    return;
                }
                ui.label(format!("{n} selected key(s), around the playhead (frame {cur})"));
                ui.horizontal(|ui| {
                    ui.label("Amount");
                    ui.add(egui::DragValue::new(&mut self.tl.scale_pct).range(2.0..=1000.0).speed(1.0).suffix(" %"))
                        .on_hover_text("100 % = unchanged · 200 % = twice as long (slower) · 50 % = half as long (faster).");
                    for v in [50.0, 200.0] {
                        let on = (self.tl.scale_pct - v).abs() < 0.01;
                        if theme::chip(ui, &format!("{v:.0} %"), Some(on), &format!("Set the amount to {v:.0} %")).clicked() {
                            self.tl.scale_pct = v;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    if theme::main_button(ui, crate::ui::icons::SCALE_TIME, "Scale", Some("Enter"), "Apply (Enter while this box is open)").clicked() {
                        apply = true;
                    }
                    if theme::action_button(ui, crate::ui::icons::CLOSE, "Cancel", "Close without changes · Esc").clicked() {
                        self.tl.scale_open = false;
                    }
                });
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.tl.scale_open = false;
                }
            });
        if apply {
            self.scale_selected_keys(cur, self.tl.scale_pct / 100.0);
            self.tl.scale_open = false;
        }
        if !open {
            self.tl.scale_open = false;
        }
    }

    fn transport(&mut self, ui: &mut egui::Ui) {
        use crate::ui::icons;
        // Below about 1400 px the play options and the right-hand group fold into a ⋯ menu.
        let compact = ui.available_width() < 1380.0;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = theme::SP_2;
            ui.set_min_height(26.0);
            // 1. Playback
            if icons::icon_button(ui, icons::SKIP_START, "Go to start · Home", false).clicked() {
                self.scene.user_set_frame(self.scene.play_start as f32);
                self.scene.force_reset_physics();
            }
            if icons::icon_button(ui, icons::PREV_KEY, "Previous key · ↓", false).clicked() {
                self.jump_key(false);
            }
            {
                // the one filled button of the bar
                let playing = self.scene.playing;
                let (r, resp) = ui.allocate_exact_size(vec2(32.0, icons::BUTTON), Sense::click());
                let fill = if resp.hovered() { theme::ACCENT } else { theme::ACCENT.linear_multiply(0.85) };
                ui.painter().rect_filled(r, theme::RADIUS, fill);
                icons::paint(ui, if playing { icons::PAUSE } else { icons::PLAY }, r, icons::ICON, theme::TEXT_HI);
                if resp.on_hover_text("Play / pause · Space").clicked() {
                    self.toggle_play();
                }
            }
            if icons::icon_button(ui, icons::STOP, "Stop: back to the start of the range", false).clicked() {
                self.stop();
            }
            if icons::icon_button(ui, icons::NEXT_KEY, "Next key · ↑", false).clicked() {
                self.jump_key(true);
            }
            if icons::icon_button(ui, icons::SKIP_END, "Go to end · End", false).clicked() {
                self.scene.user_set_frame(self.scene.end_frame() as f32);
            }
            theme::toolbar_sep(ui);
            // 2. Time
            let mut f = self.scene.frame.round() as i32;
            let fr = ui.add(egui::DragValue::new(&mut f).range(0..=1_000_000)).on_hover_text("Current frame (← / → step one frame)");
            self.tl.frame_drag = fr.dragged();
            if fr.changed() {
                self.scene.user_set_frame(f as f32);
            }
            ui.label(RichText::new(format!("{:.2}s", self.scene.frame / self.scene.fps)).monospace().color(theme::TEXT_DIM));
            theme::toolbar_sep(ui);
            // 3. Range
            ui.add(egui::DragValue::new(&mut self.scene.play_start).range(0..=1_000_000)).on_hover_text("Play range: first frame");
            ui.label(RichText::new("–").color(theme::TEXT_DIM));
            let end_max = 1_000_000u32;
            ui.add(egui::DragValue::new(&mut self.scene.play_end).range(self.scene.play_start..=end_max)).on_hover_text("Play range: last frame");
            if icons::icon_button(ui, icons::FIT_RANGE, "Fit: range = whole animation", false).clicked() {
                self.scene.play_start = 0;
                self.scene.play_end = self.scene.end_frame().max(30);
            }
            if self.tl_state() == crate::ui::shell::TlView::Short {
                theme::toolbar_sep(ui);
                if theme::button(ui, "Show all tracks").on_hover_text("The whole timeline: groups, bones and expressions").clicked() {
                    self.set_tl_state(crate::ui::shell::TlView::Full);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| self.fold_button(ui));
                return;
            }
            theme::toolbar_sep(ui);
            // 4. Play options (folded into ⋯ when narrow)
            if !compact {
                self.play_options(ui);
                theme::toolbar_sep(ui);
            }
            // 5. Keys
            {
                let (r, resp) = ui.allocate_exact_size(vec2(66.0, icons::BUTTON), Sense::click());
                let fill = if resp.hovered() { theme::KEY } else { theme::KEY.linear_multiply(0.92) };
                ui.painter().rect_filled(r, theme::RADIUS, fill);
                icons::paint(ui, icons::KEY, Rect::from_min_size(r.min + vec2(8.0, 0.0), vec2(icons::ICON, r.height())), 14.0, theme::ON_KEY);
                ui.painter().text(pos2(r.left() + 8.0 + icons::ICON + 6.0, r.center().y), egui::Align2::LEFT_CENTER, "Key", egui::FontId::proportional(theme::TEXT_MD), theme::ON_KEY);
                if resp.on_hover_text("Register key · Enter").clicked() {
                    self.register_selected();
                }
            }
            if ui.add_enabled_ui(!self.sel_keys.is_empty(), |ui| icons::icon_button(ui, icons::TRASH, if self.sel_keys.is_empty() { "Delete selected keys · Del\nNo keys selected: click or drag over keys first" } else { "Delete selected keys · Del" }, false)).inner.clicked() {
                self.delete_selected_keys();
            }
            if icons::icon_button(ui, icons::COPY, "Copy keys / pose · Ctrl+C", false).clicked() {
                self.copy_keys_or_pose();
            }
            if icons::icon_button(ui, icons::PASTE, "Paste at playhead · Ctrl+V", false).clicked() {
                self.paste_keys_or_pose(false);
            }
            if icons::icon_button(ui, icons::PASTE_MIRROR, "Paste mirrored · Ctrl+Shift+V", false).clicked() {
                self.paste_keys_or_pose(true);
            }
            if ui
                .add_enabled_ui(!self.sel_keys.is_empty(), |ui| icons::icon_button(ui, icons::SCALE_TIME, if self.sel_keys.is_empty() { "Scale the selected keys' timing around the playhead · Alt+S\nNo keys selected: click or drag over keys first" } else { "Scale the selected keys' timing around the playhead · Alt+S" }, self.tl.scale_open))
                .inner
                .clicked()
            {
                self.tl.scale_open = true;
            }
            theme::toolbar_sep(ui);
            // 6. How new keys get made: Auto key (a record-style red dot while on), then the
            // curve they get (one dropdown showing each curve's shape and name)
            let r = icons::icon_button(ui, icons::AUTO_KEY, "Auto key: edits become keyframes at the playhead · K", self.auto_key);
            if self.auto_key {
                icons::paint(ui, icons::AUTO_KEY, r.rect, icons::ICON, theme::RECORD);
            }
            if r.clicked() {
                self.toggle_auto_key();
            }
            self.new_key_curve(ui);
            // 7. Right side: snap, zoom (or the ⋯ menu when narrow); the animation fps is on the Render page
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = theme::SP_2;
                self.fold_button(ui);
                if compact {
                    let more = icons::icon_button(ui, icons::MORE, "More: loop, follow, speed, play WAV with frame, snapping and zoom", false);
                    // Settings, not commands: clicks inside keep it open. egui keeps one open popup
                    // at a time, so the menu's own open state is kept apart from it; otherwise
                    // opening the speed dropdown closes the menu (and the dropdown with it).
                    if more.clicked() {
                        self.tl.more_open = !self.tl.more_open;
                    }
                    // a click in an open dropdown's list is not a click outside the menu
                    let list_open = egui::Popup::is_any_open(ui.ctx());
                    let mut open = self.tl.more_open;
                    let shown = egui::Popup::menu(&more).open_bool(&mut open).close_behavior(egui::PopupCloseBehavior::IgnoreClicks).show(|ui| {
                        ui.set_min_width(230.0);
                        ui.label(RichText::new("Playback").size(theme::TEXT_SM).color(theme::TEXT_DIM));
                        ui.horizontal(|ui| self.play_options(ui));
                        ui.separator();
                        ui.label(RichText::new("Timeline").size(theme::TEXT_SM).color(theme::TEXT_DIM));
                        ui.horizontal(|ui| {
                            icons::icon_toggle(ui, &mut self.tl.snap, icons::SNAP, "Snap dragged keys to markers and beats (hold Shift while dragging to turn it off)");
                            self.zoom_slider(ui, 120.0);
                        });
                    });
                    if shown.is_some_and(|r| r.response.clicked_elsewhere()) && !list_open && !more.clicked() {
                        open = false;
                    }
                    self.tl.more_open = open;
                } else {
                    self.tl.more_open = false;
                    let w = (ui.available_width() - 40.0).clamp(30.0, 110.0);
                    self.zoom_slider(ui, w);
                    icons::icon_toggle(ui, &mut self.tl.snap, icons::SNAP, "Snap dragged keys to markers and beats (hold Shift while dragging to turn it off)");
                }
            });
        });
    }

    /// The chevron at the transport's right end: fold the timeline to one line.
    fn fold_button(&mut self, ui: &mut egui::Ui) {
        if crate::ui::icons::icon_button(ui, crate::ui::icons::CHEVRON_DOWN, "Fold the timeline to one line", false).clicked() {
            self.set_tl_state(crate::ui::shell::TlView::Folded);
        }
    }

    /// Loop, follow, speed and "play WAV with frame".
    fn play_options(&mut self, ui: &mut egui::Ui) {
        use crate::ui::icons;
        icons::icon_toggle(ui, &mut self.scene.loop_play, icons::LOOP, "Loop playback over the play range");
        icons::icon_toggle(ui, &mut self.tl.follow, icons::FOLLOW, "Follow: keep the playhead in view when the frame changes");
        let speed = self.scene.speed;
        let slow = (speed - 1.0).abs() > 1e-3;
        let label = RichText::new(format!("{}×", crate::app::fmt_speed(speed)));
        let mut pick: Option<f32> = None;
        theme::combo("speed", if slow { label.color(theme::KEY) } else { label })
            .width(48.0)
            .show_ui(ui, |ui| {
                for v in [0.25f32, 0.5, 1.0] {
                    if ui.selectable_label((speed - v).abs() < 1e-3, format!("{}×", crate::app::fmt_speed(v))).clicked() {
                        pick = Some(v);
                    }
                }
            })
            .response
            .on_hover_text("Preview speed · the song is muted unless 1× · renders use full speed");
        if let Some(v) = pick {
            self.set_speed(v);
        }
        icons::icon_toggle(
            ui,
            &mut self.scene.audio_scrub,
            icons::AUDIO_SCRUB,
            "Play WAV with frame: while stopped, each frame plays its bit of the song",
        );
    }

    /// Timeline zoom slider with the zoom icon.
    fn zoom_slider(&mut self, ui: &mut egui::Ui, width: f32) {
        ui.spacing_mut().slider_width = width;
        ui.add(crate::ui::theme::slider(&mut self.tl.px_per_frame, 0.6..=40.0).logarithmic(true).show_value(false)).on_hover_text("Timeline zoom · Ctrl+wheel");
        let (r, _) = ui.allocate_exact_size(vec2(16.0, crate::ui::icons::BUTTON), Sense::hover());
        crate::ui::icons::paint(ui, crate::ui::icons::ZOOM, r, 14.0, theme::TEXT_DIM);
    }

    /// The dropdown for the curve new keys get; it draws the chosen curve instead of an arrow.
    fn new_key_curve(&mut self, ui: &mut egui::Ui) {
        let presets = Curve::presets();
        let cur_name = presets.iter().find(|(_, c)| *c == self.default_curve).map(|(n, _)| *n).unwrap_or("Custom");
        let tip = "Curve for new keys · existing keys: right-click → Set curve";
        let mut pick: Option<Curve> = None;
        theme::combo("new_key_curve", cur_name)
            .width(96.0)
            .icon({
                let c = self.default_curve;
                move |ui: &egui::Ui, rect: Rect, _visuals: &egui::style::WidgetVisuals, _open: bool| {
                    // a small drawing of the chosen curve instead of the arrow
                    let r = Rect::from_center_size(rect.center(), vec2(rect.width().max(12.0), rect.height().max(10.0)));
                    let pts: Vec<egui::Pos2> = (0..=12)
                        .map(|i| {
                            let x = i as f32 / 12.0;
                            pos2(r.left() + x * r.width(), r.bottom() - c.eval(x).clamp(-0.1, 1.1) * r.height())
                        })
                        .collect();
                    ui.painter().add(egui::Shape::line(pts, Stroke::new(1.6, theme::KEY)));
                }
            })
            .show_ui(ui, |ui| {
                ui.set_min_width(150.0);
                for (n, c) in presets {
                    let on = self.default_curve == c;
                    if crate::ui::anim::curve_choice(ui, c, on, n).on_hover_text(format!("New keys use the “{n}” curve")).clicked() {
                        pick = Some(c);
                        ui.close();
                    }
                }
            })
            .response
            .on_hover_text(tip);
        if let Some(c) = pick {
            self.default_curve = c;
            let n = presets.iter().find(|(_, x)| *x == c).map(|(n, _)| *n).unwrap_or("Custom");
            self.prefs.new_key_curve = n.to_string();
            self.set_status(format!("New keys will use the “{n}” curve"));
        }
    }
}

/// "Camera & light", "Miku", "Miku › 腕" for a Show group key.
fn group_label(key: &str) -> String {
    if key == "stage" {
        return "Camera & light".into();
    }
    key.trim_start_matches("m:").replacen('/', " › ", 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bone(i: usize) -> TrackId {
        TrackId::Bone(format!("b{i}"))
    }

    /// Every track has a key on frames 0, 10, 20 … 100.
    fn every_ten(_: &TrackId, from: u32, to: u32) -> Vec<u32> {
        (0..=100).step_by(10).filter(|f| *f >= from && *f <= to).collect()
    }

    #[test]
    fn a_box_touches_the_rows_its_top_and_bottom_reach_into() {
        // If this fails, a box over the timeline picks rows it doesn't cover, or misses the
        // first or last row it only partly covers.
        let (pitch, h) = (24.0, 22.0);
        assert_eq!(rows_in_box(30.0, 40.0, pitch, h, 10), 1..2, "inside one row");
        assert_eq!(rows_in_box(40.0, 30.0, pitch, h, 10), 1..2, "dragged upwards: the same");
        assert_eq!(rows_in_box(35.0, 80.0, pitch, h, 10), 1..4, "from the middle of row 1 to the middle of row 3");
        assert_eq!(rows_in_box(22.5, 23.5, pitch, h, 10), 1..1, "only the gap between two rows: none");
        assert_eq!(rows_in_box(-50.0, 500.0, pitch, h, 10), 0..10, "past both ends: every row, nothing more");
    }

    #[test]
    fn a_box_picks_the_keys_of_each_row_between_its_left_and_right_edges() {
        // If this fails, a box drag selects keys outside its frames, or only the first row's.
        let (b0, b1) = (bone(0), bone(1));
        let one = keys_in_box(&[std::slice::from_ref(&b0)], 15.0, 42.0, every_ten);
        assert_eq!(one, vec![(b0.clone(), 20), (b0.clone(), 30), (b0.clone(), 40)]);
        let two = keys_in_box(&[std::slice::from_ref(&b0), std::slice::from_ref(&b1)], 42.0, 15.0, every_ten);
        assert_eq!(two.len(), 6, "both rows, dragged right to left: {two:?}");
        assert!(keys_in_box(&[std::slice::from_ref(&b0)], 11.0, 19.0, every_ten).is_empty(), "no key between 11 and 19");
        assert_eq!(keys_in_box(&[std::slice::from_ref(&b0)], -30.0, 0.0, every_ten), vec![(b0.clone(), 0)], "left of frame 0");
    }

    #[test]
    fn a_folded_group_row_in_a_box_picks_its_childrens_keys_once() {
        // If this fails, a box over a folded group misses its bones' keys, or an open group and
        // its own child rows pick the same key twice.
        let kids = [bone(0), bone(1), bone(2)];
        let folded = keys_in_box(&[&kids[..]], 20.0, 20.0, every_ten);
        assert_eq!(folded, kids.iter().map(|t| (t.clone(), 20)).collect::<Vec<_>>());
        let open = keys_in_box(&[&kids[..], std::slice::from_ref(&kids[0]), std::slice::from_ref(&kids[1])], 20.0, 30.0, every_ten);
        assert_eq!(open.len(), 6, "3 bones × 2 frames, no repeats: {open:?}");
    }

    #[test]
    fn shift_adds_a_box_to_the_selection_and_ctrl_takes_it_out() {
        // If this fails, Shift+box drops the keys already selected, Ctrl+box doesn't remove the
        // keys it covers, or a plain box keeps the old selection.
        let k = |f: u32| (bone(0), f);
        let sel = vec![k(0), k(10)];
        assert_eq!(box_selection(&sel, vec![k(20)], BoxMode::Replace), vec![k(20)]);
        assert_eq!(box_selection(&sel, vec![k(10), k(20)], BoxMode::Add), vec![k(0), k(10), k(20)], "no repeats");
        assert_eq!(box_selection(&sel, vec![k(10), k(20)], BoxMode::Remove), vec![k(0)]);
        let ctrl_shift = egui::Modifiers { shift: true, ..egui::Modifiers::COMMAND };
        assert_eq!(BoxMode::of(ctrl_shift), BoxMode::Remove, "Ctrl wins over Shift");
        assert_eq!(BoxMode::of(egui::Modifiers::SHIFT), BoxMode::Add);
        assert_eq!(BoxMode::of(egui::Modifiers::NONE), BoxMode::Replace);
    }

    #[test]
    fn a_box_dragged_to_an_edge_scrolls_that_way_and_faster_further_out() {
        // If this fails, a box drag can't reach keys outside the view (or the view drifts while
        // the mouse is in the middle).
        let area = Rect::from_min_max(pos2(244.0, 100.0), pos2(1600.0, 400.0));
        let dt = 1.0 / 60.0;
        assert_eq!(edge_scroll(area, pos2(900.0, 250.0), dt), (0.0, 0.0), "the middle: still");
        let (_, down) = edge_scroll(area, pos2(900.0, 390.0), dt);
        let (_, down_far) = edge_scroll(area, pos2(900.0, 460.0), dt);
        assert!(down > 0.0 && down_far > down, "{down} {down_far}");
        assert!(edge_scroll(area, pos2(900.0, 105.0), dt).1 < 0.0, "near the top: up");
        assert!(edge_scroll(area, pos2(250.0, 250.0), dt).0 < 0.0, "near the names: earlier frames");
        assert!(edge_scroll(area, pos2(1595.0, 250.0), dt).0 > 0.0, "near the right: later frames");
        assert!((edge_scroll(area, pos2(900.0, 2000.0), dt).1 - 20.0).abs() < 1e-3, "capped at 20 points a frame");
    }

    #[test]
    fn scrolling_mid_drag_keeps_the_box_start_on_its_frame_and_row() {
        // If this fails, the box's start corner slides with the rows or frames scrolled under
        // the mouse, so it selects from the wrong place.
        let before = RowsView { keys_left: 244.0, scroll: 0.0, ppf: 6.0, top: 100.0 };
        let start = before.anchor(pos2(304.0, 160.0));
        assert_eq!(start, BoxAnchor { frame: 10.0, depth: 60.0 });
        // 50 frames to the right and 5 rows (120 points) down
        let after = RowsView { scroll: 50.0, top: -20.0, ..before };
        let p = after.screen(start);
        assert_eq!(p, pos2(304.0 - 50.0 * 6.0, 160.0 - 120.0), "the corner moves with the content");
        assert_eq!(after.anchor(p), start, "and still means frame 10, the same row");
    }

    #[test]
    fn expression_tracks_show_by_default_hide_with_show_and_a_tab_pick_gets_its_row() {
        // If this fails, a model's expression tracks don't reach the timeline (or Show →
        // Expressions / Keyed + selected / the Expressions tab no longer steer them).
        let ctx = egui::Context::default();
        let mut app = crate::selftest_tlperf::headless_app(&ctx);
        let mut d = crate::selftest_tlperf::model(5, 6);
        d.frames.retain(|f| f.items.iter().all(|x| !x.0)); // like many models: no expression frame
        for (i, mo) in d.morphs.iter_mut().enumerate() {
            mo.panel = [1, 2, 3, 4, 4, 0][i];
        }
        let mi = app.scene.add_model(d);
        app.scene.selected = Some(mi);
        app.scene.models[mi].motion.set_morph_key("morph01", crate::motion::MorphKey { frame: 5, weight: 1.0 });
        let morph_rows = |app: &crate::app::App| -> Vec<String> { app.build_rows().iter().filter_map(|r| if let Row::Track { id: TrackId::Morph(n), .. } = r { Some(n.clone()) } else { None }).collect() };
        let groups = |app: &crate::app::App| -> Vec<String> { app.build_rows().iter().filter_map(|r| if let Row::Group { label, .. } = r { Some(label.clone()) } else { None }).collect() };
        assert!(app.tl.show_morphs && crate::uistate::UiState::default().tl_show_morphs, "Expressions is on by default");
        assert_eq!(morph_rows(&app), vec!["morph01"], "Keyed + selected shows the keyed expression");
        assert!(groups(&app).contains(&"Expressions · Eyes".to_string()), "{:?}", groups(&app));
        assert!(!app.show_hides_something(&app.build_rows()));
        app.tl.show_morphs = false;
        assert!(morph_rows(&app).is_empty(), "Show → Expressions off still lists them");
        assert!(app.show_hides_something(&app.build_rows()), "the Show dot doesn't count hidden expression keys");
        app.tl.show_morphs = true;
        // the tab: opening it reveals the expressions; picking an unkeyed one gives it a row
        app.tl.collapsed.insert(format!("{}/morphs/2", app.scene.models[mi].id));
        let raw = || egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(360.0, 600.0))), ..Default::default() };
        let _ = ctx.run_ui(raw(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| app.morph_tab(ui, mi));
        });
        assert!(app.tl.collapsed.is_empty() && app.tl.reveal_morph.is_some(), "opening the tab didn't unfold and reveal the expressions");
        app.sel_morph = Some(4);
        app.reveal_morph_rows(mi, Some(4));
        assert_eq!(morph_rows(&app), vec!["morph01", "morph04"], "a selected unkeyed expression has no row");
        app.tl.tracks = crate::app::TrackFilter::Keyed;
        assert_eq!(morph_rows(&app), vec!["morph01"]);
    }
}
