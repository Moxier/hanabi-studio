//! The right panel (inspector), laid out like a properties editor: a column of icon tabs on its
//! left edge (between the view and the panel), and the chosen tab's sections beside it. Which tabs show depends on what is
//! selected (a model's bones, a prop, the camera, the song, or nothing); each kind of selection
//! remembers its last tab, and every tab keeps its own scroll position.

use crate::app::App;
use crate::ui::modifiers_ui::ModOwner;
use crate::ui::{icons, theme};
use egui::{pos2, vec2, Color32, Rect, RichText};

/// Width of the tab column.
pub const STRIP_W: f32 = 32.0;

/// What the panel is showing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InspCtx {
    /// A model (its bones and expressions).
    Bone,
    /// A prop (.x accessory).
    Accessory,
    Camera,
    Song,
    /// Nothing selected.
    Scene,
}

impl InspCtx {
    pub fn key(self) -> &'static str {
        match self {
            InspCtx::Bone => "bone",
            InspCtx::Accessory => "accessory",
            InspCtx::Camera => "camera",
            InspCtx::Song => "song",
            InspCtx::Scene => "scene",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InspTab {
    Pose,
    Layers,
    Modifiers,
    Hands,
    PoseLib,
    Expressions,
    Tools,
    Physics,
    Placement,
    Camera,
    Light,
    Stage,
    Song,
    Scene,
}

const ALL_TABS: [InspTab; 14] = [InspTab::Pose, InspTab::Layers, InspTab::Modifiers, InspTab::Hands, InspTab::PoseLib, InspTab::Expressions, InspTab::Tools, InspTab::Physics, InspTab::Placement, InspTab::Camera, InspTab::Light, InspTab::Stage, InspTab::Song, InspTab::Scene];

impl InspTab {
    pub fn key(self) -> &'static str {
        match self {
            InspTab::Pose => "pose",
            InspTab::Layers => "layers",
            InspTab::Modifiers => "modifiers",
            InspTab::Hands => "hands",
            InspTab::PoseLib => "poselib",
            InspTab::Expressions => "expressions",
            InspTab::Tools => "tools",
            InspTab::Physics => "physics",
            InspTab::Placement => "placement",
            InspTab::Camera => "camera",
            InspTab::Light => "light",
            InspTab::Stage => "stage",
            InspTab::Song => "song",
            InspTab::Scene => "scene",
        }
    }
    pub fn from_key(k: &str) -> Option<Self> {
        ALL_TABS.into_iter().find(|t| t.key() == k)
    }
    pub fn name(self) -> &'static str {
        match self {
            InspTab::Pose => "Pose",
            InspTab::Layers => "Layers",
            InspTab::Modifiers => "Modifiers",
            InspTab::Hands => "Hands",
            InspTab::PoseLib => "Pose library",
            InspTab::Expressions => "Expressions",
            InspTab::Tools => "Tools",
            InspTab::Physics => "Physics",
            InspTab::Placement => "Placement",
            InspTab::Camera => "Camera",
            InspTab::Light => "Light",
            InspTab::Stage => "Stage",
            InspTab::Song => "Song",
            InspTab::Scene => "Scene",
        }
    }
    fn what(self, c: InspCtx) -> &'static str {
        match self {
            InspTab::Tools if c == InspCtx::Camera => "bake modifiers to keys, reduce camera keys",
            InspTab::Pose => "bone values and interpolation",
            InspTab::Layers => "motion layers: order, blend, weight, mute, solo, lock",
            InspTab::Modifiers => "Smooth, Noise and other live changes",
            InspTab::Hands => "finger curl and spread, hand shapes",
            InspTab::PoseLib => "saved poses: apply, mirror, blend, save and import",
            InspTab::Expressions => "morph sliders",
            InspTab::Tools => "timing, multiply / offset, in-between, bake and reduce keys",
            InspTab::Physics => "hair, skirt and other physics parts: pick them in the view, tune chains, collisions, scene settings",
            InspTab::Placement => "where the prop sits and what it follows",
            InspTab::Camera => "camera values and interpolation",
            InspTab::Light => "light colour and direction",
            InspTab::Stage => "background and shadow range",
            InspTab::Song => "volume, start frame, replace or remove",
            InspTab::Scene => "stage and physics",
        }
    }
    fn icon(self) -> egui::ImageSource<'static> {
        match self {
            InspTab::Pose => icons::BONE,
            InspTab::Layers => icons::LAYER,
            InspTab::Modifiers => icons::MODIFIERS,
            InspTab::Hands => icons::HAND,
            InspTab::PoseLib => icons::POSELIB,
            InspTab::Expressions => icons::MORPH,
            InspTab::Tools => icons::TOOLS,
            InspTab::Physics => icons::PHYSICS,
            InspTab::Placement => icons::MOVE,
            InspTab::Camera => icons::CAMERA,
            InspTab::Light => icons::LIGHT,
            InspTab::Stage => icons::STAGE,
            InspTab::Song => icons::AUDIO,
            InspTab::Scene => icons::STAGE,
        }
    }
}

