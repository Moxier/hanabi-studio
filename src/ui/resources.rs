//! The resource bar in the top bar (CPU, GPU, RAM, graphics memory and fps, always shown) and its
//! details window: numbers to look at. The only note is a gentle one while the computer is really
//! struggling (sysmon::Struggle), never in advance.

use crate::app::App;
use crate::render::timing::Part;
use crate::sysmon::bytes;
use crate::ui::theme;
use egui::RichText;

impl App {
    /// The bar's parts, left to right ("CPU 12%", "GPU 35%"…); fps is drawn on its own.
    fn resource_parts(&self) -> Vec<(String, String)> {
        let s = &self.sysmon.now;
        let mut v = Vec::new();
        if let Some(c) = s.cpu {
            v.push((format!("CPU {c:.0}%"), "This app's share of the whole processor (all cores)".to_string()));
        }
        let gpu_ms = self.renderer.as_ref().and_then(|r| r.timer.ms(Part::Frame));
        match (s.gpu_busy, gpu_ms) {
            (Some(b), _) => v.push((format!("GPU {b:.0}%"), "How busy this app keeps the graphics card".into())),
            (None, Some(t)) => v.push((format!("GPU {t:.1} ms"), "Graphics card time for each frame of the view".into())),
            _ => {}
        }
        if let Some(a) = s.ram_app {
            v.push((format!("RAM {}", bytes(a)), "Memory this app uses".into()));
        }
        if let Some(a) = s.vram_app {
            v.push((format!("VRAM {}", bytes(a)), "Graphics memory this app uses".into()));
        } else if let (Some(t), Some(f)) = (s.vram_total, s.vram_free) {
            v.push((format!("VRAM {}", bytes(t.saturating_sub(f))), "Graphics memory in use on the card (all apps)".into()));
        }
        v
    }

    /// The top bar's fps (click for this computer's resources).
    pub fn fps_label(&mut self, ui: &mut egui::Ui) {
        // the accent colour only while playback really can't keep up
        let col = if self.struggle.slow { theme::ACCENT_TEXT } else { theme::TEXT_DIM };
        let r = ui.add(egui::Label::new(RichText::new(fps_text(self.fps_shown.unwrap_or(self.fps))).size(theme::TEXT_SM).color(col).monospace()).sense(egui::Sense::click()));
        if r.on_hover_text("Frames drawn per second in the view · click for this computer's resources").clicked() {
            self.show_resources = !self.show_resources;
        }
    }

    /// The resource bar (status bar, right-to-left layout): CPU, GPU, RAM and graphics memory,
    /// always shown when it fits (in a narrow window the first two). Click for details.
    pub fn resource_strip(&mut self, ui: &mut egui::Ui) {
        self.sysmon.tick();
        self.struggle.update(std::time::Instant::now(), self.scene.playing, self.fps, self.scene.fps, &self.sysmon.now);
        let parts = self.resource_parts();
        let tip = parts.iter().map(|p| format!("{}: {}", p.0, p.1)).collect::<Vec<_>>().join("\n");
        let fits = |t: &str, ui: &egui::Ui| !t.is_empty() && ui.available_width() > t.chars().count() as f32 * 6.6 + 24.0;
        let all = parts.iter().map(|p| p.0.as_str()).collect::<Vec<_>>().join(" · ");
        let two = parts.iter().take(2).map(|p| p.0.as_str()).collect::<Vec<_>>().join(" · ");
        if let Some(text) = [all, two].into_iter().find(|t| fits(t, ui)) {
            ui.label(RichText::new("·").size(theme::TEXT_SM).color(theme::TEXT_DIM));
            let r = ui.add(egui::Label::new(RichText::new(text).size(theme::TEXT_SM).color(theme::TEXT_DIM).monospace()).sense(egui::Sense::click()));
            if r.on_hover_text(format!("{tip}\nClick for details")).clicked() {
                self.show_resources = !self.show_resources;
            }
        }
        // a gentle note while the computer is really struggling (not a pop-up)
        if let Some(n) = self.struggle.note() {
            let short = if self.struggle.slow { "Can't keep up" } else { "Memory nearly full" };
            ui.label(RichText::new("·").size(theme::TEXT_SM).color(theme::TEXT_DIM));
            if ui.add(egui::Label::new(RichText::new(short).size(theme::TEXT_SM).color(theme::ACCENT_TEXT)).sense(egui::Sense::click())).on_hover_text(format!("{n}\nClick for details")).clicked() {
                self.show_resources = true;
            }
        }
    }

