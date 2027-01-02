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

// ── Design tokens: the one place sizes, spacing, corner radii and colours live ─────────────
// Panels use these names, never numbers or colour literals of their own.

/// Text sizes (only these four): badges, counts and timeline numbers.
pub const TEXT_XS: f32 = 10.5;
/// Secondary text: hints, units, value names.
pub const TEXT_SM: f32 = 11.5;
/// Normal labels and values (egui body text).
pub const TEXT_MD: f32 = 12.0;
/// Panel titles (the model name in the inspector header).
pub const TEXT_LG: f32 = 13.0;
/// The mode rail's labels.
pub const TEXT_RAIL: f32 = 10.0;
/// Lines between panels, under headers and section titles.
pub const LINE: Color32 = Color32::from_rgb(42, 45, 54);
/// The keys part of a group row, of the song row, and keys of effect and light settings.
pub const GROUP_KEYS: Color32 = Color32::from_rgb(30, 32, 40);
pub const SONG_KEYS: Color32 = Color32::from_rgb(28, 31, 39);
pub const FX_KEY: Color32 = Color32::from_rgb(183, 148, 255);
/// Fill of everything that is on or selected (with white text and icons).
pub const ON_FILL: Color32 = Color32::from_rgba_unmultiplied_const(255, 106, 146, 66);
/// Text and icons on solid ACCENT and KEY buttons.
pub const ON_ACCENT: Color32 = BG0;

/// The semibold face: panel titles, section titles, the one main button.
pub fn semi(size: f32) -> egui::FontId {
    egui::FontId::new(size, FontFamily::Name("semibold".into()))
}

/// Spacing steps: inside a row SP_2, between groups SP_3, before a section SP_4.
pub const SP_1: f32 = 2.0;
pub const SP_2: f32 = 4.0;
pub const SP_3: f32 = 8.0;
pub const SP_4: f32 = 12.0;
#[allow(dead_code)]
pub const SP_5: f32 = 16.0;

/// Corner radius of chips, small buttons and fields.
pub const R_SM: f32 = 4.0;
/// Corner radius of buttons and cards.
pub const R_MD: f32 = 6.0;
/// Corner radius of popups and windows.
pub const R_LG: f32 = 8.0;
/// Corner radius of buttons (the same as R_MD).
pub const RADIUS: f32 = R_MD;

/// Normal text and icons.
pub const TEXT: Color32 = Color32::from_rgb(214, 218, 228);
/// Text that isn't interactive (plain labels).
pub const TEXT_SOFT: Color32 = Color32::from_rgb(200, 204, 214);
/// Text under the pointer (value names, view-cube faces).
pub const TEXT_HOVER: Color32 = Color32::from_rgb(225, 228, 236);
/// Hovered, selected or emphasised text.
pub const TEXT_HI: Color32 = Color32::WHITE;
/// Accent-coloured text on an "on" (accent-tinted) background. Plain ACCENT there only reaches
/// 3.8 : 1; this lighter pink keeps 4.5 : 1 or more.
pub const ACCENT_TEXT: Color32 = Color32::from_rgb(255, 156, 184);
/// Something went wrong (text and icons).
pub const ERROR: Color32 = Color32::from_rgb(255, 130, 120);
/// Running / connected (text and dots).
pub const OK: Color32 = Color32::from_rgb(110, 220, 140);
/// Warning box (a skirt turned over): fill and text; the edge is KEY.
pub const WARN_FILL: Color32 = Color32::from_rgb(55, 45, 25);
pub const WARN_TEXT: Color32 = Color32::from_rgb(255, 225, 160);
/// Error box (physics failed): fill, edge and text.
pub const ERROR_FILL: Color32 = Color32::from_rgb(70, 40, 30);
pub const ERROR_EDGE: Color32 = Color32::from_rgb(255, 150, 90);
pub const ERROR_TEXT: Color32 = Color32::from_rgb(255, 210, 170);

/// Text and icons on the yellow Key button, and its shortcut hint.
pub const ON_KEY: Color32 = BG0;
pub const ON_KEY_HINT: Color32 = Color32::from_black_alpha(140);
/// The yellow button under the pointer.
pub const KEY_HOVER: Color32 = Color32::from_rgb(255, 210, 122);
/// Button and chip fill under the pointer.
pub const BTN_HOVER: Color32 = Color32::from_rgb(56, 60, 72);
/// egui's own widgets under the pointer (strong and weak fill).
pub const HOVER_FILL: Color32 = Color32::from_rgb(58, 62, 75);
pub const HOVER_WEAK: Color32 = Color32::from_rgb(52, 56, 68);
/// Scroll thumb, idle and under the pointer.
pub const SCROLL_THUMB: Color32 = Color32::from_rgb(74, 78, 92);
pub const SCROLL_THUMB_HOT: Color32 = TEXT_DIM;
/// Where a dragged row will land.
pub const DROP_LINE: Color32 = Color32::from_gray(120);
/// Behind a row being dragged.
pub const DRAG_SHADOW: Color32 = Color32::from_black_alpha(60);
/// Floating labels and menus over the 3D view.
pub const OVERLAY_BG: Color32 = Color32::from_black_alpha(170);
/// Thin light edge of an overlay panel.
pub const OVERLAY_EDGE: Color32 = Color32::from_rgba_premultiplied(120, 120, 120, 120);
/// Text on the 3D view (frame number, notes) and its dimmer form.
pub const HUD_TEXT: Color32 = Color32::from_rgba_premultiplied(200, 200, 200, 200);
pub const HUD_TEXT_DIM: Color32 = Color32::from_rgba_premultiplied(170, 170, 170, 170);
/// The view outside the camera frame and the frame's safe-area line.
pub const VIEW_OUTSIDE: Color32 = Color32::from_black_alpha(140);
pub const VIEW_SAFE: Color32 = Color32::from_rgba_premultiplied(35, 35, 35, 35);
/// The render area's line in the view.
pub const VIEW_FRAME: Color32 = Color32::from_rgba_premultiplied(46, 46, 46, 46);
/// The 3D view before anything is drawn.
pub const VIEW_EMPTY: Color32 = Color32::from_rgb(10, 10, 13);
/// Dark edge around dots (keys, curve points) so they read on any background.
pub const DOT_EDGE: Color32 = Color32::from_black_alpha(190);
/// Dark edge of timeline key diamonds.
pub const KEY_EDGE: Color32 = Color32::from_black_alpha(160);
/// Soft shadow under the rotate gizmo.
pub const SHADOW: Color32 = Color32::from_black_alpha(25);

