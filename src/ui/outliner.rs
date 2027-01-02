//! Scene panel: Camera & Light, Audio, and Objects. Objects are models, props and stages, which
//! can be put in groups (groups can hold groups, like collections), dragged between groups by
//! their handle, and hidden a whole group at a time.

use crate::app::App;
use crate::ui::home::ConfirmAction;
use crate::ui::icons;
use crate::ui::theme;
use egui::{vec2, Color32, RichText, Sense, Stroke};
use glam::Vec3;

#[derive(Clone, Copy)]
pub(crate) enum Drag {
    Object(u64),
    Group(u64),
    Light(u64),
}

enum Op {
    Select(usize),
    Object(&'static str, u64),
    MoveObject(u64, Option<u64>),
    NewGroupWith(u64),
    ToggleGroup(u64),
    OpenGroup(u64, bool),
    RenameGroup(u64),
    NewGroup(Option<u64>),
    MoveGroup(u64, Option<u64>),
    Ungroup(u64),
    DeleteGroup(u64),
    RenameDone,
    LoadAnimation,
    SelectLight(u64),
    /// "toggle", "rename", "duplicate", "delete", "save_rig"
    Light(&'static str, u64),
    MoveLight(u64, Option<u64>),
    NewGroupWithLight(u64),
}

const MODEL_COLOR: Color32 = theme::KIND_MODEL;
const STAGE_COLOR: Color32 = theme::KIND_STAGE;
const PROP_COLOR: Color32 = theme::KIND_PROP;
const AUDIO_COLOR: Color32 = theme::KIND_AUDIO;
const CAM_COLOR: Color32 = theme::KIND_CAMERA;
const LIGHT_COLOR: Color32 = theme::KIND_LIGHT;

/// Height of one Scene list row.
pub const ROW_H: f32 = 26.0;
/// The Scene list's fold state, kept with the right panel's sections in ui-state.json.
pub const SCENE_FOLD: &str = "scene.list";
/// The most of the left side the Scene list takes by itself (until its divider is dragged).
pub const SCENE_AUTO_MAX: f32 = 0.35;
/// The bones and expressions below the list always keep at least this much.
pub const BONES_MIN_H: f32 = 140.0;

/// Height of the Scene list's rows area, out of `total` (the left side's height). Until the
/// divider is dragged (`dragged` None) it's just enough for the rows, at most 35 % of the left
/// side; after a drag it's the share it was dragged to. The bones keep at least 140 px, the
/// list at least one row.
pub fn scene_list_height(rows: f32, total: f32, dragged: Option<f32>) -> f32 {
    let h = match dragged {
        Some(share) => total * share,
        None => rows.min(total * SCENE_AUTO_MAX),
    };
    let max = (total - BONES_MIN_H).max(ROW_H);
    h.min(max).max(ROW_H)
}

/// The Scene header's ⋯ menu, in order.
pub const SCENE_MENU: [&str; 8] = ["New group", "Add light", "Load light rig…", "Draw order…", "Load model (.pmx / .pmd)…", "Load prop / stage (.x)…", "Load motion or pose…", "Load song (.wav)…"];

/// The rows pinned at the top of the Scene list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TopRow {
    Camera,
    Song,
}

/// The pinned rows in order: Camera & Light always (every project, new ones too), then the
/// song when there is one.
pub fn top_rows(has_song: bool) -> Vec<TopRow> {
    let mut v = vec![TopRow::Camera];
    if has_song {
        v.push(TopRow::Song);
    }
    v
}

/// The ⋯ menu of an object row (also on right-click), in order. "Load animation file…" and
/// "Reset pose" only show for objects that can move (not .x props).
pub const OBJECT_MENU: [&str; 8] = ["Load animation file…", "Rename", "Duplicate", "Shadows", "Reset pose", "Move to group", "New group with this", "Delete…"];
/// The ⋯ menu of the song row (also on right-click).
pub const SONG_MENU: [&str; 2] = ["Replace with another song…", "Remove…"];
/// The ⋯ menu of the Camera & Light row (also on right-click).
pub const CAMERA_MENU: [&str; 1] = ["Load camera motion…"];
/// The ⋯ menu of a light row (also on right-click).
pub const LIGHT_MENU: [&str; 7] = ["Rename", "Duplicate", "Shadows", "Move to group", "New group with this", "Save lights as my rig…", "Delete…"];
/// The ⋯ menu of a group row (also on right-click).
pub const GROUP_MENU: [&str; 5] = ["Rename", "New group inside", "Move into", "Ungroup (keep objects)", "Delete group and its objects…"];

/// What kind of object a row is: its colour, icon and name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ObjKind {
    Model,
    Stage,
    Prop,
}

impl ObjKind {
    pub fn name(self) -> &'static str {
        match self {
            ObjKind::Model => "Model",
            ObjKind::Stage => "Stage",
            ObjKind::Prop => "Prop",
        }
    }
    pub fn color(self) -> Color32 {
        match self {
            ObjKind::Model => MODEL_COLOR,
            ObjKind::Stage => STAGE_COLOR,
            ObjKind::Prop => PROP_COLOR,
        }
    }
    pub fn icon(self) -> egui::ImageSource<'static> {
        match self {
            ObjKind::Model => icons::MODEL,
            ObjKind::Stage | ObjKind::Prop => icons::STAGE,
        }
    }
}

/// What the old Scene cards said about an object; the row shows the kind, the inspector the rest.
pub struct ObjSummary {
    pub kind: ObjKind,
    /// The file type ("PMX", "X") or "BUILT-IN".
    pub ext: String,
    /// The first line of the model's own comment.
    pub comment: Option<String>,
    /// "304 bones · 113 morphs · 182 physics parts" for characters, else vertices and materials.
    pub counts: String,
    /// The animation line ("No animation", "250 keys · to frame 240 · dance.vmd"), for objects
    /// that can move; None for .x props.
    pub anim: Option<String>,
}

pub fn object_summary(m: &crate::scene::ModelInstance) -> ObjSummary {
    let character = !m.data.rigid_bodies.is_empty() || m.data.bone_index("上半身").is_some() || m.data.bone_index("頭").is_some();
    let (lo, hi) = m.data.bounds();
    let small = (hi - lo).max_element() < 25.0;
    let kind = if m.is_accessory() || (!character && small) {
        ObjKind::Prop
    } else if character {
        ObjKind::Model
    } else {
        ObjKind::Stage
    };
    let comment = m.data.comment.lines().map(str::trim).find(|l| !l.is_empty()).map(str::to_string);
    let counts = if character {
        format!("{} bones · {} morphs{}", m.data.bones.len(), m.data.morphs.len(), if m.data.rigid_bodies.is_empty() { String::new() } else { format!(" · {} physics parts", m.data.rigid_bodies.len()) })
    } else {
        format!("{} vertices · {} materials", m.data.vertices.len(), m.data.materials.len())
    };
    let anim = (!m.is_accessory()).then(|| {
        let keys = m.motion.key_count();
        if keys == 0 {
            "No animation".to_string()
        } else {
            let files: Vec<String> = m.motion_files.iter().map(|p| crate::findfile::display_name(p.file_name().unwrap_or_default())).collect();
            let files = if files.is_empty() { String::new() } else { format!(" · {}", files.join(", ")) };
            format!("{keys} keys · to frame {}{files}", m.motion.max_frame())
        }
    });
    let ext = m.data.path.as_ref().and_then(|p| p.extension()).map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_else(|| "BUILT-IN".into());
    ObjSummary { kind, ext, comment, counts, anim }
}