    /// The details window: every reading with what it means, the GPU time per part, the levels.
    pub fn resource_window(&mut self, ctx: &egui::Context) {
        if !self.show_resources {
            return;
        }
        let mut open = true;
        let s = self.sysmon.now.clone();
        let (gpu_name, timer) = match &self.renderer {
            Some(r) => (r.gl_renderer.clone(), Some((r.timer.ms(Part::Frame), r.timer.ms(Part::Shadows), r.timer.ms(Part::Reflection)))),
            None => (String::new(), None),
        };
        let fx_ms: f32 = self.graph.nodes.iter().filter_map(|n| self.renderer.as_ref().and_then(|r| r.timer.ms(Part::Node(n.id)))).sum();
        let fps = self.fps;
        let proj_fps = self.scene.fps;
        let note = self.struggle.note();
        let readings = self.sysmon.readings;
        egui::Window::new("This computer").open(&mut open).collapsible(false).default_width(420.0).show(ctx, |ui| {
            // rates need two readings a second apart
            let first = readings < 2;
            let na = |ui: &mut egui::Ui| ui.label(RichText::new(if first { "measuring…" } else { "not reported here" }).color(theme::TEXT_DIM));
            egui::Grid::new("res_grid").num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
                ui.label("Frame rate");
                ui.label(format!("{fps:.0} fps in the view (the project plays at {proj_fps:.0} fps)"));
                ui.end_row();
                ui.label("Graphics card");
                ui.vertical(|ui| {
                    if !gpu_name.is_empty() {
                        ui.label(&gpu_name);
                    }
                    match s.gpu_busy {
                        Some(b) => ui.label(format!("{b:.0}% busy with this app")),
                        None => ui.label(RichText::new(if first { "busy %: measuring…" } else { "busy %: not reported here" }).color(theme::TEXT_DIM)),
                    };
                    if let Some((frame, shadows, refl)) = timer {
                        if let Some(f) = frame {
                            let mut parts = vec![format!("{f:.1} ms a frame")];
                            if let Some(t) = shadows {
                                parts.push(format!("shadows {t:.1}"));
                            }
                            if let Some(t) = refl {
                                parts.push(format!("reflection {t:.1}"));
                            }
                            if fx_ms > 0.0 {
                                parts.push(format!("effects {fx_ms:.1}"));
                            }
                            ui.label(parts.join(" · "));
                        }
                    }
                });
                ui.end_row();
                ui.label("Processor");
                match s.cpu {
                    Some(c) => ui.label(format!("{c:.0}% of the whole processor ({} cores)", std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1))),
                    None => na(ui),
                };
                ui.end_row();
                ui.label("Memory");
                ui.vertical(|ui| {
                    match s.ram_app {
                        Some(a) => ui.label(format!("This app: {}", bytes(a))),
                        None => na(ui),
                    };
                    if let (Some(t), Some(a)) = (s.ram_total, s.ram_avail) {
                        ui.label(format!("Computer: {} free of {}", bytes(a), bytes(t)));
                    }
                });
                ui.end_row();
                ui.label("Graphics memory");
                ui.vertical(|ui| {
                    match s.vram_app {
                        Some(a) => ui.label(format!("This app: {}", bytes(a))),
                        None => ui.label(RichText::new(if first { "This app: measuring…" } else { "This app: not reported by this graphics driver" }).color(theme::TEXT_DIM)),
                    };
                    match (s.vram_total, s.vram_free) {
                        (Some(t), Some(f)) => ui.label(format!("Card: {} free of {}", bytes(f), bytes(t))),
                        (Some(t), None) => ui.label(format!("Card: {} (how much is free: not reported by this driver)", bytes(t))),
                        _ => ui.label(RichText::new(if first { "Card total: measuring…" } else { "Card total: not reported by this graphics driver" }).color(theme::TEXT_DIM)),
                    };
                });
                ui.end_row();
                ui.label("Quality");
                ui.horizontal(|ui| {
                    ui.label("View");
                    crate::ui::render_ws::quality_combo(ui, "res_view_q", "View", &mut self.prefs.view_quality, "Picture quality in the view");
                    ui.label(format!("· Render: {}", self.render_settings.render_quality.label()));
                });
                ui.end_row();
            });
            if let Some(n) = &note {
                ui.separator();
                ui.label(RichText::new(n).color(theme::ACCENT_TEXT));
            }
            ui.separator();
            ui.label(RichText::new("Read once a second. Each effect's own time is on its row (Effects workspace).").size(theme::TEXT_SM).color(theme::TEXT_DIM));
        });
        self.show_resources = open;
    }
}

/// The fps reading padded to three digits ("  82 fps"), so its width never changes (monospace).
pub fn fps_text(fps: f32) -> String {
    format!("{:>3.0} fps", fps.clamp(0.0, 999.0))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_fps_reading_keeps_one_width_whatever_the_number() {
        // If this fails, the top bar's fps text changes width and nudges what sits beside it.
        let w: Vec<usize> = [4.0, 82.4, 165.0, 2400.0].iter().map(|f| super::fps_text(*f).chars().count()).collect();
        assert!(w.iter().all(|x| *x == w[0]), "{w:?}");
    }
}