/// Bones: IK, movable and rotate-only (dots in the view and names in the list), and a picked
/// (not active) bone's dot.
pub const BONE_IK: Color32 = Color32::from_rgb(255, 160, 60);
pub const BONE_MOVE: Color32 = Color32::from_rgb(110, 220, 140);
pub const BONE_ROT: Color32 = Color32::from_rgb(150, 200, 255);
pub const BONE_DOT_SEL: Color32 = Color32::from_rgb(255, 150, 190);
/// Bone symbols in the view (MMD-style, flat): every bone the same blue, red when selected, green
/// when moved but not keyed, orange for IK.
pub const BONE_NORMAL: Color32 = Color32::from_rgb(116, 116, 255);
pub const BONE_SELECTED: Color32 = Color32::from_rgb(255, 72, 72);
pub const BONE_MOVED: Color32 = Color32::from_rgb(70, 225, 110);
/// The ring round the bone under the pointer.
pub const BONE_HOVER: Color32 = Color32::WHITE;
/// Points that can be clicked on a mesh (pick a vertex).
pub const MESH_PICK_DOT: Color32 = Color32::from_rgb(255, 200, 90);
/// The path a bone travels over time.
pub const MOTION_PATH: Color32 = Color32::from_rgba_unmultiplied_const(140, 190, 255, 150);
/// The view ring of the rotate gizmo, and a gizmo ring under the pointer.
pub const GIZMO_VIEW_RING: Color32 = Color32::from_gray(220);
pub const GIZMO_HOVER: Color32 = Color32::from_rgb(255, 235, 120);
/// View cube (navigation gizmo): edges, top and side faces, and the halo behind it.
pub const CUBE_EDGE: Color32 = Color32::from_rgb(90, 95, 112);
pub const CUBE_TOP: Color32 = HOVER_FILL;
pub const CUBE_SIDE: Color32 = BG3;
pub const CUBE_HALO: Color32 = Color32::from_rgba_premultiplied(18, 18, 18, 18);

/// Physics parts by kind: following a bone, simulated, simulated with the bone's position.
pub const PHYS_FOLLOW: Color32 = Color32::from_rgb(90, 200, 255);
pub const PHYS_SIM: Color32 = Color32::from_rgb(255, 170, 60);
pub const PHYS_SIM_BONE: Color32 = Color32::from_rgb(140, 230, 120);
/// The same, see-through, for the shapes drawn in the 3D view.
pub const PHYS_FOLLOW_SHAPE: Color32 = Color32::from_rgba_unmultiplied_const(90, 200, 255, 120);
pub const PHYS_SIM_SHAPE: Color32 = Color32::from_rgba_unmultiplied_const(255, 170, 60, 140);
pub const PHYS_SIM_BONE_SHAPE: Color32 = Color32::from_rgba_unmultiplied_const(140, 230, 120, 140);
/// Physics joints in the 3D view.
pub const PHYS_JOINT: Color32 = Color32::from_rgba_unmultiplied_const(255, 90, 200, 170);

/// Scene list: the colour strip of each kind of item.
pub const KIND_MODEL: Color32 = Color32::from_rgb(86, 170, 110);
pub const KIND_STAGE: Color32 = Color32::from_rgb(70, 150, 160);
pub const KIND_PROP: Color32 = Color32::from_rgb(200, 140, 60);
pub const KIND_AUDIO: Color32 = Color32::from_rgb(196, 110, 200);
pub const KIND_CAMERA: Color32 = Color32::from_rgb(90, 130, 220);
pub const KIND_LIGHT: Color32 = Color32::from_rgb(222, 186, 70);

/// Opacity of a disabled control (egui's own and ours).
pub const DISABLED_ALPHA: f32 = 0.4;

/// The keyboard focus outline: 1 px ACCENT around a focused control (Tab moves the focus).
pub fn focus_ring(ui: &egui::Ui, resp: &egui::Response) {
    if resp.has_focus() {
        ui.painter().rect_stroke(resp.rect, RADIUS, Stroke::new(1.0, ACCENT), egui::StrokeKind::Inside);
    }
}

/// The focus outline for a fold header made of a toggle (the chevron) and its title row:
/// drawn round the whole row while the toggle has keyboard focus.
pub fn fold_focus(ui: &egui::Ui, toggle: &egui::Response, row: egui::Rect) {
    if toggle.has_focus() {
        ui.painter().rect_stroke(row.union(toggle.rect).expand2(egui::vec2(SP_2, SP_1)), RADIUS, Stroke::new(1.0, ACCENT), egui::StrokeKind::Inside);
    }
}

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
    v.text_edit_bg_color = Some(BG2);
    v.faint_bg_color = BG2;
    v.code_bg_color = BG0;
    v.window_stroke = Stroke::new(1.0, BG3);
    // One look for every toggle and selected option: ON = a light accent background with
    // accent text; OFF = no background. Solid ACCENT is kept for the one main action of an area.
    v.selection.bg_fill = ON_FILL;
    v.selection.stroke = Stroke::new(1.0, TEXT_HI);
    v.hyperlink_color = ACCENT2;
    v.widgets.noninteractive.bg_fill = BG1;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_SOFT);
    v.widgets.inactive.bg_fill = BG3;
    v.widgets.inactive.weak_bg_fill = BG2;
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.hovered.bg_fill = HOVER_FILL;
    v.widgets.hovered.weak_bg_fill = HOVER_WEAK;
    v.widgets.active.bg_fill = ACCENT.linear_multiply(0.7);
    v.widgets.active.weak_bg_fill = ACCENT.linear_multiply(0.5);
    // egui draws a focused widget with the active look: its 1 px ACCENT edge is the keyboard
    // focus outline (the same one `focus_ring` paints on our own widgets)
    v.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    // disabled = 40 % opacity everywhere (our own widgets use DISABLED_ALPHA too)
    v.disabled_alpha = DISABLED_ALPHA;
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
    v.window_corner_radius = CornerRadius::same(R_LG as u8);
    v.menu_corner_radius = CornerRadius::same(R_LG as u8);
    ctx.set_visuals(v);
    ctx.all_styles_mut(|s: &mut Style| {
        s.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(TEXT_MD));
        s.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(TEXT_MD));
        s.text_styles.insert(egui::TextStyle::Small, egui::FontId::proportional(TEXT_XS));
        s.text_styles.insert(egui::TextStyle::Monospace, egui::FontId::monospace(11.0));
        s.text_styles.insert(egui::TextStyle::Heading, semi(TEXT_LG));
        s.drag_value_text_style = egui::TextStyle::Monospace;
        s.spacing.item_spacing = egui::vec2(6.0, 5.0);
        s.spacing.button_padding = egui::vec2(9.0, 5.0);
        s.spacing.icon_spacing = 6.0;
        s.spacing.slider_width = 150.0;
        s.spacing.interact_size.y = 20.0;
        // Labels are not selectable text (double-clicking a value label resets it; it must not
        // highlight the word). Places where copying is useful turn it back on with .selectable(true).
        s.interaction.selectable_labels = false;
    });
    ctx.set_fonts(font_definitions());
}