/// The tabs a kind of selection shows, in order.
pub fn tabs_for(c: InspCtx) -> &'static [InspTab] {
    match c {
        InspCtx::Bone => &[InspTab::Pose, InspTab::Layers, InspTab::Modifiers, InspTab::Hands, InspTab::PoseLib, InspTab::Expressions, InspTab::Tools, InspTab::Physics],
        InspCtx::Accessory => &[InspTab::Placement],
        InspCtx::Camera => &[InspTab::Camera, InspTab::Light, InspTab::Stage, InspTab::Modifiers, InspTab::Tools],
        InspCtx::Song => &[InspTab::Song],
        InspCtx::Scene => &[InspTab::Scene],
    }
}

impl App {
    /// What kind of thing the panel is showing now.
    pub fn insp_ctx(&self) -> InspCtx {
        if self.sel_audio && self.scene.audio.is_some() {
            return InspCtx::Song;
        }
        if self.sel_camera {
            return InspCtx::Camera;
        }
        match self.scene.selected.filter(|&i| i < self.scene.models.len()) {
            Some(i) if self.scene.models[i].is_accessory() => InspCtx::Accessory,
            Some(_) => InspCtx::Bone,
            None => InspCtx::Scene,
        }
    }

    /// The tab a kind of selection shows (its last one, or its first).
    pub fn insp_tab(&self, c: InspCtx) -> InspTab {
        let tabs = tabs_for(c);
        self.insp_tabs.get(c.key()).and_then(|k| InspTab::from_key(k)).filter(|t| tabs.contains(t)).unwrap_or(tabs[0])
    }

    pub fn set_insp_tab(&mut self, c: InspCtx, t: InspTab) {
        self.insp_tabs.insert(c.key().to_string(), t.key().to_string());
    }

    /// Ctrl+Tab / Ctrl+Shift+Tab: the next / previous tab.
    pub fn cycle_insp_tab(&mut self, back: bool) {
        let c = self.insp_ctx();
        let tabs = tabs_for(c);
        let i = tabs.iter().position(|&t| t == self.insp_tab(c)).unwrap_or(0);
        let n = tabs.len();
        let j = if back { (i + n - 1) % n } else { (i + 1) % n };
        self.set_insp_tab(c, tabs[j]);
    }

    pub fn inspector(&mut self, ui: &mut egui::Ui) {
        let c = self.insp_ctx();
        let tab = self.insp_tab(c);
        let full = ui.available_rect_before_wrap();
        // the column sits flush against the panel's left edge (over the panel's own margin);
        // the tab's sections, with their scroll bar on the right, fill the rest
        let edge = ui.clip_rect();
        let left = edge.left().max(full.left() - 12.0);
        let strip = Rect::from_min_max(pos2(left, edge.top().max(full.top() - 12.0)), pos2(left + STRIP_W, edge.bottom().min(full.bottom() + 12.0)));
        let body = Rect::from_min_max(pos2(strip.right() + 1.0 + 6.0, full.top()), full.max);
        if let Some(t) = self.insp_tab_strip(ui, strip, c, tab) {
            self.set_insp_tab(c, t);
        }
        let tab = self.insp_tab(c);
        let mut b = ui.new_child(egui::UiBuilder::new().max_rect(body).layout(egui::Layout::top_down(egui::Align::Min)).id_salt("insp_body"));
        // the tab column stays visible: nothing in the tab draws over it
        b.set_clip_rect(body.intersect(ui.clip_rect()));
        self.insp_body(&mut b, c, tab);
        // wide contents widen the panel (as before the tab column), the column staying beside them
        let need = (b.min_rect().right() - full.left()).max(full.width());
        ui.advance_cursor_after_rect(Rect::from_min_size(full.min, vec2(need, full.height())));
    }

