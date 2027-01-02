//! Edit → Preferences… (Ctrl+,): app-wide settings that follow the person (preferences.json).
//! Changes apply at once; settings needing a restart say so. Every setting's name resets it
//! (double-click or right-click), like the value names in the inspector.

use crate::app::App;
use crate::motion::Curve;
use crate::prefs::{Preferences, StartScreen};
use crate::ui::{icons, theme};
use egui::{vec2, Color32, RichText};

const SECTIONS: [&str; 7] = ["General", "Interface", "Animation", "Viewport", "Rendering", "Advanced", "Shortcuts"];

/// The settings in each section (also what the search box looks through).
const ROWS: [&[&str]; 7] = [
    &["Start screen", "Autosave every", "Undo steps", "Recent projects"],
    &["UI scale", "Show hints"],
    &["Curve for new keys", "Same curve for move & rotate", "Curve editor shows", "Frame rate of new projects", "Snap dragged keys", "Follow the playhead", "Mark bones keyed on this frame", "Key rings while playing"],
    &["Orbit speed", "Pan speed", "Zoom speed", "Invert zoom", "Limit vertical orbit", "Navigation gizmo", "Gizmo size", "Transform gizmo size", "Default selection method", "Feet pick IK", "Grid strength", "Bone size"],
    &["ffmpeg location", "Render folder for new projects", "Grid in renders"],
    &["AI connection (MCP)", "MCP port", "Show timings", "Config folder", "Export / import"],
    &[],
];

/// Width of the name column.
const NAME_W: f32 = 200.0;

/// A setting name that isn't a value (nothing to reset), in the name column.
fn plain_name(ui: &mut egui::Ui, name: &str) {
    ui.allocate_ui_with_layout(vec2(NAME_W, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_width(NAME_W);
        ui.add_space(2.0);
        ui.label(RichText::new(name).size(11.5).color(theme::TEXT_DIM));
    });
}

fn matches(q: &str, name: &str) -> bool {
    q.is_empty() || name.to_lowercase().contains(q)
}

fn section_matches(i: usize, q: &str) -> bool {
    if i == 6 {
        return crate::app::SHORTCUTS.iter().any(|(k, d)| matches(q, k) || matches(q, d));
    }
    ROWS[i].iter().any(|n| matches(q, n)) || matches(q, SECTIONS[i])
}

