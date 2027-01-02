//! The one screen every mode shares: the mode rail, the left panel, the view, the right panel,
//! the mode's own dock and the timeline.

/// The mouse over the 3D view itself: None while it is over something on top of the view (the
/// floating bar, a menu, a window), so nothing under those lights up or can be picked.
pub fn view_pointer(ui: &egui::Ui) -> Option<egui::Pos2> {
    ui.input(|i| i.pointer.hover_pos()).filter(|p| ui.ctx().layer_id_at(*p).is_none_or(|l| l == ui.layer_id()))
}

use crate::app::{App, Workspace};
use crate::ui::{icons, theme};
use egui::{pos2, vec2, Rect, Sense, Stroke};

/// The mode rail's width (and a LINE at its right).
pub const RAIL_W: f32 = 64.0;
/// The left panel's width in every mode (and a LINE at its right); it can be dragged wider.
pub const LEFT_W: f32 = 300.0;
/// The right panel's width in Animate and Look (and a LINE at its left).
pub const RIGHT_W: f32 = 320.0;
/// A panel header's height (and a LINE under it).
pub const HEAD_H: f32 = 34.0;
/// The folded timeline's height (a LINE and 30).
pub const FOLDED_H: f32 = 31.0;
/// The short timeline's first height.
pub const SHORT_H: f32 = 160.0;
/// The floating bar's top, from the view's top, and its height.
pub const BAR_TOP: f32 = 10.0;
pub const BAR_H: f32 = 34.0;
/// Where notes over the view start, from its top: under the floating bar.
pub const NOTES_TOP: f32 = BAR_TOP + BAR_H + 8.0;

/// The timeline's three states; each mode remembers its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TlView {
    /// Everything.
    Full,
    /// The transport's first groups, the ruler and one row each for the camera and keyed settings.
    Short,
    /// One line: Play, the frame and a small ruler.
    Folded,
}

impl TlView {
    fn key(self) -> &'static str {
        match self {
            TlView::Full => "full",
            TlView::Short => "short",
            TlView::Folded => "folded",
        }
    }
}

/// A mode's name in ui-state.json, and its timeline's first state.
fn tl_mode(ws: Workspace) -> (&'static str, TlView) {
    match ws {
        Workspace::Animation | Workspace::Graph => ("animate", TlView::Full),
        Workspace::Effects => ("look", TlView::Short),
        Workspace::Color => ("color", TlView::Folded),
        Workspace::Render => ("render", TlView::Short),
    }
}

fn bare() -> egui::Frame {
    egui::Frame::new().fill(theme::BG1)
}

/// A panel's contents in a fixed rectangle, `pad` inside at the left, right and top (none at
/// the bottom: lists run to the edge). Contents that are too wide are cut: they never widen the
/// panel, which would move the view when the mode changes.
pub fn body<R>(ui: &mut egui::Ui, pad: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let r = ui.available_rect_before_wrap();
    let inner = Rect::from_min_max(r.min + vec2(pad, pad), pos2(r.right() - pad, r.bottom()));
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
    c.set_clip_rect(r.intersect(ui.clip_rect()));
    // the theme's spacing again (a header above may have set it to 0)
    c.spacing_mut().item_spacing = ui.ctx().global_style().spacing.item_spacing;
    let out = add(&mut c);
    ui.advance_cursor_after_rect(r);
    out
}

/// Text tabs that wrap onto a second row, a LINE under them; the clicked tab's index.
pub fn tab_row(ui: &mut egui::Ui, tabs: &[(&str, bool)]) -> Option<usize> {
    tab_row_tips(ui, tabs, &[])
}

/// `tab_row` with a tooltip for each tab.
pub fn tab_row_tips(ui: &mut egui::Ui, tabs: &[(&str, bool)], tips: &[String]) -> Option<usize> {
    let mut out = None;
    let r = egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
            ui.horizontal_wrapped(|ui| {
                for (i, (t, on)) in tabs.iter().enumerate() {
                    let g = ui.painter().layout_no_wrap(t.to_string(), egui::FontId::proportional(theme::TEXT_SM), theme::TEXT_HI);
                    let (b, resp) = ui.allocate_exact_size(vec2(g.size().x + 16.0, 26.0), Sense::click());
                    if *on {
                        ui.painter().rect_filled(b, 6.0, theme::ON_FILL);
                    } else if resp.hovered() {
                        ui.painter().rect_filled(b, 6.0, theme::BG3);
                    }
                    let col = if *on || resp.hovered() { theme::TEXT_HI } else { theme::TEXT_DIM };
                    ui.painter().galley_with_override_text_color(b.center() - g.size() * 0.5, g, col);
                    theme::focus_ring(ui, &resp);
                    let resp = match tips.get(i) {
                        Some(tip) => resp.on_hover_text(tip),
                        None => resp,
                    };
                    if resp.clicked() {
                        out = Some(i);
                    }
                }
            });
        })
        .response
        .rect;
    ui.painter().line_segment([pos2(r.left(), r.bottom() + 0.5), pos2(r.right(), r.bottom() + 0.5)], Stroke::new(1.0, theme::LINE));
    ui.add_space(1.0);
    out
}

