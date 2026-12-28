//! Simple Effects view: a scene look, an on/off stack of effects with sliders, and per-model /
//! per-material look assignment. It edits the same graph the node editor shows.

use crate::app::App;
use crate::effects::{presets, EffectGraph, ModelLook, Node, NodeKind, PKind, PVal, Socket};
use crate::ui::theme;
use egui::{Color32, RichText};

/// A number parameter of an effect node, for undo.
pub fn param_f(a: &mut App, id: u32, pi: usize) -> Option<&mut f32> {
    match a.graph.node_mut(id)?.values.get_mut(pi)? {
        PVal::F(x) => Some(x),
        _ => None,
    }
}

/// A colour parameter of an effect node, for undo.
pub fn param_c(a: &mut App, id: u32, pi: usize) -> Option<&mut [f32; 3]> {
    match a.graph.node_mut(id)?.values.get_mut(pi)? {
        PVal::C(c) => Some(c),
        _ => None,
    }
}

/// What the effect settings need from the scene (Depth of Field's model and bone lists, the
/// camera's field of view), and whether the focus eyedropper was pressed.
pub struct NodeCtx {
    pub models: Vec<(String, Vec<String>)>,
    /// The same models' data and ids (for the bone picker).
    pub datas: Vec<(std::sync::Arc<crate::model::ModelData>, u64)>,
    pub bone_pick: crate::ui::bonepick::BonePickState,
    pub fov: f32,
    pub pick: bool,
    /// Each setting's ◆ state and the interpolation of its key at the playhead, by its place
    /// in the node (empty: no ◆ buttons).
    pub marks: Vec<(crate::paramkeys::Mark, Option<crate::paramkeys::Interp>)>,
    /// The ◆ clicks made while drawing (setting place, what was asked).
    pub key_clicks: Vec<(usize, crate::paramkeys::KeyClick)>,
    /// The view's and the render's picture levels (for what an effect's Quality box gives).
    pub view_quality: crate::quality::Tier,
    pub render_quality: crate::quality::Tier,
}

impl App {
    pub fn node_ctx(&self) -> NodeCtx {
        let models = self.scene.models.iter().filter(|m| !m.is_accessory()).map(|m| (m.name().to_string(), m.data.bones.iter().map(|b| b.name.clone()).collect())).collect();
        let datas = self.scene.models.iter().filter(|m| !m.is_accessory()).map(|m| (m.data.clone(), m.id)).collect();
        NodeCtx { models, datas, bone_pick: self.bone_pick.clone(), fov: self.scene.camera.fov, pick: false, marks: Vec::new(), key_clicks: Vec::new(), view_quality: self.view_level().0, render_quality: self.render_settings.render_quality }
    }

    /// `node_ctx` with the ◆ states of effect `id`'s settings.
    pub fn node_ctx_keyed(&self, id: u32) -> NodeCtx {
        let mut c = self.node_ctx();
        if let Some(n) = self.graph.node(id) {
            let owner = crate::ui::keying::KeyOwner::Fx(id);
            c.marks = (0..n.kind.info().params.len()).map(|i| crate::params::fx_id(n.kind, i).map(|pid| self.param_mark(owner, &pid)).unwrap_or_default()).collect();
        }
        c
    }

    /// The ◆ clicks made in effect `id`'s settings.
    pub fn apply_key_clicks(&mut self, ctx: &mut NodeCtx, id: u32) {
        let Some(kind) = self.graph.node(id).map(|n| n.kind) else { return };
        for (pi, click) in std::mem::take(&mut ctx.key_clicks) {
            if let Some(pid) = crate::params::fx_id(kind, pi) {
                self.param_key(crate::ui::keying::KeyOwner::Fx(id), &pid, click);
            }
        }
    }

    /// After an effect's settings were drawn: the eyedropper starts picking a focus point.
    pub fn after_node_params(&mut self, ctx: &NodeCtx, id: u32) {
        if ctx.bone_pick.request.is_some() && ctx.bone_pick.request != self.bone_pick.request {
            self.set_status("Click a bone in the view to focus on it · Esc cancels");
        }
        self.bone_pick = ctx.bone_pick.clone();
        if ctx.pick {
            self.dof_pick = Some(id);
            self.set_status("Click in the view to focus there · Esc cancels");
        }
    }
}

/// One setting's row: slider, colour, choice or toggle with its name (double-click resets).
/// The ◆ of setting `pi` (when the settings are drawn with them).
fn key_mark(ui: &mut egui::Ui, ctx: &mut NodeCtx, pi: usize) {
    if let Some(&(m, here)) = ctx.marks.get(pi) {
        if let Some(c) = crate::paramkeys::diamond(ui, m, here) {
            ctx.key_clicks.push((pi, c));
        }
    }
}

