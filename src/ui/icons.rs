//! The app's icons: 24×24 white-stroke SVGs drawn for this project (assets/icons), compiled
//! into the binary. They are tinted when drawn, so one file serves every colour. Every icon-only
//! button must have a tooltip naming it and its shortcut.

use crate::ui::theme;
use egui::{pos2, vec2, Color32, ImageSource, Rect, Response, Sense, Stroke};

pub const AUDIO: ImageSource<'static> = egui::include_image!("../../assets/icons/audio.svg");
pub const AUDIO_SCRUB: ImageSource<'static> = egui::include_image!("../../assets/icons/audio-scrub.svg");
pub const AUTO_KEY: ImageSource<'static> = egui::include_image!("../../assets/icons/auto-key.svg");
pub const BEATS: ImageSource<'static> = egui::include_image!("../../assets/icons/beats.svg");
pub const BONE: ImageSource<'static> = egui::include_image!("../../assets/icons/bone.svg");
pub const CAMERA: ImageSource<'static> = egui::include_image!("../../assets/icons/camera.svg");
pub const CHEVRON_DOWN: ImageSource<'static> = egui::include_image!("../../assets/icons/chevron-down.svg");
pub const CHEVRON_RIGHT: ImageSource<'static> = egui::include_image!("../../assets/icons/chevron-right.svg");
pub const CHEVRON_UP: ImageSource<'static> = egui::include_image!("../../assets/icons/chevron-up.svg");
pub const CLOSE: ImageSource<'static> = egui::include_image!("../../assets/icons/close.svg");
pub const COPY: ImageSource<'static> = egui::include_image!("../../assets/icons/copy.svg");
pub const CURVE_EASE: ImageSource<'static> = egui::include_image!("../../assets/icons/curve-ease.svg");
pub const CURVE_LINEAR: ImageSource<'static> = egui::include_image!("../../assets/icons/curve-linear.svg");
pub const DISPLAY: ImageSource<'static> = egui::include_image!("../../assets/icons/display.svg");
pub const EYE_OFF: ImageSource<'static> = egui::include_image!("../../assets/icons/eye-off.svg");
pub const EYEDROPPER: ImageSource<'static> = egui::include_image!("../../assets/icons/eyedropper.svg");
pub const FILTER_KEYED: ImageSource<'static> = egui::include_image!("../../assets/icons/filter-keyed.svg");
pub const FILTER_SELECTED: ImageSource<'static> = egui::include_image!("../../assets/icons/filter-selected.svg");
pub const FIT_RANGE: ImageSource<'static> = egui::include_image!("../../assets/icons/fit-range.svg");
pub const FOLDER_OPEN: ImageSource<'static> = egui::include_image!("../../assets/icons/folder-open.svg");
pub const FOLLOW: ImageSource<'static> = egui::include_image!("../../assets/icons/follow.svg");
pub const FPS: ImageSource<'static> = egui::include_image!("../../assets/icons/fps.svg");
pub const FRAME_FULL: ImageSource<'static> = egui::include_image!("../../assets/icons/frame-full.svg");
pub const FRAME_GUIDE: ImageSource<'static> = egui::include_image!("../../assets/icons/frame-guide.svg");
pub const FRAME_ONLY: ImageSource<'static> = egui::include_image!("../../assets/icons/frame-only.svg");
pub const FULL_HEIGHT: ImageSource<'static> = egui::include_image!("../../assets/icons/full-height.svg");
pub const GRIP: ImageSource<'static> = egui::include_image!("../../assets/icons/grip.svg");
pub const HAND: ImageSource<'static> = egui::include_image!("../../assets/icons/hand.svg");
pub const HELP: ImageSource<'static> = egui::include_image!("../../assets/icons/help.svg");
pub const HISTORY: ImageSource<'static> = egui::include_image!("../../assets/icons/history.svg");
pub const IMPORT: ImageSource<'static> = egui::include_image!("../../assets/icons/import.svg");
pub const KEY: ImageSource<'static> = egui::include_image!("../../assets/icons/key.svg");
pub const KEY_ADD: ImageSource<'static> = egui::include_image!("../../assets/icons/key-add.svg");
pub const KEY_OUTLINE: ImageSource<'static> = egui::include_image!("../../assets/icons/key-outline.svg");
pub const LAYER: ImageSource<'static> = egui::include_image!("../../assets/icons/layer.svg");
pub const LAYER_ADD: ImageSource<'static> = egui::include_image!("../../assets/icons/layer-add.svg");
pub const LIGHT: ImageSource<'static> = egui::include_image!("../../assets/icons/light.svg");
/// Self shadow (half-dark circle).
pub const SHADOW: ImageSource<'static> = egui::include_image!("../../assets/icons/shadow.svg");
pub const LOCAL_AXES: ImageSource<'static> = egui::include_image!("../../assets/icons/local-axes.svg");
pub const SHAKE: ImageSource<'static> = egui::include_image!("../../assets/icons/shake.svg");
pub const RESET: ImageSource<'static> = egui::include_image!("../../assets/icons/reset.svg");
pub const MIRROR: ImageSource<'static> = egui::include_image!("../../assets/icons/mirror.svg");
pub const BAKE: ImageSource<'static> = egui::include_image!("../../assets/icons/bake.svg");
pub const REDUCE: ImageSource<'static> = egui::include_image!("../../assets/icons/reduce.svg");
pub const POSELIB: ImageSource<'static> = egui::include_image!("../../assets/icons/poselib.svg");
pub const CHECK: ImageSource<'static> = egui::include_image!("../../assets/icons/check.svg");
pub const REVERSE: ImageSource<'static> = egui::include_image!("../../assets/icons/reverse.svg");
pub const CAMERA_FOLLOW: ImageSource<'static> = egui::include_image!("../../assets/icons/camera-follow.svg");
pub const FX: ImageSource<'static> = egui::include_image!("../../assets/icons/fx.svg");
pub const FLOOR_GRID: ImageSource<'static> = egui::include_image!("../../assets/icons/floor-grid.svg");
pub const PHYS_OVERLAY: ImageSource<'static> = egui::include_image!("../../assets/icons/phys-overlay.svg");
pub const PHYSICS_RESET: ImageSource<'static> = egui::include_image!("../../assets/icons/physics-reset.svg");
pub const PICK_BONES: ImageSource<'static> = egui::include_image!("../../assets/icons/pick-bones.svg");
pub const PICK_MESH: ImageSource<'static> = egui::include_image!("../../assets/icons/pick-mesh.svg");
pub const PICK_BOTH: ImageSource<'static> = egui::include_image!("../../assets/icons/pick-both.svg");
pub const LOCK: ImageSource<'static> = egui::include_image!("../../assets/icons/lock.svg");
pub const LOOP: ImageSource<'static> = egui::include_image!("../../assets/icons/loop.svg");
pub const MARKER: ImageSource<'static> = egui::include_image!("../../assets/icons/marker.svg");
pub const MARKER_ADD: ImageSource<'static> = egui::include_image!("../../assets/icons/marker-add.svg");
pub const MCP: ImageSource<'static> = egui::include_image!("../../assets/icons/mcp.svg");
pub const MODIFIERS: ImageSource<'static> = egui::include_image!("../../assets/icons/modifiers.svg");
pub const MODE_CURVES: ImageSource<'static> = egui::include_image!("../../assets/icons/mode-curves.svg");
pub const MODE_DOPESHEET: ImageSource<'static> = egui::include_image!("../../assets/icons/mode-dopesheet.svg");
pub const MODEL: ImageSource<'static> = egui::include_image!("../../assets/icons/model.svg");
pub const MORE: ImageSource<'static> = egui::include_image!("../../assets/icons/more.svg");
pub const MORPH: ImageSource<'static> = egui::include_image!("../../assets/icons/morph.svg");
pub const MOTION_PATH: ImageSource<'static> = egui::include_image!("../../assets/icons/motion-path.svg");
pub const MUTE: ImageSource<'static> = egui::include_image!("../../assets/icons/mute.svg");
pub const MOVE: ImageSource<'static> = egui::include_image!("../../assets/icons/move.svg");
pub const NEXT_KEY: ImageSource<'static> = egui::include_image!("../../assets/icons/next-key.svg");
pub const ONION_SKIN: ImageSource<'static> = egui::include_image!("../../assets/icons/onion-skin.svg");
pub const PASTE: ImageSource<'static> = egui::include_image!("../../assets/icons/paste.svg");
pub const PASTE_MIRROR: ImageSource<'static> = egui::include_image!("../../assets/icons/paste-mirror.svg");
pub const PAUSE: ImageSource<'static> = egui::include_image!("../../assets/icons/pause.svg");
pub const PHYSICS: ImageSource<'static> = egui::include_image!("../../assets/icons/physics.svg");
pub const PLAY: ImageSource<'static> = egui::include_image!("../../assets/icons/play.svg");
pub const PLUS: ImageSource<'static> = egui::include_image!("../../assets/icons/plus.svg");
pub const PREV_KEY: ImageSource<'static> = egui::include_image!("../../assets/icons/prev-key.svg");
pub const REDO: ImageSource<'static> = egui::include_image!("../../assets/icons/redo.svg");
pub const RESET_VIEW: ImageSource<'static> = egui::include_image!("../../assets/icons/reset-view.svg");
pub const ROTATE: ImageSource<'static> = egui::include_image!("../../assets/icons/rotate.svg");
pub const SCALE_TIME: ImageSource<'static> = egui::include_image!("../../assets/icons/scale-time.svg");
pub const SETTINGS: ImageSource<'static> = egui::include_image!("../../assets/icons/settings.svg");
pub const SHOW: ImageSource<'static> = egui::include_image!("../../assets/icons/show.svg");
pub const SKIP_END: ImageSource<'static> = egui::include_image!("../../assets/icons/skip-end.svg");
pub const SKIP_START: ImageSource<'static> = egui::include_image!("../../assets/icons/skip-start.svg");
pub const SNAP: ImageSource<'static> = egui::include_image!("../../assets/icons/snap.svg");
pub const SOLO: ImageSource<'static> = egui::include_image!("../../assets/icons/solo.svg");
pub const SPEED: ImageSource<'static> = egui::include_image!("../../assets/icons/speed.svg");
pub const STAGE: ImageSource<'static> = egui::include_image!("../../assets/icons/stage.svg");
pub const STOP: ImageSource<'static> = egui::include_image!("../../assets/icons/stop.svg");
pub const TOOLS: ImageSource<'static> = egui::include_image!("../../assets/icons/tools.svg");
pub const TRASH: ImageSource<'static> = egui::include_image!("../../assets/icons/trash.svg");
pub const UNDO: ImageSource<'static> = egui::include_image!("../../assets/icons/undo.svg");
pub const WS_ANIMATION: ImageSource<'static> = egui::include_image!("../../assets/icons/ws-animation.svg");
pub const WS_COLOR: ImageSource<'static> = egui::include_image!("../../assets/icons/ws-color.svg");
pub const WS_EFFECTS: ImageSource<'static> = egui::include_image!("../../assets/icons/ws-effects.svg");
pub const WS_GRAPH: ImageSource<'static> = egui::include_image!("../../assets/icons/ws-graph.svg");
pub const WS_RENDER: ImageSource<'static> = egui::include_image!("../../assets/icons/ws-render.svg");
pub const HOME: ImageSource<'static> = egui::include_image!("../../assets/icons/home.svg");
pub const SEARCH: ImageSource<'static> = egui::include_image!("../../assets/icons/search.svg");
pub const STAR: ImageSource<'static> = egui::include_image!("../../assets/icons/star.svg");
pub const PANEL_LEFT: ImageSource<'static> = egui::include_image!("../../assets/icons/panel-left.svg");
pub const LIST: ImageSource<'static> = egui::include_image!("../../assets/icons/list.svg");
pub const VOLUME: ImageSource<'static> = egui::include_image!("../../assets/icons/volume.svg");
pub const ZOOM: ImageSource<'static> = egui::include_image!("../../assets/icons/zoom.svg");

