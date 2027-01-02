//! Materials section: pick a model part, choose what it's made of, add your own texture maps,
//! special kinds (glass, water, wet, fur, grass, glow), presets, and an optional node editor.

use crate::app::App;
use crate::effects::{MatPreset, ModelLook, NodeKind};
use crate::material::{builtin_material_presets, MatGraph, MatNodeKind, MaterialFx, Special};
use crate::ui::theme;
use egui::{pos2, vec2, Color32, CornerRadius, Pos2, Rect, RichText, Sense, Stroke};

const MN_W: f32 = 170.0;
const MN_HEAD: f32 = 24.0;
const MN_ROW: f32 = 20.0;

fn pick_image() -> Option<String> {
    rfd::FileDialog::new()
        .add_filter("Pictures", &["png", "jpg", "jpeg", "bmp", "tga", "dds", "spa", "sph"])
        .pick_file()
        .map(|p| p.display().to_string())
}

/// A toon ramp's gradient bar with its stops: drag a stop sideways to move it, click to pick
/// it (its colour below), double-click the bar to add one, right-click a stop to remove it.
/// "Start from" fills it with a ready-made ramp. Returns true when the ramp changed.
pub fn ramp_editor(ui: &mut egui::Ui, id: egui::Id, ramp: &mut Vec<crate::material::RampStop>) -> bool {
    use crate::material::{ramp_at, RampStop, RAMP_MAX};
    let mut changed = false;
    if ramp.is_empty() {
        *ramp = crate::material::builtin_ramps().remove(1).1;
        changed = true;
    }
    let sel_id = id.with("sel");
    let mut sel: usize = ui.data(|d| d.get_temp(sel_id)).unwrap_or(0).min(ramp.len() - 1);
    let w = ui.available_width().min(320.0);
    let (bar, bresp) = ui.allocate_exact_size(vec2(w, 22.0), Sense::click());
    let p = ui.painter_at(bar.expand(1.0));
    let to_c = |c: [f32; 3]| Color32::from_rgb((c[0] * 230.0).min(255.0) as u8, (c[1] * 230.0).min(255.0) as u8, (c[2] * 230.0).min(255.0) as u8);
    // one smooth strip: a quad per gap between stops, coloured from one stop to the next
    let mut mesh = egui::Mesh::default();
    let mut edges: Vec<(f32, [f32; 3])> = vec![(0.0, ramp_at(ramp, 0.0))];
    edges.extend(ramp.iter().map(|s| (s.at.clamp(0.0, 1.0), s.colour)));
    edges.push((1.0, ramp_at(ramp, 1.0)));
    for w in edges.windows(2) {
        let (x0, x1) = (bar.left() + w[0].0 * bar.width(), bar.left() + w[1].0 * bar.width());
        if x1 - x0 < 0.01 {
            continue;
        }
        let i = mesh.vertices.len() as u32;
        mesh.colored_vertex(pos2(x0, bar.top()), to_c(w[0].1));
        mesh.colored_vertex(pos2(x1, bar.top()), to_c(w[1].1));
        mesh.colored_vertex(pos2(x1, bar.bottom()), to_c(w[1].1));
        mesh.colored_vertex(pos2(x0, bar.bottom()), to_c(w[0].1));
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i, i + 2, i + 3);
    }
    p.add(mesh);
    p.rect_stroke(bar, 2.0, Stroke::new(1.0, theme::BG3), egui::StrokeKind::Outside);
    let bresp = bresp.on_hover_text("Left: in shadow · right: facing the light · double-click to add a colour");
    if bresp.double_clicked() && ramp.len() < RAMP_MAX {
        if let Some(mp) = bresp.interact_pointer_pos() {
            let at = ((mp.x - bar.left()) / bar.width()).clamp(0.0, 1.0);
            ramp.push(RampStop { at, colour: ramp_at(ramp, at) });
            ramp.sort_by(|a, b| a.at.total_cmp(&b.at));
            sel = ramp.iter().position(|s| s.at == at).unwrap_or(0);
            changed = true;
        }
    }
    // the stops, as small handles under the bar
    let (row, _) = ui.allocate_exact_size(vec2(w, 12.0), Sense::hover());
    let mut remove = None;
    for i in 0..ramp.len() {
        let cx = bar.left() + ramp[i].at * bar.width();
        let hr = Rect::from_center_size(pos2(cx, row.center().y), vec2(10.0, 12.0));
        let r = ui.interact(hr, id.with(("stop", i)), Sense::click_and_drag());
        let pts = vec![pos2(cx, row.top()), pos2(cx + 5.0, row.bottom()), pos2(cx - 5.0, row.bottom())];
        let on = i == sel;
        ui.painter().add(egui::Shape::convex_polygon(pts, to_c(ramp[i].colour), Stroke::new(if on { 2.0 } else { 1.0 }, if on { theme::ACCENT } else { theme::TEXT_DIM })));
        if r.clicked() || r.drag_started() {
            sel = i;
        }
        if r.dragged() {
            if let Some(mp) = ui.input(|i| i.pointer.hover_pos()) {
                ramp[i].at = ((mp.x - bar.left()) / bar.width()).clamp(0.0, 1.0);
                changed = true;
            }
        }
        if r.secondary_clicked() && ramp.len() > 2 {
            remove = Some(i);
        }
        r.on_hover_text("Drag to move · click to pick its colour · right-click to remove");
    }
    if let Some(i) = remove {
        ramp.remove(i);
        sel = sel.min(ramp.len() - 1);
        changed = true;
    }
    if changed {
        // keep the stops in order (the picked one stays picked)
        let picked = ramp[sel.min(ramp.len() - 1)];
        ramp.sort_by(|a, b| a.at.total_cmp(&b.at));
        sel = ramp.iter().position(|s| *s == picked).unwrap_or(0);
    }
    ui.horizontal(|ui| {
        if let Some(s) = ramp.get_mut(sel) {
            changed |= crate::ui::theme::color_button(ui, &mut s.colour).on_hover_text("This colour multiplies the part's own colour (white = unchanged)").changed();
            ui.label(RichText::new(format!("at {:.0} %", s.at * 100.0)).size(theme::TEXT_SM).color(theme::TEXT_DIM));
        }
        ui.menu_button("Start from…", |ui| {
            for (n, r) in crate::material::builtin_ramps() {
                if ui.button(n).clicked() {
                    *ramp = r;
                    sel = 0;
                    changed = true;
                    ui.close();
                }
            }
        })
        .response
        .on_hover_text("Replace this ramp with a ready-made one");
    });
    ui.data_mut(|d| d.insert_temp(sel_id, sel));
    changed
}

/// One foldable section of the material editor (its open/closed state is kept across parts).
fn fold(ui: &mut egui::Ui, id: &str, title: &str, tip: &str, open: bool, add: impl FnOnce(&mut egui::Ui)) {
    egui::CollapsingHeader::new(RichText::new(title).strong().size(13.0))
        .id_salt(("matfold", id))
        .default_open(open)
        .show(ui, |ui| theme::card(ui, add))
        .header_response
        .on_hover_text(tip);
}

fn short(p: &str) -> String {
    std::path::Path::new(p).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| p.to_string())
}

impl App {
    fn selected_material_name(&self) -> Option<String> {
        let (mi, mat) = self.mat_sel?;
        self.scene.models.get(mi)?.data.materials.get(mat).map(|m| m.name.clone())
    }

    /// A part's current settings: its own, or the automatic ones it's drawn with.
    fn mat_fx_or_auto(&self, name: &str) -> MaterialFx {
        self.graph.mat_fx.get(name).cloned().unwrap_or_else(|| MaterialFx::from_preset(self.auto_guess(name), 0.55))
    }

