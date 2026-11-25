//! Visual theme and fonts.

use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Stroke, Style, Visuals};
use std::sync::Arc;

pub const ACCENT: Color32 = Color32::from_rgb(255, 106, 146);
pub const ACCENT2: Color32 = Color32::from_rgb(92, 196, 255);
pub const BG0: Color32 = Color32::from_rgb(17, 18, 23);
pub const BG1: Color32 = Color32::from_rgb(24, 26, 32);
pub const BG2: Color32 = Color32::from_rgb(33, 35, 43);
pub const BG3: Color32 = Color32::from_rgb(44, 47, 57);
pub const TEXT_DIM: Color32 = Color32::from_rgb(140, 145, 160);
pub const KEY: Color32 = Color32::from_rgb(255, 196, 84);
pub const AXIS_X: Color32 = Color32::from_rgb(235, 80, 90);
pub const AXIS_Y: Color32 = Color32::from_rgb(120, 210, 90);
pub const AXIS_Z: Color32 = Color32::from_rgb(80, 140, 245);
/// Auto-key on: the record-style red dot.
pub const RECORD: Color32 = Color32::from_rgb(240, 70, 85);
/// Corner radius of buttons (cards use 8).
pub const RADIUS: f32 = 6.0;

/// Separator between groups inside a toolbar: a 1 px BG3 line, 16 px high, 6 px space each side.
pub fn toolbar_sep(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(13.0, 16.0), egui::Sense::hover());
    let x = r.center().x.round() + 0.5;
    ui.painter().line_segment([egui::pos2(x, r.top()), egui::pos2(x, r.bottom())], Stroke::new(1.0, BG3));
}

pub fn apply(ctx: &egui::Context) {
    // SVG icons (ui::icons) are decoded by egui_extras' loaders.
    egui_extras::install_image_loaders(ctx);
    let mut v = Visuals::dark();
    v.panel_fill = BG1;
    v.window_fill = BG1;
    v.extreme_bg_color = BG0;
    v.faint_bg_color = BG2;
    v.code_bg_color = BG0;
    v.window_stroke = Stroke::new(1.0, BG3);
    // One look for every toggle and selected option: ON = a light accent background with
    // accent text; OFF = no background. Solid ACCENT is kept for the one main action of an area.
    v.selection.bg_fill = ACCENT.linear_multiply(0.25);
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.hyperlink_color = ACCENT2;
    v.widgets.noninteractive.bg_fill = BG1;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BG3);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, Color32::from_rgb(200, 204, 214));
    v.widgets.inactive.bg_fill = BG3;
    v.widgets.inactive.weak_bg_fill = BG2;
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, Color32::from_rgb(214, 218, 228));
    v.widgets.hovered.bg_fill = Color32::from_rgb(58, 62, 75);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(52, 56, 68);
    v.widgets.active.bg_fill = ACCENT.linear_multiply(0.7);
    v.widgets.active.weak_bg_fill = ACCENT.linear_multiply(0.5);
    let r = CornerRadius::same(RADIUS as u8);
    v.widgets.noninteractive.corner_radius = r;
    v.widgets.inactive.corner_radius = r;
    v.widgets.hovered.corner_radius = r;
    v.widgets.active.corner_radius = r;
    v.widgets.open.corner_radius = r;
    // buttons keep their exact size on hover / press (egui grows them by 1 px by default)
    v.widgets.hovered.expansion = 0.0;
    v.widgets.active.expansion = 0.0;
    v.widgets.open.expansion = 0.0;
    v.window_corner_radius = CornerRadius::same(8);
    ctx.set_visuals(v);
    ctx.all_styles_mut(|s: &mut Style| {
        s.spacing.item_spacing = egui::vec2(6.0, 5.0);
        s.spacing.button_padding = egui::vec2(8.0, 3.0);
        s.spacing.slider_width = 150.0;
        s.spacing.interact_size.y = 20.0;
    });
    load_fonts(ctx);
}