/// Side of an icon button.
pub const BUTTON: f32 = 26.0;
/// Icon size inside buttons.
pub const ICON: f32 = 15.0;

/// Button side and icon size here: 26 / 16, or bigger where a bar asks for bigger targets by
/// raising `interact_size.y` (the viewport toolbar: 30 / 18).
pub fn sizes(ui: &egui::Ui) -> (f32, f32) {
    let b = ui.spacing().interact_size.y.max(BUTTON);
    (b, (b * ICON / BUTTON).round())
}

/// The icon fitted to exactly `size` and tinted with the current text colour.
pub fn icon(ui: &egui::Ui, src: ImageSource<'static>, size: f32) -> egui::Image<'static> {
    egui::Image::new(src).fit_to_exact_size(vec2(size, size)).tint(ui.visuals().text_color())
}

/// Paint an icon centred in `rect` with a colour, on whole pixels so its lines stay sharp.
pub fn paint(ui: &egui::Ui, src: ImageSource<'static>, rect: Rect, size: f32, color: Color32) {
    use egui::emath::GuiRounding;
    let r = Rect::from_center_size(rect.center(), vec2(size, size)).round_to_pixels(ui.pixels_per_point());
    egui::Image::new(src).tint(color).paint_at(ui, r);
}

fn icon_color(ui: &egui::Ui, selected: bool, hovered: bool) -> Color32 {
    if !ui.is_enabled() {
        theme::TEXT.linear_multiply(theme::DISABLED_ALPHA)
    } else if selected {
        theme::TEXT_HI
    } else if hovered {
        theme::TEXT_HI
    } else {
        theme::TEXT
    }
}

/// Background of a button in the shared look: none when idle, BG3 on hover, a light accent
/// when selected.
fn paint_bg(ui: &egui::Ui, rect: Rect, selected: bool, hovered: bool) {
    let p = ui.painter();
    if selected {
        p.rect_filled(rect, theme::RADIUS, theme::ON_FILL);
    } else if hovered && ui.is_enabled() {
        p.rect_filled(rect, theme::RADIUS, theme::BG3);
    }
}

/// A 26×26 icon button with a 16 px icon. Frameless when idle.
pub fn icon_button(ui: &mut egui::Ui, src: ImageSource<'static>, tooltip: &str, selected: bool) -> Response {
    let (b, icon) = sizes(ui);
    let (rect, resp) = ui.allocate_exact_size(vec2(b, b), Sense::click());
    let hovered = resp.hovered();
    paint_bg(ui, rect, selected, hovered);
    paint(ui, src, rect, icon, icon_color(ui, selected, hovered));
    theme::focus_ring(ui, &resp);
    resp.on_hover_text(tooltip).on_disabled_hover_text(tooltip)
}

/// An icon button `h` px high, for rows lower than 26 px (a section title: 22).
pub fn icon_button_h(ui: &mut egui::Ui, h: f32, src: ImageSource<'static>, tooltip: &str, selected: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(h, h), Sense::click());
    paint_bg(ui, rect, selected, resp.hovered());
    paint(ui, src, rect, 14.0, icon_color(ui, selected, resp.hovered()));
    theme::focus_ring(ui, &resp);
    resp.on_hover_text(tooltip).on_disabled_hover_text(tooltip)
}

/// `icon_button` with a fixed id: for a button that opens a menu, whose open state is kept
/// under the button's id (an automatic id changes when anything before it changes).
pub fn icon_button_id(ui: &mut egui::Ui, id: egui::Id, src: ImageSource<'static>, tooltip: &str, selected: bool) -> Response {
    let (rect, _) = ui.allocate_exact_size(vec2(BUTTON, BUTTON), Sense::hover());
    let resp = ui.interact(rect, id, Sense::click());
    let hovered = resp.hovered();
    paint_bg(ui, rect, selected, hovered);
    paint(ui, src, rect, ICON, icon_color(ui, selected, hovered));
    theme::focus_ring(ui, &resp);
    resp.on_hover_text(tooltip).on_disabled_hover_text(tooltip)
}

/// An icon button that switches `on` when clicked.
pub fn icon_toggle(ui: &mut egui::Ui, on: &mut bool, src: ImageSource<'static>, tooltip: &str) -> Response {
    let mut r = icon_button(ui, src, tooltip, *on);
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    r
}

/// An icon with a text label in the shared button look (for the few buttons that keep text).
pub fn icon_text_button(ui: &mut egui::Ui, src: ImageSource<'static>, text: &str, tooltip: &str) -> Response {
    icon_text_button_sel(ui, src, text, tooltip, false)
}

/// `icon_text_button` that can show the selected look.
pub fn icon_text_button_sel(ui: &mut egui::Ui, src: ImageSource<'static>, text: &str, tooltip: &str, selected: bool) -> Response {
    let font = egui::FontId::proportional(theme::TEXT_MD);
    let g = ui.painter().layout_no_wrap(text.to_string(), font, theme::TEXT_HI);
    let (b, icon) = sizes(ui);
    let w = 8.0 + icon + 6.0 + g.size().x + 10.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, b), Sense::click());
    let hovered = resp.hovered();
    // buttons with a label keep the normal button background, so they read as buttons
    if !selected && !(hovered && ui.is_enabled()) {
        ui.painter().rect_filled(rect, theme::RADIUS, ui.visuals().widgets.inactive.weak_bg_fill);
    }
    paint_bg(ui, rect, selected, hovered);
    let col = icon_color(ui, selected, hovered);
    paint(ui, src, Rect::from_min_size(rect.min + vec2(8.0, 0.0), vec2(icon, b)), icon, col);
    let tc = col;
    ui.painter().galley_with_override_text_color(pos2(rect.left() + 8.0 + icon + 6.0, rect.center().y - g.size().y * 0.5), g, tc);
    theme::focus_ring(ui, &resp);
    resp.on_hover_text(tooltip).on_disabled_hover_text(tooltip)
}