/// Inter and JetBrains Mono, then the built-in and the system's Japanese and Chinese fonts.
pub(crate) fn font_definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    for (key, bytes) in [
        ("inter", &include_bytes!("../../assets/fonts/Inter-Regular.ttf")[..]),
        ("inter-semibold", &include_bytes!("../../assets/fonts/Inter-SemiBold.ttf")[..]),
        ("jetbrains-mono", &include_bytes!("../../assets/fonts/JetBrainsMono-Regular.ttf")[..]),
    ] {
        fonts.font_data.insert(key.into(), Arc::new(FontData::from_static(bytes)));
    }
    fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "inter".into());
    fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "jetbrains-mono".into());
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
    // the bold family: Inter SemiBold first, then the same fallbacks as normal text
    let mut semi = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    semi.insert(0, "inter-semibold".into());
    fonts.families.insert(FontFamily::Name("semibold".into()), semi);
    fonts
}

/// Section header: 12 px of space above, the title, and a 1 px BG3 line under it. Inside a
/// row (horizontal layout) it is just the title.
pub fn section(ui: &mut egui::Ui, title: &str) {
    if ui.layout().is_horizontal() {
        ui.label(section_text(title, TEXT_DIM));
        return;
    }
    section_with_note(ui, title, None);
}

/// A section title's text: semibold, upper case, 0.63 px wider letter spacing.
pub fn section_text(title: &str, color: Color32) -> egui::text::LayoutJob {
    let f = egui::TextFormat { font_id: semi(TEXT_XS), extra_letter_spacing: 0.63, color, ..Default::default() };
    egui::text::LayoutJob::single_section(title.to_uppercase(), f)
}

/// The 23 px strip of a section title: 10 px above and below, a LINE under it.
fn section_strip(ui: &mut egui::Ui, sense: egui::Sense) -> (egui::Rect, egui::Response) {
    ui.add_space((10.0 - ui.spacing().item_spacing.y).max(0.0));
    let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 23.0), sense);
    ui.painter().line_segment([egui::pos2(r.left(), r.bottom() - 0.5), egui::pos2(r.right(), r.bottom() - 0.5)], Stroke::new(1.0, LINE));
    (r, resp)
}

/// A section titled with a name from a file (a bone): like `section`, but never upper-cased.
pub fn section_name(ui: &mut egui::Ui, name: &str) {
    let (r, _) = section_strip(ui, egui::Sense::hover());
    let f = egui::TextFormat { font_id: semi(TEXT_SM), color: TEXT_DIM, ..Default::default() };
    let g = ui.fonts_mut(|x| x.layout_job(egui::text::LayoutJob::single_section(name.to_string(), f)));
    ui.painter().galley(egui::pos2(r.left(), r.top() + 11.0 - g.size().y * 0.5), g, TEXT_DIM);
    ui.add_space((10.0 - ui.spacing().item_spacing.y).max(0.0));
}

/// The first section of a panel: no space above it but the panel's own padding.
pub fn section_top(ui: &mut egui::Ui, title: &str) {
    ui.add_space(-(10.0 - ui.spacing().item_spacing.y).max(0.0));
    section_with_note(ui, title, None);
}

/// Section header with a short note on the right (e.g. "moved, not keyed").
pub fn section_with_note(ui: &mut egui::Ui, title: &str, note: Option<(&str, Color32)>) {
    let (r, _) = section_strip(ui, egui::Sense::hover());
    let g = ui.fonts_mut(|f| f.layout_job(section_text(title, TEXT_DIM)));
    let p = ui.painter();
    p.galley(egui::pos2(r.left(), r.top() + 11.0 - g.size().y * 0.5), g, TEXT_DIM);
    if let Some((t, c)) = note {
        p.text(egui::pos2(r.right(), r.top() + 11.0), egui::Align2::RIGHT_CENTER, t, egui::FontId::proportional(TEXT_XS), c);
    }
    ui.add_space((10.0 - ui.spacing().item_spacing.y).max(0.0));
}

/// A beginner's hint sentence (how-to or a description) under a section. Panels show state,
/// not instructions, so this draws nothing unless hints are switched on.
pub fn hint(ui: &mut egui::Ui, text: &str) {
    if !HINTS.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    ui.label(egui::RichText::new(text).size(TEXT_XS).color(TEXT_DIM));
}

/// A description cut to one tooltip line: its first sentence, at most about 80 characters.
pub fn one_line(text: &str) -> String {
    let first = text.split_inclusive(". ").next().unwrap_or(text).trim().trim_end_matches('.');
    if first.chars().count() <= 80 {
        return first.to_string();
    }
    let cut: String = first.chars().take(78).collect();
    let cut = cut.rsplit_once(' ').map(|(a, _)| a).unwrap_or(&cut).trim_end_matches([',', ';', ':', '—', '-', ' ']);
    format!("{cut}…")
}

