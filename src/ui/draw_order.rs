//! "Draw order…" (Scene ⋯ menu): one list of the scene's models and props, dragged into the
//! order they're drawn in. It decides how see-through materials (hair tips, glass, effects
//! planes) of one model show over another's. The default is the Scene list's order.

use crate::app::{App, ValueFix};
use crate::ui::{outliner, theme};
use egui::{vec2, RichText, Sense, Stroke};

/// Move the item at `from` so it lands before the item now at `to` (`to` = len: last).
pub fn move_item<T>(v: &mut Vec<T>, from: usize, to: usize) {
    if from >= v.len() || to > v.len() || to == from || to == from + 1 {
        return;
    }
    let item = v.remove(from);
    let to = if to > from { to - 1 } else { to };
    v.insert(to, item);
}

impl App {
    pub fn draw_order_window(&mut self, ctx: &egui::Context) {
        if !self.show_draw_order {
            return;
        }
        let mut open = true;
        let seq = self.scene.draw_sequence();
        let mut moved: Option<(usize, usize)> = None;
        let mut reset = false;
        egui::Window::new("Draw order").open(&mut open).collapsible(false).resizable(false).default_width(340.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new("Drag to reorder. Models lower in the list are drawn later, so their see-through parts (hair tips, glass, effects) show over the ones above.").size(theme::TEXT_SM).color(theme::TEXT_DIM));
            ui.add_space(theme::SP_3);
            if seq.is_empty() {
                ui.label(RichText::new("No models or props in the scene yet").color(theme::TEXT_DIM));
            }
            let line = Stroke::new(2.0, theme::ACCENT);
            for (row, &i) in seq.iter().enumerate() {
                let m = &self.scene.models[i];
                let kind = outliner::object_summary(m).kind;
                let id = ui.make_persistent_id(("draw_order_row", m.id));
                let resp = ui
                    .dnd_drag_source(id, row, |ui| {
                        ui.set_min_width(300.0);
                        ui.horizontal(|ui| {
                            // grip
                            let (r, _) = ui.allocate_exact_size(vec2(10.0, 16.0), Sense::hover());
                            for k in 0..3 {
                                let y = r.top() + 4.0 + k as f32 * 4.0;
                                ui.painter().hline(r.x_range(), y, Stroke::new(1.5, theme::DROP_LINE));
                            }
                            ui.label(RichText::new(format!("{}", row + 1)).monospace().color(theme::TEXT_DIM));
                            ui.add(egui::Image::new(kind.icon()).fit_to_exact_size(vec2(14.0, 14.0)).tint(kind.color()));
                            let shown = if m.shown() { theme::TEXT_HI } else { theme::TEXT_DIM };
                            ui.add(egui::Label::new(RichText::new(m.data.name.as_str()).color(shown)).truncate());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(RichText::new(kind.name()).size(theme::TEXT_SM).color(kind.color()));
                            });
                        });
                    })
                    .response;
                if let (Some(p), Some(_)) = (ui.input(|i| i.pointer.interact_pos()), resp.dnd_hover_payload::<usize>()) {
                    let above = p.y < resp.rect.center().y;
                    ui.painter().hline(resp.rect.x_range(), if above { resp.rect.top() - 1.0 } else { resp.rect.bottom() + 1.0 }, line);
                    if let Some(from) = resp.dnd_release_payload::<usize>() {
                        moved = Some((*from, if above { row } else { row + 1 }));
                    }
                }
            }
            ui.add_space(theme::SP_3);
            ui.horizontal(|ui| {
                let custom = !self.scene.draw_order.is_empty();
                let tip = if custom { "Draw in the Scene list's order again (the default)" } else { "Already drawing in the Scene list's order" };
                if ui.add_enabled_ui(custom, |ui| theme::action_button(ui, crate::ui::icons::RESET, "Scene list order", tip)).inner.clicked() {
                    reset = true;
                }
                if !custom {
                    ui.label(RichText::new("Following the Scene list").size(theme::TEXT_SM).color(theme::TEXT_DIM));
                }
            });
        });
        let before = self.scene.draw_order.clone();
        if let Some((from, to)) = moved {
            let mut ids: Vec<u64> = seq.iter().map(|&i| self.scene.models[i].id).collect();
            move_item(&mut ids, from, to);
            self.scene.set_draw_order(ids);
        } else if reset {
            self.scene.draw_order.clear();
        }
        if self.scene.draw_order != before {
            let mut held = before;
            self.apply_value_fixes(vec![ValueFix {
                status: "Changed the draw order".into(),
                swap: Box::new(move |a: &mut App| std::mem::swap(&mut a.scene.draw_order, &mut held)),
            }]);
        }
        self.show_draw_order = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragging_a_row_puts_it_where_it_was_dropped() {
        // If this fails, dropping a model in the Draw order list puts it one place off, or
        // dropping it where it already is changes the order.
        let base = vec!['a', 'b', 'c', 'd'];
        let moved = |from, to| {
            let mut v = base.clone();
            move_item(&mut v, from, to);
            v.into_iter().collect::<String>()
        };
        assert_eq!(moved(0, 4), "bcda", "first to the end");
        assert_eq!(moved(3, 0), "dabc", "last to the top");
        assert_eq!(moved(1, 3), "acbd", "down one, before d");
        assert_eq!(moved(2, 1), "acbd", "up one");
        assert_eq!(moved(1, 1), "abcd", "dropped above itself");
        assert_eq!(moved(1, 2), "abcd", "dropped below itself");
        assert_eq!(moved(9, 0), "abcd", "nothing to move");
    }

    #[test]
    fn the_scene_menu_has_draw_order() {
        // If this fails, the Scene ⋯ menu lost "Draw order…", so the order can't be changed.
        assert!(outliner::SCENE_MENU.contains(&"Draw order…"));
    }
}