/// An icon and a word on a floating bar: 26 high, no fill when idle.
pub fn icon_text_flat(ui: &mut egui::Ui, src: ImageSource<'static>, text: &str, tooltip: &str, selected: bool) -> Response {
    let g = ui.painter().layout_no_wrap(text.to_string(), egui::FontId::proportional(theme::TEXT_MD), theme::TEXT_HI);
    let (rect, resp) = ui.allocate_exact_size(vec2(9.0 + ICON + 6.0 + g.size().x + 9.0, BUTTON), Sense::click());
    paint_bg(ui, rect, selected, resp.hovered());
    let col = icon_color(ui, selected, resp.hovered());
    paint(ui, src, Rect::from_min_size(rect.min + vec2(9.0, 0.0), vec2(ICON, BUTTON)), ICON, col);
    ui.painter().galley_with_override_text_color(pos2(rect.left() + 9.0 + ICON + 6.0, rect.center().y - g.size().y * 0.5), g, col);
    theme::focus_ring(ui, &resp);
    resp.on_hover_text(tooltip)
}

/// A word on a floating bar: 26 high, 9 px each side, no fill when idle.
pub fn text_flat(ui: &mut egui::Ui, text: &str, selected: bool) -> Response {
    let g = ui.painter().layout_no_wrap(text.to_string(), egui::FontId::proportional(theme::TEXT_MD), theme::TEXT_HI);
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 18.0, BUTTON), Sense::click());
    paint_bg(ui, rect, selected, resp.hovered());
    let col = icon_color(ui, selected, resp.hovered());
    ui.painter().galley_with_override_text_color(rect.center() - g.size() * 0.5, g, col);
    theme::focus_ring(ui, &resp);
    resp
}