impl App {
    pub fn preferences_window(&mut self, ctx: &egui::Context) {
        if !self.show_prefs {
            return;
        }
        let mut open = true;
        egui::Window::new("Preferences").open(&mut open).default_size([720.0, 480.0]).collapsible(false).show(ctx, |ui| {
            ui.horizontal(|ui| {
                icons::search_field(ui, &mut self.prefs_search, "Search settings", 280.0);
                if !self.prefs_search.is_empty() && ui.small_button("Clear").on_hover_text("Show all settings again").clicked() {
                    self.prefs_search.clear();
                }
            });
            ui.separator();
            let q = self.prefs_search.trim().to_lowercase();
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(130.0);
                    for (i, name) in SECTIONS.iter().enumerate() {
                        let dim = !q.is_empty() && !section_matches(i, &q);
                        let text = RichText::new(*name).color(if dim { theme::TEXT_DIM.linear_multiply(0.6) } else { Color32::from_gray(225) });
                        if ui.add_sized(vec2(126.0, 24.0), egui::Button::selectable(self.prefs_section == i && q.is_empty(), text)).clicked() {
                            self.prefs_section = i;
                            self.prefs_search.clear();
                        }
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| ui.vertical(|ui| {
                    ui.set_min_width(ui.available_width());
                    if q.is_empty() {
                        let i = self.prefs_section;
                        ui.label(RichText::new(SECTIONS[i]).size(16.0).strong());
                        ui.add_space(4.0);
                        self.prefs_section_ui(ui, i, "");
                        if i != 6 {
                            ui.add_space(12.0);
                            if theme::button(ui, "Reset this section").on_hover_text(format!("Put every {} setting back to its default", SECTIONS[i])).clicked() {
                                self.reset_prefs_section(i);
                                self.set_status(format!("{} preferences reset to their defaults", SECTIONS[i]));
                            }
                        }
                    } else {
                        let mut any = false;
                        for i in 0..SECTIONS.len() {
                            if section_matches(i, &q) {
                                any = true;
                                theme::section(ui, SECTIONS[i]);
                                let sq = if matches(&q, SECTIONS[i]) { String::new() } else { q.clone() };
                                self.prefs_section_ui(ui, i, &sq);
                            }
                        }
                        if !any {
                            ui.label(RichText::new("No setting matches that.").color(theme::TEXT_DIM));
                        }
                    }
                }));
            });
        });
        self.show_prefs = open;
    }

    fn reset_prefs_section(&mut self, i: usize) {
        let d = Preferences::default();
        let p = &mut self.prefs;
        match i {
            0 => {
                p.start_screen = d.start_screen;
                p.autosave_minutes = d.autosave_minutes;
                p.undo_steps = d.undo_steps;
            }
            1 => {
                p.ui_scale = d.ui_scale;
                p.show_hints = d.show_hints;
                self.ui_scale_edit = None;
            }
            2 => {
                p.new_key_curve = d.new_key_curve;
                p.same_curve_move_rotate = d.same_curve_move_rotate;
                p.curve_editor_follows = d.curve_editor_follows;
                p.new_project_fps = d.new_project_fps;
                p.snap_default = d.snap_default;
                p.follow_default = d.follow_default;
                p.mark_keyed_bones = d.mark_keyed_bones;
                p.key_rings_while_playing = d.key_rings_while_playing;
            }
            3 => {
                p.orbit_speed = d.orbit_speed;
                p.pan_speed = d.pan_speed;
                p.zoom_speed = d.zoom_speed;
                p.invert_zoom = d.invert_zoom;
                p.limit_vertical_orbit = d.limit_vertical_orbit;
                p.select_method_default = d.select_method_default;
                p.feet_pick_ik = d.feet_pick_ik;
                p.grid_strength = d.grid_strength;
                p.bone_size = d.bone_size;
            }
            4 => {
                p.ffmpeg_path = d.ffmpeg_path;
                p.render_folder = d.render_folder;
                p.grid_in_renders = d.grid_in_renders;
                crate::export::recheck_ffmpeg();
            }
            5 => {
                p.mcp_enabled = d.mcp_enabled;
                p.mcp_port = d.mcp_port;
                p.show_timings = d.show_timings;
            }
            _ => {}
        }
    }

    fn prefs_section_ui(&mut self, ui: &mut egui::Ui, i: usize, q: &str) {
        let d = Preferences::default();
        let show = |name: &str| matches(q, name);
        match i {
            // ── General
            0 => {
                if show("Start screen") {
                    ui.horizontal(|ui| {
                        if theme::reset_name(ui, "Start screen", NAME_W, self.prefs.start_screen != d.start_screen, d.start_screen.label()) {
                            self.prefs.start_screen = d.start_screen;
                        }
                        theme::combo("pref_start", self.prefs.start_screen.label()).show_ui(ui, |ui| {
                            for s in StartScreen::ALL {
                                ui.selectable_value(&mut self.prefs.start_screen, s, s.label());
                            }
                        });
                    });
                }
                if show("Autosave every") {
                    ui.horizontal(|ui| {
                        if let Some(v) = theme::value_label(ui, "Autosave every", NAME_W, self.prefs.autosave_minutes, d.autosave_minutes) {
                            self.prefs.autosave_minutes = v;
                        }
                        ui.add(egui::DragValue::new(&mut self.prefs.autosave_minutes).range(0.0..=120.0).speed(0.1).max_decimals(1).suffix(" min"))
                            .on_hover_text("A backup of the project while it has unsaved changes. 0 = off.");
                        if self.prefs.autosave_minutes <= 0.0 {
                            ui.label(RichText::new("off").color(theme::TEXT_DIM));
                        }
                    });
                }
                if show("Undo steps") {
                    ui.horizontal(|ui| {
                        if let Some(v) = theme::value_label(ui, "Undo steps", NAME_W, self.prefs.undo_steps, d.undo_steps) {
                            self.prefs.undo_steps = v;
                        }
                        ui.add(egui::DragValue::new(&mut self.prefs.undo_steps).range(2..=1000)).on_hover_text("How many edits Ctrl+Z can go back (fewer for very large motions)");
                    });
                }
                if show("Recent projects") {
                    ui.horizontal(|ui| {
                        plain_name(ui, "Recent projects");
                        let (n, pinned) = (self.recent.len(), self.recent.iter().filter(|r| r.pinned).count());
                        ui.label(format!("{n} in the list ({pinned} pinned)"));
                        if ui.add_enabled(n > pinned, egui::Button::new("Clear list").min_size(theme::BUTTON_MIN)).on_hover_text("Forget the recent projects (pinned ones stay; the files aren't touched)").clicked() {
                            let mut v = crate::ui::home::load_recent();
                            v.retain(|r| r.pinned);
                            crate::ui::home::save_recent(&v);
                            self.recent = v;
                            self.set_status("Cleared the recent projects list (pinned ones stay)");
                        }
                    });
                }
            }
            // ── Interface
            1 => {
                if show("UI scale") {
                    let screen = crate::app::screen_points(ui.ctx());
                    ui.horizontal(|ui| {
                        // the slider, reset and Auto only pick a value; the window changes size
                        // on Apply (changing it while dragging moves the slider under the mouse)
                        let cur = self.prefs.ui_scale;
                        let mut want = self.ui_scale_edit.unwrap_or(cur);
                        if let Some(v) = theme::value_label(ui, "UI scale", NAME_W, want, d.ui_scale) {
                            want = v;
                        }
                        let mut pct = (want * 100.0).round();
                        if ui.add(crate::ui::theme::slider(&mut pct, 90.0..=150.0).step_by(5.0).suffix(" %")).on_hover_text("Size of everything in the window: pick a size, then press Apply (Ctrl +/- changes it at once)").changed() {
                            want = pct / 100.0;
                        }
                        let auto_tip = match screen {
                            Some([w, h]) => format!("Pick the size that suits this screen ({w:.0}×{h:.0}): {:.0} %", crate::prefs::auto_ui_scale([w, h]) * 100.0),
                            None => "The screen size isn't known".to_string(),
                        };
                        if ui.add_enabled(screen.is_some(), egui::Button::new("Auto").min_size(theme::BUTTON_MIN)).on_hover_text(auto_tip).on_disabled_hover_text("The system didn't tell the screen size").clicked() {
                            if let Some(sc) = screen {
                                want = crate::prefs::auto_ui_scale(sc);
                            }
                        }
                        let pending = ui_scale_pending(cur, want);
                        if ui.add_enabled(pending.is_some(), egui::Button::new("Apply").min_size(theme::BUTTON_MIN)).on_hover_text(format!("Change the size of everything to {:.0} %", want * 100.0)).on_disabled_hover_text("Pick a different size first").clicked() {
                            self.prefs.ui_scale = want;
                        }
                        if ui.add_enabled(pending.is_some(), egui::Button::new("Cancel").min_size(theme::BUTTON_MIN)).on_hover_text(format!("Keep {:.0} %", cur * 100.0)).clicked() {
                            want = self.prefs.ui_scale;
                        }
                        self.ui_scale_edit = ui_scale_pending(self.prefs.ui_scale, want);
                    });
                }
                if show("Show hints") {
                    ui.horizontal(|ui| {
                        if let Some(v) = theme::value_label(ui, "Show hints", NAME_W, self.prefs.show_hints, d.show_hints) {
                            self.prefs.show_hints = v;
                        }
                        ui.checkbox(&mut self.prefs.show_hints, "").on_hover_text("Short how-to and description lines under panel sections, for beginners");
                    });
                }
            }
            // ── Animation
            2 => {
                if show("Curve for new keys") {
                    ui.horizontal(|ui| {
                        if theme::reset_name(ui, "Curve for new keys", NAME_W, self.prefs.new_key_curve != d.new_key_curve, &d.new_key_curve) {
                            self.prefs.new_key_curve = d.new_key_curve.clone();
                        }
                        theme::combo("pref_curve", &self.prefs.new_key_curve).width(130.0).show_ui(ui, |ui| {
                            ui.set_min_width(150.0);
                            for (n, c) in Curve::presets() {
                                if crate::ui::anim::curve_choice(ui, c, self.prefs.new_key_curve == n, n).clicked() {
                                    self.prefs.new_key_curve = n.to_string();
                                    ui.close();
                                }
                            }
                        });
                    });
                }
                if show("Same curve for move & rotate") {
                    ui.horizontal(|ui| {
                        if let Some(v) = theme::value_label(ui, "Same curve for move & rotate", NAME_W, self.prefs.same_curve_move_rotate, d.same_curve_move_rotate) {
                            self.prefs.same_curve_move_rotate = v;
                        }
                        ui.checkbox(&mut self.prefs.same_curve_move_rotate, "").on_hover_text("The curve editor changes all four curves of a key together");
                    });
                }
                if show("Curve editor shows") {
                    ui.horizontal(|ui| {
                        use crate::prefs::CurveFollow;
                        if theme::reset_name(ui, "Curve editor shows", NAME_W, self.prefs.curve_editor_follows != d.curve_editor_follows, d.curve_editor_follows.label()) {
                            self.prefs.curve_editor_follows = d.curve_editor_follows;
                        }
                        for v in [CurveFollow::SelectedKey, CurveFollow::Playhead] {
                            ui.selectable_value(&mut self.prefs.curve_editor_follows, v, v.label())
                                .on_hover_text(if v == CurveFollow::SelectedKey { "The Interpolation editor shows the key you clicked last, wherever the playhead is" } else { "The Interpolation editor shows only the key under the playhead" });
                        }
                    });
                }
                if show("Frame rate of new projects") {
                    ui.horizontal(|ui| {
                        if let Some(v) = theme::value_label(ui, "Frame rate of new projects", NAME_W, self.prefs.new_project_fps, d.new_project_fps) {
                            self.prefs.new_project_fps = v;
                        }
                        theme::combo("pref_fps", format!("{} fps", self.prefs.new_project_fps)).show_ui(ui, |ui| {
                            for v in [24.0, 30.0, 60.0] {
                                let label = if v == 30.0 { "30 fps (VMD standard)".to_string() } else { format!("{v} fps") };
                                ui.selectable_value(&mut self.prefs.new_project_fps, v, label);
                            }
                        }).response.on_hover_text("Frame rate for new projects · a project keeps its own rate when opened");
                    });
                }
                if show("Snap dragged keys") {
                    ui.horizontal(|ui| {
                        if let Some(v) = theme::value_label(ui, "Snap dragged keys", NAME_W, self.prefs.snap_default, d.snap_default) {
                            self.prefs.snap_default = v;
                        }
                        ui.checkbox(&mut self.prefs.snap_default, "on when the app starts").on_hover_text("Dragged keys snap to markers and beats (hold Shift to turn it off for one drag)");
                    });
                }
                if show("Follow the playhead") {
                    ui.horizontal(|ui| {
                        if let Some(v) = theme::value_label(ui, "Follow the playhead", NAME_W, self.prefs.follow_default, d.follow_default) {
                            self.prefs.follow_default = v;
                        }
                        ui.checkbox(&mut self.prefs.follow_default, "on when the app starts").on_hover_text("The timeline keeps the playhead in view");
                    });
                }
                if show("Mark bones keyed on this frame") {
                    ui.horizontal(|ui| {
                        if let Some(v) = theme::value_label(ui, "Mark bones keyed on this frame", NAME_W, self.prefs.mark_keyed_bones, d.mark_keyed_bones) {
                            self.prefs.mark_keyed_bones = v;
                        }
                        ui.checkbox(&mut self.prefs.mark_keyed_bones, "yellow dot").on_hover_text("A small yellow dot in the middle of each bone that has a key on the current frame");
                    });
                }
                if show("Key rings while playing") {
                    ui.horizontal(|ui| {
                        if theme::reset_name(ui, "Key rings while playing", NAME_W, self.prefs.key_rings_while_playing != d.key_rings_while_playing, "Hide") {
                            self.prefs.key_rings_while_playing = d.key_rings_while_playing;
                        }
                        for (v, label, tip) in [
                            (false, "Hide", "The yellow mark on bones keyed at this frame shows only when the playhead is still, so dense motions don't flicker"),
                            (true, "Show", "Draw the yellow key marks on bones while playing too"),
                        ] {
                            ui.selectable_value(&mut self.prefs.key_rings_while_playing, v, label).on_hover_text(tip);
                        }
                    });
                }
            }
            // ── Viewport
            3 => {
                for (name, which, tip) in [
                    ("Orbit speed", 0, "Right-drag (or Alt+left-drag) turns the view"),
                    ("Pan speed", 1, "Middle-drag (or Shift+right-drag) moves the view"),
                    ("Zoom speed", 2, "The mouse wheel moves closer or further"),
                ] {
                    if !show(name) {
                        continue;
                    }
                    ui.horizontal(|ui| {
                        let v = match which {
                            0 => &mut self.prefs.orbit_speed,
                            1 => &mut self.prefs.pan_speed,
                            _ => &mut self.prefs.zoom_speed,
                        };
                        if let Some(x) = theme::value_label(ui, name, NAME_W, *v, 1.0) {
                            *v = x;
                        }
                        ui.add(crate::ui::theme::slider(v, 0.25..=3.0).logarithmic(true).suffix(" ×")).on_hover_text(tip);
                    });
                }
                if show("Invert zoom") {
                    ui.horizontal(|ui| {
                        if let Some(v) = theme::value_label(ui, "Invert zoom", NAME_W, self.prefs.invert_zoom, d.invert_zoom) {
                            self.prefs.invert_zoom = v;
                        }
                        ui.checkbox(&mut self.prefs.invert_zoom, "wheel up moves away").on_hover_text("Turn the mouse wheel the other way round");
                    });
                }
                if show("Limit vertical orbit") {
                    ui.horizontal(|ui| {
                        if let Some(v) = theme::value_label(ui, "Limit vertical orbit", NAME_W, self.prefs.limit_vertical_orbit, d.limit_vertical_orbit) {
                            self.prefs.limit_vertical_orbit = v;
                        }
                        ui.checkbox(&mut self.prefs.limit_vertical_orbit, "game-style").on_hover_text("On: the view stops just short of straight above or below (±88.8°). Off (like MMD): orbit freely over the top and under the floor");
                    });
                }
                if show("Navigation gizmo") {
                    ui.horizontal(|ui| {
                        if theme::reset_name(ui, "Navigation gizmo", NAME_W, self.prefs.nav_gizmo != d.nav_gizmo, d.nav_gizmo.label()) {
                            self.prefs.nav_gizmo = d.nav_gizmo;
                        }
                        for v in crate::prefs::NavGizmo::ALL {
                            ui.selectable_value(&mut self.prefs.nav_gizmo, v, v.label()).on_hover_text(v.tip());
                        }
                    });
                }
                if show("Gizmo size") {
                    ui.horizontal(|ui| {
                        if let Some(x) = theme::value_label(ui, "Gizmo size", NAME_W, self.prefs.nav_gizmo_size, d.nav_gizmo_size) {
                            self.prefs.nav_gizmo_size = x;
                        }
                        ui.add(crate::ui::theme::slider(&mut self.prefs.nav_gizmo_size, crate::ui::navgizmo::SIZE_MIN..=crate::ui::navgizmo::SIZE_MAX).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)).custom_parser(|t| t.trim().trim_end_matches('%').trim().parse::<f64>().ok().map(|v| v / 100.0)))
                            .on_hover_text("How big the navigation gizmo is in the view (its picture and where it takes clicks)");
                    });
                }
                if show("Transform gizmo size") {
                    ui.horizontal(|ui| {
                        let name = crate::prefs::GIZMO_SIZES[d.gizmo_size as usize].0;
                        if theme::reset_name(ui, "Transform gizmo size", NAME_W, self.prefs.gizmo_size != d.gizmo_size, name) {
                            self.prefs.gizmo_size = d.gizmo_size;
                        }
                        for (i, (label, _)) in crate::prefs::GIZMO_SIZES.iter().enumerate() {
                            ui.selectable_value(&mut self.prefs.gizmo_size, i as u8, *label).on_hover_text("How big the move / rotate gizmo is on screen · − / = change it in the view");
                        }
                    });
                }
                if show("Default selection method") {
                    ui.horizontal(|ui| {
                        use crate::meshpick::SelectMethod;
                        if theme::reset_name(ui, "Default selection method", NAME_W, self.prefs.select_method_default != d.select_method_default, d.select_method_default.label()) {
                            self.prefs.select_method_default = d.select_method_default;
                            self.select_method = d.select_method_default;
                        }
                        for (v, tip) in [
                            (SelectMethod::Bones, "Only the bone dots select (classic)"),
                            (SelectMethod::Mesh, "Click the model's surface to select the bone that moves it; the dots are for show"),
                            (SelectMethod::Both, "A bone dot under the cursor wins; anywhere else on the model picks by surface"),
                        ] {
                            if ui.selectable_value(&mut self.prefs.select_method_default, v, v.label()).on_hover_text(format!("{tip} · what the app starts with (the toolbar, or Q, changes it for now)")).clicked() {
                                self.select_method = v;
                            }
                        }
                    });
                }
                if show("Feet pick IK") {
                    ui.horizontal(|ui| {
                        if let Some(v) = theme::value_label(ui, "Feet pick IK", NAME_W, self.prefs.feet_pick_ik, d.feet_pick_ik) {
                            self.prefs.feet_pick_ik = v;
                        }
                        ui.checkbox(&mut self.prefs.feet_pick_ik, "lower leg and foot select the leg IK").on_hover_text("Clicking the shin or the foot on the model selects 足ＩＫ when IK drives the leg");
                    });
                }
                if show("Grid strength") {
                    ui.horizontal(|ui| {
                        if let Some(x) = theme::value_label(ui, "Grid strength", NAME_W, self.prefs.grid_strength, d.grid_strength) {
                            self.prefs.grid_strength = x;
                        }
                        ui.add(crate::ui::theme::slider(&mut self.prefs.grid_strength, 0.0..=2.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)).custom_parser(|t| t.trim().trim_end_matches('%').trim().parse::<f64>().ok().map(|v| v / 100.0)))
                            .on_hover_text("How strong the floor grid lines are in the view (they turn darker on a bright floor and lighter on a dark one by themselves)");
                    });
                }
                if show("Bone size") {
                    ui.horizontal(|ui| {
                        if let Some(x) = theme::value_label(ui, "Bone size", NAME_W, self.prefs.bone_size, d.bone_size) {
                            self.prefs.bone_size = x;
                        }
                        ui.add(crate::ui::theme::slider(&mut self.prefs.bone_size, 0.5..=2.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)).custom_parser(|t| t.trim().trim_end_matches('%').trim().parse::<f64>().ok().map(|v| v / 100.0)))
                            .on_hover_text("How big bones are drawn in the view: their symbols, the links between them and how close a click must be");
                    });
                }
            }
            // ── Rendering
            4 => {
                if show("ffmpeg location") {
                    ui.horizontal(|ui| {
                        if theme::reset_name(ui, "ffmpeg location", NAME_W, self.prefs.ffmpeg_path.is_some(), "find it automatically") {
                            self.prefs.ffmpeg_path = None;
                            crate::export::set_preferred_ffmpeg(None);
                            crate::export::recheck_ffmpeg();
                        }
                        let now = crate::export::ffmpeg_path();
                        let text = match (&self.prefs.ffmpeg_path, &now) {
                            (Some(p), _) => p.display().to_string(),
                            (None, Some(f)) => format!("found automatically: {}", f.display()),
                            (None, None) => "not found (needed for video export)".into(),
                        };
                        ui.add(egui::Label::new(RichText::new(text).size(11.0)).truncate().selectable(true));
                    });
                    ui.horizontal(|ui| {
                        ui.add_space(NAME_W + 6.0);
                        let pick = if cfg!(windows) { "Choose ffmpeg.exe…" } else { "Choose ffmpeg…" };
                        if theme::button(ui, pick).on_hover_text("Pick the ffmpeg program by hand").clicked() {
                            if let Some(p) = rfd::FileDialog::new().set_title("Where is ffmpeg?").pick_file() {
                                if crate::export::set_ffmpeg_path(&p) {
                                    self.prefs.ffmpeg_path = Some(p.clone());
                                    self.set_status(format!("Using ffmpeg at {}", p.display()));
                                } else {
                                    self.set_error(format!("{} didn't run as ffmpeg", p.display()));
                                }
                            }
                        }
                        if theme::button(ui, "Help…").on_hover_text("How to install ffmpeg").clicked() {
                            self.show_video_help = true;
                        }
                    });
                }
                if show("Grid in renders") {
                    ui.horizontal(|ui| {
                        if let Some(v) = theme::value_label(ui, "Grid in renders", NAME_W, self.prefs.grid_in_renders, d.grid_in_renders) {
                            self.prefs.grid_in_renders = v;
                        }
                        ui.checkbox(&mut self.prefs.grid_in_renders, "show the floor grid in pictures and videos").on_hover_text("Off: the grid is only a guide in the view. Also on the Render page");
                    });
                }
                if show("Render folder for new projects") {
                    ui.horizontal(|ui| {
                        if theme::reset_name(ui, "Render folder for new projects", NAME_W, self.prefs.render_folder.is_some(), "your home folder") {
                            self.prefs.render_folder = None;
                        }
                        let text = self.prefs.render_folder.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| format!("{} (home folder)", crate::export::dirs_home().display()));
                        ui.add(egui::Label::new(RichText::new(text).size(11.0)).truncate().selectable(true));
                    });
                    ui.horizontal(|ui| {
                        ui.add_space(NAME_W + 6.0);
                        if theme::button(ui, "Choose folder…").on_hover_text("Where a new project's video is saved (a project keeps its own place once saved)").clicked() {
                            if let Some(p) = rfd::FileDialog::new().set_title("Render folder for new projects").pick_folder() {
                                self.prefs.render_folder = Some(p);
                            }
                        }
                    });
                }
            }
            // ── Advanced
            5 => {
                let restart = (self.prefs.mcp_enabled, self.prefs.mcp_port) != self.mcp_started;
                if show("AI connection (MCP)") {
                    ui.horizontal(|ui| {
                        if let Some(v) = theme::value_label(ui, "AI connection (MCP)", NAME_W, self.prefs.mcp_enabled, d.mcp_enabled) {
                            self.prefs.mcp_enabled = v;
                        }
                        ui.checkbox(&mut self.prefs.mcp_enabled, "on").on_hover_text("Lets an AI assistant on this computer drive the studio (Help → AI connection)");
                        ui.label(RichText::new("(restart needed)").size(11.0).color(theme::TEXT_DIM));
                    });
                }
                if show("MCP port") {
                    ui.horizontal(|ui| {
                        if let Some(v) = theme::value_label(ui, "MCP port", NAME_W, self.prefs.mcp_port, d.mcp_port) {
                            self.prefs.mcp_port = v;
                        }
                        ui.add_enabled(self.prefs.mcp_enabled, egui::DragValue::new(&mut self.prefs.mcp_port).range(1024..=65535)).on_hover_text("http://127.0.0.1:<port>/mcp");
                        ui.label(RichText::new("(restart needed)").size(11.0).color(theme::TEXT_DIM));
                    });
                }
                if restart && (show("AI connection (MCP)") || show("MCP port")) {
                    ui.label(RichText::new("Restart to use the new AI connection setting").size(11.0).color(theme::KEY));
                }
                if show("Show timings") {
                    ui.horizontal(|ui| {
                        if let Some(v) = theme::value_label(ui, "Show timings", NAME_W, self.prefs.show_timings, d.show_timings) {
                            self.prefs.show_timings = v;
                        }
                        ui.checkbox(&mut self.prefs.show_timings, "").on_hover_text("GPU time, draw calls, how long modifiers take and how long the timeline takes to draw, in the panels");
                    });
                }
                if show("Config folder") {
                    ui.horizontal(|ui| {
                        plain_name(ui, "Config folder");
                        let dir = crate::ui::home::config_dir();
                        if theme::button(ui, "Open config folder").on_hover_text("Preferences, recent projects, presets and physics presets").clicked() {
                            let _ = std::fs::create_dir_all(&dir);
                            crate::ui::links::open_external(dir.as_os_str());
                        }
                        ui.add(egui::Label::new(RichText::new(dir.display().to_string()).size(11.0).color(theme::TEXT_DIM)).truncate().selectable(true));
                    });
                }
                if show("Export / import") {
                    ui.horizontal(|ui| {
                        plain_name(ui, "Export / import");
                        if theme::button(ui, "Export preferences…").on_hover_text("Save these preferences to a file, e.g. for another computer").clicked() {
                            if let Some(p) = rfd::FileDialog::new().set_file_name("hanabi-preferences.json").add_filter("Preferences", &["json"]).save_file() {
                                match crate::prefs::save_json(&p, &self.prefs) {
                                    Ok(()) => self.set_status(format!("Preferences exported to {}", p.display())),
                                    Err(e) => self.set_error(format!("Couldn't export the preferences: {e}")),
                                }
                            }
                        }
                        if theme::button(ui, "Import preferences…").on_hover_text("Use preferences from a file (settings it doesn't have keep their defaults)").clicked() {
                            if let Some(p) = rfd::FileDialog::new().add_filter("Preferences", &["json"]).pick_file() {
                                match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<serde_json::Value>(&t).map_err(|e| e.to_string())) {
                                    Ok(v) => {
                                        let mut np: Preferences = crate::prefs::lenient(v);
                                        np.sanitize();
                                        self.prefs = np;
                                        self.set_status(format!("Preferences imported from {}", p.display()));
                                    }
                                    Err(e) => self.set_error(format!("That file isn't a preferences file: {e}")),
                                }
                            }
                        }
                    });
                }
            }
            // ── Shortcuts (read-only for now)
            _ => {
                ui.label(RichText::new("Shortcuts can't be changed yet").size(11.0).color(theme::TEXT_DIM));
                egui::Grid::new("pref_keys").striped(true).show(ui, |ui| {
                    for &(k, dsc) in crate::app::SHORTCUTS.iter().filter(|(k, dsc)| matches(q, k) || matches(q, dsc)) {
                        ui.label(RichText::new(k).monospace().color(theme::KEY));
                        ui.label(dsc);
                        ui.end_row();
                    }
                });
            }
        }
    }
}

/// The UI scale still waiting for Apply: `want` when it differs from the scale in use.
fn ui_scale_pending(cur: f32, want: f32) -> Option<f32> {
    ((want - cur).abs() > 0.001).then_some(want)
}

#[cfg(test)]
mod tests {
    use super::ui_scale_pending;

    #[test]
    fn a_ui_scale_picked_on_the_slider_waits_for_apply() {
        // If this fails, the Apply / Cancel buttons are shown (or hidden) at the wrong time and a
        // picked UI scale may be lost or never applied.
        assert_eq!(ui_scale_pending(1.0, 1.25), Some(1.25));
        assert_eq!(ui_scale_pending(1.25, 1.25), None);
        assert_eq!(ui_scale_pending(1.0, 1.0 + 1e-5), None);
    }
}