    fn insp_tab_strip(&mut self, ui: &mut egui::Ui, strip: Rect, c: InspCtx, cur: InspTab) -> Option<InspTab> {
        let p = ui.painter().clone();
        p.rect_filled(strip, 0.0, theme::BG1);
        // 1 px divider between the column and the tab's sections
        let x = strip.right() + 0.5;
        p.line_segment([pos2(x, strip.top()), pos2(x, strip.bottom())], egui::Stroke::new(1.0, theme::BG3));
        let mut out = None;
        let tabs = tabs_for(c);
        if tabs.len() == 1 {
            // nothing to switch to: the lone icon just says what this is (the column keeps its
            // width so the layout doesn't jump)
            let t = tabs[0];
            let r = Rect::from_min_size(pos2(strip.left() + 2.0, strip.top() + 8.0), vec2(28.0, 28.0));
            let resp = ui.interact(r, ui.scope_id().with(("insp_tab", t.key())), egui::Sense::hover());
            icons::paint(ui, t.icon(), r, 17.0, theme::TEXT_DIM.linear_multiply(0.55));
            resp.on_hover_text(format!("{}: {}", t.name(), t.what(c)));
            return None;
        }
        for (i, &t) in tabs.iter().enumerate() {
            let r = Rect::from_min_size(pos2(strip.left() + 2.0, strip.top() + 8.0 + i as f32 * 32.0), vec2(28.0, 28.0));
            let resp = ui.interact(r, ui.scope_id().with(("insp_tab", t.key())), egui::Sense::click());
            let sel = t == cur;
            if sel {
                p.rect_filled(r, theme::RADIUS, theme::ACCENT.linear_multiply(0.3));
                p.rect_filled(Rect::from_min_max(pos2(strip.left(), r.top() + 4.0), pos2(strip.left() + 2.0, r.bottom() - 4.0)), 1.0, theme::ACCENT);
            } else if resp.hovered() {
                p.rect_filled(r, theme::RADIUS, theme::BG3);
            }
            let col = if sel {
                theme::ACCENT
            } else if resp.hovered() {
                Color32::WHITE
            } else {
                theme::TEXT_DIM
            };
            icons::paint(ui, t.icon(), r, 17.0, col);
            let resp = resp.on_hover_text(format!("{}: {} · Ctrl+Tab", t.name(), t.what(c)));
            if resp.clicked() {
                out = Some(t);
            }
        }
        out
    }

    /// A foldable section header in the right panel (`id` names it in ui-state.json). Returns
    /// whether the section is open. Alt+click folds or opens every section of the current tab.
    pub fn fold(&mut self, ui: &mut egui::Ui, id: &str, title: &str, note: Option<(&str, Color32)>, default_open: bool) -> bool {
        self.fold_tip(ui, id, title, note, default_open, None)
    }

    /// `fold` with a one-line description of the section on its header's tooltip.
    pub fn fold_tip(&mut self, ui: &mut egui::Ui, id: &str, title: &str, note: Option<(&str, Color32)>, default_open: bool, tip: Option<&str>) -> bool {
        let open = self.sections_open.get(id).copied().unwrap_or(default_open);
        let ids = self.fold_ids.entry(self.fold_scope.clone()).or_default();
        if !ids.iter().any(|i| i == id) {
            ids.push(id.to_string());
        }
        let r = theme::fold_header(ui, title, note, open, tip);
        self.last_fold_rect = r.rect;
        if r.clicked() {
            let to = !open;
            if ui.input(|i| i.modifiers.alt) {
                let all = self.fold_ids.get(&self.fold_scope).cloned().unwrap_or_default();
                for i in all {
                    self.sections_open.insert(i, to);
                }
                self.set_status(if to { "Opened every section in this tab" } else { "Folded every section in this tab" });
            } else {
                self.sections_open.insert(id.to_string(), to);
            }
            return to;
        }
        open
    }