/// Whether `hint` draws (set once per frame from the preferences).
pub static HINTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A plain section header whose title explains itself on hover (one line).
pub fn section_tip(ui: &mut egui::Ui, title: &str, tip: &str) {
    let (r, resp) = section_strip(ui, egui::Sense::hover());
    let g = ui.fonts_mut(|f| f.layout_job(section_text(title, TEXT_DIM)));
    ui.painter().galley(egui::pos2(r.left(), r.top() + 11.0 - g.size().y * 0.5), g, TEXT_DIM);
    ui.add_space((10.0 - ui.spacing().item_spacing.y).max(0.0));
    resp.on_hover_text(tip);
}

/// A section header that folds its section: chevron, title and an optional note on the right.
/// Returns the header's response (clicked = toggle).
pub fn fold_header(ui: &mut egui::Ui, title: &str, note: Option<(&str, Color32)>, open: bool, tip: Option<&str>) -> egui::Response {
    let (r, resp) = section_strip(ui, egui::Sense::click());
    let hovered = resp.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let col = if hovered { TEXT_HI } else { TEXT_DIM };
    let chev = egui::Rect::from_min_size(r.left_top(), egui::vec2(11.0, 22.0));
    crate::ui::icons::paint(ui, if open { crate::ui::icons::CHEVRON_DOWN } else { crate::ui::icons::CHEVRON_RIGHT }, chev, 11.0, col);
    let g = ui.fonts_mut(|f| f.layout_job(section_text(title, col)));
    let p = ui.painter();
    p.galley(egui::pos2(r.left() + 16.0, r.top() + 11.0 - g.size().y * 0.5), g, col);
    if let Some((t, c)) = note {
        p.text(egui::pos2(r.right(), r.top() + 11.0), egui::Align2::RIGHT_CENTER, t, egui::FontId::proportional(TEXT_XS), c);
    }
    focus_ring(ui, &resp);
    ui.add_space(if open { (10.0 - ui.spacing().item_spacing.y).max(0.0) } else { 0.0 });
    let how = if open { "Click: fold · Alt+click: fold all" } else { "Click: open · Alt+click: open all" };
    match tip {
        Some(t) => resp.on_hover_text(format!("{t} · {how}")),
        None => resp.on_hover_text(how),
    }
}

/// Width of value labels in the inspector, so every row lines up.
pub const LABEL_COL: f32 = 70.0;
/// Width of number boxes in the inspector.
pub const NUM_W: f32 = 56.0;


/// A typed number, or None (the box keeps its value) for text, "nan", "inf" and numbers too big
/// for a scene.
pub fn typed_number(text: &str) -> Option<f64> {
    let t: String = text.chars().filter(|c| !c.is_whitespace()).map(|c| if c == '−' { '-' } else { c }).collect();
    t.parse().ok().filter(|v: &f64| v.abs() <= crate::motion::MAX_FRAME as f64)
}

/// A number field, 56 px wide.
pub fn num(ui: &mut egui::Ui, dv: egui::DragValue) -> egui::Response {
    num_w(ui, NUM_W, dv)
}

/// A number field as wide as its text and 21 px high (the transport bar's frames).
pub fn num_fit(ui: &mut egui::Ui, dv: egui::DragValue) -> egui::Response {
    let dv = dv.custom_parser(typed_number);
    ui.scope(|ui| {
        ui.spacing_mut().interact_size = egui::vec2(0.0, 21.0);
        ui.spacing_mut().button_padding = egui::vec2(7.0, 3.0);
        let v = &mut ui.visuals_mut().widgets;
        for x in [&mut v.inactive, &mut v.hovered, &mut v.active] {
            x.corner_radius = CornerRadius::same(5);
        }
        ui.add(dv)
    })
    .inner
}

/// A number field `w` px wide and 22 high: BG2, mono 11, the number at the left.
pub fn num_w(ui: &mut egui::Ui, w: f32, dv: egui::DragValue) -> egui::Response {
    let dv = dv.custom_parser(typed_number);
    ui.scope(|ui| {
        let v = &mut ui.visuals_mut().widgets;
        v.inactive.weak_bg_fill = BG2;
        for x in [&mut v.inactive, &mut v.hovered, &mut v.active] {
            x.corner_radius = CornerRadius::same(5);
        }
        ui.style_mut().drag_value_text_style = egui::TextStyle::Monospace;
        // the unit in the number's own font (egui draws it in the button font)
        ui.style_mut().override_text_style = Some(egui::TextStyle::Monospace);
        ui.spacing_mut().button_padding = egui::vec2(6.0, 2.0);
        ui.spacing_mut().interact_size = egui::vec2(w, 22.0);
        // the number starts at the left: egui puts it where the layout's main direction says
        ui.with_layout(ui.layout().with_main_align(egui::Align::LEFT), |ui| ui.add(dv)).inner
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

/// A dropdown with the action-button look: the chevron in front, then the chosen text.
pub fn combo(id: impl std::hash::Hash + std::fmt::Debug, text: impl Into<egui::RichText>) -> egui::ComboBox<'static> {
    combo_look(egui::ComboBox::from_id_salt(id), text.into())
}

/// `combo` with its name after it (egui's `ComboBox::from_label`).
pub fn combo_named(name: &str, text: impl Into<egui::RichText>) -> egui::ComboBox<'static> {
    combo_look(egui::ComboBox::new(name, name.to_string()), text.into())
}

fn combo_look(c: egui::ComboBox<'static>, text: egui::RichText) -> egui::ComboBox<'static> {
    use egui::AtomExt;
    // the chevron's box is 16 high: with 5 px above and below the field is 26
    let chevron = crate::ui::icons::img(crate::ui::icons::CHEVRON_DOWN, 15.0, TEXT).atom_size(egui::vec2(15.0, 16.0));
    c.selected_text((chevron, text)).icon(|_, _, _, _| {})
}

/// A group of rows under a section title: no box, the full width.
pub fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new().show(ui, add).inner
}

/// A box: BG2, radius 7, 8 px inside (a summary).
pub fn boxed<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new().fill(BG2).corner_radius(CornerRadius::same(7)).inner_margin(egui::Margin::same(SP_3 as i8)).show(ui, add).inner
}