/// A search box with the zoom icon in front.
pub fn search_field(ui: &mut egui::Ui, text: &mut String, hint: &str, width: f32) -> Response {
    let w = if width.is_finite() { width } else { ui.available_width() };
    let (r, _) = ui.allocate_exact_size(vec2(w, BUTTON), Sense::hover());
    ui.painter().rect_filled(r, theme::RADIUS, theme::BG2);
    paint(ui, SEARCH, Rect::from_min_size(r.min + vec2(8.0, 0.0), vec2(13.0, BUTTON)), 13.0, theme::TEXT_DIM);
    let inner = Rect::from_min_max(r.min + vec2(27.0, 0.0), r.max - vec2(8.0, 0.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
        ui.add(egui::TextEdit::singleline(text).hint_text(hint).frame(egui::Frame::NONE).margin(egui::Margin::ZERO).font(egui::FontId::proportional(theme::TEXT_SM)).align(egui::Align2::LEFT_CENTER).min_size(vec2(0.0, BUTTON)).desired_width(inner.width()))
    })
    .inner
}

/// An image atom for buttons and labels: `src` at `size`, tinted.
pub fn img(src: ImageSource<'static>, size: f32, tint: Color32) -> egui::Image<'static> {
    egui::Image::new(src).fit_to_exact_size(vec2(size, size)).tint(tint)
}

/// The yellow key button: key icon, label, and a dim shortcut hint on the right.
pub fn key_button(ui: &mut egui::Ui, text: &str, hint: Option<&str>, tooltip: &str) -> Response {
    let font = egui::FontId::proportional(theme::TEXT_MD);
    let g = ui.painter().layout_no_wrap(text.to_string(), font.clone(), theme::ON_KEY);
    let hg = hint.map(|h| ui.painter().layout_no_wrap(h.to_string(), egui::FontId::proportional(theme::TEXT_SM), theme::ON_KEY));
    let w = 8.0 + 14.0 + 6.0 + g.size().x + hg.as_ref().map(|h| 10.0 + h.size().x).unwrap_or(0.0) + 10.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, BUTTON), Sense::click());
    // disabled: 40 % opacity, like every other control
    let k = if resp.enabled() { 1.0 } else { theme::DISABLED_ALPHA };
    let fill = if resp.enabled() && resp.hovered() { theme::KEY_HOVER } else { theme::KEY };
    ui.painter().rect_filled(rect, theme::RADIUS, fill.linear_multiply(k));
    paint(ui, KEY, Rect::from_min_size(rect.min + vec2(8.0, 0.0), vec2(14.0, BUTTON)), 13.0, theme::ON_KEY.linear_multiply(k));
    let tx = rect.left() + 8.0 + 14.0 + 6.0;
    ui.painter().galley_with_override_text_color(pos2(tx, rect.center().y - g.size().y * 0.5), g, theme::ON_KEY.linear_multiply(k));
    if let Some(h) = hg {
        let hx = rect.right() - 10.0 - h.size().x;
        ui.painter().galley_with_override_text_color(pos2(hx, rect.center().y - h.size().y * 0.5), h, theme::ON_KEY_HINT.linear_multiply(k));
    }
    theme::focus_ring(ui, &resp);
    resp.on_hover_text(tooltip).on_disabled_hover_text(tooltip)
}

/// Segmented control: icons side by side in one rounded frame; returns the index clicked.
pub fn segmented(ui: &mut egui::Ui, items: &[(ImageSource<'static>, &str)], selected: usize) -> Option<usize> {
    let mut picked = None;
    let (b, icon) = sizes(ui);
    let w = b * items.len() as f32 + 4.0;
    let (rect, _) = ui.allocate_exact_size(vec2(w, b), Sense::hover());
    ui.painter().rect_stroke(rect, theme::RADIUS, Stroke::new(1.0, theme::BG3), egui::StrokeKind::Inside);
    for (i, (src, tip)) in items.iter().enumerate() {
        let r = Rect::from_min_size(rect.min + vec2(2.0 + i as f32 * b, 0.0), vec2(b, b)).shrink(1.0);
        let resp = ui.interact(r, ui.scope_id().with(("seg", tip)), Sense::click()).on_hover_text(*tip);
        let sel = i == selected;
        paint_bg(ui, r, sel, resp.hovered());
        paint(ui, src.clone(), r, icon, icon_color(ui, sel, resp.hovered()));
        theme::focus_ring(ui, &resp);
        if resp.clicked() {
            picked = Some(i);
        }
    }
    picked
}