fn load_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    // Use system fonts for Japanese, then Chinese, bone/morph/file names (models come from
    // both). Fonts already on the PC are used, never shipped.
    let win = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let wf = |n: &str| format!("{win}\\Fonts\\{n}");
    let japanese: Vec<String> = vec![
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc".into(),
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc".into(),
        "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc".into(),
        "/usr/share/fonts/opentype/noto/NotoSansCJKjp-Regular.otf".into(),
        "/usr/share/fonts/noto-cjk/NotoSansCJKjp-Regular.otf".into(),
        "/usr/share/fonts/truetype/fonts-japanese-gothic.ttf".into(),
        wf("YuGothM.ttc"),
        wf("meiryo.ttc"),
        wf("msgothic.ttc"),
        "/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc".into(),
        "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf".into(),
    ];
    let chinese: Vec<String> = vec![
        wf("msyh.ttc"),
        wf("simsun.ttc"),
        "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc".into(),
        "/usr/share/fonts/wenquanyi/wqy-microhei/wqy-microhei.ttc".into(),
        "/System/Library/Fonts/Hiragino Sans GB.ttc".into(),
        "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf".into(),
    ];
    let mut loaded: Vec<String> = Vec::new();
    for (key, list) in [("cjk", &japanese), ("cjk-sc", &chinese)] {
        for path in list.iter() {
            if loaded.contains(path) {
                continue;
            }
            if let Ok(bytes) = std::fs::read(path) {
                fonts.font_data.insert(key.into(), Arc::new(FontData::from_owned(bytes)));
                for fam in [FontFamily::Proportional, FontFamily::Monospace] {
                    fonts.families.entry(fam).or_default().push(key.into());
                }
                loaded.push(path.clone());
                break;
            }
        }
        // Noto CJK already covers Chinese; no need for a second font.
        if loaded.iter().any(|p| p.contains("NotoSansCJK-Regular")) {
            break;
        }
    }
    ctx.set_fonts(fonts);
}

/// Section header: 12 px of space above, the title, and a 1 px BG3 line under it. Inside a
/// row (horizontal layout) it is just the title.
pub fn section(ui: &mut egui::Ui, title: &str) {
    if ui.layout().is_horizontal() {
        ui.label(egui::RichText::new(title.to_uppercase()).size(10.5).color(TEXT_DIM).strong());
        return;
    }
    section_with_note(ui, title, None);
}

/// Section header with a short note on the right (e.g. "moved, not keyed").
pub fn section_with_note(ui: &mut egui::Ui, title: &str, note: Option<(&str, Color32)>) {
    ui.add_space(12.0);
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 15.0), egui::Sense::hover());
    let p = ui.painter();
    p.text(r.left_center(), egui::Align2::LEFT_CENTER, title.to_uppercase(), egui::FontId::proportional(10.5), TEXT_DIM);
    if let Some((t, c)) = note {
        p.text(r.right_center(), egui::Align2::RIGHT_CENTER, t, egui::FontId::proportional(10.5), c);
    }
    let y = r.bottom() + 2.5;
    p.line_segment([egui::pos2(r.left(), y), egui::pos2(r.right(), y)], Stroke::new(1.0, BG3));
    ui.add_space(6.0);
}

/// Width of value labels in the inspector, so every row lines up.
pub const LABEL_COL: f32 = 70.0;
/// Width of number boxes in the inspector.
pub const NUM_W: f32 = 56.0;

/// A value label in the fixed-width label column; double-click resets (returns true).
pub fn field_label(ui: &mut egui::Ui, text: egui::RichText) -> bool {
    ui.allocate_ui_with_layout(egui::vec2(LABEL_COL, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_width(LABEL_COL);
        reset_label(ui, text)
    })
    .inner
}

/// A number box: 56 px wide on a BG0 fill, so it looks editable.
pub fn num(ui: &mut egui::Ui, dv: egui::DragValue) -> egui::Response {
    ui.scope(|ui| {
        let w = &mut ui.visuals_mut().widgets;
        w.inactive.bg_fill = BG0;
        w.inactive.weak_bg_fill = BG0;
        w.inactive.bg_stroke = Stroke::new(1.0, BG3);
        ui.add_sized(egui::vec2(NUM_W, 20.0), dv)
    })
    .inner
}

/// Click area for a card that holds its own buttons. It is registered *before* the card's
/// contents (using the card's size from the previous frame), so the buttons inside stay on top
/// and keep working. Call `remember_card` with the card's rect after drawing it.
pub fn card_behind(ui: &mut egui::Ui, id: egui::Id) -> Option<egui::Response> {
    let rect: Option<egui::Rect> = ui.ctx().data(|d| d.get_temp(id));
    rect.map(|r| ui.interact(r, id, egui::Sense::click()))
}

pub fn remember_card(ui: &egui::Ui, id: egui::Id, rect: egui::Rect) {
    ui.ctx().data_mut(|d| d.insert_temp(id, rect));
}

pub fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(BG2)
        .stroke(Stroke::new(1.0, BG3))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::same(8))
        .show(ui, add)
        .inner
}

/// Double-click a slider or value to put it back to its default (marks the response changed).
pub fn dbl<T: PartialEq + Copy>(mut r: egui::Response, v: &mut T, default: T) -> egui::Response {
    if r.double_clicked() && *v != default {
        *v = default;
        r.mark_changed();
    }
    r
}

/// A label that resets something when double-clicked (for value fields that edit on click).
pub fn reset_label(ui: &mut egui::Ui, text: egui::RichText) -> bool {
    ui.add(egui::Label::new(text).sense(egui::Sense::click())).on_hover_text("Double-click to reset").double_clicked()
}