/// A value that a value label can reset, copy and paste.
pub trait Val: Copy + PartialEq {
    fn text(&self) -> String;
    fn parse(s: &str) -> Option<Self>;
    fn same(&self, o: &Self) -> bool {
        self == o
    }
}

fn num_text(v: f32) -> String {
    let t = format!("{:.3}", v);
    let t = t.trim_end_matches('0').trim_end_matches('.').to_string();
    if t == "-0" { "0".into() } else { t }
}

fn nums(s: &str) -> Vec<f32> {
    s.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter(|x| !x.is_empty()).filter_map(|x| x.trim_end_matches(['°', '%']).parse::<f32>().ok()).filter(|v| v.is_finite()).collect()
}

impl Val for f32 {
    fn text(&self) -> String {
        num_text(*self)
    }
    fn parse(s: &str) -> Option<Self> {
        nums(s).first().copied()
    }
    fn same(&self, o: &Self) -> bool {
        (self - o).abs() <= 1e-4 * o.abs().max(1.0)
    }
}
macro_rules! int_val {
    ($($t:ty),*) => {$(
        impl Val for $t {
            fn text(&self) -> String {
                self.to_string()
            }
            fn parse(s: &str) -> Option<Self> {
                nums(s).first().map(|v| v.round() as $t)
            }
        }
    )*};
}
int_val!(i32, u32, usize);
impl Val for bool {
    fn text(&self) -> String {
        if *self { "on".into() } else { "off".into() }
    }
    fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "on" | "true" | "yes" | "1" => Some(true),
            "off" | "false" | "no" | "0" => Some(false),
            _ => None,
        }
    }
}
impl Val for u16 {
    fn text(&self) -> String {
        self.to_string()
    }
    fn parse(s: &str) -> Option<Self> {
        nums(s).first().filter(|v| (0.0..=65535.0).contains(*v)).map(|v| v.round() as u16)
    }
}
impl Val for glam::Vec3 {
    fn text(&self) -> String {
        format!("{}, {}, {}", num_text(self.x), num_text(self.y), num_text(self.z))
    }
    fn parse(s: &str) -> Option<Self> {
        let v = nums(s);
        (v.len() >= 3).then(|| glam::Vec3::new(v[0], v[1], v[2]))
    }
    fn same(&self, o: &Self) -> bool {
        (*self - *o).abs().max_element() <= 1e-4 * o.abs().max_element().max(1.0)
    }
}
impl Val for [f32; 3] {
    fn text(&self) -> String {
        glam::Vec3::from(*self).text()
    }
    fn parse(s: &str) -> Option<Self> {
        glam::Vec3::parse(s).map(|v| v.to_array())
    }
    fn same(&self, o: &Self) -> bool {
        glam::Vec3::from(*self).same(&glam::Vec3::from(*o))
    }
}

/// The app's slider: it changes the value only when the user moves it. egui's default writes
/// the value back rounded (fixed_decimals / step_by) and clamped on every draw and reports a
/// change, so an animated 0.333 showed as an edit each frame (auto key then keyed every frame
/// passed, and unkeyed edits froze playback).
pub fn slider<Num: egui::emath::Numeric>(value: &mut Num, range: std::ops::RangeInclusive<Num>) -> egui::Slider<'_> {
    egui::Slider::new(value, range).clamping(egui::SliderClamping::Edits)
}

/// The app's colour button: it writes the colour only when the user changes it. egui's
/// converts it to HSV and back on every draw, moving it by ~1e-7, which marked the project
/// unsaved just from opening a panel.
pub fn color_button(ui: &mut egui::Ui, rgb: &mut [f32; 3]) -> egui::Response {
    let mut c = *rgb;
    let r = ui.color_edit_button_rgb(&mut c);
    if r.changed() {
        *rgb = c;
    }
    r
}

/// One undo step per edit gesture: true on the first change of a press, drag or typing
/// session on `resp`; later changes in the same gesture give false.
pub fn edit_begins(ui: &egui::Ui, resp: &egui::Response) -> bool {
    // a typed value is applied on the frame the field loses focus (after Enter)
    let held = resp.is_pointer_button_down_on() || resp.dragged() || resp.has_focus() || resp.lost_focus();
    let open = ui.ctx().data(|d| d.get_temp::<bool>(resp.id)).unwrap_or(false);
    ui.ctx().data_mut(|d| d.insert_temp(resp.id, held && (open || resp.changed())));
    resp.changed() && !open
}

/// A value's name that works like a small button: double-click resets it to `default`,
/// right-click offers reset / copy / paste. It is tinted while the value differs from the
/// default and flashes for a moment when reset. `width` > 0 gives it a fixed column.
/// Returns the new value when it was reset or pasted.
pub fn value_label<T: Val>(ui: &mut egui::Ui, name: &str, width: f32, cur: T, default: T) -> Option<T> {
    let (resp, flash_id, now) = label_button(ui, name, width, !cur.same(&default));
    let dtext = default.text();
    let resp = resp.on_hover_text(format!("Double-click to reset to {dtext} · right-click for more"));
    let mut out = None;
    if resp.double_clicked() {
        out = Some(default);
    }
    let clip_id = egui::Id::NULL.with("hanabi_value_clip");
    resp.context_menu(|ui| {
        if ui.button(format!("Reset to {dtext}")).on_hover_text("Same as double-clicking the name").clicked() {
            out = Some(default);
            ui.close();
        }
        if ui.button("Copy value").on_hover_text(cur.text()).clicked() {
            ui.ctx().copy_text(cur.text());
            ui.ctx().data_mut(|d| d.insert_temp(clip_id, cur.text()));
            ui.close();
        }
        let clip: Option<String> = ui.ctx().data(|d| d.get_temp(clip_id));
        let parsed = clip.as_deref().and_then(T::parse);
        if ui.add_enabled(parsed.is_some(), egui::Button::new("Paste value")).on_hover_text(clip.unwrap_or_else(|| "Copy a value first".into())).clicked() {
            out = parsed;
            ui.close();
        }
    });
    if out.is_some() {
        ui.ctx().data_mut(|d| d.insert_temp(flash_id, now));
        ui.ctx().request_repaint();
    }
    out
}

