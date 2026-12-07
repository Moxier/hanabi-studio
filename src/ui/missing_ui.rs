//! Files a project uses that weren't found when it opened: their placeholders in the Scene
//! list (greyed, "missing"), and the window to find them again.

use crate::app::App;
use crate::ui::theme;
use egui::{Color32, RichText};

impl App {
    /// Scene list rows for missing models, props and the song: the same card look as the
    /// others, greyed, with a grey ⚠ and "missing" (unlike the yellow "repaired" ⚠). Returns
    /// true when one was clicked.
    pub fn missing_rows(&mut self, ui: &mut egui::Ui) -> bool {
        let mut rows: Vec<(String, &'static str, String)> = self
            .scene
            .missing_models
            .iter()
            .map(|m| (m.label(), if m.accessory { "Accessory" } else { "Model" }, m.path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "(no file saved)".into())))
            .collect();
        if let (None, Some(a)) = (&self.scene.audio, &self.scene.missing_audio) {
            rows.push((a.path.file_name().map(crate::findfile::display_name).unwrap_or_else(|| "Song".into()), "Audio", a.path.display().to_string()));
        }
        let mut clicked = false;
        for (name, kind, path) in rows {
            theme::card(ui, |ui| {
                ui.set_width(ui.available_width());
                let row = ui
                    .horizontal(|ui| {
                        ui.label(RichText::new("⚠").color(theme::TEXT_DIM).size(13.0));
                        ui.add(egui::Label::new(RichText::new(&name).strong().size(13.5).color(theme::TEXT_DIM)).truncate());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(format!("{kind} · missing")).size(10.5).color(Color32::from_rgb(205, 150, 150)));
                        });
                    })
                    .response;
                let hit = ui.interact(row.rect, ui.make_persistent_id(("missing_row", &path)), egui::Sense::click());
                if hit.on_hover_text(format!("This file wasn't found: {path}\nIts work is kept in the project. Click to find it again.")).clicked() {
                    clicked = true;
                }
            });
        }
        clicked
    }
}