/// One line of the Scene list: the grip (while the mouse is on the row), a thin strip in the
/// type's colour, then `content` (icon, name, buttons). The returned response is the row's
/// background: click, double-click and right-click anywhere that isn't a button.
pub(crate) fn scene_row(ui: &mut egui::Ui, strip: Option<Color32>, selected: bool, drag: Option<(egui::Id, Drag)>, content: impl FnOnce(&mut egui::Ui)) -> egui::Response {
    let w = ui.available_width();
    let (rect, bg) = ui.allocate_exact_size(vec2(w, ROW_H), Sense::click());
    let hot = ui.rect_contains_pointer(rect);
    let tint = strip.unwrap_or(theme::ACCENT);
    if selected {
        // selected: tinted in the row's type colour
        ui.painter().rect_filled(rect, theme::R_MD, theme::BG2.lerp_to_gamma(tint, 0.25));
        ui.painter().rect_stroke(rect, theme::R_MD, Stroke::new(1.0, tint.linear_multiply(0.85)), egui::StrokeKind::Inside);
    } else if hot {
        ui.painter().rect_filled(rect, theme::R_MD, theme::BG2);
    }
    if bg.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let mut row = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(3.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
    row.spacing_mut().item_spacing.x = theme::SP_2;
    // The grip is always there, only painted while the mouse is on the row: adding it only on
    // hover moved the automatic ids of everything after it, so a ⋯ menu lost its button (and
    // closed) as soon as the mouse left the row.
    match drag {
        Some((did, payload)) => {
            let show = hot || row.ctx().is_being_dragged(did);
            row.dnd_drag_source(did, payload, |ui| handle(ui, show)).response.on_hover_text("Drag onto a group · or below the list for no group");
        }
        None => {
            // the grip's room (with its spacing), so every name lines up
            let gap = 12.0 + row.spacing().item_spacing.x;
            row.add_space(gap);
        }
    }
    if let Some(c) = strip {
        let (r, _) = row.allocate_exact_size(vec2(3.0, ROW_H - 10.0), Sense::hover());
        row.painter().rect_filled(r, theme::R_SM, c);
    }
    content(&mut row);
    // keyboard focus (Tab): the same 1 px accent outline as every other control
    theme::focus_ring(ui, &bg);
    bg
}

/// A row's type icon.
fn kind_icon(ui: &mut egui::Ui, icon: egui::ImageSource<'static>, color: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(16.0, 18.0), Sense::hover());
    icons::paint(ui, icon, r, 15.0, color);
}

/// The id of a Scene ⋯ button, from what it belongs to ("obj" + object id, "group" + group id,
/// "song", "camera", "scene"): its menu's open state is kept under it, so it must not change
/// while the menu is open.
pub fn more_id(what: &str, n: u64) -> egui::Id {
    egui::Id::NULL.with(("scene_more", what, n))
}

/// The ⋯ button at a row's right end (`id` from `more_id`), opening `menu`.
fn more_button(ui: &mut egui::Ui, id: egui::Id, tip: &str, menu: impl FnOnce(&mut egui::Ui)) -> egui::Response {
    let more = icons::icon_button_id(ui, id, icons::MORE, tip, false);
    egui::Popup::menu(&more).show(menu);
    more
}

/// The grip icon to grab an object or group by (painted only when `show`).
fn handle(ui: &mut egui::Ui, show: bool) {
    let (r, _) = ui.allocate_exact_size(vec2(12.0, 18.0), Sense::hover());
    if show {
        icons::paint(ui, icons::GRIP, r, 14.0, theme::TEXT_DIM);
    }
}

/// Fold / unfold chevron; true when clicked.
fn chevron(ui: &mut egui::Ui, collapsed: bool, tip: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, theme::RADIUS, theme::DRAG_SHADOW);
    }
    icons::paint(ui, if collapsed { icons::CHEVRON_RIGHT } else { icons::CHEVRON_DOWN }, r, 14.0, theme::TEXT_HI);
    resp.on_hover_text(tip).clicked()
}

/// Eye button: `display` while shown, `eye-off` while hidden; true when clicked.
fn eye(ui: &mut egui::Ui, visible: bool, tip: &str) -> bool {
    icons::icon_button(ui, if visible { icons::DISPLAY } else { icons::EYE_OFF }, tip, false).clicked()
}

/// A small picture of the song, with where the playhead is (`at`: 0 – 1).
pub fn waveform(ui: &mut egui::Ui, peaks: &[f32], at: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, theme::R_SM, theme::BG0);
    if peaks.is_empty() {
        return;
    }
    let n = r.width().max(1.0) as usize;
    for k in 0..n {
        let idx = k * peaks.len() / n;
        let v = peaks[idx.min(peaks.len() - 1)] * r.height() * 0.45;
        let x = r.left() + k as f32;
        p.line_segment([egui::pos2(x, r.center().y - v), egui::pos2(x, r.center().y + v)], Stroke::new(1.0, AUDIO_COLOR.linear_multiply(0.7)));
    }
    let x = r.left() + at.clamp(0.0, 1.0) * r.width();
    p.line_segment([egui::pos2(x, r.top()), egui::pos2(x, r.bottom())], Stroke::new(2.0, theme::TEXT_HI));
}

impl App {
    /// The list of groups for "Move to…" menus: (id, indented name).
    fn group_choices(&self) -> Vec<(u64, String)> {
        fn walk(app: &App, parent: Option<u64>, depth: usize, out: &mut Vec<(u64, String)>) {
            for g in app.scene.groups.iter().filter(|g| g.parent == parent) {
                out.push((g.id, format!("{}{}", "   ".repeat(depth), g.name)));
                walk(app, Some(g.id), depth + 1, out);
            }
        }
        let mut v = Vec::new();
        walk(self, None, 0, &mut v);
        v
    }