/// A setting's name that resets it (double-click or right-click → Reset), for settings that
/// aren't plain values (file locations, …). Returns true when it should be reset.
pub fn reset_name(ui: &mut egui::Ui, name: &str, width: f32, changed: bool, default_text: &str) -> bool {
    let (resp, flash_id, now) = label_button(ui, name, width, changed);
    let resp = resp.on_hover_text(format!("Double-click to reset to {default_text} · right-click for more"));
    let mut out = resp.double_clicked();
    resp.context_menu(|ui| {
        if ui.button(format!("Reset to {default_text}")).clicked() {
            out = true;
            ui.close();
        }
    });
    if out {
        ui.ctx().data_mut(|d| d.insert_temp(flash_id, now));
        ui.ctx().request_repaint();
    }
    out
}

/// The look shared by value names: pointer and BG3 background on hover, accent tint while
/// changed, a short accent flash after a reset. Returns the response, the flash key and now.
fn label_button(ui: &mut egui::Ui, name: &str, width: f32, changed: bool) -> (egui::Response, egui::Id, f64) {
    let font = egui::FontId::proportional(TEXT_SM);
    let g = ui.painter().layout_no_wrap(name.to_string(), font.clone(), TEXT_HI);
    let w = width.max(g.size().x + 6.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, ACTION_H), egui::Sense::click());
    let now = ui.input(|i| i.time);
    let flash_id = resp.id.with("flash");
    let flashed: Option<f64> = ui.ctx().data(|d| d.get_temp(flash_id));
    let flashing = flashed.map(|t| now - t < 0.3).unwrap_or(false);
    if flashing {
        ui.ctx().request_repaint();
    }
    let hovered = resp.hovered();
    let text_rect = egui::Rect::from_min_size(egui::pos2(rect.left(), rect.center().y - g.size().y * 0.5), g.size()).expand2(egui::vec2(2.0, 1.0));
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter().rect_filled(text_rect, R_SM, BG3);
    }
    let col = if flashing {
        ACCENT
    } else if changed {
        if hovered { ACCENT } else { ACCENT.linear_multiply(0.8) }
    } else if hovered {
        TEXT_HOVER
    } else {
        TEXT_DIM
    };
    ui.painter().galley_with_override_text_color(egui::pos2(rect.left() + 2.0, rect.center().y - g.size().y * 0.5), g, col);
    focus_ring(ui, &resp);
    (resp, flash_id, now)
}

// ── Action buttons: one look for every "do something" button in the panels ──────────────

/// Height of an action button.
pub const ACTION_H: f32 = 26.0;
/// The least size of egui's own buttons in panels: as high as the action buttons (egui makes
/// them 25 with the 5 px padding).
pub const BUTTON_MIN: egui::Vec2 = egui::Vec2::new(0.0, ACTION_H);

/// egui's plain text button at the panels' 26 px (menus keep egui's own `ui.button`).
pub fn button<'a>(ui: &mut egui::Ui, text: impl egui::IntoAtoms<'a>) -> egui::Response {
    ui.add(egui::Button::new(text).min_size(BUTTON_MIN))
}
const ACTION_GAP: f32 = SP_2;

/// A label cut to `max_w` with "…" (one line).
fn action_galley(ui: &egui::Ui, text: &str, max_w: f32, color: Color32) -> std::sync::Arc<egui::Galley> {
    action_galley_in(ui, egui::FontId::proportional(TEXT_MD), text, max_w, color)
}

fn action_galley_in(ui: &egui::Ui, font: egui::FontId, text: &str, max_w: f32, color: Color32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap.max_width = max_w.max(8.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    ui.fonts_mut(|f| f.layout_job(job))
}

/// Paint an action button in `rect` (BG3 fill, radius 6, 14 px icon + label; 40 % opacity when
/// disabled). `key`: the yellow Key look, with `hint` (its shortcut) on the right.
fn paint_action(ui: &egui::Ui, rect: egui::Rect, resp: &egui::Response, icon: egui::ImageSource<'static>, label: &str, key: bool, hint: Option<&str>) {
    let on = resp.enabled();
    let hot = on && resp.hovered();
    let k = if on { 1.0 } else { DISABLED_ALPHA };
    let (fill, fg) = if key {
        (if hot { KEY_HOVER } else { KEY }, ON_KEY)
    } else {
        (if hot { BG3 } else { BG2 }, if hot { TEXT_HI } else { TEXT })
    };
    let p = ui.painter();
    p.rect_filled(rect, RADIUS, fill.linear_multiply(k));
    let icon_r = egui::Rect::from_min_size(rect.min + egui::vec2(9.0, 0.0), egui::vec2(15.0, rect.height()));
    crate::ui::icons::paint(ui, icon, icon_r, 15.0, fg.linear_multiply(k));
    let hint_g = hint.map(|h| action_galley(ui, h, 60.0, if key { ON_KEY_HINT } else { TEXT_DIM }));
    let hint_w = hint_g.as_ref().map(|g| g.size().x + 10.0).unwrap_or(0.0);
    let tx = rect.left() + 9.0 + 15.0 + 6.0;
    let font = if key { semi(TEXT_MD) } else { egui::FontId::proportional(TEXT_MD) };
    let g = action_galley_in(ui, font, label, rect.right() - 6.0 - hint_w - tx, fg.linear_multiply(k));
    p.galley(egui::pos2(tx, rect.center().y - g.size().y * 0.5), g, fg.linear_multiply(k));
    if let Some(h) = hint_g {
        p.galley(egui::pos2(rect.right() - 8.0 - h.size().x, rect.center().y - h.size().y * 0.5), h, ON_KEY);
    }
    focus_ring(ui, resp);
}

/// An action button sized to its label (follows `ui.is_enabled()`).
pub fn action_button(ui: &mut egui::Ui, icon: egui::ImageSource<'static>, label: &str, tooltip: &str) -> egui::Response {
    let g = action_galley(ui, label, 400.0, TEXT_HI);
    let w = 9.0 + 15.0 + 6.0 + g.size().x + 9.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, ACTION_H), egui::Sense::click());
    paint_action(ui, rect, &resp, icon, label, false, None);
    resp.on_hover_text(tooltip).on_disabled_hover_text(tooltip)
}