    /// A section header with a reset icon at its right end: (open, reset clicked).
    pub fn fold_reset(&mut self, ui: &mut egui::Ui, id: &str, title: &str, reset_tip: &str, can_reset: bool) -> (bool, bool) {
        let open = self.fold(ui, id, title, None, true);
        let h = self.last_fold_rect;
        let r = Rect::from_center_size(pos2(h.right() - 9.0, h.center().y), vec2(18.0, 18.0));
        let resp = ui.interact(r, ui.make_persistent_id(("fold_reset", id)), if can_reset { egui::Sense::click() } else { egui::Sense::hover() });
        let col = if !can_reset {
            theme::TEXT_DIM.linear_multiply(0.4)
        } else if resp.hovered() {
            Color32::WHITE
        } else {
            theme::TEXT_DIM
        };
        icons::paint(ui, icons::RESET, r, 12.0, col);
        let resp = resp.on_hover_text(if can_reset { reset_tip.to_string() } else { "Already at the defaults".to_string() });
        (open, can_reset && resp.clicked())
    }

    /// The tab's contents, each tab with its own scroll position.
    fn insp_body(&mut self, ui: &mut egui::Ui, c: InspCtx, tab: InspTab) {
        self.fold_scope = format!("{}.{}", c.key(), tab.key());
        let mi = self.scene.selected.filter(|&i| i < self.scene.models.len());
        if let (Some(mi), InspCtx::Bone | InspCtx::Accessory) = (mi, c) {
            self.model_header(ui, mi);
        }
        if c == InspCtx::Camera {
            self.camera_header(ui);
        }
        egui::ScrollArea::vertical().id_salt(("insp", c.key(), tab.key())).auto_shrink([false, false]).show(ui, |ui| match (c, tab, mi) {
            (InspCtx::Bone, InspTab::Pose, Some(mi)) => self.pose_tab(ui, mi),
            (InspCtx::Bone, InspTab::Modifiers, Some(mi)) => self.modifiers_section(ui, ModOwner::Model(mi)),
            (InspCtx::Bone, InspTab::Layers, Some(mi)) => self.layers_tab(ui, mi),
            (InspCtx::Bone, InspTab::Hands, Some(mi)) => self.hands_tab(ui, mi),
            (InspCtx::Bone, InspTab::PoseLib, Some(_)) => self.pose_library_section(ui),
            (InspCtx::Bone, InspTab::Expressions, Some(mi)) => self.morph_tab(ui, mi),
            (InspCtx::Bone, InspTab::Tools, Some(_)) => self.tools_panel(ui),
            (InspCtx::Bone, InspTab::Physics, Some(_)) => self.physics_tab(ui),
            (InspCtx::Accessory, _, Some(mi)) => self.accessory_inspector(ui, mi),
            (InspCtx::Camera, InspTab::Camera, _) => self.camera_tab(ui),
            (InspCtx::Camera, InspTab::Light, _) => self.light_tab(ui),
            (InspCtx::Camera, InspTab::Stage, _) => self.stage_section(ui),
            (InspCtx::Camera, InspTab::Modifiers, _) => self.modifiers_section(ui, ModOwner::Camera),
            (InspCtx::Camera, InspTab::Tools, _) => self.operations_card(ui, ModOwner::Camera),
            (InspCtx::Song, _, _) => self.audio_props(ui),
            _ => self.scene_tab(ui),
        });
    }

    /// Nothing selected: the stage and physics for the whole scene.
    fn scene_tab(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.label(RichText::new("Nothing selected · pick something in the Scene list").size(11.0).color(theme::TEXT_DIM));
        self.stage_section(ui);
        if !self.fold(ui, "scene.physics", "Physics", None, true) {
            return;
        }
        theme::card(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut on = self.scene.stage.physics;
            if ui.checkbox(&mut on, "Physics on").on_hover_text("Hair, skirts and other rigid-body parts move by themselves").changed() {
                self.scene.stage.physics = on;
                self.scene.force_reset_physics();
                self.set_status(if on { "Physics on" } else { "Physics off" });
            }
        });
    }
}