fn param_row(ui: &mut egui::Ui, node: &mut Node, pi: usize, fixes: &mut Vec<crate::app::ValueFix>, ctx: &mut NodeCtx) -> bool {
    let info = node.kind.info();
    let Some(spec) = info.params.get(pi) else { return false };
    let id = node.id;
    let mut changed = false;
    let Some(v) = node.values.get_mut(pi) else { return false };
    ui.horizontal(|ui| {
        key_mark(ui, ctx, pi);
        match (&spec.kind, v) {
            (PKind::Float(min, max, d), PVal::F(x)) => {
                changed |= ui.add(crate::ui::theme::slider(x, *min..=*max).logarithmic(*max / min.max(0.001) > 200.0 && *min > 0.0)).changed();
                changed |= vlabel!(ui, fixes, spec.name, 0.0, *x, *d, [] |a| param_f(a, id, pi));
            }
            (PKind::Color(d), PVal::C(c)) => {
                changed |= crate::ui::theme::color_button(ui, c).changed();
                changed |= vlabel!(ui, fixes, spec.name, 0.0, *c, *d, [] |a| param_c(a, id, pi));
            }
            (PKind::Choice(opts, _), PVal::I(i)) => {
                egui::ComboBox::from_id_salt((id, pi)).selected_text(opts.get(*i).copied().unwrap_or("?")).show_ui(ui, |ui| {
                    for (k, o) in opts.iter().enumerate() {
                        changed |= ui.selectable_value(i, k, *o).changed();
                    }
                });
                ui.label(spec.name);
            }
            (PKind::Toggle(_), PVal::B(b)) => {
                changed |= ui.checkbox(b, spec.name).changed();
            }
            _ => {}
        }
    })
    .response
    .on_hover_text(theme::one_line(spec.help));
    changed
}

fn pidx(node: &Node, name: &str) -> usize {
    node.kind.info().params.iter().position(|p| p.name == name).unwrap_or(usize::MAX)
}

/// A model and one of its bones, chosen from the scene (settings `model_p` and `bone_p`: the
/// model's place among those that aren't props; the bone + 1, 0 = automatic).
fn model_bone_rows(ui: &mut egui::Ui, node: &mut Node, model_p: &str, bone_p: &str, ctx: &mut NodeCtx) -> bool {
    let mut changed = false;
    let id = node.id;
    let (mi, bi) = (pidx(node, model_p), pidx(node, bone_p));
    let cur_model = node.i(model_p).min(ctx.models.len().saturating_sub(1));
    ui.horizontal(|ui| {
        key_mark(ui, ctx, mi);
        if let Some(PVal::I(m)) = node.values.get_mut(mi) {
            let name = ctx.models.get(*m).or(ctx.models.first()).map(|x| x.0.clone()).unwrap_or_else(|| "No model".into());
            egui::ComboBox::from_id_salt((id, model_p)).selected_text(name).width(150.0).show_ui(ui, |ui| {
                for (k, (n, _)) in ctx.models.iter().enumerate() {
                    changed |= ui.selectable_value(m, k, n).changed();
                }
            });
        }
        ui.label("Model");
    });
    ui.horizontal(|ui| {
        key_mark(ui, ctx, bi);
        if let Some(PVal::I(b)) = node.values.get_mut(bi) {
            let bones = ctx.models.get(cur_model).map(|x| x.1.as_slice()).unwrap_or(&[]);
            let auto = ["頭", "首", "センター", "head", "neck", "center"].iter().find(|n| bones.iter().any(|b| b == *n)).copied().unwrap_or("first bone");
            if let Some((data, mid)) = ctx.datas.get(cur_model).cloned() {
                let cur = (*b > 0 && *b - 1 < data.bones.len()).then(|| *b - 1);
                let pid = egui::Id::NULL.with((bone_p, id));
                if let Some(c) = crate::ui::theme::bone_picker(ui, pid, &data, mid, cur, Some(&format!("Auto ({auto})")), 190.0, &mut ctx.bone_pick) {
                    *b = c.map_or(0, |k| k + 1);
                    changed = true;
                }
            }
        }
        ui.label("Bone");
    });
    changed
}

/// Particles: its settings, and with "Emit from: A bone" which model's bone.
fn particle_params(ui: &mut egui::Ui, node: &mut Node, fixes: &mut Vec<crate::app::ValueFix>, ctx: &mut NodeCtx) -> bool {
    let mut changed = false;
    for (pi, p) in node.kind.info().params.iter().enumerate() {
        if !p.quality && !matches!(p.name, "Follow model" | "Follow bone") {
            changed |= param_row(ui, node, pi, fixes, ctx);
        }
    }
    if node.i("Emit from") == 1 {
        if ctx.models.is_empty() {
            theme::hint(ui, "Load a model to let particles come from one of its bones");
        } else {
            changed |= model_bone_rows(ui, node, "Follow model", "Follow bone", ctx);
            theme::hint(ui, "Area and Height are the size of the box round the bone the particles start in");
        }
    }
    changed
}

/// Depth of Field, laid out by what it does: what stays sharp, then the lens.
fn dof_params(ui: &mut egui::Ui, node: &mut Node, fixes: &mut Vec<crate::app::ValueFix>, ctx: &mut NodeCtx) -> bool {
    let mut changed = false;
    let id = node.id;
    let mode_i = pidx(node, "Focus on");
    ui.horizontal(|ui| {
        key_mark(ui, ctx, mode_i);
        if let Some(PVal::I(m)) = node.values.get_mut(mode_i) {
            egui::ComboBox::from_id_salt((id, "focus_on")).selected_text(crate::effects::FOCUS_MODES.get(*m).copied().unwrap_or("?")).show_ui(ui, |ui| {
                for (k, o) in crate::effects::FOCUS_MODES.iter().enumerate() {
                    changed |= ui.selectable_value(m, k, *o).changed();
                }
            });
        }
        ui.label("Focus on").on_hover_text("What stays sharp: a bone of a model, the camera's target point, or a fixed distance");
        if crate::ui::icons::icon_button(ui, crate::ui::icons::EYEDROPPER, "Pick in view: click a point to focus there (sets a fixed distance)", false).clicked() {
            ctx.pick = true;
        }
    });
    if node.i("Focus on") == 0 {
        changed |= model_bone_rows(ui, node, "Focus model", "Focus bone", ctx);
    }
    if node.i("Focus on") == 2 {
        changed |= param_row(ui, node, pidx(node, "Focus distance"), fixes, ctx);
    }
    changed |= param_row(ui, node, pidx(node, "Focus offset"), fixes, ctx);
    changed |= param_row(ui, node, pidx(node, "Sharp zone"), fixes, ctx);
    changed |= param_row(ui, node, pidx(node, "Focus pull"), fixes, ctx);
    changed |= param_row(ui, node, pidx(node, "F-stop"), fixes, ctx);
    ui.horizontal(|ui| {
        changed |= param_row(ui, node, pidx(node, "Lens"), fixes, ctx);
        if node.i("Lens") == 0 {
            ui.label(RichText::new(format!("≈ {:.0} mm", crate::focus::focal_from_fov(ctx.fov))).size(11.0).color(theme::TEXT_DIM)).on_hover_text("Focal length from the camera's field of view (24 mm sensor)");
        }
    });
    if node.i("Lens") == 1 {
        changed |= param_row(ui, node, pidx(node, "Lens (mm)"), fixes, ctx);
    }
    for name in ["Bokeh shape", "Bokeh brightness", "Max blur", "Show focus"] {
        changed |= param_row(ui, node, pidx(node, name), fixes, ctx);
    }
    changed
}