/// An on/off action button (e.g. Compare): the action look, lit in the accent while on.
pub fn toggle_action(ui: &mut egui::Ui, icon: egui::ImageSource<'static>, label: &str, tooltip: &str, on: bool) -> egui::Response {
    let g = action_galley(ui, label, 400.0, TEXT_HI);
    let w = 9.0 + 15.0 + 6.0 + g.size().x + 9.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, ACTION_H), egui::Sense::click());
    if on {
        let p = ui.painter();
        p.rect_filled(rect, RADIUS, ON_FILL);
        crate::ui::icons::paint(ui, icon, egui::Rect::from_min_size(rect.min + egui::vec2(9.0, 0.0), egui::vec2(15.0, rect.height())), 15.0, TEXT_HI);
        let g = action_galley(ui, label, rect.right() - 6.0 - (rect.left() + 30.0), TEXT_HI);
        p.galley(egui::pos2(rect.left() + 30.0, rect.center().y - g.size().y * 0.5), g, TEXT_HI);
        focus_ring(ui, &resp);
    } else {
        paint_action(ui, rect, &resp, icon, label, false, None);
    }
    resp.on_hover_text(tooltip).on_disabled_hover_text(tooltip)
}

/// The one main action of a dialog or panel, sized to its label: the yellow Key look with
/// `icon`, and its shortcut (`hint`) on the right. At most one per panel.
pub fn main_button(ui: &mut egui::Ui, icon: egui::ImageSource<'static>, label: &str, hint: Option<&str>, tooltip: &str) -> egui::Response {
    let g = action_galley(ui, label, 400.0, TEXT_HI);
    let hw = hint.map(|h| action_galley(ui, h, 60.0, TEXT_HI).size().x + 10.0).unwrap_or(0.0);
    let w = 8.0 + 14.0 + 6.0 + g.size().x + hw + 12.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, ACTION_H), egui::Sense::click());
    paint_action(ui, rect, &resp, icon, label, true, hint);
    resp.on_hover_text(tooltip).on_disabled_hover_text(tooltip)
}

/// Action buttons in equal-width columns, so rows line up and never wrap like text.
pub struct ActionGrid<'u> {
    ui: &'u mut egui::Ui,
    cols: usize,
    origin: egui::Pos2,
    width: f32,
    /// Next free cell (counting cells row by row).
    cell: usize,
    salt: egui::Id,
}

impl ActionGrid<'_> {
    fn cell_w(&self) -> f32 {
        (self.width - ACTION_GAP * (self.cols as f32 - 1.0)) / self.cols as f32
    }
    fn place(&mut self, span: usize) -> egui::Rect {
        let span = span.clamp(1, self.cols);
        // a wide button starts a new row when it doesn't fit in this one
        if self.cell % self.cols + span > self.cols {
            self.cell += self.cols - self.cell % self.cols;
        }
        let (row, col) = (self.cell / self.cols, self.cell % self.cols);
        self.cell += span;
        let w = self.cell_w();
        egui::Rect::from_min_size(
            self.origin + egui::vec2(col as f32 * (w + ACTION_GAP), row as f32 * (ACTION_H + ACTION_GAP)),
            egui::vec2(w * span as f32 + ACTION_GAP * (span as f32 - 1.0), ACTION_H),
        )
    }
    fn add(&mut self, span: usize, enabled: bool, icon: egui::ImageSource<'static>, label: &str, tooltip: &str, key: Option<Option<&str>>) -> egui::Response {
        let rect = self.place(span);
        let sense = if enabled { egui::Sense::click() } else { egui::Sense::hover() };
        let mut resp = self.ui.interact(rect, self.salt.with(label), sense);
        if !enabled {
            resp.flags.remove(egui::response::Flags::ENABLED);
        }
        paint_action(self.ui, rect, &resp, icon, label, key.is_some(), key.flatten());
        resp.on_hover_text(tooltip).on_disabled_hover_text(tooltip)
    }
    /// The next cell.
    pub fn button(&mut self, enabled: bool, icon: egui::ImageSource<'static>, label: &str, tooltip: &str) -> egui::Response {
        self.add(1, enabled, icon, label, tooltip, None)
    }
    /// A button over the whole row.
    pub fn wide(&mut self, enabled: bool, icon: egui::ImageSource<'static>, label: &str, tooltip: &str) -> egui::Response {
        self.add(self.cols, enabled, icon, label, tooltip, None)
    }
    /// The main action in the next cell: the yellow Key look with `icon` and its shortcut.
    pub fn main(&mut self, icon: egui::ImageSource<'static>, label: &str, hint: Option<&str>, tooltip: &str) -> egui::Response {
        self.add(1, true, icon, label, tooltip, Some(hint))
    }
    /// The yellow Key button over the whole row (the main action), with its shortcut.
    pub fn key(&mut self, label: &str, hint: Option<&str>, tooltip: &str) -> egui::Response {
        self.add(self.cols, true, crate::ui::icons::KEY, label, tooltip, Some(hint))
    }
}

/// Lay out action buttons `cols` per row over the available width.
pub fn action_grid<R>(ui: &mut egui::Ui, cols: usize, add: impl FnOnce(&mut ActionGrid) -> R) -> R {
    let origin = ui.cursor().min;
    let width = ui.available_width();
    let salt = ui.make_persistent_id(("action_grid", origin.y as i32));
    let mut g = ActionGrid { ui, cols: cols.max(1), origin, width, cell: 0, salt };
    let r = add(&mut g);
    let rows = g.cell.div_ceil(g.cols).max(1) as f32;
    let used = egui::Rect::from_min_size(origin, egui::vec2(width, rows * ACTION_H + (rows - 1.0) * ACTION_GAP));
    g.ui.advance_cursor_after_rect(used);
    r
}

/// A labelled row: the name in the fixed label column (like the value rows), then `add`.
pub fn labelled_row<R>(ui: &mut egui::Ui, label: &str, tip: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.horizontal(|ui| {
        let (r, resp) = ui.allocate_exact_size(egui::vec2(LABEL_COL, ACTION_H), egui::Sense::hover());
        // the same look as the value rows' names (11.5 pt, dim), so the columns line up
        let g = ui.painter().layout_no_wrap(label.to_string(), egui::FontId::proportional(TEXT_SM), TEXT_DIM);
        ui.painter().galley(egui::pos2(r.left() + 2.0, r.center().y - g.size().y * 0.5), g, TEXT_DIM);
        if !tip.is_empty() {
            resp.on_hover_text(tip);
        }
        add(ui)
    })
    .inner
}