    /// Give part `from`'s toon settings to every other part of the same kind (face, eyes, hair,
    /// skin, cloth…) on model `mi`. Returns how many parts changed.
    pub fn copy_toon_to_kind(&mut self, mi: usize, from: &str) -> usize {
        let src = self.mat_fx_or_auto(from);
        let kind = crate::material::ToonPart::guess(from);
        let names: Vec<String> = self.scene.models.get(mi).map(|m| m.data.materials.iter().map(|x| x.name.clone()).collect()).unwrap_or_default();
        let mut n = 0;
        for name in names {
            if name == from || crate::material::ToonPart::guess(&name) != kind {
                continue;
            }
            let mut fx = self.mat_fx_or_auto(&name);
            fx.copy_toon_from(&src);
            self.graph.mat_fx.insert(name, fx);
            n += 1;
        }
        n
    }

    /// The Game toon setup on every part of model `mi` (see `material::game_toon`).
    pub fn game_toon_model(&mut self, mi: usize) {
        let names: Vec<String> = self.scene.models.get(mi).map(|m| m.data.materials.iter().map(|x| x.name.clone()).collect()).unwrap_or_default();
        for name in names {
            let fx = crate::material::game_toon(&name, &self.mat_fx_or_auto(&name));
            self.graph.mat_fx.insert(name, fx);
        }
    }

    fn auto_guess(&self, name: &str) -> MatPreset {
        let auto = self.graph.fx_of(NodeKind::RayLighting).map(|n| n.b("Auto materials")).unwrap_or(true);
        self.graph.materials.get(name).copied().unwrap_or(if auto { MatPreset::guess(name) } else { MatPreset::Cloth })
    }