    /// The Scene list's header: "SCENE" (click to fold the list to this one line; remembered),
    /// + Add and the ⋯ menu. Returns whether the list is open.
    pub fn scene_header(&mut self, ui: &mut egui::Ui) -> bool {
        let open = self.sections_open.get(SCENE_FOLD).copied().unwrap_or(true);
        let mut ops: Vec<Op> = Vec::new();
        let mut toggle = false;
        ui.add_space(theme::SP_2);
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = theme::SP_2;
                let more = icons::icon_button_id(ui, more_id("scene", 0), icons::MORE, "More: new group, load one kind of file", false);
                egui::Popup::menu(&more).show(|ui| {
                    for item in SCENE_MENU {
                        let load = match item {
                            "New group" => {
                                if ui.button(item).clicked() {
                                    ops.push(Op::NewGroup(None));
                                    ui.close();
                                }
                                continue;
                            }
                            "Add light" => {
                                ui.menu_button(item, |ui| {
                                    for k in crate::material::LightKind::ALL {
                                        if ui.button(k.label()).clicked() {
                                            self.add_light(k);
                                            ui.close();
                                        }
                                    }
                                });
                                continue;
                            }
                            "Load light rig…" => {
                                ui.menu_button(item, |ui| self.light_rig_menu(ui));
                                ui.separator();
                                continue;
                            }
                            "Draw order…" => {
                                if ui.button(item).on_hover_text("The order models and props are drawn in: how see-through parts of one show over another").clicked() {
                                    self.show_draw_order = true;
                                    ui.close();
                                }
                                continue;
                            }
                            "Load model (.pmx / .pmd)…" => "model",
                            "Load prop / stage (.x)…" => "accessory",
                            "Load motion or pose…" => "animation",
                            _ => "audio",
                        };
                        if ui.button(item).clicked() {
                            self.load_dialog(load);
                            ui.close();
                        }
                    }
                });
                // the one Add button, next to the menu
                if icons::icon_text_button(ui, icons::PLUS, "Add", "Add models, stages, props, dances, poses, cameras and songs · or drop files").clicked() {
                    self.open_dialog();
                }
                // the rest of the line folds the list
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
                let hot = resp.hovered();
                if hot {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let col = if hot { theme::TEXT_HI } else { theme::TEXT };
                let chev = egui::Rect::from_min_size(r.left_top() + vec2(2.0, 0.0), vec2(14.0, r.height()));
                icons::paint(ui, if open { icons::CHEVRON_DOWN } else { icons::CHEVRON_RIGHT }, chev, 13.0, col);
                let n = self.scene.models.len() + self.scene.lights.len() + usize::from(self.scene.audio.is_some());
                let title = if open { "SCENE".to_string() } else { format!("SCENE  ({n})") };
                ui.painter().text(egui::pos2(r.left() + 20.0, r.center().y), egui::Align2::LEFT_CENTER, title, egui::FontId::proportional(theme::TEXT_MD), col);
                theme::focus_ring(ui, &resp);
                toggle = resp.on_hover_text(if open { "Click to fold the Scene list (more room for the bones)" } else { "Click to show the Scene list" }).clicked();
            });
        });
        if toggle {
            self.sections_open.insert(SCENE_FOLD.to_string(), !open);
        }
        for op in ops {
            self.apply_op(op);
        }
        open != toggle
    }

    /// The Scene list's rows (under `scene_header`, in their own scroll area).
    pub fn scene_panel(&mut self, ui: &mut egui::Ui) {
        let mut ops: Vec<Op> = Vec::new();
        // Text in the rows must not catch clicks: the whole row selects its object.
        ui.style_mut().interaction.selectable_labels = false;
        ui.spacing_mut().item_spacing.y = theme::SP_1;
        // ── Pinned: Camera & Light (always, first), then the song
        for row in top_rows(self.scene.audio.is_some()) {
            match row {
                TopRow::Camera => self.camera_row(ui),
                TopRow::Song => self.song_row(ui),
            }
        }
        if self.scene.models.is_empty() && self.scene.lights.is_empty() && self.scene.groups.is_empty() && self.scene.audio.is_none() {
            if theme::empty_state(ui, icons::MODEL, "No models yet · drop files here", Some((icons::PLUS, "Add", "Add models, stages, props, dances, poses, cameras and songs · or drop files"))) {
                self.open_dialog();
            }
        }

        // ── Objects and groups
        let choices = self.group_choices();
        self.object_tree(ui, None, &choices, &mut ops);
        // files the project uses that weren't found (their work is kept)
        if self.missing_rows(ui) {
            self.open_missing_window();
        }
        if egui::DragAndDrop::has_payload_of_type::<Drag>(ui.ctx()) {
            let (_, dropped) = ui.dnd_drop_zone::<Drag, ()>(egui::Frame::new().inner_margin(6).corner_radius(6), |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Drop here to move to the top level").size(theme::TEXT_SM).color(theme::TEXT_DIM));
            });
            match dropped.as_deref() {
                Some(Drag::Object(id)) => ops.push(Op::MoveObject(*id, None)),
                Some(Drag::Group(id)) => ops.push(Op::MoveGroup(*id, None)),
                Some(Drag::Light(id)) => ops.push(Op::MoveLight(*id, None)),
                None => {}
            }
        }
        for op in ops {
            self.apply_op(op);
        }
    }

    pub fn select_camera(&mut self) {
        self.sel_camera = true;
        self.sel_audio = false;
        self.sel_light = None;
    }

    pub fn select_audio(&mut self) {
        self.sel_audio = true;
        self.sel_camera = false;
        self.sel_light = None;
    }

    /// The Camera & Light menu (⋯ and right-click).
    fn camera_menu(&mut self, ui: &mut egui::Ui) {
        for item in CAMERA_MENU {
            if ui.button(item).on_hover_text("A camera / light motion file (.vmd)").clicked() {
                self.load_dialog("motion");
                ui.close();
            }
        }
    }

    fn camera_row(&mut self, ui: &mut egui::Ui) {
        let (cam, light) = (self.scene.camera_motion.camera.len(), self.scene.camera_motion.light.len());
        let bg = scene_row(ui, Some(CAM_COLOR), self.sel_camera, None, |ui| {
            kind_icon(ui, icons::CAMERA, CAM_COLOR);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                more_button(ui, more_id("camera", 0), "More: load camera motion", |ui| self.camera_menu(ui));
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new("Camera & Light").color(theme::TEXT_HI)).truncate());
                });
            });
        });
        bg.context_menu(|ui| self.camera_menu(ui));
        let tip = if cam + light == 0 { "Camera & Light · no keys yet".to_string() } else { format!("Camera & Light · {cam} camera keys · {light} light keys") };
        if bg.on_hover_text(tip).clicked() {
            self.select_camera();
        }
    }

    /// The song menu (⋯ and right-click): what was picked.
    fn song_menu(ui: &mut egui::Ui, act: &mut Option<&'static str>) {
        for item in SONG_MENU {
            let b = if item == "Remove…" { egui::Button::new(RichText::new(item).color(theme::ERROR)) } else { egui::Button::new(item) };
            if ui.add(b).clicked() {
                *act = Some(if item == "Remove…" { "remove" } else { "replace" });
                ui.close();
            }
        }
    }

    fn song_row(&mut self, ui: &mut egui::Ui) {
        let Some(a) = &self.scene.audio else { return };
        let name = crate::findfile::display_name(a.path.file_name().unwrap_or_default());
        let ext = a.path.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_default();
        let (muted, vol, dur) = (a.muted, a.volume, a.info.duration);
        let mut act: Option<&'static str> = None;
        let bg = scene_row(ui, Some(AUDIO_COLOR), self.sel_audio, None, |ui| {
            kind_icon(ui, icons::AUDIO, AUDIO_COLOR);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                more_button(ui, more_id("song", 0), "More: replace or remove the song", |ui| Self::song_menu(ui, &mut act));
                let icon = if muted || vol <= 0.0 { "🔇" } else { "🔊" };
                if ui.add(egui::Button::new(icon).min_size(theme::BUTTON_MIN).frame(false)).on_hover_text(if muted { "Unmute" } else { "Mute (also leaves the song out of video exports)" }).clicked() {
                    act = Some("mute");
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new(&name).color(if muted { theme::TEXT_DIM } else { theme::TEXT_HI })).truncate());
                });
            });
        });
        bg.context_menu(|ui| Self::song_menu(ui, &mut act));
        if bg.on_hover_text(format!("Song · {ext} · {dur:.1} s")).clicked() {
            self.select_audio();
        }
        match act {
            Some("replace") => self.load_dialog("audio"),
            Some("remove") => self.ask("Remove the song?", &format!("“{name}” will be taken out of the project (the file stays on disk)."), "Remove", ConfirmAction::RemoveAudio),
            Some("mute") => {
                if let Some(t) = self.scene.audio.as_mut() {
                    t.muted = !t.muted;
                }
            }
            _ => {}
        }
    }

    /// Audio properties (the right panel's Song tab).
    pub fn audio_props(&mut self, ui: &mut egui::Ui) {
        if !self.fold(ui, "song", "Audio properties", None, true) {
            return;
        }
        let fps = self.scene.fps.max(1.0);
        let playhead = self.scene.frame.round() as i32;
        let Some(t) = self.scene.audio.as_mut() else {
            ui.label(RichText::new("No song loaded.").color(theme::TEXT_DIM));
            return;
        };
        let name = crate::findfile::display_name(t.path.file_name().unwrap_or_default());
        let at = (self.scene.frame - t.offset_frames as f32) / fps / t.info.duration.max(0.01);
        let mut fixes: Vec<crate::app::ValueFix> = Vec::new();
        theme::card(ui, |ui| {
            ui.set_width(ui.available_width());
            // the song's file name and path can be copied
            ui.add(egui::Label::new(RichText::new(&name).strong()).truncate().selectable(true)).on_hover_text(t.path.display().to_string());
            waveform(ui, &t.info.peaks, at);
            ui.label(RichText::new(format!("{:.1} s · {} Hz · {} channel(s) · plays frames {} – {}", t.info.duration, t.info.sample_rate, t.info.channels, t.offset_frames, t.offset_frames + (t.info.duration * fps).round() as i32)).size(theme::TEXT_XS).color(theme::TEXT_DIM));
            ui.add_space(theme::SP_2);
            ui.horizontal(|ui| {
                let icon = if t.muted || t.volume <= 0.0 { "🔇" } else { "🔊" };
                if ui.add(egui::Button::new(icon).min_size(theme::BUTTON_MIN).frame(false)).on_hover_text(if t.muted { "Unmute" } else { "Mute (also leaves the song out of video exports)" }).clicked() {
                    t.muted = !t.muted;
                }
                let mut pct = t.volume * 100.0;
                ui.spacing_mut().slider_width = (ui.available_width() - 110.0).max(60.0);
                let r = ui.add_enabled(!t.muted, crate::ui::theme::slider(&mut pct, 0.0..=200.0).suffix("%").step_by(1.0).trailing_fill(true))
                    .on_hover_text("Song volume for playback and video export. 100% = as recorded.").on_disabled_hover_text("The song is muted: unmute it to change its volume");
                if r.changed() {
                    t.volume = (pct / 100.0).clamp(0.0, 2.0);
                }
                vlabel!(ui, fixes, "Volume", 0.0, t.volume, 1.0, [] |a| a.scene.audio.as_mut().map(|t| &mut t.volume));
            });
            ui.horizontal(|ui| {
                vlabel!(ui, fixes, "Starts at frame", 0.0, t.offset_frames, 0, [] |a| a.scene.audio.as_mut().map(|t| &mut t.offset_frames));
                ui.add(egui::DragValue::new(&mut t.offset_frames).range(-1_000_000..=1_000_000).speed(0.25))
                    .on_hover_text("Start frame of the song · negative skips its beginning");
                ui.label(RichText::new(format!("{:+.2} s", t.offset_frames as f32 / fps)).size(theme::TEXT_XS).color(theme::TEXT_DIM));
            });
            theme::action_grid(ui, 4, |g| {
                for (label, d, tip) in [("−10", -10, "10 frames earlier"), ("−1", -1, "1 frame earlier"), ("+1", 1, "1 frame later"), ("+10", 10, "10 frames later")] {
                    let icon = if d < 0 { crate::ui::icons::PREV_KEY } else { crate::ui::icons::NEXT_KEY };
                    if g.button(true, icon, label, tip).clicked() {
                        t.offset_frames += d;
                    }
                }
                if g.wide(true, crate::ui::icons::MARKER, "At playhead", "Start the song at the current frame").clicked() {
                    t.offset_frames = playhead;
                }
            });
        });
        self.apply_value_fixes(fixes);
        ui.checkbox(&mut self.scene.audio_scrub, RichText::new("Play WAV with frame").size(theme::TEXT_SM))
            .on_hover_text("While stopped, moving to a frame plays that bit of the song");
        ui.horizontal(|ui| {
            if theme::button(ui, "Replace song…").clicked() {
                self.load_dialog("audio");
            }
            if theme::button(ui, RichText::new("Remove…").color(theme::ERROR)).clicked() {
                self.ask("Remove the song?", &format!("“{name}” will be taken out of the project (the file stays on disk)."), "Remove", ConfirmAction::RemoveAudio);
            }
        });
    }

    fn object_tree(&mut self, ui: &mut egui::Ui, parent: Option<u64>, choices: &[(u64, String)], ops: &mut Vec<Op>) {
        let groups: Vec<(u64, String, bool, bool)> = self.scene.groups.iter().filter(|g| g.parent == parent).map(|g| (g.id, g.name.clone(), g.visible, g.open)).collect();
        for (gid, name, vis, open) in groups {
            self.group_row(ui, gid, &name, vis, open, choices, ops);
            if open {
                ui.indent(("group_body", gid), |ui| {
                    self.object_tree(ui, Some(gid), choices, ops);
                    if self.scene.group_object_count(gid) == 0 && !self.scene.groups.iter().any(|g| g.parent == Some(gid)) {
                        ui.label(RichText::new("Empty group · drag objects in").size(theme::TEXT_XS).color(theme::TEXT_DIM));
                    }
                });
            } else {
                // the selection inside a folded group stays in sight (and clickable) under it
                let inside = |g: Option<u64>| matches!(g, Some(g) if self.scene.group_within(g, gid));
                let (models, lights) = self.selected_rows();
                let models: Vec<usize> = models.into_iter().filter(|&i| inside(self.scene.models[i].group)).collect();
                let lights: Vec<u64> = lights.into_iter().filter(|&id| self.scene.light_by_id(id).is_some_and(|k| inside(self.scene.lights[k].group))).collect();
                if !models.is_empty() || !lights.is_empty() {
                    ui.indent(("group_sel", gid), |ui| self.rows_dimmed(ui, &models, &lights, choices, ops));
                }
            }
        }
        let ids: Vec<usize> = (0..self.scene.models.len()).filter(|&i| self.scene.models[i].group == parent).collect();
        for i in ids {
            self.object_row(ui, i, choices, ops);
        }
        let lights: Vec<u64> = self.scene.lights.iter().filter(|l| l.group == parent).map(|l| l.id).collect();
        for id in lights {
            self.light_row(ui, id, choices, ops);
        }
    }

    /// The selected model (or prop) and light, as rows of the Scene list.
    fn selected_rows(&self) -> (Vec<usize>, Vec<u64>) {
        let model = self.scene.selected.filter(|&i| i < self.scene.models.len() && !self.sel_camera && !self.sel_audio && self.sel_light.is_none());
        (model.into_iter().collect(), self.sel_light.into_iter().collect())
    }

    /// Rows shown under a folded header for what's selected inside it, a little dimmed.
    fn rows_dimmed(&mut self, ui: &mut egui::Ui, models: &[usize], lights: &[u64], choices: &[(u64, String)], ops: &mut Vec<Op>) {
        ui.multiply_opacity(0.85);
        for &i in models {
            self.object_row(ui, i, choices, ops);
        }
        for &id in lights {
            self.light_row(ui, id, choices, ops);
        }
    }

    /// The Scene list folded: the selected object still shows as one row under its header.
    pub fn scene_selection_row(&mut self, ui: &mut egui::Ui) {
        let mut ops: Vec<Op> = Vec::new();
        ui.style_mut().interaction.selectable_labels = false;
        if self.sel_camera {
            self.camera_row(ui);
        } else if self.sel_audio && self.scene.audio.is_some() {
            self.song_row(ui);
        } else {
            let (models, lights) = self.selected_rows();
            if models.is_empty() && lights.is_empty() {
                return;
            }
            let choices = self.group_choices();
            self.rows_dimmed(ui, &models, &lights, &choices, &mut ops);
        }
        for op in ops {
            self.apply_op(op);
        }
    }

    /// A light's menu (⋯ and right-click).
    fn light_menu(ui: &mut egui::Ui, id: u64, group: Option<u64>, shadows: bool, choices: &[(u64, String)], ops: &mut Vec<Op>) {
        for item in LIGHT_MENU {
            match item {
                "Shadows" => {
                    if ui.add(egui::Button::selectable(shadows, "Shadows")).on_hover_text("This light's objects throw shadows (on or off for each light)").clicked() {
                        ops.push(Op::Light("shadows", id));
                        ui.close();
                    }
                }
                "Move to group" => {
                    ui.separator();
                    ui.menu_button(item, |ui| {
                        if ui.add_enabled(group.is_some(), egui::Button::new("No group")).on_disabled_hover_text("Not in a group").clicked() {
                            ops.push(Op::MoveLight(id, None));
                            ui.close();
                        }
                        for (gid, gname) in choices {
                            if ui.add_enabled(group != Some(*gid), egui::Button::new(gname)).on_disabled_hover_text("Already in this group").clicked() {
                                ops.push(Op::MoveLight(id, Some(*gid)));
                                ui.close();
                            }
                        }
                    });
                }
                "New group with this" => {
                    if ui.button(item).clicked() {
                        ops.push(Op::NewGroupWithLight(id));
                        ui.close();
                    }
                }
                "Delete…" => {
                    ui.separator();
                    if ui.button(RichText::new(item).color(theme::ERROR)).clicked() {
                        ops.push(Op::Light("delete", id));
                        ui.close();
                    }
                }
                _ => {
                    let what = match item {
                        "Rename" => "rename",
                        "Duplicate" => "duplicate",
                        _ => "save_rig",
                    };
                    let tip = if what == "save_rig" { "Keep every extra light of the scene as a rig for other projects (Scene ⋯ → Load light rig…)" } else { "" };
                    if ui.button(item).on_hover_text(tip).clicked() {
                        ops.push(Op::Light(what, id));
                        ui.close();
                    }
                }
            }
        }
    }

    fn light_row(&mut self, ui: &mut egui::Ui, id: u64, choices: &[(u64, String)], ops: &mut Vec<Op>) {
        let Some(k) = self.scene.light_by_id(id) else { return };
        let (on, shown, name, group, kind, color, follows, shadows) = {
            let l = &self.scene.lights[k];
            (l.light.enabled, l.shown(), l.light.name.clone(), l.group, l.light.kind, l.light.color, l.attach.is_some(), l.shadows)
        };
        let sel = self.sel_light == Some(id);
        let renaming = matches!(&self.renaming, Some((rid, _)) if *rid == id);
        let mut rename_buf = self.renaming.as_ref().filter(|r| r.0 == id).map(|r| r.1.clone()).unwrap_or_default();
        let did = ui.make_persistent_id(("drag_light", id));
        let bg = scene_row(ui, Some(LIGHT_COLOR), sel, Some((did, Drag::Light(id))), |ui| {
            kind_icon(ui, icons::LIGHT, LIGHT_COLOR);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                more_button(ui, more_id("light", id), "More: rename, duplicate, move to group, save as a rig, delete", |ui| Self::light_menu(ui, id, group, shadows, choices, ops));
                if eye(ui, on, if on { "Turn this light off" } else { "Turn this light on" }) {
                    ops.push(Op::Light("toggle", id));
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    if renaming {
                        let r = ui.add(egui::TextEdit::singleline(&mut rename_buf).desired_width(ui.available_width()));
                        r.request_focus();
                        if r.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            ops.push(Op::RenameDone);
                        }
                    } else {
                        // its colour, as a small dot
                        let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                        let c = Color32::from_rgb((color[0].min(1.0) * 255.0) as u8, (color[1].min(1.0) * 255.0) as u8, (color[2].min(1.0) * 255.0) as u8);
                        ui.painter().circle_filled(r.center(), 4.5, if shown { c } else { c.linear_multiply(0.35) });
                        ui.add(egui::Label::new(RichText::new(&name).color(if shown { theme::TEXT_HI } else { theme::TEXT_DIM })).truncate());
                    }
                });
            });
        });
        if renaming {
            if let Some(r) = self.renaming.as_mut() {
                r.1 = rename_buf;
            }
        }
        bg.context_menu(|ui| Self::light_menu(ui, id, group, shadows, choices, ops));
        let hidden = if on && !shown { " · off with its group" } else { "" };
        let follow = if follows { " · follows a bone" } else { "" };
        let shade = if shadows { " · throws shadows" } else { "" };
        let bg = bg.on_hover_text(format!("{}{follow}{shade}{hidden}\nClick to select · double-click to rename · right-click for more", kind.label()));
        if bg.double_clicked() {
            ops.push(Op::SelectLight(id));
            ops.push(Op::Light("rename", id));
        } else if bg.clicked() {
            ops.push(Op::SelectLight(id));
        }
    }

    /// A group's menu (⋯ and right-click).
    fn group_menu(&self, ui: &mut egui::Ui, gid: u64, choices: &[(u64, String)], ops: &mut Vec<Op>) {
        for item in GROUP_MENU {
            match item {
                "Rename" => {
                    if ui.button(item).clicked() {
                        ops.push(Op::RenameGroup(gid));
                        ui.close();
                    }
                }
                "New group inside" => {
                    if ui.button(item).clicked() {
                        ops.push(Op::NewGroup(Some(gid)));
                        ui.close();
                    }
                }
                "Move into" => {
                    ui.menu_button(item, |ui| {
                        if ui.button("Top level").clicked() {
                            ops.push(Op::MoveGroup(gid, None));
                            ui.close();
                        }
                        for (cid, cname) in choices {
                            if !self.scene.group_within(*cid, gid) && ui.button(cname).clicked() {
                                ops.push(Op::MoveGroup(gid, Some(*cid)));
                                ui.close();
                            }
                        }
                    });
                }
                "Ungroup (keep objects)" => {
                    ui.separator();
                    if ui.button(item).clicked() {
                        ops.push(Op::Ungroup(gid));
                        ui.close();
                    }
                }
                _ => {
                    if ui.button(RichText::new(item).color(theme::ERROR)).clicked() {
                        ops.push(Op::DeleteGroup(gid));
                        ui.close();
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn group_row(&mut self, ui: &mut egui::Ui, gid: u64, name: &str, vis: bool, open: bool, choices: &[(u64, String)], ops: &mut Vec<Op>) {
        let count = self.scene.group_object_count(gid);
        let shown = self.scene.group_shown(gid);
        let did = ui.make_persistent_id(("drag_group", gid));
        let bg = scene_row(ui, None, false, Some((did, Drag::Group(gid))), |ui| {
            if chevron(ui, !open, if open { "Fold" } else { "Unfold" }) {
                ops.push(Op::OpenGroup(gid, !open));
            }
            kind_icon(ui, icons::FOLDER_OPEN, theme::KEY);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                more_button(ui, more_id("group", gid), "More: rename, new group inside, move, ungroup, delete", |ui| self.group_menu(ui, gid, choices, ops));
                if eye(ui, vis, if vis { "Hide everything in this group" } else { "Show this group" }) {
                    ops.push(Op::ToggleGroup(gid));
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    match &mut self.renaming {
                        Some((rid, buf)) if *rid == gid => {
                            let r = ui.add(egui::TextEdit::singleline(buf).desired_width((ui.available_width() - 24.0).max(40.0)));
                            r.request_focus();
                            if r.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                ops.push(Op::RenameDone);
                            }
                        }
                        _ => {
                            ui.add(egui::Label::new(RichText::new(name).strong().color(if shown { theme::TEXT_HI } else { theme::TEXT_DIM })).truncate());
                            ui.label(RichText::new(format!("({count})")).size(theme::TEXT_XS).color(theme::TEXT_DIM));
                        }
                    }
                });
            });
        });
        // objects and groups dragged onto the row go into the group
        let rect = bg.rect;
        if ui.rect_contains_pointer(rect) && egui::DragAndDrop::has_payload_of_type::<Drag>(ui.ctx()) {
            ui.painter().rect_stroke(rect, theme::R_MD, Stroke::new(1.5, theme::ACCENT), egui::StrokeKind::Inside);
            if ui.input(|i| i.pointer.any_released()) {
                match egui::DragAndDrop::take_payload::<Drag>(ui.ctx()).as_deref() {
                    Some(Drag::Object(id)) => ops.push(Op::MoveObject(*id, Some(gid))),
                    Some(Drag::Group(id)) if *id != gid => ops.push(Op::MoveGroup(*id, Some(gid))),
                    Some(Drag::Light(id)) => ops.push(Op::MoveLight(*id, Some(gid))),
                    _ => {}
                }
            }
        }
        bg.context_menu(|ui| self.group_menu(ui, gid, choices, ops));
        let bg = bg.on_hover_text("Click to fold · double-click to rename · right-click for more");
        if bg.double_clicked() {
            ops.push(Op::RenameGroup(gid));
        } else if bg.clicked() {
            ops.push(Op::OpenGroup(gid, !open));
        }
    }

    /// An object's menu (⋯ and right-click).
    fn object_menu(ui: &mut egui::Ui, id: u64, i: usize, can_move: bool, shadows: bool, group: Option<u64>, choices: &[(u64, String)], ops: &mut Vec<Op>) {
        for item in OBJECT_MENU {
            match item {
                "Shadows" => {
                    if ui.add(egui::Button::selectable(shadows, "Shadows")).on_hover_text("This object throws shadows (it's still lit and shadowed with this off)").clicked() {
                        ops.push(Op::Object("shadows", id));
                        ui.close();
                    }
                }
                "Load animation file…" | "Reset pose" if !can_move => {}
                "Load animation file…" => {
                    if ui.button(item).on_hover_text("A dance (.vmd / .hmo) or pose (.vpd) for this object").clicked() {
                        ops.push(Op::Select(i));
                        ops.push(Op::LoadAnimation);
                        ui.close();
                    }
                }
                "Move to group" => {
                    ui.separator();
                    ui.menu_button(item, |ui| {
                        if ui.add_enabled(group.is_some(), egui::Button::new("No group")).on_disabled_hover_text("Not in a group").clicked() {
                            ops.push(Op::MoveObject(id, None));
                            ui.close();
                        }
                        for (gid, gname) in choices {
                            if ui.add_enabled(group != Some(*gid), egui::Button::new(gname)).on_disabled_hover_text("Already in this group").clicked() {
                                ops.push(Op::MoveObject(id, Some(*gid)));
                                ui.close();
                            }
                        }
                    });
                }
                "New group with this" => {
                    if ui.button(item).clicked() {
                        ops.push(Op::NewGroupWith(id));
                        ui.close();
                    }
                }
                "Delete…" => {
                    ui.separator();
                    if ui.button(RichText::new(item).color(theme::ERROR)).clicked() {
                        ops.push(Op::Object("delete", id));
                        ui.close();
                    }
                }
                _ => {
                    let what = match item {
                        "Rename" => "rename",
                        "Duplicate" => "duplicate",
                        _ => "reset",
                    };
                    if ui.button(item).clicked() {
                        ops.push(Op::Object(what, id));
                        ui.close();
                    }
                }
            }
        }
    }

    fn object_row(&mut self, ui: &mut egui::Ui, i: usize, choices: &[(u64, String)], ops: &mut Vec<Op>) {
        let sel = self.scene.selected == Some(i) && !self.sel_camera && !self.sel_audio && self.sel_light.is_none();
        let sum = object_summary(&self.scene.models[i]);
        let (id, vis, shown, name, group, can_move, shadows) = {
            let m = &self.scene.models[i];
            (m.id, m.visible, m.shown(), m.name().to_string(), m.group, !m.is_accessory(), m.casts_shadow)
        };
        // broken links repaired when the file was read (empty for a correct file)
        let repairs = self.scene.models.get(i).map(|m| m.data.repairs_text()).unwrap_or_default();
        let renaming = matches!(&self.renaming, Some((rid, _)) if *rid == id);
        let mut rename_buf = self.renaming.as_ref().filter(|r| r.0 == id).map(|r| r.1.clone()).unwrap_or_default();
        let did = ui.make_persistent_id(("drag_obj", id));
        let bg = scene_row(ui, Some(sum.kind.color()), sel, Some((did, Drag::Object(id))), |ui| {
            kind_icon(ui, sum.kind.icon(), sum.kind.color());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                more_button(ui, more_id("obj", id), "More: load animation, rename, duplicate, shadows, reset pose, move to group, delete", |ui| Self::object_menu(ui, id, i, can_move, shadows, group, choices, ops));
                if eye(ui, vis, if vis { "Hide" } else { "Show" }) {
                    ops.push(Op::Object("toggle", id));
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    if renaming {
                        let r = ui.add(egui::TextEdit::singleline(&mut rename_buf).desired_width(ui.available_width()));
                        r.request_focus();
                        if r.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            ops.push(Op::RenameDone);
                        }
                    } else {
                        if !repairs.is_empty() {
                            // (sensing clicks so it wins the hover over the row under it)
                            ui.add(egui::Label::new(RichText::new("⚠").color(theme::KEY).size(theme::TEXT_MD)).sense(Sense::click())).on_hover_text(format!("Repaired when loading: {repairs}\nThe model file had broken links; they were repaired automatically, so it may move a little differently from the original. The file itself isn't changed."));
                        }
                        ui.add(egui::Label::new(RichText::new(&name).color(if shown { theme::TEXT_HI } else { theme::TEXT_DIM })).truncate());
                    }
                });
            });
        });
        if renaming {
            if let Some(r) = self.renaming.as_mut() {
                r.1 = rename_buf;
            }
        }
        bg.context_menu(|ui| Self::object_menu(ui, id, i, can_move, shadows, group, choices, ops));
        let hidden = if vis && !shown { " · hidden by its group" } else { "" };
        let bg = bg.on_hover_text(format!("{} · {}{hidden}\nClick to select · double-click to rename · right-click for more", sum.kind.name(), sum.ext));
        if bg.double_clicked() {
            ops.push(Op::Select(i));
            ops.push(Op::Object("rename", id));
        } else if bg.clicked() {
            ops.push(Op::Select(i));
        }
    }

    fn apply_op(&mut self, op: Op) {
        match op {
            Op::LoadAnimation => self.load_dialog("animation"),
            Op::Select(i) => {
                if i < self.scene.models.len() {
                    self.scene.selected = Some(i);
                    self.sel_camera = false;
                    self.sel_audio = false;
                    self.sel_light = None;
                    if self.sel_bone.map(|b| b >= self.scene.models[i].data.bones.len()).unwrap_or(false) {
                        self.sel_bone = None;
                    }
                }
            }
            Op::RenameDone => {
                if let Some((id, new)) = self.renaming.take() {
                    let new = new.trim().to_string();
                    if !new.is_empty() {
                        if let Some(g) = self.scene.group_index(id) {
                            self.scene.groups[g].name = new;
                        } else if let Some(i) = self.scene.model_by_id(id) {
                            std::sync::Arc::make_mut(&mut self.scene.models[i].data).name = new;
                        } else if let Some(k) = self.scene.light_by_id(id) {
                            self.scene.lights[k].light.name = new;
                        }
                    }
                }
            }
            Op::NewGroup(parent) => {
                let n = self.scene.groups.len() + 1;
                let id = self.scene.new_group(&format!("Group {n}"), parent);
                if let Some(p) = parent.and_then(|p| self.scene.group_index(p)) {
                    self.scene.groups[p].open = true;
                }
                self.renaming = Some((id, format!("Group {n}")));
            }
            Op::NewGroupWith(oid) => {
                if let Some(i) = self.scene.model_by_id(oid) {
                    let parent = self.scene.models[i].group;
                    let n = self.scene.groups.len() + 1;
                    let gid = self.scene.new_group(&format!("Group {n}"), parent);
                    self.scene.models[i].group = Some(gid);
                    self.scene.sync_groups();
                    self.renaming = Some((gid, format!("Group {n}")));
                }
            }
            Op::MoveObject(oid, to) => {
                if let Some(i) = self.scene.model_by_id(oid) {
                    self.scene.models[i].group = to;
                    if let Some(g) = to.and_then(|g| self.scene.group_index(g)) {
                        self.scene.groups[g].open = true;
                    }
                    self.scene.sync_groups();
                }
            }
            Op::MoveGroup(gid, to) => {
                if !self.scene.move_group(gid, to) {
                    self.set_error("A group can't go inside itself");
                }
            }
            Op::ToggleGroup(gid) => {
                if let Some(g) = self.scene.group_index(gid) {
                    self.scene.groups[g].visible = !self.scene.groups[g].visible;
                    self.scene.sync_groups();
                }
            }
            Op::OpenGroup(gid, open) => {
                if let Some(g) = self.scene.group_index(gid) {
                    self.scene.groups[g].open = open;
                }
            }
            Op::RenameGroup(gid) => {
                if let Some(g) = self.scene.group_index(gid) {
                    self.renaming = Some((gid, self.scene.groups[g].name.clone()));
                }
            }
            Op::Ungroup(gid) => {
                let name = self.scene.group_index(gid).map(|g| self.scene.groups[g].name.clone()).unwrap_or_default();
                self.scene.delete_group(gid, true);
                self.set_status(format!("Ungrouped “{name}”; its objects moved up one level"));
            }
            Op::DeleteGroup(gid) => {
                let name = self.scene.group_index(gid).map(|g| self.scene.groups[g].name.clone()).unwrap_or_default();
                let n = self.scene.group_object_count(gid);
                if n == 0 {
                    self.scene.delete_group(gid, false);
                } else {
                    self.ask(
                        "Delete the group and its objects?",
                        &format!("“{name}” and the {n} object(s) inside it, with their keyframes, will be removed from the project. Use Ungroup to keep the objects."),
                        "Delete",
                        ConfirmAction::DeleteGroup(gid),
                    );
                }
            }
            Op::SelectLight(id) => self.select_light(id),
            Op::MoveLight(id, to) => {
                if let Some(k) = self.scene.light_by_id(id) {
                    self.scene.lights[k].group = to;
                    if let Some(g) = to.and_then(|g| self.scene.group_index(g)) {
                        self.scene.groups[g].open = true;
                    }
                    self.scene.sync_groups();
                }
            }
            Op::NewGroupWithLight(id) => {
                if let Some(k) = self.scene.light_by_id(id) {
                    let parent = self.scene.lights[k].group;
                    let n = self.scene.groups.len() + 1;
                    let gid = self.scene.new_group(&format!("Group {n}"), parent);
                    self.scene.lights[k].group = Some(gid);
                    self.scene.sync_groups();
                    self.renaming = Some((gid, format!("Group {n}")));
                }
            }
            Op::Light(what, id) => {
                let Some(k) = self.scene.light_by_id(id) else { return };
                match what {
                    "toggle" => {
                        let l = &mut self.scene.lights[k].light;
                        l.enabled = !l.enabled;
                    }
                    "rename" => self.renaming = Some((id, self.scene.lights[k].light.name.clone())),
                    "shadows" => {
                        self.checkpoint();
                        let o = &mut self.scene.lights[k];
                        o.shadows = !o.shadows;
                        let (n, on) = (o.light.name.clone(), o.shadows);
                        self.set_status(format!("{n}: shadows {}", if on { "on" } else { "off" }));
                    }
                    "duplicate" => self.duplicate_light(id),
                    "save_rig" => self.show_save_rig = true,
                    "delete" => {
                        let name = self.scene.lights[k].light.name.clone();
                        self.ask("Delete the light?", &format!("“{name}” will be removed from the project."), "Delete", ConfirmAction::DeleteLight(id));
                    }
                    _ => {}
                }
            }
            Op::Object(what, id) => {
                let Some(i) = self.scene.model_by_id(id) else { return };
                match what {
                    "toggle" => self.scene.models[i].visible = !self.scene.models[i].visible,
                    "shadows" => {
                        let on = !self.scene.models[i].casts_shadow;
                        self.set_casts_shadow(id, on);
                    }
                    "rename" => self.renaming = Some((id, self.scene.models[i].name().to_string())),
                    "duplicate" => {
                        let (data, motion, attach, pos, rot, scale, group, shadows) = {
                            let m = &self.scene.models[i];
                            ((*m.data).clone(), m.motion.clone(), (m.attach, m.attach_tracks.clone(), m.prop_keys.clone()), m.acc_pos, m.acc_rot, m.acc_scale, m.group, (m.casts_shadow, m.parts.clone()))
                        };
                        let mut data = data;
                        data.name = format!("{} copy", data.name);
                        let ni = self.scene.add_model(data);
                        let m = &mut self.scene.models[ni];
                        m.motion = motion;
                        (m.attach, m.attach_tracks, m.prop_keys) = attach;
                        m.acc_pos = pos + Vec3::new(5.0, 0.0, 0.0);
                        m.acc_rot = rot;
                        m.acc_scale = scale;
                        // the copy keeps its Casts shadows and its parts' settings
                        (m.casts_shadow, m.parts) = shadows;
                        m.group = group;
                        m.world = glam::Mat4::IDENTITY;
                        self.scene.sync_groups();
                        self.set_status("Duplicated (its motion was copied too)");
                    }
                    "reset" => {
                        self.scene.models[i].morph_edit.clear();
                        let n = self.reset_model_pose(i);
                        if self.auto_key {
                            self.set_status(format!("Pose reset{}", self.keyed_note(n)));
                        } else {
                            self.set_status("Pose reset (press Enter to key it, or change frame to undo)");
                        }
                    }
                    "delete" => {
                        let name = self.scene.models[i].name().to_string();
                        let keys = self.scene.models[i].motion.key_count();
                        let extra = if keys > 0 { format!(" Its {keys} keyframes will be lost too.") } else { String::new() };
                        self.ask("Delete from the scene?", &format!("“{name}” will be removed from the project.{extra}"), "Delete", ConfirmAction::DeleteModel(id));
                    }
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folded_group_still_shows_its_selected_object() {
        // If this fails, folding a group (or the Scene list) hides what's selected inside it,
        // so it can't be seen or clicked.
        let ctx = egui::Context::default();
        let mut app = crate::selftest_tlperf::headless_app(&ctx);
        let mi = app.scene.add_model(crate::model::ModelData { name: "Inside".into(), ..Default::default() });
        let g = app.scene.new_group("Folded", None);
        app.scene.models[mi].group = Some(g);
        app.scene.groups.iter_mut().for_each(|x| x.open = false);
        let rows = |app: &mut App| -> usize {
            for t in [0.0, 0.1] {
                let raw = egui::RawInput { time: Some(t), ..Default::default() };
                let _ = ctx.run_ui(raw, |ui| {
                    egui::CentralPanel::default().show(ui, |ui| app.scene_panel(ui));
                });
            }
            // the rows that select something (the eye and ⋯ buttons are small)
            ctx.viewport(|v| v.prev_pass.widgets.layers().flat_map(|(_, w)| w.iter()).filter(|w| w.sense.senses_click() && w.rect.width() > 120.0).count())
        };
        app.scene.selected = None;
        let without = rows(&mut app);
        app.scene.selected = Some(mi);
        (app.sel_camera, app.sel_audio, app.sel_light) = (false, false, None);
        let with = rows(&mut app);
        assert_eq!(with, without + 1, "the selected object shows under its folded group");
    }

    /// The actions the old Scene cards had (Camera & Light, song, object and group cards).
    const OLD_CAMERA: [&str; 1] = ["Load camera motion…"];
    const OLD_SONG: [&str; 2] = ["Replace with another song…", "Remove…"];
    const OLD_OBJECT: [&str; 7] = ["Load animation file…", "Rename", "Duplicate", "Reset pose", "Move to group", "New group with this", "Delete…"];
    const OLD_GROUP: [&str; 5] = ["Rename", "New group inside", "Move into", "Ungroup (keep objects)", "Delete group and its objects…"];

    #[test]
    fn every_action_of_the_old_scene_cards_is_in_a_row_menu() {
        // If this fails, something the big Scene cards could do can no longer be reached from
        // the one-line rows (their ⋯ / right-click menus).
        for a in OLD_CAMERA {
            assert!(CAMERA_MENU.contains(&a), "camera: {a}");
        }
        for a in OLD_SONG {
            assert!(SONG_MENU.contains(&a), "song: {a}");
        }
        for a in OLD_OBJECT {
            assert!(OBJECT_MENU.contains(&a), "object: {a}");
        }
        for a in OLD_GROUP {
            assert!(GROUP_MENU.contains(&a), "group: {a}");
        }
    }

    #[test]
    fn the_inspector_shows_what_the_old_cards_showed() {
        // If this fails, the details that left the Scene list (stats, animation, Load animation,
        // camera keys, Load camera motion, the song's picture) are missing from the right panel.
        let anim = include_str!("anim.rs");
        let header = &anim[anim.find("pub fn model_tab").unwrap()..anim.find("pub fn pose_tab").unwrap()];
        assert!(header.contains("object_summary(") && header.contains("sum.anim") && header.contains("load_dialog(\"animation\")"));
        assert!(header.contains("Hidden by its group") && header.contains("Repaired when loading"));
        let cam = &anim[anim.find("pub fn camera_header").unwrap()..anim.find("pub fn camera_tab").unwrap()];
        assert!(cam.contains("camera keys") && cam.contains("load_dialog(\"motion\")"));
        let me = include_str!("outliner.rs");
        let props = &me[me.find("pub fn audio_props").unwrap()..me.find("fn object_tree").unwrap()];
        assert!(props.contains("waveform("));
    }

    #[test]
    fn the_song_settings_show_in_the_right_panel_only() {
        // If this fails, selecting the song shows "Audio properties" twice again (under the
        // Scene list and in the right panel), or not in the right panel at all.
        let anim = include_str!("anim.rs");
        let left = &anim[anim.find("fn outliner(").unwrap()..];
        let left = &left[..left.find("\n    pub fn ").or_else(|| left.find("\n    fn ")).unwrap()];
        assert!(!left.contains("audio_props"), "the left panel still draws the song settings");
        // a Windows checkout has CRLF line endings
        let insp = include_str!("inspector.rs").replace("\r\n", "\n");
        assert!(insp.contains("(InspCtx::Song, _, _) => self.audio_props(ui)"));
        assert!(insp.contains("if self.sel_audio && self.scene.audio.is_some() {\n            return InspCtx::Song;"));
    }

    #[test]
    fn the_scene_list_starts_as_tall_as_its_rows_but_at_most_35_percent() {
        // If this fails, the Scene list again opens big and pushes the bones down (or cuts its
        // own rows off when they would fit).
        let total = 900.0;
        assert_eq!(scene_list_height(4.0 * ROW_H, total, None), 4.0 * ROW_H);
        assert_eq!(scene_list_height(40.0 * ROW_H, total, None), total * SCENE_AUTO_MAX);
        // never less than a row, and the bones always keep their room
        assert_eq!(scene_list_height(0.0, total, None), ROW_H);
        assert!(scene_list_height(40.0 * ROW_H, 300.0, None) <= 300.0 - BONES_MIN_H);
    }

    #[test]
    fn a_dragged_divider_keeps_its_height() {
        // If this fails, dragging the divider under the Scene list doesn't stick: the list snaps
        // back to its rows' height (or ignores the 35 % cap only when untouched).
        let total = 900.0;
        assert_eq!(scene_list_height(2.0 * ROW_H, total, Some(0.5)), 450.0);
        assert_eq!(scene_list_height(40.0 * ROW_H, total, Some(0.2)), 180.0);
        assert!(scene_list_height(2.0 * ROW_H, total, Some(0.9)) <= total - BONES_MIN_H);
    }

    #[test]
    fn the_fold_state_and_divider_are_remembered_and_old_files_start_small() {
        // If this fails, the Scene list's fold state or dragged height is lost at the next start,
        // or people upgrading keep the old big list instead of the new small default.
        let mut u = crate::uistate::UiState::default();
        u.sections.insert(SCENE_FOLD.to_string(), false);
        u.outliner_split = 0.3;
        u.outliner_split_set = true;
        let back: crate::uistate::UiState = crate::prefs::lenient(serde_json::to_value(&u).unwrap());
        assert_eq!(back.sections.get(SCENE_FOLD), Some(&false));
        assert!(back.outliner_split_set && (back.outliner_split - 0.3).abs() < 1e-6);
        // a ui-state.json from before (a split, no flag): the list fits its rows
        let old: crate::uistate::UiState = crate::prefs::lenient(serde_json::json!({ "outliner_split": 0.55 }));
        assert!(!old.outliner_split_set);
        assert!(!crate::uistate::UiState::default().outliner_split_set);
    }

    #[test]
    fn lights_are_added_loaded_and_managed_from_the_scene_list() {
        // If this fails, extra lights can't be added, loaded as a rig, renamed, grouped, given
        // shadows or deleted from the Scene list (they would need the Effects page again), or
        // selecting a light doesn't show its settings in the right panel.
        assert!(SCENE_MENU.contains(&"Add light") && SCENE_MENU.contains(&"Load light rig…"));
        for a in ["Rename", "Duplicate", "Shadows", "Move to group", "New group with this", "Delete…"] {
            assert!(LIGHT_MENU.contains(&a), "light: {a}");
        }
        let me = include_str!("outliner.rs");
        assert!(me.contains("self.light_row(ui, id, choices, ops)"), "light rows are drawn with the objects of each group");
        let insp = include_str!("inspector.rs").replace("\r\n", "\n");
        assert!(insp.contains("if self.sel_light.is_some() {\n            return InspCtx::Light;"));
        assert!(insp.contains("(InspCtx::Light, _, _) => self.light_inspector(ui)"));
        // the Effects page has no Lights tab (nor its main-light card): the lighting style
        // sits on top of Materials
        let fx = include_str!("fxstack.rs").replace("\r\n", "\n");
        assert!(!fx.contains("FxTab::Lights") && !fx.contains("lights_section") && !fx.contains("light_overlay"));
        assert!(fx.contains("FxTab::Materials => {\n                    self.lighting_style(ui);"));
    }

    #[test]
    fn a_new_project_shows_camera_and_light_as_the_first_row() {
        // If this fails, Camera & Light is hidden again in new projects (or not first), or the
        // old menu item that showed it is back.
        assert_eq!(top_rows(false), vec![TopRow::Camera]);
        assert_eq!(top_rows(true), vec![TopRow::Camera, TopRow::Song]);
        assert!(!SCENE_MENU.iter().any(|m| m.contains("Camera")));
        let me = include_str!("outliner.rs");
        let (menu, quote) = ("Show Camera", "&");
        assert!(!me.contains(&format!("\"{menu} {quote} Light\"")), "the menu item is still drawn");
        let app = include_str!("../app.rs");
        assert!(!app.contains(&["show_camera", "_card"].concat()), "the flag that hid the row is still there");
    }

    /// One frame of a lone object row (with its drag grip and ⋯ menu) at the top left, the mouse
    /// at `at` (`press`: the left button goes down / up there). Returns the ⋯ button's rect and id.
    fn row_frame(ctx: &egui::Context, at: egui::Pos2, press: Option<bool>) -> (egui::Rect, egui::Id) {
        let mut events = vec![egui::Event::PointerMoved(at)];
        if let Some(pressed) = press {
            events.push(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
        }
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0))), events, ..Default::default() };
        let mut out = (egui::Rect::NOTHING, egui::Id::NULL);
        let _ = ctx.run_ui(input, |ui| {
            ui.set_max_width(240.0);
            let did = ui.make_persistent_id(("drag_obj", 7u64));
            scene_row(ui, Some(MODEL_COLOR), false, Some((did, Drag::Object(7))), |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let more = more_button(ui, more_id("obj", 7), "More", |ui| {
                        let _ = theme::button(ui, "Rename");
                    });
                    out = (more.rect, more.id);
                    let _ = theme::button(ui, "eye");
                });
            });
        });
        out
    }

    #[test]
    fn a_row_menu_stays_open_when_the_mouse_leaves_the_row() {
        // If this fails, a Scene row's ⋯ menu closes by itself as soon as the mouse leaves the
        // row (before anything in it can be clicked): its button changed id when the row stopped
        // being hovered, so the open menu no longer belonged to any button.
        let ctx = egui::Context::default();
        let (r, _) = row_frame(&ctx, egui::pos2(400.0, 400.0), None);
        let c = r.center();
        let (_, id_hovered) = row_frame(&ctx, c, None);
        row_frame(&ctx, c, Some(true));
        row_frame(&ctx, c, Some(false));
        assert!(egui::Popup::is_any_open(&ctx), "clicking ⋯ didn't open the menu");
        // the mouse goes away from the row (to the menu, or anywhere)
        let mut id_away = egui::Id::NULL;
        for _ in 0..3 {
            id_away = row_frame(&ctx, egui::pos2(400.0, 400.0), None).1;
        }
        assert_eq!(id_hovered, id_away, "the ⋯ button's id depends on the mouse being on the row");
        assert!(egui::Popup::is_any_open(&ctx), "the menu closed when the mouse left the row");
    }

    #[test]
    fn a_model_summary_has_its_counts_and_animation_and_a_prop_has_no_animation() {
        // If this fails, the inspector header (and the row tooltip) shows the wrong kind, counts
        // or animation line for an object.
        let mut scene = crate::scene::Scene::new();
        let i = scene.add_model(crate::demo::mannequin());
        let m = &scene.models[i];
        let s = object_summary(m);
        assert_eq!(s.kind, ObjKind::Model);
        assert_eq!(s.ext, "BUILT-IN");
        assert!(s.counts.contains(&format!("{} bones", m.data.bones.len())), "{}", s.counts);
        assert_eq!(s.anim.as_deref(), Some("No animation"));
        let mut prop = crate::demo::mannequin();
        prop.is_accessory = true;
        let j = scene.add_model(prop);
        let s = object_summary(&scene.models[j]);
        assert_eq!(s.kind, ObjKind::Prop);
        assert!(s.anim.is_none());
    }
}