/// Toggle chips in equal cells over the rest of the row: (label, tooltip, on). Returns the
/// one clicked.
pub fn chips(ui: &mut egui::Ui, items: &[(&str, &str, bool)]) -> Option<usize> {
    let n = items.len().max(1) as f32;
    // the cells plus their ACTION_GAP gaps (set below) fill the width, never more
    let w = ((ui.available_width() - ACTION_GAP * (n - 1.0)) / n).floor().max(30.0);
    let mut out = None;
    for (i, (label, tip, on)) in items.iter().enumerate() {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, ACTION_H - 2.0), egui::Sense::click());
        let k = if resp.enabled() { 1.0 } else { DISABLED_ALPHA };
        let hot = resp.enabled() && resp.hovered();
        let p = ui.painter();
        if *on {
            p.rect_filled(rect, RADIUS, ON_FILL.linear_multiply(k));
        } else {
            p.rect_filled(rect, RADIUS, (if hot { BG3 } else { BG2 }).linear_multiply(k));
        }
        let col = (if *on { TEXT_HI } else { TEXT }).linear_multiply(k);
        let g = action_galley(ui, label, w - 12.0, col);
        ui.painter().galley(rect.center() - g.size() * 0.5, g, col);
        focus_ring(ui, &resp);
        if resp.on_hover_text(*tip).on_disabled_hover_text(*tip).clicked() {
            out = Some(i);
        }
        if i + 1 < items.len() {
            ui.add_space(ACTION_GAP - ui.spacing().item_spacing.x);
        }
    }
    out
}

/// A checkbox: 14 px, radius 4; pink with a dark tick when on.
pub fn check(ui: &mut egui::Ui, on: &mut bool, label: &str, tip: &str) -> egui::Response {
    let g = ui.painter().layout_no_wrap(label.to_string(), egui::FontId::proportional(TEXT_MD), TEXT);
    let (r, mut resp) = ui.allocate_exact_size(egui::vec2(14.0 + 7.0 + g.size().x, 22.0), egui::Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let b = egui::Rect::from_min_size(egui::pos2(r.left(), r.center().y - 7.0), egui::vec2(14.0, 14.0));
    let k = if resp.enabled() { 1.0 } else { DISABLED_ALPHA };
    ui.painter().rect_filled(b, 4.0, if *on { ACCENT } else if resp.hovered() { HOVER_FILL } else { BG3 }.linear_multiply(k));
    if *on {
        crate::ui::icons::paint(ui, crate::ui::icons::CHECK, b, 11.0, ON_ACCENT);
    }
    ui.painter().galley_with_override_text_color(egui::pos2(r.left() + 21.0, r.center().y - g.size().y * 0.5), g, TEXT.linear_multiply(k));
    focus_ring(ui, &resp);
    resp.on_hover_text(tip)
}

/// One toggle chip sized to its label (for rows that wrap, like a list of groups). `on`:
/// Some(true) on, Some(false) off, None mixed (some of the picked parts).
pub fn chip(ui: &mut egui::Ui, label: &str, on: Option<bool>, tip: &str) -> egui::Response {
    let mark = if on.is_none() { "– " } else { "" };
    let text = format!("{mark}{label}");
    let g = ui.painter().layout_no_wrap(text, egui::FontId::proportional(TEXT_SM), TEXT_HI);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(g.size().x + 20.0, ACTION_H - 2.0), egui::Sense::click());
    let k = if resp.enabled() { 1.0 } else { DISABLED_ALPHA };
    let hot = resp.enabled() && resp.hovered();
    let p = ui.painter();
    match on {
        // on: the accent look of every selected option (fill and edge), so on/off reads at a
        // glance; mixed: a faint accent with the edge
        Some(true) => {
            p.rect_filled(rect, RADIUS, ON_FILL.linear_multiply(k));
        }
        None => {
            p.rect_filled(rect, RADIUS, ACCENT.linear_multiply(0.12 * k));
            p.rect_stroke(rect, RADIUS, Stroke::new(1.0, ACCENT.linear_multiply(0.5 * k)), egui::StrokeKind::Inside);
        }
        Some(false) => {
            p.rect_filled(rect, RADIUS, (if hot { BG3 } else { BG2 }).linear_multiply(k));
        }
    }
    let col = (if on == Some(false) { TEXT } else { TEXT_HI }).linear_multiply(k);
    ui.painter().galley_with_override_text_color(rect.center() - g.size() * 0.5, g, col);
    focus_ring(ui, &resp);
    resp.on_hover_text(tip).on_disabled_hover_text(tip)
}

/// An empty panel, the same everywhere: a dim icon, one line saying what is missing, and
/// (optionally) the action that fills it — (icon, label, tooltip). Returns true when the
/// action was clicked.
pub fn empty_state(ui: &mut egui::Ui, icon: egui::ImageSource<'static>, text: &str, action: Option<(egui::ImageSource<'static>, &str, &str)>) -> bool {
    let mut clicked = false;
    ui.vertical_centered(|ui| {
        ui.add_space(SP_4);
        let (r, _) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::hover());
        crate::ui::icons::paint(ui, icon, r, 22.0, TEXT_DIM);
        ui.add_space(SP_2);
        ui.label(egui::RichText::new(text).size(TEXT_SM).color(TEXT_DIM));
        if let Some((icon, label, tip)) = action {
            ui.add_space(SP_3);
            clicked = action_button(ui, icon, label, tip).clicked();
        }
        ui.add_space(SP_4);
    });
    clicked
}

/// A long job in progress, the same everywhere: egui's spinner and a dim label after it.
pub fn busy(ui: &mut egui::Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.add(egui::Spinner::new().size(14.0).color(ACCENT));
        ui.label(egui::RichText::new(text).size(TEXT_SM).color(TEXT_DIM));
    });
}

/// The one bone picker (see `ui::bonepick`).
pub use crate::ui::bonepick::bone_picker;
