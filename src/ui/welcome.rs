//! Home: the four start buttons and the project library, help and support links at the
//! right. The library is a grid that wraps to the window width and scrolls down (or a compact
//! list), with search, sorting and pinned projects, so every project stays reachable.

use crate::app::App;
use crate::ui::home::{fmt_date, save_recent, thumb_path_for, ConfirmAction, RecentProject};
use crate::ui::{links, theme};
use egui::{vec2, Color32, CornerRadius, RichText, Sense, Stroke};

#[derive(Default)]
pub struct HomeUi {
    pub search: String,
    pub sort_by_name: bool,
    pub list_view: bool,
}

fn ago(secs: u64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let d = now.saturating_sub(secs);
    match d {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", d / 60),
        3600..=86399 => format!("{} h ago", d / 3600),
        86400..=172799 => "yesterday".into(),
        172800..=604799 => format!("{} days ago", d / 86400),
        _ => fmt_date(secs).split(' ').next().unwrap_or_default().to_string(),
    }
}

enum Act {
    Open(std::path::PathBuf),
    Forget(std::path::PathBuf),
    Pin(std::path::PathBuf),
    Folder(std::path::PathBuf),
}

/// One of Home's four start buttons: 36 high, BG2 with a BG3 edge, a pink icon and 12.5 text.
fn start_button(ui: &mut egui::Ui, w: f32, icon: egui::ImageSource<'static>, text: &str, tip: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(w, 36.0), Sense::click());
    let hot = resp.hovered();
    ui.painter().rect_filled(r, 8.0, if hot { theme::BG3 } else { theme::BG2 });
    ui.painter().rect_stroke(r, 8.0, Stroke::new(1.0, theme::BG3), egui::StrokeKind::Inside);
    crate::ui::icons::paint(ui, icon, egui::Rect::from_min_size(r.min + vec2(13.0, 0.0), vec2(15.0, r.height())), 15.0, theme::ACCENT_TEXT);
    ui.painter().text(egui::pos2(r.left() + 36.0, r.center().y), egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(12.5), if hot { theme::TEXT_HI } else { theme::TEXT });
    theme::focus_ring(ui, &resp);
    if hot {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(tip).clicked()
}

fn link_button(ui: &mut egui::Ui, text: &str, url: Option<String>, tip: &str) {
    let enabled = url.is_some();
    let label = if enabled { text.to_string() } else { format!("{text} · coming soon") };
    let b = egui::Button::new(RichText::new(label).size(12.5)).min_size(vec2(ui.available_width(), 28.0));
    let r = ui.add_enabled(enabled, b).on_hover_text(tip).on_disabled_hover_text("The address will be added when the project is published");
    if r.clicked() {
        if let Some(u) = url {
            links::open_url(&u);
        }
    }
}

impl App {
    pub fn welcome_ui(&mut self, ui: &mut egui::Ui) {
        // ── Right: help and support (the version at the bottom)
        egui::Panel::right("home_side")
            .resizable(false)
            .exact_size(281.0)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(theme::BG1).inner_margin(egui::Margin { left: 11, right: 10, top: 0, bottom: 10 }))
            .show(ui, |ui| {
                let r = ui.max_rect();
                ui.painter().line_segment([egui::pos2(r.left() - 10.5, r.top()), egui::pos2(r.left() - 10.5, r.bottom() + 10.0)], Stroke::new(1.0, theme::LINE));
                let (h, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
                ui.painter().text(egui::pos2(h.left(), h.center().y), egui::Align2::LEFT_CENTER, "Help", theme::semi(theme::TEXT_LG), theme::TEXT_HI);
                ui.painter().line_segment([egui::pos2(h.left() - 10.0, h.bottom() + 0.5), egui::pos2(h.right() + 10.0, h.bottom() + 0.5)], Stroke::new(1.0, theme::LINE));
                ui.add_space(10.0);
                theme::action_grid(ui, 1, |g| {
                    if g.wide(true, crate::ui::icons::HELP, "Keyboard shortcuts", "Keys and mouse, for every mode").clicked() {
                        self.show_help = true;
                    }
                });
                ui.add_space(4.0);
                link_button(ui, "Report a problem", links::github_issues(), "Tell us about a bug or ask for a feature");
                link_button(ui, "GitHub", (!links::GITHUB.is_empty()).then(|| links::GITHUB.to_string()), "Source code, releases and updates");
                theme::section(ui, "Support");
                theme::action_grid(ui, 1, |g| {
                    if g.wide(true, crate::ui::icons::STAR, "Support on Ko-fi", "Hanabi Studio is free. If it helps you, you can buy the developer a coffee.").clicked() {
                        links::open_url(links::KOFI);
                    }
                });
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.label(RichText::new("Free and open source · MIT licence").size(theme::TEXT_XS).color(theme::TEXT_DIM));
                    ui.label(RichText::new(format!("Hanabi Studio {}", env!("CARGO_PKG_VERSION"))).size(theme::TEXT_XS).color(theme::TEXT_DIM));
                });
            });

        // ── Right: the project library
        egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::BG0).inner_margin(egui::Margin { left: 24, right: 24, top: 18, bottom: 0 })).show(ui, |ui| {
            let mut acts: Vec<Act> = Vec::new();
            let missing = self.recent.iter().filter(|r| !r.path.exists()).count();
            // the four start buttons; each asks about unsaved work first (the project is open)
            let w = ((ui.available_width() - 30.0) / 4.0).floor();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if start_button(ui, w, crate::ui::icons::PLUS, "New project", "An empty stage for your model, motion and song") {
                    self.guard_unsaved(ConfirmAction::NewProject, "Start a new project");
                }
                if start_button(ui, w, crate::ui::icons::FOLDER_OPEN, "Open project…", "Continue a saved .hproj project") {
                    self.guard_unsaved(ConfirmAction::OpenProjectDialog, "Open another project");
                }
                if start_button(ui, w, crate::ui::icons::MODEL, "Start from a model…", "New project with a .pmx / .pmd model") {
                    // the file first: Cancel in the dialog changes nothing
                    if let Some(p) = rfd::FileDialog::new().set_title("Start from a model").add_filter("Models (PMX / PMD)", &["pmx", "pmd"]).pick_file() {
                        self.guard_unsaved(ConfirmAction::NewWithModel(p), "Start a new project");
                    }
                }
                if start_button(ui, w, crate::ui::icons::WS_EFFECTS, "Sample project", "The demo mannequin with a short dance") {
                    self.guard_unsaved(ConfirmAction::OpenSample, "Open the sample");
                }
            });
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Recent projects").font(theme::semi(17.0)).color(theme::TEXT_HI));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let h = &mut self.home_ui;
                    if ui.selectable_label(h.list_view, "☰ List").on_hover_text("Compact list").clicked() {
                        h.list_view = true;
                    }
                    if ui.selectable_label(!h.list_view, "▦ Grid").on_hover_text("Pictures").clicked() {
                        h.list_view = false;
                    }
                    ui.add_space(8.0);
                    theme::combo("home_sort", if h.sort_by_name { "Sort: name" } else { "Sort: last opened" }).width(120.0).show_ui(ui, |ui| {
                        ui.selectable_value(&mut h.sort_by_name, false, "Last opened");
                        ui.selectable_value(&mut h.sort_by_name, true, "Name");
                    });
                    // narrower in a small window, so it never covers the title
                    let w = (ui.available_width() - 8.0).clamp(90.0, 200.0);
                    crate::ui::icons::search_field(ui, &mut h.search, "Search projects", w);
                });
            });
            if missing > 0 {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{missing} project file(s) missing (moved or deleted)")).size(11.0).color(theme::TEXT_DIM));
                    if ui.small_button("Remove them from the list").clicked() {
                        self.recent.retain(|r| r.path.exists());
                        save_recent(&self.recent);
                    }
                });
            }
            ui.add_space(10.0);

            if self.recent.is_empty() {
                egui::Frame::new().fill(theme::BG1).stroke(Stroke::new(1.0, theme::BG3)).corner_radius(CornerRadius::same(10)).inner_margin(egui::Margin::same(28)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("No recent projects").size(16.0).strong().color(Color32::WHITE));
                        theme::hint(ui, "Projects you save or open appear here with a picture of the scene.");
                        ui.add_space(10.0);
                        if ui.add(egui::Button::new((crate::ui::icons::img(crate::ui::icons::PLUS, 15.0, Color32::WHITE), RichText::new("New project").color(Color32::WHITE))).fill(theme::ACCENT).min_size(vec2(160.0, 30.0))).clicked() {
                            self.guard_unsaved(ConfirmAction::NewProject, "Start a new project");
                        }
                        if theme::button(ui, "Try the sample project").clicked() {
                            self.guard_unsaved(ConfirmAction::OpenSample, "Open the sample");
                        }
                    });
                });
                return;
            }

            // Filter and sort
            let q = self.home_ui.search.trim().to_lowercase();
            let mut items: Vec<RecentProject> = self.recent.iter().filter(|r| q.is_empty() || r.name.to_lowercase().contains(&q) || r.path.display().to_string().to_lowercase().contains(&q)).cloned().collect();
            if self.home_ui.sort_by_name {
                items.sort_by_key(|r| r.name.to_lowercase());
            } else {
                items.sort_by(|a, b| b.opened_secs.cmp(&a.opened_secs));
            }
            let pinned: Vec<RecentProject> = items.iter().filter(|r| r.pinned).cloned().collect();
            let rest: Vec<RecentProject> = items.into_iter().filter(|r| !r.pinned).collect();
            let list_view = self.home_ui.list_view;

            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                if pinned.is_empty() && rest.is_empty() {
                    ui.label(RichText::new("No project matches your search.").color(theme::TEXT_DIM));
                }
                for (title, list) in [("Pinned", &pinned), ("Recent", &rest)] {
                    if list.is_empty() {
                        continue;
                    }
                    if !pinned.is_empty() {
                        theme::section(ui, title);
                    }
                    if list_view {
                        for r in list.iter() {
                            self.recent_row(ui, r, &mut acts);
                        }
                    } else {
                        // As many columns as fit; cards stretch to fill the row (scrollbar room kept).
                        let gap = 12.0;
                        let avail = ui.available_width() - 14.0;
                        let cols = (((avail + gap) / (210.0 + gap)).floor() as usize).max(1);
                        let card_w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).clamp(180.0, 320.0);
                        for row in list.chunks(cols) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                for r in row {
                                    self.recent_card(ui, r, card_w, &mut acts);
                                }
                            });
                            ui.add_space(gap);
                        }
                    }
                    ui.add_space(8.0);
                }
            });

            for a in acts {
                match a {
                    // the open project's card just goes back to it (loading it again would lose the edits)
                    Act::Open(p) if self.project_path.as_deref() == Some(p.as_path()) => self.home = false,
                    Act::Open(p) => self.guard_unsaved(ConfirmAction::OpenProject(p), "Open another project"),
                    Act::Forget(p) => {
                        self.recent.retain(|r| r.path != p);
                        save_recent(&self.recent);
                    }
                    Act::Pin(p) => {
                        if let Some(r) = self.recent.iter_mut().find(|r| r.path == p) {
                            r.pinned = !r.pinned;
                        }
                        save_recent(&self.recent);
                    }
                    Act::Folder(p) => {
                        if let Some(d) = p.parent() {
                            links::open_external(d.as_os_str());
                        }
                    }
                }
            }
        });
    }

    fn recent_menu(ui: &mut egui::Ui, r: &RecentProject, exists: bool, acts: &mut Vec<Act>) {
        if ui.add_enabled(exists, egui::Button::new("Open")).clicked() {
            acts.push(Act::Open(r.path.clone()));
            ui.close();
        }
        if ui.add_enabled(exists, egui::Button::new("Show in folder")).clicked() {
            acts.push(Act::Folder(r.path.clone()));
            ui.close();
        }
        if ui.button(if r.pinned { "Unpin" } else { "Pin to the top" }).clicked() {
            acts.push(Act::Pin(r.path.clone()));
            ui.close();
        }
        ui.separator();
        if ui.button("Remove from this list").on_hover_text("The project file stays on disk").clicked() {
            acts.push(Act::Forget(r.path.clone()));
            ui.close();
        }
    }

    fn recent_thumb(&mut self, ui: &egui::Ui, r: &RecentProject) -> Option<egui::TextureHandle> {
        let thumb = r.thumb.clone().or_else(|| Some(thumb_path_for(&r.path)).filter(|t| t.exists()));
        thumb.and_then(|t| self.thumb_texture(ui.ctx(), &t))
    }

    fn recent_card(&mut self, ui: &mut egui::Ui, r: &RecentProject, w: f32, acts: &mut Vec<Act>) {
        let exists = r.path.exists();
        let tex = self.recent_thumb(ui, r);
        let card_id = ui.make_persistent_id(("recent_card", r.path.display().to_string()));
        let behind = theme::card_behind(ui, card_id);
        let hovered = behind.as_ref().map(|b| b.hovered()).unwrap_or(false);
        let inner_w = w - 16.0;
        let resp = egui::Frame::new()
            .fill(if hovered { theme::BG3 } else { theme::BG2 })
            .stroke(Stroke::new(1.0, if self.project_path.as_deref() == Some(r.path.as_path()) { theme::ACCENT } else if hovered { theme::ACCENT.linear_multiply(0.7) } else { theme::BG3 }))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.set_width(inner_w);
                ui.vertical(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(inner_w, inner_w * 9.0 / 16.0), Sense::hover());
                    match &tex {
                        Some(t) => {
                            ui.painter().image(t.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), if exists { Color32::WHITE } else { Color32::from_gray(90) });
                        }
                        None => {
                            ui.painter().rect_filled(rect, 5.0, theme::BG0);
                            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "no picture yet", egui::FontId::proportional(11.0), theme::TEXT_DIM);
                        }
                    }
                    if !exists {
                        ui.painter().text(rect.center() + vec2(0.0, 18.0), egui::Align2::CENTER_CENTER, "file missing", egui::FontId::proportional(12.0), Color32::from_rgb(255, 140, 120));
                    }
                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.menu_button("⋯", |ui| Self::recent_menu(ui, r, exists, acts));
                            let star = if r.pinned { RichText::new("★").color(theme::KEY) } else { RichText::new("☆").color(theme::TEXT_DIM) };
                            if ui.add(egui::Button::new(star).min_size(theme::BUTTON_MIN).frame(false)).on_hover_text(if r.pinned { "Unpin" } else { "Pin to the top" }).clicked() {
                                acts.push(Act::Pin(r.path.clone()));
                            }
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.add(egui::Label::new(RichText::new(&r.name).strong().color(if exists { Color32::WHITE } else { theme::TEXT_DIM })).truncate());
                            });
                        });
                    });
                    ui.label(RichText::new(ago(r.opened_secs)).size(10.5).color(theme::TEXT_DIM));
                });
            })
            .response;
        theme::remember_card(ui, card_id, resp.rect);
        if let Some(b) = behind {
            let b = b.on_hover_text(r.path.display().to_string());
            if b.hovered() && exists {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if b.clicked() && exists {
                acts.push(Act::Open(r.path.clone()));
            }
            b.context_menu(|ui| Self::recent_menu(ui, r, exists, acts));
        }
    }

    fn recent_row(&mut self, ui: &mut egui::Ui, r: &RecentProject, acts: &mut Vec<Act>) {
        let exists = r.path.exists();
        let tex = self.recent_thumb(ui, r);
        let card_id = ui.make_persistent_id(("recent_row", r.path.display().to_string()));
        let behind = theme::card_behind(ui, card_id);
        let hovered = behind.as_ref().map(|b| b.hovered()).unwrap_or(false);
        let resp = egui::Frame::new()
            .fill(if hovered { theme::BG3 } else { theme::BG2 })
            .stroke(Stroke::new(1.0, theme::BG3))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(64.0, 36.0), Sense::hover());
                    match &tex {
                        Some(t) => {
                            ui.painter().image(t.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                        }
                        None => {
                            ui.painter().rect_filled(rect, 4.0, theme::BG0);
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.menu_button("⋯", |ui| Self::recent_menu(ui, r, exists, acts));
                        let star = if r.pinned { RichText::new("★").color(theme::KEY) } else { RichText::new("☆").color(theme::TEXT_DIM) };
                        if ui.add(egui::Button::new(star).min_size(theme::BUTTON_MIN).frame(false)).on_hover_text(if r.pinned { "Unpin" } else { "Pin to the top" }).clicked() {
                            acts.push(Act::Pin(r.path.clone()));
                        }
                        ui.label(RichText::new(if exists { ago(r.opened_secs) } else { "file missing".into() }).size(11.0).color(theme::TEXT_DIM));
                        ui.add_space(12.0);
                        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                            ui.add(egui::Label::new(RichText::new(&r.name).strong().color(if exists { Color32::WHITE } else { theme::TEXT_DIM })).truncate());
                            ui.add(egui::Label::new(RichText::new(r.path.display().to_string()).size(10.5).color(theme::TEXT_DIM)).truncate());
                        });
                    });
                });
            })
            .response;
        theme::remember_card(ui, card_id, resp.rect);
        if let Some(b) = behind {
            if b.clicked() && exists {
                acts.push(Act::Open(r.path.clone()));
            }
            b.context_menu(|ui| Self::recent_menu(ui, r, exists, acts));
        }
        ui.add_space(4.0);
    }
}