/// Sliders, colours, choices and toggles for one effect. Returns true when something changed.
pub fn node_params(ui: &mut egui::Ui, node: &mut Node, fixes: &mut Vec<crate::app::ValueFix>, ctx: &mut NodeCtx) -> bool {
    node.upgrade();
    let mut changed = node_settings(ui, node, fixes, ctx);
    if node.kind.is_picture_effect() {
        changed |= apply_to_rows(ui, node, ctx);
    }
    changed
}

/// "Apply to" for a picture effect: the whole picture, only some models, or all but some.
fn apply_to_rows(ui: &mut egui::Ui, node: &mut Node, ctx: &NodeCtx) -> bool {
    use crate::effects::ApplyTo;
    let mut changed = false;
    let a = &mut node.apply;
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt((node.id, "apply_to")).selected_text(ApplyTo::LABELS[a.mode.min(2)]).width(150.0).show_ui(ui, |ui| {
            for (i, l) in ApplyTo::LABELS.iter().enumerate() {
                changed |= ui.selectable_value(&mut a.mode, i, *l).changed();
            }
        });
        ui.label("Apply to");
    })
    .response
    .on_hover_text("Which part of the picture this effect changes: everything, only the models you tick (e.g. glow on the singer only), or everything except them (e.g. blur the stage, keep the dancers sharp)");
    if a.mode != 0 {
        if ctx.models.is_empty() {
            ui.label(RichText::new("No model in the scene").color(theme::TEXT_DIM));
        }
        ui.horizontal_wrapped(|ui| {
            for (name, _) in &ctx.models {
                let mut on = a.models.iter().any(|m| m == name);
                if ui.checkbox(&mut on, name).changed() {
                    if on {
                        a.models.push(name.clone());
                    } else {
                        a.models.retain(|m| m != name);
                    }
                    changed = true;
                }
            }
        });
        if a.mode == 1 && a.models.is_empty() {
            theme::hint(ui, "Tick a model: with none ticked this effect changes nothing.");
        }
    }
    changed
}

fn node_settings(ui: &mut egui::Ui, node: &mut Node, fixes: &mut Vec<crate::app::ValueFix>, ctx: &mut NodeCtx) -> bool {
    let mut changed = false;
    if node.kind == NodeKind::DepthOfField {
        changed |= dof_params(ui, node, fixes, ctx);
    } else if node.kind == NodeKind::Particles {
        changed |= particle_params(ui, node, fixes, ctx);
    } else {
        let info = node.kind.info();
        for (pi, p) in info.params.iter().enumerate() {
            if !p.quality {
                changed |= param_row(ui, node, pi, fixes, ctx);
            }
        }
        if info.params.is_empty() {
            ui.label(RichText::new("No settings.").color(theme::TEXT_DIM));
        }
    }
    changed | quality_box(ui, node, fixes, ctx)
}

/// A heavy effect's Quality box: its level (Overall / Low…Ultra / Custom), what that gives in
/// the view and in renders, and with Custom its own numbers.
fn quality_box(ui: &mut egui::Ui, node: &mut Node, fixes: &mut Vec<crate::app::ValueFix>, ctx: &mut NodeCtx) -> bool {
    let info = node.kind.info();
    let Some(first) = info.params.iter().position(|p| p.quality) else { return false };
    let mut changed = false;
    let mode = node.i("Quality");
    let head = format!("Quality · {}", crate::quality::MODES.get(mode).copied().unwrap_or("?"));
    egui::CollapsingHeader::new(RichText::new(head).size(theme::TEXT_SM)).id_salt(("fx_quality", node.id)).default_open(mode != 0).show(ui, |ui| {
        changed |= param_row(ui, node, first, fixes, ctx);
        if node.i("Quality") == 5 {
            // the box's own numbers (settings added after it are drawn with the others)
            for pi in (first + 1..info.params.len()).filter(|&pi| info.params[pi].quality) {
                changed |= param_row(ui, node, pi, fixes, ctx);
            }
        }
        let (v, r) = (crate::quality::node_summary(node, ctx.view_quality), crate::quality::node_summary(node, ctx.render_quality));
        let line = if v == r { format!("View and render: {v}") } else { format!("View: {v} · Render: {r}") };
        ui.label(RichText::new(line).size(theme::TEXT_SM).color(theme::TEXT_DIM));
    });
    changed
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum SceneLook {
    Classic,
    Polished,
    Bright,
    Realistic,
}

fn scene_look_of(g: &crate::effects::EffectGraph) -> SceneLook {
    if g.fx_of(NodeKind::RayLighting).is_some() {
        return SceneLook::Realistic;
    }
    match g.fx_of(NodeKind::ShadingStyle).map(|n| n.i("Style")) {
        Some(1) => SceneLook::Polished,
        Some(3) => SceneLook::Bright,
        Some(2) => SceneLook::Realistic,
        _ => SceneLook::Classic,
    }
}

/// The lighting style's name, as its button says (for the Undo history).
pub fn lighting_style_name(g: &crate::effects::EffectGraph) -> &'static str {
    match scene_look_of(g) {
        SceneLook::Classic => "Classic toon",
        SceneLook::Polished => "Polished toon",
        SceneLook::Bright => "Bright anime",
        SceneLook::Realistic => "Realistic",
    }
}

