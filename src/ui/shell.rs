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

impl App {
    /// Go to a mode: leaves Home, switches, shows the left panel. (Hiding the panel is the rail's
    /// own click on the lit mode; F1–F4 only switch.)
    pub fn go_mode(&mut self, ws: Workspace) {
        self.home = false;
        self.ws = ws;
        self.left_open = true;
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