    pub fn materials_list(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        theme::section(ui, "Model looks");
        let names: Vec<String> = self.scene.models.iter().filter(|m| !m.is_accessory()).map(|m| m.name().to_string()).collect();
        for name in &names {
            // the name on its own line: a long one would push the button out of the panel
            ui.add(egui::Label::new(RichText::new(name).strong()).truncate());
            ui.horizontal(|ui| {
                let cur = self.graph.model_looks.get(name).copied();
                theme::combo(("look", name), cur.map(|l| l.label()).unwrap_or("Same as scene")).width((ui.available_width() - 110.0).max(80.0)).show_ui(ui, |ui| {
                    if ui.selectable_label(cur.is_none(), "Same as scene").clicked() {
                        self.graph.model_looks.remove(name);
                    }
                    for l in ModelLook::ALL {
                        if ui.selectable_label(cur == Some(l), l.label()).clicked() {
                            self.graph.model_looks.insert(name.clone(), l);
                        }
                    }
                });
                if ui
                    .button("Game toon")
                    .on_hover_text("Set up every part for a game-style toon look: a flat face that gets the fringe's shadow, eyes and brows showing through the hair, hard two-tone shading and clean outlines. The model file isn't changed; each part can be tuned after.")
                    .clicked()
                {
                    if let Some(mi) = self.scene.models.iter().position(|m| !m.is_accessory() && m.name() == name.as_str()) {
                        self.game_toon_model(mi);
                        self.set_status(format!("Game toon set up on {name}'s parts"));
                    }
                }
            });
        }
        theme::hint(ui, "Materials matter most with the Realistic look; special kinds (glass, water, fur…) work in every look.");
        theme::section_tip(ui, "Parts (materials)", "What each part is made of · matters most with the Realistic look. Point at a part in the view to see its name; click to choose it");
        if self.scene.models.is_empty() {
            ui.label(RichText::new("No model loaded · add one in Animation").color(theme::TEXT_DIM));
            return;
        }
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.mat_search).hint_text("Search parts").desired_width(150.0)).on_hover_text("Finds parts by name, English name or kind (face, hair, skin, cloth…)");
            ui.selectable_value(&mut self.mat_by_kind, false, "File order").on_hover_text("The parts in the model file's order");
            ui.selectable_value(&mut self.mat_by_kind, true, "By kind").on_hover_text("Grouped by what each part looks like it is (face, eyes, hair, skin, cloth…)");
        });
        // two ways back: parts hidden in the view only, and (on their own) parts hidden everywhere
        ui.horizontal_wrapped(|ui| {
            if !self.mat_hidden.is_empty() {
                let n = self.mat_hidden.len();
                if theme::button(ui, format!("Show all ({n} hidden in the view)")).on_hover_text("Show the parts hidden in the view only (parts hidden everywhere stay hidden)").clicked() {
                    self.mat_hidden.clear();
                }
            }
            let everywhere = self.hidden_everywhere();
            if !everywhere.is_empty() {
                if theme::button(ui, format!("Show in renders again ({} hidden everywhere)", everywhere.len())).on_hover_text("Show the parts hidden everywhere again, in the view and in renders (one undo step)").clicked() {
                    self.change_parts(&everywhere, "shown again", |f| f.hidden = false);
                }
            }
        });
        let query = self.mat_search.trim().to_lowercase();
        let reveal = self.mat_reveal.take();
        for mi in 0..self.scene.models.len() {
            let m = &self.scene.models[mi];
            let (mid, mname) = (m.id, m.name().to_string());
            let mut rows: Vec<PartRow> = m
                .data
                .materials
                .iter()
                .enumerate()
                .map(|(k, x)| PartRow { k, kind: part_kind(&x.name), name: x.name.clone(), name_en: x.name_en.clone(), memo: x.memo.clone(), colour: x.diffuse, tex: x.texture })
                .filter(|r| query.is_empty() || [&r.name, &r.name_en].iter().any(|t| t.to_lowercase().contains(&query)) || r.kind.0.to_lowercase().contains(&query))
                .collect();
            if rows.is_empty() {
                continue;
            }
            if self.mat_by_kind {
                rows.sort_by_key(|r| (r.kind.1, r.k));
            }
            // a part chosen on the model: its model unfolds and the list scrolls to it
            let open = reveal.filter(|r| r.0 == mi).map(|_| true).or((!query.is_empty()).then_some(true));
            egui::CollapsingHeader::new(RichText::new(&mname).strong()).id_salt(("mlist", mi)).default_open(true).open(open).show(ui, |ui| {
                let mut group = None;
                for row in &rows {
                    if self.mat_by_kind && group != Some(row.kind.1) {
                        group = Some(row.kind.1);
                        ui.label(RichText::new(row.kind.0).size(theme::TEXT_SM).color(theme::TEXT_DIM));
                    }
                    self.part_row(ui, frame, mi, mid, row, reveal);
                }
            });
        }
    }

    /// One part's row: picture, eye, Solo, name, guessed kind and state (Auto / Custom /
    /// nodes); its English name and memo from the model file in the tip. Hovering lights the part
    /// up in the view; a click chooses it (Ctrl adds or removes, Shift adds a run).
    fn part_row(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame, mi: usize, mid: u64, row: &PartRow, reveal: Option<(usize, usize)>) {
        let k = row.k;
        let part = (mid, k);
        let state = match self.graph.mat_fx.get(&row.name) {
            Some(f) => format!("Custom{}", if f.graph.is_some() { " · nodes" } else { "" }),
            None => "Auto".into(),
        };
        let thumb = self.part_thumb(frame, mid, row.tex);
        // saved settings of the part, and what the row says about them
        let flags = self.scene.models[mi].part(k);
        let file_casts = self.scene.models[mi].data.materials[k].cast_shadow;
        let view_only = self.mat_hidden.contains(&part);
        let note = if flags.hidden {
            " · hidden"
        } else if view_only {
            " · view only"
        } else {
            match (flags.shadow, file_casts) {
                (crate::scene::PartShadow::Off, true) => " · no shadow",
                (crate::scene::PartShadow::On, false) => " · casts shadow",
                _ => "",
            }
        };
        // a change on a chosen part goes to every chosen part
        let targets = if self.mat_chosen(mi, k) { self.chosen_parts() } else { vec![part] };
        let sel = self.mat_chosen(mi, k);
        let resp = ui
            .horizontal(|ui| {
                // the eye: shown / hidden everywhere (highlighted) / hidden in the view only
                let tip = if flags.hidden {
                    "Hidden everywhere: not in the view or any render (saved with the project) · click to show it · right-click for more"
                } else if view_only {
                    "Hidden in the view only: renders keep it (not saved) · click to show it · right-click for more"
                } else {
                    "Shown · click to hide it everywhere (the view and renders) · right-click to hide it in the view only"
                };
                let eye = crate::ui::icons::icon_button(ui, if flags.hidden || view_only { crate::ui::icons::EYE_OFF } else { crate::ui::icons::DISPLAY }, tip, flags.hidden);
                if eye.clicked() {
                    if view_only {
                        for p in &targets {
                            self.mat_hidden.remove(p);
                        }
                    } else {
                        let hide = !flags.hidden;
                        self.change_parts(&targets, if hide { "hidden everywhere" } else { "shown" }, |f| f.hidden = hide);
                    }
                }
                eye.context_menu(|ui| {
                    let state = if flags.hidden { 1 } else if view_only { 2 } else { 0 };
                    for (i, label, hint) in [
                        (0, "Shown", "In the view and in renders"),
                        (1, "Hidden everywhere", "Not in the view or any render; saved with the project"),
                        (2, "Hidden in the view only", "Only to see what's behind it: renders keep it; not saved"),
                    ] {
                        if ui.radio(state == i, label).on_hover_text(hint).clicked() {
                            for p in &targets {
                                if i == 2 {
                                    self.mat_hidden.insert(*p);
                                } else {
                                    self.mat_hidden.remove(p);
                                }
                            }
                            let everywhere = i == 1;
                            if targets.iter().any(|&(id, k)| self.scene.model_by_id(id).is_some_and(|m| self.scene.models[m].part(k).hidden != everywhere)) {
                                self.change_parts(&targets, if everywhere { "hidden everywhere" } else if i == 2 { "hidden in the view only" } else { "shown" }, |f| f.hidden = everywhere);
                            }
                            ui.close();
                        }
                    }
                });
                let solo = self.is_solo(part);
                if crate::ui::icons::icon_button(ui, crate::ui::icons::SOLO, if solo { "Show every part again" } else { "Show only this part (and the other chosen ones) in the view" }, solo).clicked() {
                    if solo {
                        self.mat_hidden.clear();
                    } else {
                        let keep = if self.mat_chosen(mi, k) { self.chosen_parts() } else { vec![part] };
                        self.solo_parts(&keep);
                    }
                }
                // the part's colour, over its texture when it has one
                let c = row.colour;
                let tint = egui::Color32::from_rgb((c.x.clamp(0.0, 1.0) * 255.0) as u8, (c.y.clamp(0.0, 1.0) * 255.0) as u8, (c.z.clamp(0.0, 1.0) * 255.0) as u8);
                match thumb {
                    Some(t) => {
                        ui.add(egui::Image::new((t, vec2(16.0, 16.0))).tint(tint).corner_radius(3));
                    }
                    None => {
                        let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), egui::Sense::hover());
                        ui.painter().rect_filled(r, 3.0, tint);
                    }
                }
                let resp = ui.selectable_label(sel, RichText::new(&row.name).strong());
                ui.label(RichText::new(format!("{} · {state}{note}", row.kind.0)).size(10.5).color(if note.is_empty() { theme::TEXT_DIM } else { theme::ACCENT_TEXT }));
                resp
            })
            .inner;
        let mut tip = String::new();
        if !row.name_en.is_empty() {
            tip += &format!("English name: {}\n", row.name_en);
        }
        if !row.memo.trim().is_empty() {
            tip += &format!("Memo: {}\n", row.memo.trim());
        }
        tip += &format!("Part {} of {} · looks like {} · {state}", k + 1, self.scene.models[mi].name(), row.kind.0.to_lowercase());
        let resp = resp.on_hover_text(tip);
        // the hovered row's part lights up in the view
        if resp.hovered() {
            self.mat_tint.push(part);
        }
        if reveal == Some((mi, k)) {
            resp.scroll_to_me(Some(egui::Align::Center));
        }
        if resp.clicked() {
            let mods = ui.input(|i| i.modifiers);
            self.choose_material(mi, k, mods);
        }
    }

    /// A model texture as a small picture for its part's row (registered with the interface once).
    fn part_thumb(&mut self, frame: &mut eframe::Frame, mid: u64, tex: i32) -> Option<egui::TextureId> {
        if tex < 0 {
            return None;
        }
        if let Some(t) = self.mat_thumbs.get(&(mid, tex)) {
            return *t;
        }
        let gl_tex = self.renderer.as_ref().and_then(|r| r.model_texture(mid, tex));
        // not uploaded yet: ask again next time
        let t = gl_tex.map(|g| frame.register_native_glow_texture(g));
        if t.is_some() {
            self.mat_thumbs.insert((mid, tex), t);
        }
        t
    }

    /// Forget the chosen parts and show every hidden part again (a new or opened project, a
    /// model replaced): hiding is only a viewing aid.
    pub fn reset_material_view(&mut self) {
        self.mat_sel = None;
        self.mat_more.clear();
        self.mat_hidden.clear();
        self.mat_surface = None;
    }

    /// Every part of every model and prop, (model id, material).
    fn all_parts(&self) -> Vec<(u64, usize)> {
        self.scene.models.iter().flat_map(|m| (0..m.data.materials.len()).map(move |k| (m.id, k))).collect()
    }

    /// The chosen parts as (model id, material).
    pub fn chosen_parts(&self) -> Vec<(u64, usize)> {
        self.mat_sel.iter().chain(self.mat_more.iter()).filter_map(|&(mi, k)| self.scene.models.get(mi).map(|m| (m.id, k))).collect()
    }

    /// "Casts shadows" for the chosen part (and every other chosen part): as the model file says,
    /// on or off; highlighted with a way back when it differs from the file.
    fn part_shadow_row(&mut self, ui: &mut egui::Ui) {
        use crate::scene::PartShadow;
        let Some((mi, k)) = self.mat_sel else { return };
        let Some(m) = self.scene.models.get(mi) else { return };
        let Some(mat) = m.data.materials.get(k) else { return };
        let (cur, file) = (m.part(k).shadow, mat.cast_shadow);
        let file_label = format!("As the model file says ({})", if file { "on" } else { "off" });
        let differs = match cur {
            PartShadow::File => false,
            PartShadow::On => !file,
            PartShadow::Off => file,
        };
        let mut pick = cur;
        ui.horizontal(|ui| {
            let label = RichText::new("Casts shadows").color(if differs { theme::ACCENT_TEXT } else { theme::TEXT });
            ui.label(label).on_hover_text("Throws shadows from the sun, on the ground and from extra lights · off: the part still shows, lit and shadowed, it just casts none · the object's own Casts shadows off wins");
            let shown = match cur {
                PartShadow::File => file_label.clone(),
                PartShadow::On => "On".into(),
                PartShadow::Off => "Off".into(),
            };
            theme::combo(("part_shadow", mi, k), shown).show_ui(ui, |ui| {
                ui.selectable_value(&mut pick, PartShadow::File, file_label.as_str());
                ui.selectable_value(&mut pick, PartShadow::On, "On");
                ui.selectable_value(&mut pick, PartShadow::Off, "Off");
            });
            if cur != PartShadow::File && crate::ui::icons::icon_button(ui, crate::ui::icons::RESET, "Back to the model file's setting", false).clicked() {
                pick = PartShadow::File;
            }
        });
        if pick != cur {
            let targets = self.chosen_parts();
            let what = match pick {
                PartShadow::File => "shadows as the model file says",
                PartShadow::On => "casts shadows",
                PartShadow::Off => "casts no shadows",
            };
            self.change_parts(&targets, what, |f| f.shadow = pick);
        }
    }

    /// The parts hidden everywhere (view and renders), as (model id, material).
    pub fn hidden_everywhere(&self) -> Vec<(u64, usize)> {
        self.scene.models.iter().flat_map(|m| m.parts.iter().enumerate().filter(|(_, p)| p.hidden).map(move |(k, _)| (m.id, k))).collect()
    }

    /// Show only `keep` in the view (every other part of every model hidden).
    pub fn solo_parts(&mut self, keep: &[(u64, usize)]) {
        self.mat_hidden = self.all_parts().into_iter().filter(|p| !keep.contains(p)).collect();
    }

    /// `part` is shown alone or with others in a Solo (some parts hidden, `part` not).
    fn is_solo(&self, part: (u64, usize)) -> bool {
        !self.mat_hidden.is_empty() && !self.mat_hidden.contains(&part) && self.all_parts().iter().filter(|p| !self.mat_hidden.contains(p)).count() <= self.chosen_parts().len().max(1)
    }

    /// Part k of model mi is chosen (the main one or one added with Ctrl/Shift).
    pub fn mat_chosen(&self, mi: usize, k: usize) -> bool {
        self.mat_sel == Some((mi, k)) || self.mat_more.contains(&(mi, k))
    }

    /// Choose a part (in the list or on the model): a plain click chooses it alone, Ctrl adds or
    /// removes it, Shift adds the run of parts from the main one to it (in the same model).
    pub fn choose_material(&mut self, mi: usize, k: usize, mods: egui::Modifiers) {
        self.mnodes.selected = None;
        match (self.mat_sel, mods.command, mods.shift) {
            (Some(main), true, _) => {
                if main == (mi, k) {
                    self.mat_sel = (!self.mat_more.is_empty()).then(|| self.mat_more.remove(0));
                } else if let Some(i) = self.mat_more.iter().position(|x| *x == (mi, k)) {
                    self.mat_more.remove(i);
                } else {
                    self.mat_more.push((mi, k));
                }
            }
            (Some(main), false, true) if main.0 == mi => {
                let (a, b) = (main.1.min(k), main.1.max(k));
                for j in a..=b {
                    if (mi, j) != main && !self.mat_more.contains(&(mi, j)) {
                        self.mat_more.push((mi, j));
                    }
                }
            }
            _ => {
                self.mat_sel = Some((mi, k));
                self.mat_more.clear();
            }
        }
    }

    pub fn material_editor(&mut self, ui: &mut egui::Ui) {
        let Some(name) = self.selected_material_name() else {
            theme::section(ui, "Material");
            ui.label(RichText::new("No part selected · pick one on the left").color(theme::TEXT_DIM));
            return;
        };
        theme::section(ui, "Material");
        ui.label(RichText::new(&name).strong().size(15.0).color(theme::ACCENT));
        if !self.mat_more.is_empty() {
            theme::hint(ui, &format!("{} more parts chosen (Ctrl/Shift-click). The eye and Casts shadows change all of them; the other settings are for {name} only for now", self.mat_more.len()));
        }
        let guess = self.auto_guess(&name);
        if !self.graph.mat_fx.contains_key(&name) {
            ui.label(RichText::new(format!("Automatic: {}", guess.label())).color(theme::TEXT_DIM));
            if theme::button(ui, "Customise this material").clicked() {
                self.graph.mat_fx.insert(name.clone(), MaterialFx::from_preset(guess, 0.55));
            }
            self.material_presets_menu(ui, &name);
            fold(ui, "toon_auto", "Toon & shadow", "Whether this part throws shadows", true, |ui| self.part_shadow_row(ui));
            return;
        }
        self.material_presets_menu(ui, &name);
        let Some(mut fx) = self.graph.mat_fx.get(&name).cloned() else { return };
        let before = fx.clone();
        // value labels reset to this material's base preset
        let md = MaterialFx::from_preset(fx.base, 0.55);
        let mut fixes: Vec<crate::app::ValueFix> = Vec::new();
        let mut copy_kind = false;
        let tip_special = fx.special != Special::None;
        let has_glow = fx.emissive > 0.0 || fx.emit_light;
        let has_pics = fx.normal_map.is_some() || fx.height_map.is_some() || fx.metal_map.is_some() || fx.rough_map.is_some() || fx.graph.is_some();
        fold(ui, "look", "Look", "How this part is drawn: its own look, what it's made of, colour and surface", true, |ui| {
            let model_look = self.mat_sel.and_then(|(mi, _)| self.scene.models.get(mi)).and_then(|m| self.graph.model_looks.get(m.name()).copied());
            let same = format!("Same as the model ({})", model_look.map(|l| l.label()).unwrap_or("scene look"));
            theme::combo_named("Look", fx.look.map(|l| l.label().to_string()).unwrap_or(same.clone())).show_ui(ui, |ui| {
                ui.selectable_value(&mut fx.look, None, same);
                for l in ModelLook::ALL {
                    ui.selectable_value(&mut fx.look, Some(l), l.label());
                }
            })
            .response
            .on_hover_text("This part's own look: e.g. realistic skin on a model dressed in toon, or a toon face on a realistic one");
            theme::combo_named("Made of", fx.base.label()).show_ui(ui, |ui| {
                for p in MatPreset::ALL {
                    if ui.selectable_label(fx.base == p, p.label()).clicked() && fx.base != p {
                        let keep = fx.clone();
                        fx = MaterialFx { normal_map: keep.normal_map, height_map: keep.height_map, metal_map: keep.metal_map, rough_map: keep.rough_map, graph: keep.graph, special: keep.special, ..MaterialFx::from_preset(p, 0.55) };
                    }
                }
            });
            ui.horizontal(|ui| {
                crate::ui::theme::color_button(ui, &mut fx.tint);
                vlabel!(ui, fixes, "Colour tint", 0.0, fx.tint, md.tint, [k = name.clone()] |a| a.graph.mat_fx.get_mut(&k).map(|f| &mut f.tint));
            });
            ui.horizontal(|ui| {
                ui.add(crate::ui::theme::slider(&mut fx.rough, 0.02..=1.0));
                vlabel!(ui, fixes, "Roughness", 0.0, fx.rough, md.rough, [k = name.clone()] |a| a.graph.mat_fx.get_mut(&k).map(|f| &mut f.rough));
            });
            ui.horizontal(|ui| {
                ui.add(crate::ui::theme::slider(&mut fx.metal, 0.0..=1.0));
                vlabel!(ui, fixes, "Metallic", 0.0, fx.metal, md.metal, [k = name.clone()] |a| a.graph.mat_fx.get_mut(&k).map(|f| &mut f.metal));
            });
            ui.horizontal(|ui| {
                ui.add(crate::ui::theme::slider(&mut fx.spec, 0.0..=2.0));
                vlabel!(ui, fixes, "Shine", 0.0, fx.spec, md.spec, [k = name.clone()] |a| a.graph.mat_fx.get_mut(&k).map(|f| &mut f.spec));
            });
            ui.horizontal(|ui| {
                ui.add(crate::ui::theme::slider(&mut fx.sss, 0.0..=1.0));
                vlabel!(ui, fixes, "Skin scattering", 0.0, fx.sss, md.sss, [k = name.clone()] |a| a.graph.mat_fx.get_mut(&k).map(|f| &mut f.sss));
            });
        });
        fold(ui, "toon", "Toon & shadow", "Toon shading from light to shadow, face and hair shadows, and the sphere map / matcap shine", true, |ui| {
            self.part_shadow_row(ui);
            theme::combo_named("Toon ramp", if fx.ramp_mode == 1 { "This part's ramp" } else { "The model's own" }).show_ui(ui, |ui| {
                ui.selectable_value(&mut fx.ramp_mode, 0, "The model's own").on_hover_text("The toon texture that came with the model");
                ui.selectable_value(&mut fx.ramp_mode, 1, "This part's ramp").on_hover_text("Draw how light turns to shadow on this part");
            })
            .response
            .on_hover_text("How the toon looks go from light to shadow on this part");
            if fx.ramp_mode == 1 {
                ramp_editor(ui, ui.make_persistent_id(("ramp", &name)), &mut fx.ramp);
            }
            theme::combo_named("Face shading", ["Like any part", "Flat", "Follows the head"][fx.face_shadow.min(2)]).show_ui(ui, |ui| {
                ui.selectable_value(&mut fx.face_shadow, 0, "Like any part").on_hover_text("Shaded from the surface's shape, like everything else");
                ui.selectable_value(&mut fx.face_shadow, 1, "Flat").on_hover_text("No shading at all: the clean, evenly lit face of game and anime toon looks");
                ui.selectable_value(&mut fx.face_shadow, 2, "Follows the head").on_hover_text("Light on the side of the face the light is on, with a clean edge that turns with the head (no blotches from the nose and cheeks)");
            })
            .response
            .on_hover_text("For face parts in toon looks");
            theme::combo_named("Hair shadow", ["Neither", "This is hair", "This is the face"][fx.hair_role.min(2)]).show_ui(ui, |ui| {
                ui.selectable_value(&mut fx.hair_role, 0, "Neither");
                ui.selectable_value(&mut fx.hair_role, 1, "This is hair").on_hover_text("Throws a shadow on parts marked as the face, and eyes can show through it");
                ui.selectable_value(&mut fx.hair_role, 2, "This is the face").on_hover_text("Gets the shadow of the fringe (parts marked as hair), falling away from the light");
            })
            .response
            .on_hover_text("The fringe's shadow on the face (toon looks)");
            ui.horizontal(|ui| {
                ui.add(crate::ui::theme::slider(&mut fx.through_hair, 0.0..=1.0));
                vlabel!(ui, fixes, "Shows through hair", 0.0, fx.through_hair, md.through_hair, [k = name.clone()] |a| a.graph.mat_fx.get_mut(&k).map(|f| &mut f.through_hair));
            })
            .response
            .on_hover_text("For eyes and brows: how much they show through the fringe (parts marked as hair) when the face is toward the camera");
            ui.checkbox(&mut fx.keep_colours, "Keep the model's colours")
                .on_hover_text("Toon looks don't add their shadow tint, warm skin glow, rim light or colour boost here: the shadow colour comes from the model's own toon picture");
            ui.separator();
            ui.label(RichText::new("Sphere map / matcap").strong()).on_hover_text("A picture of a lit ball that gives the part its shine (toon looks): the model's own, none, or your own picture");
            theme::combo_named("Sphere map", ["As the model says", "None", "Multiply", "Add"][fx.sphere_mode.min(3)]).show_ui(ui, |ui| {
                for (i, l) in ["As the model says", "None", "Multiply", "Add"].iter().enumerate() {
                    ui.selectable_value(&mut fx.sphere_mode, i, *l);
                }
            })
            .response
            .on_hover_text("Multiply: darkens like a matte matcap · Add: brightens like a shiny one");
            if fx.sphere_mode != 1 {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Picture").strong());
                    let text = fx.sphere_map.as_deref().map(short).unwrap_or_else(|| "the model's own".into());
                    ui.label(RichText::new(text).size(11.0).color(if fx.sphere_map.is_some() { Color32::WHITE } else { theme::TEXT_DIM }));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if fx.sphere_map.is_some() && crate::ui::icons::icon_button(ui, crate::ui::icons::CLOSE, "Back to the model's own sphere map", false).clicked() {
                            fx.sphere_map = None;
                        }
                        if ui.small_button("Pick…").on_hover_text("A sphere map or matcap picture (.png, .jpg, .bmp, .spa, .sph)").clicked() {
                            if let Some(p) = pick_image() {
                                fx.sphere_map = Some(p);
                                if fx.sphere_mode == 0 {
                                    fx.sphere_mode = 3;
                                }
                            }
                        }
                    });
                });
            }
            ui.separator();
            let kind = crate::material::ToonPart::guess(&name);
            if ui
                .button(format!("Use for every {} part", kind.label()))
                .on_hover_text("Copy this part's toon settings (look, ramp, outline, sphere map, face shading, hair shadow, showing through hair, keep colours) to the model's other parts of the same kind")
                .clicked()
            {
                copy_kind = true;
            }
        });
        fold(ui, "outline", "Outline", "This part's outline (the line round the model in toon looks) · the model's own settings unless you change them", true, |ui| {
            theme::combo_named("Outline", ["As the model says", "On", "Off"][fx.edge_mode.min(2)]).show_ui(ui, |ui| {
                for (i, l) in ["As the model says", "On", "Off"].iter().enumerate() {
                    ui.selectable_value(&mut fx.edge_mode, i, *l);
                }
            });
            if fx.edge_mode != 2 {
                ui.horizontal(|ui| {
                    ui.add(crate::ui::theme::slider(&mut fx.edge_width, 0.0..=5.0));
                    vlabel!(ui, fixes, "Width", 0.0, fx.edge_width, md.edge_width, [k = name.clone()] |a| a.graph.mat_fx.get_mut(&k).map(|f| &mut f.edge_width));
                })
                .response
                .on_hover_text("Times the model's own width");
                ui.horizontal(|ui| {
                    ui.checkbox(&mut fx.edge_own_colour, "Own colour").on_hover_text("Off: the colour the model's outline has");
                    if fx.edge_own_colour {
                        crate::ui::theme::color_button(ui, &mut fx.edge_colour);
                    }
                });
                ui.horizontal(|ui| {
                    ui.add(crate::ui::theme::slider(&mut fx.edge_far_thin, 0.0..=1.0));
                    vlabel!(ui, fixes, "Thinner far away", 0.0, fx.edge_far_thin, md.edge_far_thin, [k = name.clone()] |a| a.graph.mat_fx.get_mut(&k).map(|f| &mut f.edge_far_thin));
                })
                .response
                .on_hover_text("0: the same width at any distance · 1: thinner in proportion as the part goes further than 40 units from the camera");
                theme::hint(ui, "A part a morph hides loses its outline too.");
            }
        });
        fold(ui, "glow", "Glow", "A part that gives light · its glow spreads with Bloom (Camera & Screen)", has_glow, |ui| {
            ui.horizontal(|ui| {
                crate::ui::theme::color_button(ui, &mut fx.emissive_color);
                ui.horizontal(|ui| {
                    ui.add(crate::ui::theme::slider(&mut fx.emissive, 0.0..=10.0));
                    vlabel!(ui, fixes, "Glow", 0.0, fx.emissive, md.emissive, [k = name.clone()] |a| a.graph.mat_fx.get_mut(&k).map(|f| &mut f.emissive));
                });
            });
            ui.checkbox(&mut fx.emit_light, "Light up the surroundings (becomes a light source)");
            if fx.emit_light {
                ui.horizontal(|ui| {
                    ui.add(crate::ui::theme::slider(&mut fx.light_range, 2.0..=150.0));
                    vlabel!(ui, fixes, "Light reach", 0.0, fx.light_range, md.light_range, [k = name.clone()] |a| a.graph.mat_fx.get_mut(&k).map(|f| &mut f.light_range));
                });
            }
            theme::hint(ui, "Bright glow spreads with a Bloom effect in Camera & Screen.");
        });
        fold(ui, "special", "Special", "Glass, water, wet, fur, grass or glow: special surfaces that work in every look", tip_special, |ui| {
            theme::combo_named("Special kind", fx.special.label()).show_ui(ui, |ui| {
                for s in Special::ALL {
                    ui.selectable_value(&mut fx.special, s, s.label());
                }
            });
            match fx.special {
                Special::None => {}
                Special::Glass => {
                    ui.label(RichText::new("Glass").strong());
                    ui.horizontal(|ui| {
                        ui.add(crate::ui::theme::slider(&mut fx.glass_opacity, 0.0..=1.0));
                        vlabel!(ui, fixes, "Opacity", 0.0, fx.glass_opacity, md.glass_opacity, [k = name.clone()] |a| a.graph.mat_fx.get_mut(&k).map(|f| &mut f.glass_opacity));
                    });
                }
                Special::Water => {
                    ui.label(RichText::new("Water").strong());
                    ui.horizontal(|ui| {
                        ui.add(crate::ui::theme::slider(&mut fx.ripple_scale, 0.1..=5.0));
                        vlabel!(ui, fixes, "Ripple size", 0.0, fx.ripple_scale, md.ripple_scale, [k = name.clone()] |a| a.graph.mat_fx.get_mut(&k).map(|f| &mut f.ripple_scale));
                    });
                    ui.horizontal(|ui| {
                        ui.add(crate::ui::theme::slider(&mut fx.ripple_speed, 0.0..=4.0));
                        vlabel!(ui, fixes, "Ripple speed", 0.0, fx.ripple_speed, md.ripple_speed, [k = name.clone()] |a| a.graph.mat_fx.get_mut(&k).map(|f| &mut f.ripple_speed));
                    });
                }
                Special::Wet => {
                    ui.label(RichText::new("Wet + rain").strong());
                    ui.horizontal(|ui| {
                        ui.add(crate::ui::theme::slider(&mut fx.wet, 0.0..=1.0));
                        vlabel!(ui, fixes, "Wetness", 0.0, fx.wet, md.wet, [k = name.clone()] |a| a.graph.mat_fx.get_mut(&k).map(|f| &mut f.wet));
                    });
                    ui.horizontal(|ui| {
                        ui.add(crate::ui::theme::slider(&mut fx.rain, 0.0..=1.0));
                        vlabel!(ui, fixes, "Rain drops", 0.0, fx.rain, md.rain, [k = name.clone()] |a| a.graph.mat_fx.get_mut(&k).map(|f| &mut f.rain));
                    });
                    ui.horizontal(|ui| {
                        ui.add(crate::ui::theme::slider(&mut fx.ripple_scale, 0.1..=5.0));
                        vlabel!(ui, fixes, "Drop size", 0.0, fx.ripple_scale, md.ripple_scale, [k = name.clone()] |a| a.graph.mat_fx.get_mut(&k).map(|f| &mut f.ripple_scale));
                    });
                    ui.horizontal(|ui| {
                        ui.add(crate::ui::theme::slider(&mut fx.ripple_speed, 0.0..=4.0));
                        vlabel!(ui, fixes, "Drop speed", 0.0, fx.ripple_speed, md.ripple_speed, [k = name.clone()] |a| a.graph.mat_fx.get_mut(&k).map(|f| &mut f.ripple_speed));
                    });
                }
                Special::Fur | Special::Grass => {
                    ui.label(RichText::new(if fx.special == Special::Fur { "Fur" } else { "Grass" }).strong());
                    ui.horizontal(|ui| {
                        ui.add(crate::ui::theme::slider(&mut fx.fur_length, 0.02..=3.0));
                        vlabel!(ui, fixes, "Length", 0.0, fx.fur_length, md.fur_length, [k = name.clone()] |a| a.graph.mat_fx.get_mut(&k).map(|f| &mut f.fur_length));
                    });
                    ui.horizontal(|ui| {
                        ui.add(crate::ui::theme::slider(&mut fx.fur_density, 10.0..=800.0).logarithmic(true));
                        vlabel!(ui, fixes, "Density", 0.0, fx.fur_density, md.fur_density, [k = name.clone()] |a| a.graph.mat_fx.get_mut(&k).map(|f| &mut f.fur_density));
                    });
                    ui.horizontal(|ui| {
                        ui.add(crate::ui::theme::slider(&mut fx.fur_layers, 4..=48));
                        vlabel!(ui, fixes, "Layers (quality)", 0.0, fx.fur_layers, md.fur_layers, [k = name.clone()] |a| a.graph.mat_fx.get_mut(&k).map(|f| &mut f.fur_layers));
                    });
                    ui.horizontal(|ui| {
                        ui.add(crate::ui::theme::slider(&mut fx.fur_droop, 0.0..=1.0));
                        vlabel!(ui, fixes, "Droop", 0.0, fx.fur_droop, md.fur_droop, [k = name.clone()] |a| a.graph.mat_fx.get_mut(&k).map(|f| &mut f.fur_droop));
                    });
                }
                Special::Glow => {}
            }
        });
        fold(ui, "pictures", "Pictures & nodes", "Your own texture maps (laid out on the model's own UVs) and a node editor to build the material yourself", has_pics, |ui| {
            ui.label(RichText::new("Your texture maps").strong());
            let mut row = |ui: &mut egui::Ui, label: &str, tip: &str, slot: &mut Option<String>| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(label).strong()).on_hover_text(tip);
                    let text = slot.as_deref().map(short).unwrap_or_else(|| "none".into());
                    ui.label(RichText::new(text).size(11.0).color(if slot.is_some() { Color32::WHITE } else { theme::TEXT_DIM }));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if slot.is_some() && crate::ui::icons::icon_button(ui, crate::ui::icons::CLOSE, "Clear this picture", false).clicked() {
                            *slot = None;
                        }
                        if ui.small_button("Pick…").clicked() {
                            if let Some(p) = pick_image() {
                                *slot = Some(p);
                            }
                        }
                    });
                });
            };
            row(ui, "Normal", "Blue-ish normal map: fine bumps and detail", &mut fx.normal_map);
            if fx.normal_map.is_some() {
                ui.horizontal(|ui| {
                    ui.add(crate::ui::theme::slider(&mut fx.normal_strength, 0.0..=3.0));
                    vlabel!(ui, fixes, "Bump strength", 0.0, fx.normal_strength, md.normal_strength, [k = name.clone()] |a| a.graph.mat_fx.get_mut(&k).map(|f| &mut f.normal_strength));
                });
            }
            row(ui, "Height", "Grey height / displacement map: carved, deep surfaces", &mut fx.height_map);
            if fx.height_map.is_some() {
                ui.horizontal(|ui| {
                    ui.add(crate::ui::theme::slider(&mut fx.height_scale, 0.0..=0.15));
                    vlabel!(ui, fixes, "Depth", 0.0, fx.height_scale, md.height_scale, [k = name.clone()] |a| a.graph.mat_fx.get_mut(&k).map(|f| &mut f.height_scale));
                });
            }
            row(ui, "Metallic", "White = metal, black = not metal", &mut fx.metal_map);
            row(ui, "Roughness", "White = rough, black = glossy", &mut fx.rough_map);
            ui.horizontal(|ui| {
                ui.add(crate::ui::theme::slider(&mut fx.uv_scale, 0.1..=20.0).logarithmic(true));
                vlabel!(ui, fixes, "Map tiling", 0.0, fx.uv_scale, md.uv_scale, [k = name.clone()] |a| a.graph.mat_fx.get_mut(&k).map(|f| &mut f.uv_scale));
            });
            theme::hint(ui, "Maps use the model's own texture layout (UVs).");
            ui.separator();
            ui.label(RichText::new("Build it yourself").strong());
            if fx.graph.is_none() {
                theme::hint(ui, "Open a node editor to wire textures, colours, noise and maths into this material.");
                if theme::button(ui, "Open in node editor").on_hover_text("Wire textures, colours, noise and maths into this material").clicked() {
                    fx.graph = Some(MatGraph::starter());
                    self.mat_nodes_open = true;
                }
            } else {
                ui.horizontal(|ui| {
                    if theme::button(ui, if self.mat_nodes_open { "Hide node editor" } else { "Show node editor" }).clicked() {
                        self.mat_nodes_open = !self.mat_nodes_open;
                    }
                    if theme::button(ui, "Remove node graph").clicked() {
                        fx.graph = None;
                    }
                });
                if let Some(g) = &fx.graph {
                    let (code, _) = g.compile();
                    use std::hash::{Hash, Hasher};
                    let mut h = std::collections::hash_map::DefaultHasher::new();
                    code.hash(&mut h);
                    if let Some(e) = self.renderer.as_ref().and_then(|r| r.material_errors.get(&h.finish())) {
                        ui.label(RichText::new(format!("Node graph problem: {e}")).size(10.5).color(Color32::from_rgb(255, 120, 110)));
                    }
                }
                // settings of the selected node
                if let (Some(g), Some(sel)) = (fx.graph.as_mut(), self.mnodes.selected) {
                    let mut del = false;
                    if let Some(n) = g.node_mut(sel) {
                        let info = n.kind.info();
                        ui.separator();
                        ui.label(RichText::new(info.title).strong());
                        theme::hint(ui, info.about);
                        for (i, (pn, mn, mx, dv)) in info.params.iter().enumerate() {
                            ui.horizontal(|ui| {
                                ui.add(crate::ui::theme::slider(&mut n.f[i], *mn..=*mx));
                                vlabel!(ui, fixes, pn, 0.0, n.f[i], *dv, [k = name.clone(), node = sel] |a| a.graph.mat_fx.get_mut(&k).and_then(|f| f.graph.as_mut()).and_then(|g| g.node_mut(node)).and_then(|n| n.f.get_mut(i)));
                            });
                        }
                        if info.color_param {
                            let mut c = [n.f[0], n.f[1], n.f[2]];
                            if crate::ui::theme::color_button(ui, &mut c).changed() {
                                n.f[0] = c[0];
                                n.f[1] = c[1];
                                n.f[2] = c[2];
                            }
                        }
                        if n.kind == MatNodeKind::Texture {
                            ui.horizontal(|ui| {
                                ui.label(n.path.as_deref().map(short).unwrap_or_else(|| "no picture".into()));
                                if theme::button(ui, "Pick…").clicked() {
                                    if let Some(p) = pick_image() {
                                        n.path = Some(p);
                                    }
                                }
                            });
                        }
                        if n.kind != MatNodeKind::Output {
                            del = theme::button(ui, "Delete node").clicked();
                        }
                    }
                    if del {
                        g.remove(sel);
                        self.mnodes.selected = None;
                    }
                }
            }
        });

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.preset_name_buf).hint_text("preset name").desired_width(140.0));
            if theme::button(ui, "💾 Save as my preset").on_hover_text("Reuse this material in any project").clicked() {
                let pname = if self.preset_name_buf.trim().is_empty() { name.clone() } else { self.preset_name_buf.trim().to_string() };
                self.user_presets.materials.retain(|(n, _)| *n != pname);
                self.user_presets.materials.push((pname.clone(), fx.clone()));
                match self.user_presets.save() {
                    Ok(_) => self.set_status(format!("Saved material preset “{pname}” for every project")),
                    Err(e) => self.set_error(format!("Could not save: {e}")),
                }
            }
        });
        if theme::button(ui, "Back to automatic").clicked() {
            self.ask(
                "Back to automatic?",
                &format!("Your settings, texture maps and node graph for “{name}” will be thrown away."),
                "Reset material",
                crate::ui::home::ConfirmAction::MaterialAuto(name.clone()),
            );
        }
        if fx != before {
            self.graph.mat_fx.insert(name.clone(), fx);
            self.apply_value_fixes(fixes);
        }
        if copy_kind {
            if let Some((mi, _)) = self.mat_sel {
                let n = self.copy_toon_to_kind(mi, &name);
                self.set_status(format!("Toon settings copied to {n} more {} part(s)", crate::material::ToonPart::guess(&name).label()));
            }
        }
    }

    fn material_presets_menu(&mut self, ui: &mut egui::Ui, name: &str) {
        ui.menu_button("Apply a material preset…", |ui| {
            let mut pick: Option<MaterialFx> = None;
            for (n, m) in builtin_material_presets() {
                if ui.button(n).clicked() {
                    pick = Some(m);
                    ui.close();
                }
            }
            if !self.user_presets.materials.is_empty() {
                ui.separator();
                ui.label(RichText::new("My presets").strong());
                for (n, m) in &self.user_presets.materials {
                    if ui.button(n).clicked() {
                        pick = Some(m.clone());
                        ui.close();
                    }
                }
            }
            if let Some(mut m) = pick {
                // keep maps the person already picked unless the preset brings its own
                if let Some(old) = self.graph.mat_fx.get(name) {
                    m.normal_map = m.normal_map.or(old.normal_map.clone());
                    m.height_map = m.height_map.or(old.height_map.clone());
                    m.metal_map = m.metal_map.or(old.metal_map.clone());
                    m.rough_map = m.rough_map.or(old.rough_map.clone());
                }
                self.graph.mat_fx.insert(name.to_string(), m);
            }
        });
    }

    /// The material node editor canvas (bottom panel).
    pub fn mat_node_canvas(&mut self, ui: &mut egui::Ui) {
        ui.set_min_size(ui.available_size());
        let rect = ui.max_rect().intersect(ui.clip_rect());
        let Some(name) = self.selected_material_name() else { return };
        let Some(mut g) = self.graph.mat_fx.get_mut(&name).and_then(|f| f.graph.take()) else {
            let p = ui.painter_at(rect);
            p.rect_filled(rect, 0.0, Color32::from_rgb(19, 20, 25));
            p.text(rect.center(), egui::Align2::CENTER_CENTER, "This material has no node graph — use “Open in node editor”.", egui::FontId::proportional(13.0), theme::TEXT_DIM);
            return;
        };
        let resp = ui.interact(rect, ui.scope_id().with("matcanvas"), Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(19, 20, 25));
        let z = self.mnodes.zoom.clamp(0.4, 2.0);
        let origin = rect.min.to_vec2() + self.mnodes.pan;
        let gs = 24.0 * z;
        let mut x = rect.left() + (origin.x - rect.left()).rem_euclid(gs);
        while x < rect.right() {
            painter.line_segment([pos2(x, rect.top()), pos2(x, rect.bottom())], Stroke::new(1.0, Color32::from_rgb(26, 28, 34)));
            x += gs;
        }
        painter.text(rect.left_top() + vec2(10.0, 8.0), egui::Align2::LEFT_TOP, format!("Material nodes · {name}"), egui::FontId::proportional(12.0), theme::TEXT_DIM);
        let to_screen = |p: [f32; 2]| pos2(origin.x + p[0] * z, origin.y + p[1] * z);
        struct G {
            id: u32,
            rect: Rect,
            ins: Vec<Pos2>,
            out: Option<Pos2>,
        }
        let geo: Vec<G> = g
            .nodes
            .iter()
            .map(|n| {
                let info = n.kind.info();
                let h = MN_HEAD + info.inputs.len().max(1) as f32 * MN_ROW + 6.0;
                let r = Rect::from_min_size(to_screen(n.pos), vec2(MN_W, h) * z);
                let ins = (0..info.inputs.len()).map(|i| pos2(r.left(), r.top() + (MN_HEAD + MN_ROW * (i as f32 + 0.5)) * z)).collect();
                let out = info.output.then(|| pos2(r.right(), r.top() + (MN_HEAD + MN_ROW * 0.5) * z));
                G { id: n.id, rect: r, ins, out }
            })
            .collect();
        let find = |id: u32| geo.iter().find(|q| q.id == id);
        let wire = |a: Pos2, b: Pos2, col: Color32| {
            let d = ((b.x - a.x).abs() * 0.5).max(40.0);
            painter.add(egui::epaint::CubicBezierShape::from_points_stroke([a, a + vec2(d, 0.0), b - vec2(d, 0.0), b], false, Color32::TRANSPARENT, Stroke::new(2.0 * z.max(0.7), col)));
        };
        for l in &g.links {
            if let (Some(a), Some(b)) = (find(l.from), find(l.to)) {
                if let (Some(pa), Some(pb)) = (a.out, b.ins.get(l.slot)) {
                    wire(pa, *pb, theme::ACCENT2);
                }
            }
        }
        let pointer = ui.input(|i| i.pointer.hover_pos());
        if let (Some(from), Some(mp)) = (self.mnodes.link_from, pointer) {
            if let Some(pa) = find(from).and_then(|q| q.out) {
                wire(pa, mp, theme::KEY);
            }
        }
        let mut hov_node = None;
        let mut hov_out = None;
        let mut hov_in = None;
        for q in &geo {
            let Some(n) = g.node(q.id) else { continue };
            let info = n.kind.info();
            let sel = self.mnodes.selected == Some(q.id);
            let head_col = match n.kind {
                MatNodeKind::Output => Color32::from_rgb(200, 80, 120),
                MatNodeKind::BaseTexture | MatNodeKind::Texture => Color32::from_rgb(200, 140, 60),
                MatNodeKind::Color | MatNodeKind::Value | MatNodeKind::Uv | MatNodeKind::Time => Color32::from_rgb(70, 140, 200),
                MatNodeKind::Fresnel | MatNodeKind::Noise | MatNodeKind::FacingUp => Color32::from_rgb(110, 90, 200),
                _ => Color32::from_rgb(70, 160, 110),
            };
            painter.rect_filled(q.rect, 7.0 * z, theme::BG2);
            let head = Rect::from_min_size(q.rect.min, vec2(q.rect.width(), MN_HEAD * z));
            painter.rect_filled(head, CornerRadius { nw: (7.0 * z) as u8, ne: (7.0 * z) as u8, sw: 0, se: 0 }, head_col);
            painter.rect_stroke(q.rect, 7.0 * z, Stroke::new(if sel { 2.0 } else { 1.0 }, if sel { Color32::WHITE } else { theme::BG3 }), egui::StrokeKind::Outside);
            painter.text(head.left_center() + vec2(8.0 * z, 0.0), egui::Align2::LEFT_CENTER, info.title, egui::FontId::proportional(12.0 * z), Color32::WHITE);
            if info.color_param {
                let c = Color32::from_rgb((n.f[0] * 255.0) as u8, (n.f[1] * 255.0) as u8, (n.f[2] * 255.0) as u8);
                painter.rect_filled(Rect::from_min_size(q.rect.min + vec2(MN_W - 30.0, MN_HEAD + 4.0) * z, vec2(22.0, 12.0) * z), 2.0, c);
            }
            if n.kind == MatNodeKind::Texture {
                let t = n.path.as_deref().map(short).unwrap_or_else(|| "no picture".into());
                painter.text(q.rect.left_bottom() + vec2(8.0, -8.0) * z, egui::Align2::LEFT_BOTTOM, t, egui::FontId::proportional(10.0 * z), theme::TEXT_DIM);
            }
            for (i, p) in q.ins.iter().enumerate() {
                painter.circle_filled(*p, 5.0 * z, theme::ACCENT2);
                painter.text(*p + vec2(9.0 * z, 0.0), egui::Align2::LEFT_CENTER, info.inputs[i], egui::FontId::proportional(10.5 * z), theme::TEXT_DIM);
                if pointer.map(|mp| (mp - *p).length() < 9.0).unwrap_or(false) {
                    hov_in = Some((q.id, i));
                }
            }
            if let Some(p) = q.out {
                painter.circle_filled(p, 5.0 * z, theme::KEY);
                if pointer.map(|mp| (mp - p).length() < 9.0).unwrap_or(false) {
                    hov_out = Some(q.id);
                }
            }
            if pointer.map(|mp| q.rect.contains(mp)).unwrap_or(false) {
                hov_node = Some(q.id);
            }
        }
        if resp.drag_started_by(egui::PointerButton::Primary) {
            if let Some(o) = hov_out {
                self.mnodes.link_from = Some(o);
            } else if let Some((nid, slot)) = hov_in {
                if let Some(i) = g.links.iter().position(|l| l.to == nid && l.slot == slot) {
                    let l = g.links.remove(i);
                    self.mnodes.link_from = Some(l.from);
                }
            } else if let Some(n) = hov_node {
                self.mnodes.dragging = Some(n);
                self.mnodes.selected = Some(n);
            }
        }
        if resp.dragged_by(egui::PointerButton::Primary) {
            if let Some(id) = self.mnodes.dragging {
                let d = resp.drag_delta() / z;
                if let Some(n) = g.node_mut(id) {
                    n.pos[0] += d.x;
                    n.pos[1] += d.y;
                }
            }
        }
        if resp.dragged_by(egui::PointerButton::Middle) || (resp.dragged_by(egui::PointerButton::Primary) && self.mnodes.dragging.is_none() && self.mnodes.link_from.is_none()) {
            self.mnodes.pan += resp.drag_delta();
        }
        if resp.drag_stopped() {
            if let Some(from) = self.mnodes.link_from.take() {
                if let Some((to, slot)) = hov_in {
                    g.connect(from, to, slot);
                }
            }
            self.mnodes.dragging = None;
        }
        if resp.clicked() {
            self.mnodes.selected = hov_node;
        }
        if resp.hovered() {
            let s = ui.input(|i| i.smooth_scroll_delta.y);
            if s != 0.0 {
                self.mnodes.zoom = (self.mnodes.zoom * (s * 0.0015).exp()).clamp(0.4, 2.0);
            }
            if ui.input(|i| i.key_pressed(egui::Key::Delete)) {
                if let Some(sel) = self.mnodes.selected.take() {
                    g.remove(sel);
                }
            }
        }
        if resp.secondary_clicked() {
            self.mnodes.add_menu_at = pointer;
        }
        if let Some(at) = self.mnodes.add_menu_at {
            let mut close = false;
            let area = egui::Area::new(ui.scope_id().with("mat_add")).fixed_pos(at).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.label(RichText::new("Add node").strong());
                    for k in MatNodeKind::ADDABLE {
                        let info = k.info();
                        if theme::button(ui, info.title).on_hover_text(theme::one_line(info.about)).clicked() {
                            let wp = (at.to_vec2() - rect.min.to_vec2() - self.mnodes.pan) / z;
                            let id = g.add(*k, [wp.x, wp.y]);
                            self.mnodes.selected = Some(id);
                            close = true;
                        }
                    }
                });
            });
            if close || (ui.input(|i| i.pointer.any_click()) && !area.response.rect.contains(pointer.unwrap_or(at)) && !resp.secondary_clicked()) {
                self.mnodes.add_menu_at = None;
            }
        }
        if let Some(f) = self.graph.mat_fx.get_mut(&name) {
            f.graph = Some(g);
        }
    }
}