impl App {
    /// This mode's timeline state (its first one until it is changed).
    pub fn tl_state(&self) -> TlView {
        let (k, first) = tl_mode(self.ws);
        let saved = self.tl_views.get(k).map(String::as_str);
        [TlView::Full, TlView::Short, TlView::Folded].into_iter().find(|v| Some(v.key()) == saved).unwrap_or(first)
    }

    /// Set this mode's timeline state (only what differs from its first state is kept).
    pub fn set_tl_state(&mut self, v: TlView) {
        let (k, first) = tl_mode(self.ws);
        if v == first {
            self.tl_views.remove(k);
        } else {
            self.tl_views.insert(k.to_string(), v.key().to_string());
        }
    }

    /// Unfold: back to this mode's first state (Short where that is the folded one).
    fn unfold_timeline(&mut self) {
        let first = tl_mode(self.ws).1;
        self.set_tl_state(if first == TlView::Folded { TlView::Short } else { first });
    }

    /// Go to a mode: leaves Home, switches, shows the left panel. (Hiding the panel is the rail's
    /// own click on the lit mode; F1–F4 only switch.)
    pub fn go_mode(&mut self, ws: Workspace) {
        self.home = false;
        self.ws = ws;
        self.left_open = true;
    }

    /// A panel's header: the title at x +10, icon buttons right to left from 10 px before the
    /// right edge (the first one added sits at the right end), a LINE under it.
    pub fn panel_head(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEAD_H + 1.0), Sense::hover());
        let p = ui.painter();
        p.line_segment([pos2(r.left(), r.bottom() - 0.5), pos2(r.right(), r.bottom() - 0.5)], Stroke::new(1.0, theme::LINE));
        p.text(pos2(r.left() + 10.0, r.top() + HEAD_H * 0.5), egui::Align2::LEFT_CENTER, title, theme::semi(theme::TEXT_LG), theme::TEXT);
        let inner = Rect::from_min_max(pos2(r.left() + 10.0, r.top() + 4.0), pos2(r.right() - 10.0, r.top() + 30.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            add(ui);
        });
        // (the scope leaves the cursor at its own bottom edge)
        ui.advance_cursor_after_rect(r);
    }

    /// Every mode but the node graph: (right panel if full height), timeline, the mode's dock,
    /// left panel, right panel, then the view in what is left. The view's left edge and top are
    /// the same in every mode, its right edge the same in Animate and Look.
    pub fn studio(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ws = self.ws;
        let has_right = matches!(ws, Workspace::Animation | Workspace::Effects);
        // read once: the switch may flip inside a panel, which would draw that panel twice
        let full = self.inspector_full && has_right;
        let mut insp = Rect::NOTHING;
        if full {
            insp = self.right_panel(ui);
        }
        let tl = self.timeline_dock(ui);
        self.mode_dock(ui);
        if self.left_open {
            self.left_panel(ui, frame);
        }
        if has_right && !full {
            insp = self.right_panel(ui);
        }
        // double-click on the line between the timeline and the right panel: full height on / off
        let edge = ui.scope_id().with_salt(egui::IdSalt::new(if full { "inspector" } else { "timeline" })).with("__resize");
        if let Some(r) = ui.ctx().read_response(edge).filter(|r| r.double_clicked()) {
            if let Some(p) = r.interact_pointer_pos().or_else(|| ui.ctx().pointer_latest_pos()) {
                if crate::ui::anim::on_timeline_panel_line(full, p, tl, insp) {
                    self.set_inspector_full(!full);
                }
            }
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::BG0)).show(ui, |ui| {
            let rect = ui.max_rect();
            match ws {
                Workspace::Render => self.render_view(ui, frame, rect),
                _ => {
                    self.viewport(ui, frame, rect, ws == Workspace::Animation);
                    if ws == Workspace::Color {
                        self.color_split(ui, rect);
                    }
                }
            }
            if !self.left_open {
                self.show_panel_button(ui, rect);
            }
            if ws == Workspace::Color {
                self.view_bar_rect = Rect::NOTHING;
            } else {
                self.view_bar_floating(ui, rect);
            }
        });
    }

    /// The timeline in this mode's state. Each state is its own panel, so each keeps its height.
    fn timeline_dock(&mut self, ui: &mut egui::Ui) -> Rect {
        // a render owns the playhead and the keys: dimmed, and it does nothing (disabled inside
        // the panel: a panel in a disabled scope takes the whole window)
        let locked = self.job.is_some() || self.still_job.is_some();
        let rect = match self.tl_state() {
            TlView::Folded => egui::Panel::bottom("timeline_folded")
                .exact_size(FOLDED_H)
                .resizable(false)
                .show_separator_line(false)
                .frame(bare())
                .show(ui, |ui| {
                    if locked {
                        ui.disable();
                    }
                    self.timeline_folded(ui)
                })
                .response
                .rect,
            s => {
                let (id, d, range) = match s {
                    TlView::Full => ("timeline", (ui.available_height() * 0.3).clamp(170.0, 330.0).round(), 120.0..=700.0),
                    _ => ("timeline_short", SHORT_H, 104.0..=400.0),
                };
                egui::Panel::bottom(id)
                    .resizable(true)
                    .default_size(d)
                    .size_range(range)
                    .frame(bare())
                    .show(ui, |ui| {
                        if locked {
                            ui.disable();
                        }
                        self.timeline(ui)
                    })
                    .response
                    .rect
            }
        };
        // the timeline's editing keys work outside Animate after a click in it, until a click elsewhere
        if ui.input(|i| i.pointer.any_pressed()) {
            self.tl_focus = ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| rect.contains(p));
        }
        rect
    }

    /// The folded timeline: Play, the frame box, "Timeline" (unfold) and a small ruler with the
    /// keys and the playhead (click or drag moves it).
    fn timeline_folded(&mut self, ui: &mut egui::Ui) {
        let r = ui.max_rect();
        ui.painter().line_segment([pos2(r.left(), r.top() + 0.5), pos2(r.right(), r.top() + 0.5)], Stroke::new(1.0, theme::LINE));
        let bar = Rect::from_min_max(r.min + vec2(0.0, 1.0), r.max);
        let left = Rect::from_min_size(bar.min + vec2(8.0, 0.0), vec2(214.0, bar.height()));
        // a detached child: its half-pixel-centred parts must not make the panel taller
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(left).layout(egui::Layout::left_to_right(egui::Align::Center)));
        {
            let ui = &mut c;
            ui.spacing_mut().item_spacing.x = 8.0;
            let (b, resp) = ui.allocate_exact_size(vec2(26.0, 22.0), Sense::click());
            ui.painter().rect_filled(b, 5.0, theme::ACCENT);
            icons::paint(ui, if self.scene.playing { icons::PAUSE } else { icons::PLAY }, b, 12.0, theme::ON_ACCENT);
            if resp.on_hover_text("Play / pause · Space").clicked() {
                self.toggle_play();
            }
            let mut f = self.scene.frame.round() as i32;
            let fr = ui.add_sized(vec2(52.0, 19.0), egui::DragValue::new(&mut f).range(0..=1_000_000)).on_hover_text("Current frame (← / → step one frame)");
            self.tl.frame_drag = fr.dragged();
            if fr.changed() {
                self.scene.user_set_frame(f as f32);
            }
            if ui.add(egui::Button::new((icons::img(icons::CHEVRON_UP, 11.0, theme::TEXT_DIM), egui::RichText::new("Timeline").size(theme::TEXT_XS).color(theme::TEXT_DIM))).frame(false)).on_hover_text("Unfold the timeline").clicked() {
                self.unfold_timeline();
            }
        }
        let keys = Rect::from_min_max(pos2(left.right(), bar.top()), bar.max);
        self.mini_ruler(ui, keys);
    }

    fn mini_ruler(&mut self, ui: &mut egui::Ui, r: Rect) {
        let ppf = self.tl.px_per_frame;
        let scroll = self.tl.scroll;
        let fx = |f: f32| r.left() + (f - scroll) * ppf;
        let p = ui.painter_at(r);
        let step = if ppf >= 12.0 { 5 } else if ppf >= 5.0 { 10 } else if ppf >= 2.0 { 30 } else { 60 };
        let mut f = (scroll as i32 / step) * step;
        while fx(f as f32) < r.right() {
            let x = fx(f as f32);
            p.line_segment([pos2(x, r.top() + 14.0), pos2(x, r.top() + 20.0)], Stroke::new(1.0, theme::BG3));
            p.text(pos2(x + 3.0, r.top() + 3.0), egui::Align2::LEFT_TOP, f.to_string(), egui::FontId::monospace(10.0), theme::TEXT_DIM);
            f += step;
        }
        for k in self.folded_keys() {
            let x = fx(k as f32);
            if x > r.left() - 6.0 && x < r.right() + 6.0 {
                let c = pos2(x, r.top() + 23.0);
                let s = 3.5;
                p.add(egui::Shape::convex_polygon(vec![c + vec2(0.0, -s), c + vec2(s, 0.0), c + vec2(0.0, s), c + vec2(-s, 0.0)], theme::KEY, Stroke::NONE));
            }
        }
        let x = fx(self.scene.frame);
        p.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], Stroke::new(1.5, theme::ACCENT));
        let resp = ui.interact(r, ui.scope_id().with("mini_ruler"), Sense::click_and_drag()).on_hover_text("Click or drag to move the playhead");
        if resp.clicked() || resp.dragged() {
            if let Some(mp) = resp.interact_pointer_pos() {
                self.scene.user_set_frame(((mp.x - r.left()) / ppf + scroll).max(0.0).round());
            }
        }
        self.tl.ruler_scrub = resp.dragged();
    }

    /// The frames the folded strip marks: the selected model's keys, or the camera's.
    fn folded_keys(&self) -> Vec<u32> {
        let mut v: Vec<u32> = match self.tl_model() {
            Some(mi) => self.scene.models[mi].motion.bones.values().flatten().map(|k| k.frame).collect(),
            None => self.scene.camera_motion.camera.iter().map(|k| k.frame).collect(),
        };
        v.sort_unstable();
        v.dedup();
        v
    }

    /// Color's wheels and Look's material nodes: between the view and the timeline.
    fn mode_dock(&mut self, ui: &mut egui::Ui) {
        if self.ws == Workspace::Color {
            egui::Panel::bottom("grade_wheels").resizable(false).exact_size(201.0).show_separator_line(false).frame(bare()).show(ui, |ui| {
                let r = ui.max_rect();
                ui.painter().line_segment([pos2(r.left(), r.top() + 0.5), pos2(r.right(), r.top() + 0.5)], Stroke::new(1.0, theme::LINE));
                ui.add_space(1.0);
                // shortcut: scrolls when the rows are taller than the dock; B6 places them to fit 200 px
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.grade_wheels(ui))
            });
        } else if self.ws == Workspace::Effects && self.fx_tab == crate::app::FxTab::Materials && self.mat_nodes_open && self.mat_sel.is_some() {
            egui::Panel::bottom("mat_nodes").resizable(true).default_size(330.0).size_range(180.0..=800.0).frame(egui::Frame::new().fill(theme::BG0)).show(ui, |ui| self.mat_node_canvas(ui));
        }
    }

    /// The bar floating over the top of the view: the view tools in Animate and Look, the
    /// preview's own buttons in Render. It lies on its own layer, so nothing under it reacts.
    pub fn view_bar_floating(&mut self, ui: &mut egui::Ui, view: Rect) {
        let render = self.ws == Workspace::Render;
        // its width last frame, to centre it
        let wid = egui::Id::NULL.with(("view_bar_w", render));
        let w: f32 = ui.ctx().data(|d| d.get_temp(wid)).unwrap_or(436.0);
        let used = self.view_left_used();
        let x = (view.center().x - w * 0.5).round().max(view.left() + used + 8.0);
        let fr = egui::Frame::new()
            .fill(theme::BG1.gamma_multiply(0.94))
            .stroke(Stroke::new(1.0, theme::BG3))
            .corner_radius(10.0)
            .inner_margin(egui::Margin::same(3))
            .shadow(egui::Shadow { offset: [0, 6], blur: 24, spread: 0, color: egui::Color32::from_black_alpha(115) });
        // room for the buttons: the view less 8 px each side and the frame
        let room = view.width() - used - 16.0 - 8.0;
        let out = egui::Area::new(egui::Id::NULL.with(("view_bar_area", render)))
            .fixed_pos(pos2(x, view.top() + BAR_TOP))
            .order(egui::Order::Middle)
            .constrain_to(view)
            .show(ui.ctx(), |ui| {
                fr.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if render {
                            self.render_bar_items(ui)
                        } else {
                            self.view_bar_items(ui, room)
                        }
                    });
                })
                .response
                .rect
            });
        if (out.inner.width() - w).abs() > 0.5 {
            ui.ctx().data_mut(|d| d.insert_temp(wid, out.inner.width()));
            ui.ctx().request_repaint();
        }
        self.view_bar_rect = out.inner;
    }

    fn bar_sep(ui: &mut egui::Ui) {
        let (r, _) = ui.allocate_exact_size(vec2(1.0, 26.0), Sense::hover());
        ui.painter().rect_filled(Rect::from_center_size(r.center(), vec2(1.0, 16.0)), 0.0, theme::BG3);
    }

    /// The four groups in order; when `room` is short "Physics" drops its word, then the last
    /// groups go into a ⋯ menu (the first one always stays).
    fn view_bar_items(&mut self, ui: &mut egui::Ui, room: f32) {
        let word = ui.painter().layout_no_wrap("Physics".into(), egui::FontId::proportional(theme::TEXT_MD), theme::TEXT).size().x;
        // three 26 px buttons 2 apart are 82; group 3 is three of them and Physics (with its
        // word 9 + 15 + 6 + word + 9)
        let widths = |text: bool| [82.0, 82.0, 84.0 + if text { 39.0 + word } else { 26.0 }, 82.0f32];
        let total = |w: &[f32]| w.iter().sum::<f32>() + 5.0 * (w.len() as f32 - 1.0);
        let text = total(&widths(true)) <= room;
        let w = widths(text);
        let mut shown = w.len();
        while shown > 1 && (if shown < w.len() { total(&w[..shown]) + 5.0 + 26.0 } else { total(&w) }) > room {
            shown -= 1;
        }
        for g in 0..shown {
            if g > 0 {
                Self::bar_sep(ui);
            }
            self.bar_group(ui, g, text);
        }
        if shown < w.len() {
            Self::bar_sep(ui);
            let more = icons::icon_button(ui, icons::MORE, "More view tools (the view is too narrow for all of them)", false);
            egui::Popup::menu(&more).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                for g in shown..w.len() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        self.bar_group(ui, g, true);
                    });
                }
            });
        }
    }

    /// 0 gizmo, 1 selection method, 2 display, physics, onion skin, motion path, 3 render area,
    /// animation camera, follow. Outside Animate the posing buttons are dimmed: they only work there.
    fn bar_group(&mut self, ui: &mut egui::Ui, g: usize, text: bool) {
        use crate::app::{FrameMode, GizmoMode};
        let pose = self.ws == Workspace::Animation;
        const POSE_ONLY: &str = "Works in Animate only";
        match g {
            0 => {
                ui.add_enabled_ui(pose, |ui| {
                    if icons::icon_button(ui, icons::ROTATE, "Rotate · R", self.gizmo == GizmoMode::Rotate).on_disabled_hover_text(POSE_ONLY).clicked() {
                        self.gizmo = GizmoMode::Rotate;
                    }
                    if icons::icon_button(ui, icons::MOVE, "Move · T", self.gizmo == GizmoMode::Move).on_disabled_hover_text(POSE_ONLY).clicked() {
                        self.gizmo = GizmoMode::Move;
                    }
                    icons::icon_toggle(ui, &mut self.gizmo_local, icons::LOCAL_AXES, "Local axes: the gizmo follows the bone's own axes").on_disabled_hover_text(POSE_ONLY);
                });
            }
            1 => {
                ui.add_enabled_ui(pose, |ui| {
                    let items = [
                        (icons::PICK_BONES, "Select by bones: only the bone dots are clickable · Q cycles"),
                        (icons::PICK_MESH, "Select by mesh: click the model's surface to pick the bone that moves it · Q cycles"),
                        (icons::PICK_BOTH, "Select by both: a bone dot wins, anywhere else on the model picks by surface · Q cycles"),
                    ];
                    for (i, (icon, tip)) in items.into_iter().enumerate() {
                        if icons::icon_button(ui, icon, tip, self.select_method.index() == i).on_disabled_hover_text(POSE_ONLY).clicked() {
                            self.select_method = crate::meshpick::SelectMethod::from_index(i);
                            self.mesh_tint = None;
                        }
                    }
                });
            }
            2 => {
                let eye = icons::icon_button(ui, icons::DISPLAY, "Display: effects, bones, floor and grid, physics shapes, render area", false);
                if !self.effects_preview || !self.scene.stage.show_bones || !self.floor_grid_on() {
                    ui.painter().circle_filled(eye.rect.right_top() + vec2(-5.0, 5.0), 2.5, theme::ACCENT);
                }
                egui::Popup::menu(&eye).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                    ui.set_min_width(230.0);
                    let mut fx = self.effects_preview;
                    if ui
                        .add_enabled(pose, egui::Checkbox::new(&mut fx, "Effects  (E)"))
                        .on_hover_text("Off: Animate's view shows only the basic lighting and shadows (faster); renders always use the effects")
                        .on_disabled_hover_text("Look, Color and Render always show the effects")
                        .changed()
                    {
                        self.toggle_effects_preview();
                    }
                    ui.checkbox(&mut self.scene.stage.show_bones, "Bones  (H)");
                    let mut fg = self.floor_grid_on();
                    if ui.checkbox(&mut fg, "Floor & grid  (Shift+G)").changed() {
                        self.toggle_floor_grid();
                    }
                    let mut po = self.phys_overlay_on();
                    if ui.checkbox(&mut po, "Physics shapes + joints  (Shift+P)").changed() {
                        self.toggle_phys_overlay();
                    }
                    ui.separator();
                    ui.label(egui::RichText::new("Render area").size(theme::TEXT_SM).color(theme::TEXT_DIM));
                    for (m, l) in [(FrameMode::Full, "Hidden"), (FrameMode::Guide, "Line"), (FrameMode::Only, "Only the render area")] {
                        ui.radio_value(&mut self.frame_mode, m, l);
                    }
                });
                let open = self.physics_tool_open() && pose;
                let tip = "Physics tool (a tab in the right panel): pick hair and skirt parts in the view, tune them, gravity, wind";
                let b = if text { icons::icon_text_flat(ui, icons::PHYSICS, "Physics", tip, open) } else { icons::icon_button(ui, icons::PHYSICS, tip, open) };
                if b.clicked() {
                    self.go_mode(Workspace::Animation);
                    if self.show_physics {
                        self.show_physics = false;
                    } else if open {
                        // again: back to the Pose tab
                        self.set_insp_tab(crate::ui::inspector::InspCtx::Bone, crate::ui::inspector::InspTab::Pose);
                    } else {
                        self.open_physics_tab();
                    }
                }
                ui.add_enabled_ui(pose, |ui| {
                    if icons::icon_toggle(ui, &mut self.onion, icons::ONION_SKIN, "Onion skin: ghosts at the previous (blue) and next (orange) keys · O").on_disabled_hover_text(POSE_ONLY).changed() {
                        self.onion_cache = None;
                    }
                    if icons::icon_toggle(ui, &mut self.motion_path, icons::MOTION_PATH, "Motion path: where the selected bone travels, a dot per key · P").on_disabled_hover_text(POSE_ONLY).changed() {
                        self.path_cache = None;
                    }
                });
            }
            _ => {
                let shown = self.frame_mode != FrameMode::Full;
                if icons::icon_button(ui, icons::FRAME_GUIDE, "Render area: show or hide its line · Display has \"Only the render area\"", shown).clicked() {
                    self.frame_mode = if shown { FrameMode::Full } else { FrameMode::Guide };
                }
                let has_cam = !self.scene.camera_motion.camera.is_empty();
                if ui.add_enabled_ui(has_cam, |ui| icons::icon_button(ui, icons::CAMERA, "View from the animation camera at the playhead · 0", false)).inner.on_disabled_hover_text("There is no camera motion to go to yet · 0").clicked() {
                    self.view_to_camera();
                }
                let on = self.follow_model || self.follow_bone || (self.track && self.track_applies());
                let f = icons::icon_button(ui, icons::FOLLOW, "Follow: the model, the bone or the camera keys · Reset view", on);
                egui::Popup::menu(&f).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                    ui.set_min_width(200.0);
                    self.follow_menu(ui);
                    ui.separator();
                    if ui.button("Reset view").on_hover_text("Target 0, 10, 0 · angle 0, 0, 0").clicked() {
                        self.reset_view();
                        ui.close();
                    }
                });
            }
        }
    }

    /// Render's bar: Output preview or Free view, then Fit or 100 % (only for the preview).
    fn render_bar_items(&mut self, ui: &mut egui::Ui) {
        if icons::text_flat(ui, "Output preview", !self.render_free).on_hover_text("What the video will show: the render's picture on the camera keys").clicked() {
            self.render_free = false;
        }
        if icons::text_flat(ui, "Free view", self.render_free).on_hover_text("The view of the other modes, to look around · the video still uses the camera keys").clicked() {
            self.render_free = true;
        }
        Self::bar_sep(ui);
        ui.add_enabled_ui(!self.render_free, |ui| {
            if icons::text_flat(ui, "Fit", !self.render_100).on_hover_text("The whole picture in the room there is").on_disabled_hover_text("For the output preview").clicked() {
                self.render_100 = false;
                self.render_pan = vec2(0.0, 0.0);
            }
            if icons::text_flat(ui, "100 %", self.render_100).on_hover_text("One picture pixel per screen pixel · drag with the left button to move it").on_disabled_hover_text("For the output preview").clicked() {
                self.render_100 = true;
            }
        });
    }

    /// Reset view: target 0, 10, 0, angle 0, 0, 0 (the camera keys stay).
    pub fn reset_view(&mut self) {
        self.scene.camera = crate::scene::CameraState::default();
        self.scene.camera_edited = !self.scene.camera_motion.camera.is_empty();
    }

    fn hide_button(&mut self, ui: &mut egui::Ui, mode: &str) {
        if icons::icon_button(ui, icons::PANEL_LEFT, &format!("Hide this panel · the same button in the view, or {mode} on the rail, brings it back"), false).clicked() {
            self.left_open = false;
        }
    }

    /// The way back while the left panel is hidden: the same icon, at the view's top left.
    fn show_panel_button(&mut self, ui: &mut egui::Ui, view: Rect) {
        egui::Area::new(egui::Id::NULL.with("show_left_panel")).fixed_pos(view.left_top() + vec2(8.0, BAR_TOP)).order(egui::Order::Middle).show(ui.ctx(), |ui| {
            egui::Frame::new().fill(theme::BG1.gamma_multiply(0.94)).stroke(Stroke::new(1.0, theme::BG3)).corner_radius(10.0).inner_margin(egui::Margin::same(3)).show(ui, |ui| {
                if icons::icon_button(ui, icons::PANEL_LEFT, "Show the left panel", false).clicked() {
                    self.left_open = true;
                }
            });
        });
    }

    /// The room the "show the left panel" button takes at the view's left edge.
    pub fn view_left_used(&self) -> f32 {
        if self.left_open || self.ws == Workspace::Graph { 0.0 } else { 8.0 + BAR_H }
    }

    /// One width for every mode: the same id, so a drag wider holds in all of them.
    fn left_panel(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        egui::Panel::left("mode_left").resizable(true).default_size(LEFT_W + 1.0).size_range(LEFT_W + 1.0..=480.0).frame(bare()).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            match self.ws {
                Workspace::Animation => {
                    Self::panel_head(ui, "Scene", |ui| self.hide_button(ui, "Animate"));
                    body(ui, 10.0, |ui| self.outliner(ui));
                }
                Workspace::Effects => {
                    let preset = self.graph.preset_name.clone();
                    Self::panel_head(ui, "Look", |ui| {
                        self.hide_button(ui, "Look");
                        if icons::icon_button(ui, icons::WS_GRAPH, "Node graph: see and edit the whole project as nodes · F5", false).clicked() {
                            self.ws = Workspace::Graph;
                        }
                        ui.add_space(4.0);
                        ui.add(egui::Label::new(egui::RichText::new(preset).size(theme::TEXT_XS).color(theme::TEXT_DIM)).truncate());
                    });
                    body(ui, 10.0, |ui| self.fx_left(ui, frame));
                }
                Workspace::Color => {
                    Self::panel_head(ui, "Color", |ui| self.hide_button(ui, "Color"));
                    body(ui, 10.0, |ui| egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| self.grade_side(ui)));
                }
                _ => {
                    Self::panel_head(ui, "Render", |ui| self.hide_button(ui, "Render"));
                    body(ui, 10.0, |ui| self.render_left(ui, frame));
                }
            }
        });
    }

    fn right_panel(&mut self, ui: &mut egui::Ui) -> Rect {
        egui::Panel::right("inspector").resizable(true).default_size(RIGHT_W + 1.0).size_range(RIGHT_W + 1.0..=516.0).frame(bare()).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            // every row is one height (ACTION_H): buttons, fields, number boxes, checkboxes and
            // drop-downs line up in mixed rows
            ui.spacing_mut().interact_size.y = theme::ACTION_H;
            if self.ws == Workspace::Effects {
                tab_row(ui, &[("Material", true)]);
                body(ui, 10.0, |ui| egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.material_editor(ui)));
            } else {
                self.inspector(ui);
            }
        })
        .response
        .rect
    }

    /// The lit item of the rail: Home, or the mode (the node graph belongs to Look).
    fn rail_lit(&self) -> Option<Workspace> {
        match self.ws {
            _ if self.home => None,
            Workspace::Graph => Some(Workspace::Effects),
            w => Some(w),
        }
    }

    /// Home, Animate, Look, Color, Render, and Settings at the bottom.
    pub fn mode_rail(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("mode_rail").exact_size(RAIL_W + 1.0).resizable(false).show_separator_line(false).frame(egui::Frame::new().fill(theme::BG1)).show(ui, |ui| {
            let r = ui.max_rect();
            ui.painter().line_segment([pos2(r.right() - 0.5, r.top()), pos2(r.right() - 0.5, r.bottom())], Stroke::new(1.0, theme::LINE));
            let items: [(Option<Workspace>, egui::ImageSource<'static>, &str, &str); 5] = [
                (None, icons::HOME, "Home", "Home: projects and help"),
                (Some(Workspace::Animation), icons::WS_ANIMATION, "Animate", "Animate · F1"),
                (Some(Workspace::Effects), icons::WS_EFFECTS, "Look", "Look · F2"),
                (Some(Workspace::Color), icons::WS_COLOR, "Color", "Color · F3"),
                (Some(Workspace::Render), icons::WS_RENDER, "Render", "Render · F4"),
            ];
            let lit = self.rail_lit();
            for (k, (ws, icon, label, tip)) in items.into_iter().enumerate() {
                let on = if ws.is_none() { self.home } else { lit == ws };
                let b = Rect::from_min_size(pos2(r.left() + 6.0, r.top() + 8.0 + k as f32 * 52.0), vec2(52.0, 48.0));
                if rail_item(ui, b, icon, label, on).on_hover_text(tip).clicked() {
                    match ws {
                        None => self.run_confirmed(crate::ui::home::ConfirmAction::GoHome),
                        // a click on the lit mode hides or shows its left panel
                        Some(w) if on && self.ws == w => self.left_open = !self.left_open,
                        Some(w) => self.go_mode(w),
                    }
                }
            }
            let b = Rect::from_min_size(pos2(r.left() + 6.0, r.bottom() - 8.0 - 48.0), vec2(52.0, 48.0));
            if rail_item(ui, b, icons::SETTINGS, "Settings", self.show_prefs).on_hover_text("Preferences · Ctrl+,").clicked() {
                self.show_prefs = !self.show_prefs;
            }
        });
    }
}

/// One rail item: 52×48, icon 18 over a 10 px label; on = ON_FILL with the ACCENT marker.
fn rail_item(ui: &mut egui::Ui, r: Rect, icon: egui::ImageSource<'static>, label: &str, on: bool) -> egui::Response {
    let resp = ui.interact(r, ui.scope_id().with(("rail", label)), Sense::click());
    let p = ui.painter();
    if on {
        p.rect_filled(r, 8.0, theme::ON_FILL);
        p.rect_filled(Rect::from_min_size(pos2(r.left() - 5.0, r.top() + 9.0), vec2(3.0, 30.0)), 2.0, theme::ACCENT);
    } else if resp.hovered() {
        p.rect_filled(r, 8.0, theme::BG3);
    }
    let col = if on || resp.hovered() { theme::TEXT_HI } else { theme::TEXT_DIM };
    icons::paint(ui, icon, Rect::from_min_size(pos2(r.center().x - 9.0, r.top() + 6.75), vec2(18.0, 18.0)), 18.0, col);
    ui.painter().text(pos2(r.center().x, r.top() + 34.5), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(theme::TEXT_RAIL), col);
    theme::focus_ring(ui, &resp);
    resp
}
