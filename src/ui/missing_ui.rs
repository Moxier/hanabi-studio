//! Files a project uses that weren't found when it opened: their placeholders in the Scene
//! list (greyed, "missing"), and the Missing files window to find them again.

use crate::app::App;
use crate::project::MissingRef;
use crate::ui::theme;
use egui::{Color32, RichText};
use std::path::{Path, PathBuf};

/// The Missing files window's state.
#[derive(Default)]
pub struct MissingUi {
    pub open: bool,
    /// From the last Search folder…: files that matched several files there, and how many.
    pub hits: Vec<(MissingRef, usize)>,
    /// The last folder searched or picked from (the next Locate… starts there).
    pub folder: Option<PathBuf>,
}

const MISSING_RED: Color32 = Color32::from_rgb(205, 150, 150);

/// One missing file as shown: what it is, its name, where it was last, why it couldn't load.
struct Row {
    what: MissingRef,
    kind: &'static str,
    name: String,
    path: Option<PathBuf>,
    reason: Option<String>,
}

fn rows(app: &App) -> Vec<Row> {
    let mut v: Vec<Row> = app
        .scene
        .missing_models
        .iter()
        .map(|m| Row {
            what: MissingRef::Model(m.id),
            kind: if m.accessory { "Accessory" } else { "Model" },
            name: m.label(),
            path: m.path.clone(),
            reason: (m.reason != "file not found").then(|| m.reason.clone()),
        })
        .collect();
    if let (None, Some(a)) = (&app.scene.audio, &app.scene.missing_audio) {
        v.push(Row { what: MissingRef::Audio, kind: "Audio", name: a.path.file_name().map(crate::findfile::display_name).unwrap_or_else(|| "Song".into()), path: Some(a.path.clone()), reason: None });
    }
    v
}

fn file_name(p: &Path) -> String {
    p.file_name().map(crate::findfile::display_name).unwrap_or_else(|| p.display().to_string())
}

impl App {
    /// Whether the project has files that weren't found.
    pub fn has_missing(&self) -> bool {
        !self.scene.missing_models.is_empty() || (self.scene.audio.is_none() && self.scene.missing_audio.is_some())
    }

