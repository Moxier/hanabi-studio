//! Effect-graph actions shared by the Effects page and the project graph (src/ui/projgraph.rs):
//! applying presets, grouping and deleting nodes, and the material type picker.

use crate::app::App;
use crate::effects::{presets, NodeKind};
use crate::ui::theme;
use egui::RichText;

impl App {
    /// Material type picker for Ray Lighting: one row per material of every model on stage.
    pub fn material_types(&mut self, ui: &mut egui::Ui) {
        use crate::effects::MatPreset;
        theme::section_tip(ui, "Materials", "What each part is made of · “Auto” guesses from the material's name");
        let auto = self.graph.fx_of(NodeKind::RayLighting).map(|n| n.b("Auto materials")).unwrap_or(true);
        let models: Vec<(String, Vec<String>)> = self
            .scene
            .models
            .iter()
            .map(|m| (m.name().to_string(), m.data.materials.iter().map(|x| x.name.clone()).collect()))
            .collect();
        for (mi, (mname, mats)) in models.iter().enumerate() {
            egui::CollapsingHeader::new(RichText::new(mname).strong()).id_salt(("mats", mi)).default_open(mi == 0).show(ui, |ui| {
                egui::Grid::new(("matgrid", mi)).num_columns(2).striped(true).show(ui, |ui| {
                    let mut seen = std::collections::HashSet::new();
                    for name in mats {
                        if !seen.insert(name.clone()) {
                            continue;
                        }
                        ui.label(RichText::new(name).size(11.5));
                        let cur = self.graph.materials.get(name).copied();
                        let guess = if auto { MatPreset::guess(name) } else { MatPreset::Cloth };
                        let text = match cur {
                            Some(p) => p.label().to_string(),
                            None => format!("Auto ({})", guess.label()),
                        };
                        egui::ComboBox::from_id_salt(("mat", mi, name)).width(140.0).selected_text(text).show_ui(ui, |ui| {
                            if ui.selectable_label(cur.is_none(), format!("Auto ({})", guess.label())).clicked() {
                                self.graph.materials.remove(name);
                            }
                            for p in MatPreset::ALL {
                                if ui.selectable_label(cur == Some(p), p.label()).clicked() {
                                    self.graph.materials.insert(name.clone(), p);
                                }
                            }
                        });
                        ui.end_row();
                    }
                });
            });
        }
        if !self.graph.materials.is_empty() && ui.small_button("Reset all to Auto").clicked() {
            self.graph.materials.clear();
        }
    }

    pub fn group_selected(&mut self) {
        let ids = self.nodes.multi.clone();
        let n = self.graph.groups.len() + 1;
        if self.graph.group(&ids, &format!("Group {n}")).is_some() {
            self.set_status(format!("Grouped {} node(s). Double-click the group title to fold it.", ids.len()));
        }
    }

    pub fn delete_selected_nodes(&mut self) {
        let ids = std::mem::take(&mut self.nodes.multi);
        for id in ids {
            self.graph.remove(id);
        }
        self.nodes.selected = None;
        self.graph.preset_name = "Custom".into();
    }

    pub fn apply_preset(&mut self, name: &str, replace: bool) -> bool {
        let Some(p) = presets().into_iter().find(|p| p.name.eq_ignore_ascii_case(name)) else { return false };
        let built = (p.build)();
        if replace {
            self.graph = built;
            self.set_status(format!("Replaced the graph with preset “{}”", p.name));
        } else {
            let added = self.graph.merge_preset(&built, p.name);
            self.nodes.multi = added.clone();
            self.set_status(format!("Added preset “{}” to the graph ({} new nodes, grouped)", p.name, added.len()));
        }
        self.nodes.selected = None;
        self.nodes.fit_pending = true;
        self.nodes.touched = false;
        true
    }
}