/// A part's row in the list.
struct PartRow {
    k: usize,
    /// Guessed kind: its name, and its place when grouped by kind.
    kind: (&'static str, u8),
    name: String,
    name_en: String,
    memo: String,
    colour: glam::Vec4,
    tex: i32,
}

/// What a part looks like it is, from its name (face, eyes, hair, skin, cloth…), and the order
/// the kinds are grouped in.
fn part_kind(name: &str) -> (&'static str, u8) {
    use crate::material::ToonPart;
    match ToonPart::guess(name) {
        ToonPart::Face => ("Face", 0),
        ToonPart::Eyes => ("Eyes", 1),
        ToonPart::Hair => ("Hair", 2),
        ToonPart::Skin => ("Skin", 3),
        ToonPart::Other(p) => (p.label(), 4 + p as u8),
    }
}

#[cfg(test)]
mod part_tests {
    #[test]
    fn parts_are_grouped_by_what_their_names_say_they_are() {
        // If this fails, "By kind" puts faces, eyes or hair in the wrong group (or the search by
        // kind misses them).
        assert_eq!(super::part_kind("顔").0, "Face");
        assert_eq!(super::part_kind("髪").0, "Hair");
        assert_eq!(super::part_kind("目").0, "Eyes");
        assert!(super::part_kind("顔").1 < super::part_kind("髪").1, "faces before hair");
        assert_ne!(super::part_kind("tops合わせ目").0, "Eyes", "a seam is not an eye");
    }
}