    /// Scene list rows for missing models, props and the song: the same card look as the
    /// others, greyed, with a grey ⚠ and "missing" (unlike the yellow "repaired" ⚠). Returns
    /// true when one was clicked.
    pub fn missing_rows(&mut self, ui: &mut egui::Ui) -> bool {
        let mut clicked = false;
        for r in rows(self) {
            let path = r.path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "(no file saved)".into());
            theme::card(ui, |ui| {
                ui.set_width(ui.available_width());
                let row = ui
                    .horizontal(|ui| {
                        ui.label(RichText::new("⚠").color(theme::TEXT_DIM).size(13.0));
                        ui.add(egui::Label::new(RichText::new(&r.name).strong().size(13.5).color(theme::TEXT_DIM)).truncate());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(format!("{} · missing", r.kind)).size(10.5).color(MISSING_RED));
                        });
                    })
                    .response;
                let hit = ui.interact(row.rect, ui.make_persistent_id(("missing_row", &path)), egui::Sense::click());
                if hit.on_hover_text(format!("This file wasn't found: {path}\nIts work is kept in the project. Click to relink it.")).clicked() {
                    clicked = true;
                }
            });
        }
        clicked
    }

    /// Open the Missing files window (only when something is missing).
    pub fn open_missing_window(&mut self) {
        self.missing.open = self.has_missing();
    }

    /// The Missing files window: shown after opening a project whose files weren't all found,
    /// and from the ⚠ rows in the Scene list or File → Relink missing files….
    pub fn missing_window(&mut self, ctx: &egui::Context) {
        if !self.missing.open {
            return;
        }
        if !self.has_missing() {
            self.missing = MissingUi { folder: self.missing.folder.take(), ..Default::default() };
            return;
        }
        let rows = rows(self);
        let mut open = true;
        let mut locate: Option<(MissingRef, &'static str, Option<PathBuf>)> = None;
        let mut search = false;
        let mut close = false;
        egui::Window::new("Missing files").open(&mut open).collapsible(false).resizable(false).default_width(560.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            let n = rows.len();
            let head = if n == 1 { "1 file used by this project wasn't found.".to_string() } else { format!("{n} files used by this project weren't found.") };
            ui.label(RichText::new(format!("● {head} The project folder may have moved.")).color(Color32::from_rgb(255, 170, 110)).strong());
            ui.label(RichText::new("Their work (keys, layers, settings) is kept in the project, also when you save before finding them. Find each file with Locate…, or let Search folder… look for all of them.").size(11.5).color(theme::TEXT_DIM));
            ui.add_space(6.0);
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                for r in &rows {
                    theme::card(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.add_sized([70.0, 18.0], egui::Label::new(RichText::new(r.kind).size(11.0).color(theme::TEXT_DIM)));
                            ui.vertical(|ui| {
                                ui.set_max_width(300.0);
                                let name = ui.add(egui::Label::new(RichText::new(&r.name).strong()).truncate());
                                if let Some(why) = &r.reason {
                                    name.on_hover_text(format!("Found, but it couldn't be read: {why}"));
                                }
                                let last = r.path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "(no file saved)".into());
                                ui.add(egui::Label::new(RichText::new(&last).size(10.5).color(theme::TEXT_DIM)).truncate()).on_hover_text(format!("Last location: {last}"));
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Locate…").on_hover_text("Pick this file where it is now").clicked() {
                                    locate = Some((r.what, r.kind, r.path.clone()));
                                }
                                if let Some((_, k)) = self.missing.hits.iter().find(|h| h.0 == r.what).filter(|h| h.1 > 1) {
                                    ui.label(RichText::new(format!("{k} possible matches ·")).size(11.0).color(theme::KEY));
                                }
                            });
                        });
                    });
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Search folder…").on_hover_text("Look for all missing files in a folder and its sub-folders. A file is taken only when exactly one matches.").clicked() {
                    search = true;
                }
                if ui.button("Open anyway").on_hover_text("Work without them for now; they stay in the Scene list as “missing”").clicked() {
                    close = true;
                }
            });
        });
        if !open || close {
            self.missing.open = false;
        }
        if let Some((what, kind, old)) = locate {
            self.locate_missing(what, kind, old);
        }
        if search {
            self.search_missing_folder();
        }
    }

    fn start_folder(&self) -> Option<PathBuf> {
        self.missing.folder.clone().or_else(|| self.project_path.as_ref().and_then(|p| p.parent()).map(Path::to_path_buf)).filter(|d| d.is_dir())
    }

    fn locate_missing(&mut self, what: MissingRef, kind: &str, old: Option<PathBuf>) {
        let exts: &[&str] = match kind {
            "Audio" => &["wav", "WAV", "mp3", "MP3", "ogg", "OGG", "flac", "FLAC", "m4a", "M4A"],
            "Accessory" => &["x", "X"],
            _ => &["pmx", "PMX", "pmd", "PMD"],
        };
        let name = old.as_deref().map(file_name).unwrap_or_else(|| kind.to_lowercase());
        let mut dialog = rfd::FileDialog::new().set_title(format!("Where is {name}?")).add_filter(kind, exts);
        if let Some(d) = self.start_folder() {
            dialog = dialog.set_directory(d);
        }
        let Some(new) = dialog.pick_file() else { return };
        self.missing.folder = new.parent().map(Path::to_path_buf);
        match crate::project::relink(&mut self.scene, what, &new) {
            Ok(()) => {
                self.missing.hits.retain(|h| h.0 != what);
                let more = old.as_deref().map(|o| crate::project::relink_neighbours(&mut self.scene, o, &new)).unwrap_or(0);
                self.after_relink();
                let also = match more {
                    0 => String::new(),
                    1 => " and 1 more file next to it".into(),
                    n => format!(" and {n} more files next to it"),
                };
                self.set_status(format!("Found {}{also}", file_name(&new)));
            }
            Err(e) => self.set_error(format!("Couldn't use {}: {e}", file_name(&new))),
        }
    }

    fn search_missing_folder(&mut self) {
        let mut dialog = rfd::FileDialog::new().set_title("Search which folder for the missing files?");
        if let Some(d) = self.start_folder() {
            dialog = dialog.set_directory(d);
        }
        let Some(folder) = dialog.pick_folder() else { return };
        let before = crate::project::missing_list(&self.scene).len();
        self.missing.hits = crate::project::search_missing(&mut self.scene, &folder);
        self.missing.folder = Some(folder);
        let found = before - crate::project::missing_list(&self.scene).len();
        self.after_relink();
        let several = self.missing.hits.iter().filter(|h| h.1 > 1).count();
        let mut msg = match found {
            0 => "No missing file was found there".to_string(),
            1 => "Found 1 file".to_string(),
            n => format!("Found {n} files"),
        };
        if several > 0 {
            msg.push_str(&format!(" · {several} have several possible matches: pick them with Locate…"));
        }
        self.set_status(msg);
    }

    fn after_relink(&mut self) {
        // model indexes may have moved
        self.mat_sel = None;
        self.sel_bone = None;
        self.sel_morph = None;
        if !self.has_missing() {
            self.missing.open = false;
            self.missing.hits.clear();
        }
    }
}