impl App {
    pub fn effects_ws(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        use crate::app::FxTab;
        if !self.fx_simple {
            self.fx_simple = true;
        }
        egui::Panel::left("fx_side").resizable(true).default_size(360.0).size_range(290.0..=560.0).show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                for (t, icon, l, tip) in [
                    (FxTab::Materials, crate::ui::icons::WS_COLOR, "Materials", "Lighting style and sky, then what each part of a model is made of · extra lights are in the Scene list (Animation page)"),
                    (FxTab::Stage, crate::ui::icons::WS_EFFECTS, "Stage", "Particles, beams, water, mirror floor"),
                    (FxTab::Screen, crate::ui::icons::CAMERA, "Camera & Screen", "Depth of field, bloom, colour and other effects on the picture"),
                ] {
                    let sel = self.fx_tab == t;
                    let col = if sel { Color32::WHITE } else { theme::TEXT_DIM };
                    let b = egui::Button::new((crate::ui::icons::img(icon, 14.0, col), RichText::new(l).size(12.5).color(col)))
                        .fill(if sel { theme::ACCENT.linear_multiply(0.4) } else { theme::BG2 });
                    if ui.add(b).on_hover_text(tip).clicked() {
                        self.fx_tab = t;
                    }
                }
            });
            ui.separator();
            egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| match self.fx_tab {
                FxTab::Materials => {
                    self.lighting_style(ui);
                    self.materials_list(ui, frame);
                }
                FxTab::Stage => {
                    self.lighting_group(ui);
                    self.fx_section(ui, FxTab::Stage);
                }
                FxTab::Screen => self.fx_section(ui, FxTab::Screen),
            });
        });
        if self.fx_tab == FxTab::Materials {
            egui::Panel::right("mat_editor").resizable(true).default_size(340.0).size_range(280.0..=520.0).show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| self.material_editor(ui));
            });
            if self.mat_nodes_open && self.mat_sel.is_some() {
                egui::Panel::bottom("mat_nodes").resizable(true).default_size(330.0).size_range(180.0..=800.0).frame(egui::Frame::new().fill(theme::BG0)).show(ui, |ui| {
                    self.mat_node_canvas(ui);
                });
            }
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::BG0)).show(ui, |ui| {
            let rect = ui.max_rect();
            let bar = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), 30.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(bar.shrink2(egui::vec2(8.0, 3.0))), |ui| {
                ui.horizontal_centered(|ui| self.fx_view_switch(ui));
            });
            let vr = egui::Rect::from_min_max(rect.min + egui::vec2(0.0, 30.0), rect.max);
            self.viewport(ui, frame, vr, false);
        });
    }

    pub fn fx_view_switch(&mut self, ui: &mut egui::Ui) {
        ui.selectable_value(&mut self.fx_simple, true, "Simple panels");
        if ui.button((crate::ui::icons::img(crate::ui::icons::WS_GRAPH, 14.0, ui.visuals().text_color()), "Project graph")).on_hover_text("See and edit the whole project as nodes · F5").clicked() {
            self.ws = crate::app::Workspace::Graph;
            self.fx_simple = true;
        }
        ui.separator();
        ui.label(RichText::new(format!("Look: {}", self.graph.preset_name)).size(11.5).color(theme::TEXT_DIM));
    }

    pub fn apply_fx_actions(&mut self, actions: Vec<FxAction>, chain: &[u32]) {
        for a in actions {
            match a {
                FxAction::Remove(id) => {
                    self.graph.remove(id);
                    self.graph.preset_name = "Custom".into();
                }
                FxAction::Up(i) => {
                    let mut c = chain.to_vec();
                    c.swap(i, i - 1);
                    self.graph.set_chain(&c);
                    self.nodes.fit_pending = true;
                }
                FxAction::Down(i) => {
                    let mut c = chain.to_vec();
                    c.swap(i, i + 1);
                    self.graph.set_chain(&c);
                    self.nodes.fit_pending = true;
                }
                FxAction::Edited => {
                    self.graph.preset_name = format!("{} (edited)", self.graph.preset_name.trim_end_matches(" (edited)"));
                }
            }
        }
    }

    /// The scene-wide lighting style buttons and their fine-tuning rows (on top of the
    /// Materials tab).
    pub fn lighting_style(&mut self, ui: &mut egui::Ui) {
        theme::section(ui, "Lighting style");
        let cur = self.scene_look();
        ui.horizontal_wrapped(|ui| {
            for (l, name, tip) in [
                (SceneLook::Classic, "Classic toon", "Flat toon shading with outlines"),
                (SceneLook::Polished, "Polished toon", "Smooth anime shading with rim light"),
                (SceneLook::Bright, "Bright anime", "High-key, lifted shadows"),
                (SceneLook::Realistic, "Realistic", "Ray Lighting: physically based light and materials"),
            ] {
                if ui.selectable_label(cur == l, name).on_hover_text(tip).clicked() && cur != l {
                    self.set_scene_look(l);
                }
            }
        });
        let shading: Vec<u32> = self
            .graph
            .fx_ids()
            .into_iter()
            .filter(|id| matches!(self.graph.node(*id).map(|n| n.kind), Some(NodeKind::ShadingStyle) | Some(NodeKind::RayLighting) | Some(NodeKind::Sky)))
            .collect();
        let mut actions = Vec::new();
        for id in &shading {
            if let Some(a) = self.fx_row(ui, *id, None) {
                actions.push(a);
            }
            ui.add_space(2.0);
        }
        if self.graph.fx_of(NodeKind::Sky).is_none() && ui.button((crate::ui::icons::img(crate::ui::icons::PLUS, 14.0, ui.visuals().text_color()), "Sky gradient (background and sky light colour)")).clicked() {
            self.graph.append_before_output(NodeKind::Sky);
        }
        self.apply_fx_actions(actions, &[]);
    }

    /// Effects → Stage → Lighting: the sun, sky light, shadows and Ambient Occlusion in one place.
    /// Rows of the settings that already exist (Ray Lighting's, the Shadow quality box, the
    /// Ambient Occlusion effect's): no second set of values.
    fn lighting_group(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new(RichText::new("Lighting").strong()).id_salt("fx_lighting").default_open(true).show(ui, |ui| {
            let mut edited = false;
            let head = |ui: &mut egui::Ui, t: &str| ui.label(RichText::new(t).size(theme::TEXT_SM).strong().color(theme::TEXT_DIM));
            match self.graph.fx_of(NodeKind::RayLighting).map(|n| n.id) {
                Some(id) => {
                    head(ui, "Sun");
                    let by_height = self.graph.node(id).is_some_and(|n| n.i("Sun mode") == 1);
                    edited |= self.lighting_rows(ui, id, if by_height { &["Sun mode", "Sun strength", "Haze"] } else { &["Sun mode", "Sun strength"] });
                    head(ui, "Sky");
                    edited |= self.lighting_rows(ui, id, &["Sky light", "Sky light in shade"]);
                    egui::CollapsingHeader::new(RichText::new("Advanced").size(theme::TEXT_SM)).id_salt("fx_lighting_sky_adv").show(ui, |ui| {
                        edited |= self.lighting_rows(ui, id, &["Sky diffuse", "Sky reflection"]);
                    });
                    head(ui, "Shadows");
                    edited |= self.lighting_rows(ui, id, &["Shadow strength", "Shadow colour"]);
                }
                None => {
                    theme::hint(ui, "Sun, sky light and shadow strength / colour work with the Realistic lighting style");
                    if ui.button("Use Realistic lighting").on_hover_text("Ray Lighting: physically based light and materials (Materials tab → Lighting style)").clicked() {
                        self.set_scene_look(SceneLook::Realistic);
                    }
                    head(ui, "Shadows");
                }
            }
            self.shadow_quality_box(ui, "fx_stage");
            head(ui, "Ambient Occlusion");
            // the first Ambient Occlusion in the screen effects (on or off)
            let ao_of = |g: &crate::effects::EffectGraph| g.chain_ids().into_iter().find_map(|id| g.node(id).filter(|n| n.kind == NodeKind::Ssao).map(|n| (n.id, n.enabled)));
            let ao = ao_of(&self.graph);
            let mut on = ao.is_some_and(|a| a.1);
            if ui.checkbox(&mut on, "Contact shadows in creases").on_hover_text(theme::one_line(NodeKind::Ssao.info().about)).changed() {
                match ao {
                    Some((id, _)) => {
                        if let Some(n) = self.graph.node_mut(id) {
                            n.enabled = on;
                        }
                    }
                    None => {
                        // first in the screen effects, as in every preset (it reads the scene's light)
                        let id = self.graph.append_before_output(NodeKind::Ssao);
                        let mut chain = self.graph.chain_ids();
                        if let Some(i) = chain.iter().position(|c| *c == id) {
                            chain.remove(i);
                            chain.insert(0, id);
                            self.graph.set_chain(&chain);
                        }
                    }
                }
                self.graph.preset_name = "Custom".into();
            }
            if let Some((id, true)) = ao_of(&self.graph) {
                edited |= self.lighting_rows(ui, id, &["AO affects", "Radius", "Strength"]);
                egui::CollapsingHeader::new(RichText::new("Advanced").size(theme::TEXT_SM)).id_salt("fx_lighting_ao_adv").show(ui, |ui| {
                    edited |= self.lighting_rows(ui, id, &["Distance fade", "Max darkness"]);
                });
                let mut fixes = Vec::new();
                let mut nctx = self.node_ctx_keyed(id);
                if let Some(n) = self.graph.node_mut(id) {
                    edited |= quality_box(ui, n, &mut fixes, &mut nctx);
                }
                self.apply_key_clicks(&mut nctx, id);
                if !fixes.is_empty() {
                    self.apply_value_fixes(fixes);
                    edited = true;
                }
            }
            if edited {
                self.apply_fx_actions(vec![FxAction::Edited], &[]);
            }
        });
        ui.add_space(4.0);
    }

    /// Rows for settings `names` of effect `id`, with their ◆ keys and double-click resets.
    pub(crate) fn lighting_rows(&mut self, ui: &mut egui::Ui, id: u32, names: &[&str]) -> bool {
        let mut fixes = Vec::new();
        let mut nctx = self.node_ctx_keyed(id);
        let Some(node) = self.graph.node_mut(id) else { return false };
        node.upgrade();
        let mut changed = false;
        for name in names {
            changed |= param_row(ui, node, pidx(node, name), &mut fixes, &mut nctx);
        }
        self.apply_key_clicks(&mut nctx, id);
        if !fixes.is_empty() {
            self.apply_value_fixes(fixes);
            changed = true;
        }
        changed
    }

    fn scene_look(&self) -> SceneLook {
        scene_look_of(&self.graph)
    }

    pub(crate) fn set_scene_look(&mut self, look: SceneLook) {
        let g = &mut self.graph;
        let ray_ids: Vec<u32> = g.nodes.iter().filter(|n| n.kind == NodeKind::RayLighting).map(|n| n.id).collect();
        if look == SceneLook::Realistic {
            if ray_ids.is_empty() {
                g.append_before_output(NodeKind::RayLighting);
            }
            for n in g.nodes.iter_mut().filter(|n| n.kind == NodeKind::RayLighting) {
                n.enabled = true;
            }
        } else {
            for id in ray_ids {
                g.remove(id);
            }
            let style = match look {
                SceneLook::Polished => 1,
                SceneLook::Bright => 3,
                _ => 0,
            };
            let sid = match g.fx_ids().into_iter().find(|id| g.node(*id).map(|n| n.kind) == Some(NodeKind::ShadingStyle)) {
                Some(id) => id,
                None => g.append_before_output(NodeKind::ShadingStyle),
            };
            if let Some(n) = g.node_mut(sid) {
                n.enabled = true;
                n.set("Style", PVal::I(style));
            }
        }
        g.preset_name = "Custom".into();
    }

    /// An effect row's heaviness: light / medium / heavy, the GPU time measured in the view (None:
    /// not measured, an estimate), and a tip. None when switched off. Information to look at,
    /// not a warning.
    pub fn fx_cost(&self, id: u32) -> Option<(crate::render::timing::Cost, Option<f32>, String)> {
        use crate::render::timing::{Cost, Part};
        let node = self.graph.node(id).filter(|n| n.enabled)?;
        let measured = self.renderer.as_ref().and_then(|r| {
            let t = r.timer.ms(Part::Node(id))?;
            // a mirror floor or water also draws the models again for the reflection
            let refl = if matches!(node.kind, NodeKind::MirrorFloor | NodeKind::Water) { r.timer.ms(Part::Reflection).unwrap_or(0.0) } else { 0.0 };
            Some(t + refl)
        });
        Some(match measured {
            Some(t) => {
                let fps = self.scene.fps.max(1.0);
                let c = Cost::of_ms(t);
                (c, Some(t), format!("{}: {t:.2} ms of graphics card time each frame in the view (at {fps:.0} fps a frame has {:.1} ms for everything) · information only: lower its Quality if the view gets slow", cap(c.label()), 1000.0 / fps))
            }
            None => {
                let c = crate::quality::estimate(node, self.view_level().0);
                (c, None, format!("{} (estimated from what the effect does and its quality level; measured once it is drawn in the view)", cap(c.label())))
            }
        })
    }

    fn fx_row(&mut self, ui: &mut egui::Ui, id: u32, pos: Option<(usize, usize)>) -> Option<FxAction> {
        let cost = self.fx_cost(id);
        let mut action = None;
        let mut fixes: Vec<crate::app::ValueFix> = Vec::new();
        let mut nctx = self.node_ctx_keyed(id);
        let Some(node) = self.graph.node_mut(id) else { return None };
        let info = node.kind.info();
        let open_id = ui.make_persistent_id(("fxrow", id));
        let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), open_id, false);
        if let Some(i) = self.fx_unfold.iter().position(|u| *u == id) {
            self.fx_unfold.swap_remove(i);
            state.set_open(true);
        }
        let Some(node) = self.graph.node_mut(id) else { return None };
        egui::Frame::new()
            .fill(if node.enabled { theme::BG2 } else { theme::BG1 })
            .stroke(egui::Stroke::new(1.0, theme::BG3))
            .corner_radius(egui::CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(6, 4))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let open = state.is_open();
                    if crate::ui::icons::icon_button(ui, if open { crate::ui::icons::CHEVRON_DOWN } else { crate::ui::icons::CHEVRON_RIGHT }, if open { "Fold" } else { "Unfold" }, false).clicked() {
                        state.toggle(ui);
                    }
                    ui.checkbox(&mut node.enabled, "");
                    let title = RichText::new(info.title).strong().color(if node.enabled { Color32::WHITE } else { theme::TEXT_DIM });
                    // the name gives way (…) to the buttons and the heaviness label on the right
                    let room = (ui.available_width() - 172.0).max(40.0);
                    let name = ui.allocate_ui(egui::vec2(room, 18.0), |ui| ui.add(egui::Label::new(title).truncate().sense(egui::Sense::click()))).inner;
                    if name.on_hover_text(theme::one_line(info.about)).clicked() {
                        state.toggle(ui);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if crate::ui::icons::icon_button(ui, crate::ui::icons::CLOSE, "Remove this effect", false).clicked() {
                            action = Some(FxAction::Remove(id));
                        }
                        if let Some((i, n)) = pos {
                            if ui.add_enabled(i + 1 < n, egui::Button::new("▼").small()).on_hover_text("Later in the chain").clicked() {
                                action = Some(FxAction::Down(i));
                            }
                            if ui.add_enabled(i > 0, egui::Button::new("▲").small()).on_hover_text("Earlier in the chain").clicked() {
                                action = Some(FxAction::Up(i));
                            }
                        }
                        if let Some((c, ms, tip)) = &cost {
                            let ui_ms = |ui: &mut egui::Ui, t: f32| {
                                let s = if t < 0.1 { "<0.1 ms".to_string() } else { format!("{t:.1} ms") };
                                ui.label(RichText::new(s).size(theme::TEXT_SM).color(theme::TEXT_DIM).monospace())
                            };
                            let r = ms.map(|t| ui_ms(ui, t));
                            let b = cost_bars(ui, *c, ms.is_some());
                            let r = match r {
                                Some(r) => r.union(b),
                                None => b,
                            };
                            r.on_hover_text(tip.as_str());
                        }
                    });
                });
                state.show_body_unindented(ui, |ui| {
                    theme::hint(ui, info.about);
                    if node_params(ui, node, &mut fixes, &mut nctx) && action.is_none() {
                        action = Some(FxAction::Edited);
                    }
                });
            });
        state.store(ui.ctx());
        self.after_node_params(&nctx, id);
        self.apply_key_clicks(&mut nctx, id);
        if !fixes.is_empty() {
            self.apply_value_fixes(fixes);
            action = action.or(Some(FxAction::Edited));
        }
        action
    }

    /// Stage effects or the screen-effect chain, with add menus and presets.
    pub fn fx_section(&mut self, ui: &mut egui::Ui, tab: crate::app::FxTab) {
        use crate::app::FxTab;
        let stage_kinds = [NodeKind::Particles, NodeKind::LightBeams, NodeKind::Water, NodeKind::MirrorFloor];
        let mut actions = Vec::new();
        let chain = self.graph.chain_ids();
        if tab == FxTab::Stage {
            theme::section(ui, "Stage & atmosphere");
            ui.horizontal_wrapped(|ui| {
                for k in stage_kinds {
                    let info = k.info();
                    if ui.button((crate::ui::icons::img(crate::ui::icons::PLUS, 14.0, ui.visuals().text_color()), info.title)).on_hover_text(theme::one_line(info.about)).clicked() {
                        self.graph.append_before_output(k);
                        self.graph.preset_name = "Custom".into();
                    }
                }
            });
            let fx: Vec<u32> = self
                .graph
                .fx_ids()
                .into_iter()
                .filter(|id| !matches!(self.graph.node(*id).map(|n| n.kind), Some(NodeKind::ShadingStyle) | Some(NodeKind::RayLighting) | Some(NodeKind::Sky)))
                .collect();
            if fx.is_empty() {
                ui.label(RichText::new("Nothing on stage yet · add an effect above").size(11.0).color(theme::TEXT_DIM));
            }
            for id in &fx {
                if let Some(a) = self.fx_row(ui, *id, None) {
                    actions.push(a);
                }
                ui.add_space(2.0);
            }
        } else {
            theme::section_tip(ui, "Camera & screen effects (top runs first)", "Built-in GPU effects (MME effect files are not supported)");
            ui.horizontal(|ui| {
                ui.menu_button((crate::ui::icons::img(crate::ui::icons::PLUS, 14.0, ui.visuals().text_color()), "Add effect"), |ui| {
                    let mut cats: Vec<&str> = Vec::new();
                    for k in NodeKind::ALL.iter().filter(|k| k.info().output == Some(Socket::Image) && **k != NodeKind::SceneRender) {
                        let c = k.info().category;
                        if !cats.contains(&c) {
                            cats.push(c);
                        }
                    }
                    for c in cats {
                        ui.menu_button(c, |ui| {
                            for k in NodeKind::ALL.iter().filter(|k| k.info().category == c && k.info().output == Some(Socket::Image) && **k != NodeKind::SceneRender) {
                                let info = k.info();
                                if ui.button(info.title).on_hover_text(theme::one_line(info.about)).clicked() {
                                    self.graph.append_before_output(*k);
                                    self.graph.preset_name = "Custom".into();
                                    ui.close();
                                }
                            }
                        });
                    }
                });
                ui.menu_button("Presets…", |ui| {
                    let mut pick = None;
                    ui.label(RichText::new("Built-in looks (add)").strong());
                    for p in presets() {
                        if ui.button(p.name).on_hover_text(theme::one_line(p.about)).clicked() {
                            pick = Some((p.name.to_string(), false, false));
                            ui.close();
                        }
                    }
                    if !self.user_presets.screen_stacks.is_empty() {
                        ui.separator();
                        ui.label(RichText::new("My presets (add)").strong());
                        for (n, _) in &self.user_presets.screen_stacks {
                            if ui.button(n).clicked() {
                                pick = Some((n.clone(), false, true));
                                ui.close();
                            }
                        }
                    }
                    ui.separator();
                    ui.menu_button("Replace everything with…", |ui| {
                        for p in presets() {
                            if ui.button(p.name).on_hover_text(theme::one_line(p.about)).clicked() {
                                pick = Some((p.name.to_string(), true, false));
                                ui.close();
                            }
                        }
                    });
                    if let Some((n, r, user)) = pick {
                        if user {
                            if let Some((_, g)) = self.user_presets.screen_stacks.iter().find(|(x, _)| *x == n).cloned() {
                                let added = self.graph.merge_preset(&g, &n);
                                self.set_status(format!("Added your preset “{n}” ({} effects)", added.len()));
                            }
                        } else {
                            if r {
                                self.ask(
                                    "Replace all effects?",
                                    &format!("Every effect, look and stage item will be replaced by the “{n}” preset."),
                                    "Replace",
                                    crate::ui::home::ConfirmAction::ReplaceGraph(n.clone()),
                                );
                            } else {
                                self.apply_preset(&n, false);
                            }
                        }
                    }
                });
                if ui.button("Clear").on_hover_text("Remove all screen effects").clicked() && !chain.is_empty() {
                    self.ask("Clear screen effects?", &format!("All {} screen effects will be removed.", chain.len()), "Clear", crate::ui::home::ConfirmAction::ClearScreenFx);
                }
            });
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.preset_name_buf).hint_text("preset name").desired_width(150.0));
                if ui.button("💾 Save as my preset").on_hover_text("Reuse these screen effects in any project").clicked() {
                    let name = if self.preset_name_buf.trim().is_empty() { format!("My look {}", self.user_presets.screen_stacks.len() + 1) } else { self.preset_name_buf.trim().to_string() };
                    // Keep only the screen chain (scene looks belong to Lights / Stage).
                    let mut g = EffectGraph::empty();
                    let ids: Vec<u32> = chain.clone();
                    let mut new_ids = Vec::new();
                    for id in &ids {
                        if let Some(n) = self.graph.node(*id) {
                            let nid = g.add(n.kind, n.pos);
                            if let Some(x) = g.node_mut(nid) {
                                x.values = n.values.clone();
                                x.enabled = n.enabled;
                            }
                            new_ids.push(nid);
                        }
                    }
                    g.set_chain(&new_ids);
                    g.preset_name = name.clone();
                    self.user_presets.screen_stacks.retain(|(n, _)| *n != name);
                    self.user_presets.screen_stacks.push((name.clone(), g));
                    match self.user_presets.save() {
                        Ok(_) => self.set_status(format!("Saved preset “{name}” — it's available in every project")),
                        Err(e) => self.set_error(format!("Could not save preset: {e}")),
                    }
                }
            });
            if chain.is_empty() {
                ui.label(RichText::new("No screen effects yet · use Add effect").size(11.0).color(theme::TEXT_DIM));
            }
            let n = chain.len();
            for (i, id) in chain.iter().enumerate() {
                if let Some(a) = self.fx_row(ui, *id, Some((i, n))) {
                    actions.push(a);
                }
                ui.add_space(2.0);
            }
            let side = self.graph.nodes.iter().filter(|nd| nd.kind != NodeKind::SceneRender && nd.kind.info().output == Some(Socket::Image) && !chain.contains(&nd.id)).count();
            if side > 0 {
                ui.label(RichText::new(format!("{side} more on side branches · see the node graph")).size(10.5).color(theme::KEY));
            }
        }
        self.apply_fx_actions(actions, &chain);
        ui.add_space(8.0);
        if let Some(r) = self.renderer.as_ref().filter(|_| self.prefs.show_timings) {
            ui.label(RichText::new(format!("{:.2} ms per frame · {} draw calls · {} particles", r.stats.gpu_ms, r.stats.draw_calls, r.stats.particles)).size(10.5).color(theme::TEXT_DIM));
        }
    }

    /// Per-model look and per-material type, the way effects are assigned to objects.
    pub fn assign_looks(&mut self, ui: &mut egui::Ui) {
        theme::section_tip(ui, "Assign looks", "Give each model its own look");
        theme::hint(ui, "Give each model its own look. Materials say what each part is made of (used by the Realistic look).");
        let names: Vec<String> = self.scene.models.iter().filter(|m| !m.is_accessory()).map(|m| m.name().to_string()).collect();
        if names.is_empty() {
            ui.label(RichText::new("No model loaded · add one in Animation").color(theme::TEXT_DIM));
        }
        for name in &names {
            theme::card(ui, |ui| {
                ui.label(RichText::new(name).strong());
                let cur = self.graph.model_looks.get(name).copied();
                let text = cur.map(|l| l.label()).unwrap_or("Same as scene");
                egui::ComboBox::from_id_salt(("look", name)).width(200.0).selected_text(text).show_ui(ui, |ui| {
                    if ui.selectable_label(cur.is_none(), "Same as scene").clicked() {
                        self.graph.model_looks.remove(name);
                    }
                    for l in ModelLook::ALL {
                        if ui.selectable_label(cur == Some(l), l.label()).clicked() {
                            self.graph.model_looks.insert(name.clone(), l);
                        }
                    }
                });
            });
            ui.add_space(3.0);
        }
        ui.add_space(4.0);
        self.material_types(ui);
    }
}

pub enum FxAction {
    Remove(u32),
    Up(usize),
    Down(usize),
    Edited,
}

fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// Three small bars, one to three filled: light, medium, heavy (dimmer when only estimated).
pub fn cost_bars(ui: &mut egui::Ui, c: crate::render::timing::Cost, measured: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(14.0, 12.0), egui::Sense::hover());
    let n = c as usize + 1;
    let on = if measured { theme::TEXT } else { theme::TEXT_DIM };
    for i in 0..3 {
        let h = 4.0 + i as f32 * 3.5;
        let x = r.left() + 1.0 + i as f32 * 4.5;
        let bar = egui::Rect::from_min_max(egui::pos2(x, r.bottom() - h), egui::pos2(x + 3.0, r.bottom()));
        ui.painter().rect_filled(bar, 1.0, if i < n { on } else { theme::BG3 });
    }
    resp
}
