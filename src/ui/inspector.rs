//! The right panel (inspector), laid out like a properties editor: a column of icon tabs on its
//! left edge (between the view and the panel), and the chosen tab's sections beside it. Which tabs show depends on what is
//! selected (a model's bones, a prop, the camera, the song, or nothing); each kind of selection
//! remembers its last tab, and every tab keeps its own scroll position.

use crate::app::App;
use crate::ui::modifiers_ui::ModOwner;
use crate::ui::{icons, theme};
use egui::{pos2, vec2, Color32, Rect};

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
    /// An extra light.
    Light,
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
            InspCtx::Light => "extra_light",
            InspCtx::Scene => "scene",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InspTab {
    Model,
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

const ALL_TABS: [InspTab; 15] = [InspTab::Model, InspTab::Pose, InspTab::Layers, InspTab::Modifiers, InspTab::Hands, InspTab::PoseLib, InspTab::Expressions, InspTab::Tools, InspTab::Physics, InspTab::Placement, InspTab::Camera, InspTab::Light, InspTab::Stage, InspTab::Song, InspTab::Scene];

impl InspTab {
    pub fn key(self) -> &'static str {
        match self {
            InspTab::Model => "model",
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
            InspTab::Model => "Model",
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
            InspTab::Model => "file, counts, animation (Load motion…) and model settings",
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
            InspTab::Model => icons::MODEL,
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

/// Space between the last tab and the full-height switch, at the least.
pub const FULL_TOGGLE_GAP: f32 = 12.0;

/// Where the full-height switch sits in the tab column `strip` holding `n` tabs: at the bottom,
/// but never closer to the last tab than `FULL_TOGGLE_GAP`.
pub fn full_toggle_rect(strip: Rect, n: usize) -> Rect {
    let tabs_end = strip.top() + 8.0 + n as f32 * 32.0 - 4.0;
    let top = (strip.bottom() - 8.0 - 28.0).max(tabs_end + FULL_TOGGLE_GAP);
    Rect::from_min_size(pos2(strip.left() + 2.0, top), vec2(28.0, 28.0))
}

/// The tabs a kind of selection shows, in order.
pub fn tabs_for(c: InspCtx) -> &'static [InspTab] {
    match c {
        InspCtx::Bone => &[InspTab::Model, InspTab::Pose, InspTab::Layers, InspTab::Modifiers, InspTab::Hands, InspTab::PoseLib, InspTab::Expressions, InspTab::Tools, InspTab::Physics],
        InspCtx::Accessory => &[InspTab::Placement],
        InspCtx::Camera => &[InspTab::Camera, InspTab::Light, InspTab::Stage, InspTab::Modifiers, InspTab::Tools],
        InspCtx::Song => &[InspTab::Song],
        InspCtx::Light => &[InspTab::Light],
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
        if self.sel_light.is_some() {
            return InspCtx::Light;
        }
        match self.scene.selected.filter(|&i| i < self.scene.models.len()) {
            Some(i) if self.scene.models[i].is_accessory() => InspCtx::Accessory,
            Some(_) => InspCtx::Bone,
            None => InspCtx::Scene,
        }
    }

    /// The tab a kind of selection shows (its last one, or its first; for a model, Pose).
    pub fn insp_tab(&self, c: InspCtx) -> InspTab {
        let tabs = tabs_for(c);
        let first = if tabs.contains(&InspTab::Pose) { InspTab::Pose } else { tabs[0] };
        self.insp_tabs.get(c.key()).and_then(|k| InspTab::from_key(k)).filter(|t| tabs.contains(t)).unwrap_or(first)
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
        // picking a bone while the Model tab is open shows its values (the Pose tab)
        if c == InspCtx::Bone && self.sel_bone.is_some() && self.sel_bone != self.insp_seen_bone && self.insp_tab(c) == InspTab::Model {
            self.set_insp_tab(c, InspTab::Pose);
        }
        self.insp_seen_bone = self.sel_bone;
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
        if self.insp_full_toggle(ui, strip, tabs_for(c).len()) {
            self.set_inspector_full(!self.inspector_full);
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
                theme::TEXT_HI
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

    /// The "Right panel full height" switch, pinned at the bottom of the tab column (kept a small
    /// gap below the `n` tabs when the column is short). True when clicked.
    fn insp_full_toggle(&mut self, ui: &mut egui::Ui, strip: Rect, n: usize) -> bool {
        let r = full_toggle_rect(strip, n);
        let resp = ui.interact(r, ui.scope_id().with("insp_full_height"), egui::Sense::click());
        let on = self.inspector_full;
        let p = ui.painter();
        // the gap's mark: a short line between the tabs and the switch
        let y = r.top() - FULL_TOGGLE_GAP * 0.5;
        p.line_segment([pos2(r.left() + 6.0, y), pos2(r.right() - 6.0, y)], egui::Stroke::new(1.0, theme::BG3));
        if on {
            p.rect_filled(r, theme::RADIUS, theme::ACCENT.linear_multiply(0.3));
        } else if resp.hovered() {
            p.rect_filled(r, theme::RADIUS, theme::BG3);
        }
        let col = if on {
            theme::ACCENT
        } else if resp.hovered() {
            theme::TEXT_HI
        } else {
            theme::TEXT_DIM
        };
        icons::paint(ui, icons::FULL_HEIGHT, r, 17.0, col);
        let state = if on { " (on)" } else { "" };
        resp.on_hover_text(format!("Right panel full height · {}{state}", crate::ui::anim::FULL_HEIGHT_KEY)).clicked()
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
            theme::TEXT_HI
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
            (InspCtx::Bone, InspTab::Model, Some(mi)) => self.model_tab(ui, mi),
            (InspCtx::Bone, InspTab::Pose, Some(mi)) => self.pose_tab(ui, mi),
            (InspCtx::Bone, InspTab::Modifiers, Some(mi)) => self.modifiers_section(ui, ModOwner::Model(mi)),
            (InspCtx::Bone, InspTab::Layers, Some(mi)) => self.layers_tab(ui, mi),
            (InspCtx::Bone, InspTab::Hands, Some(mi)) => self.hands_tab(ui, mi),
            (InspCtx::Bone, InspTab::PoseLib, Some(_)) => self.pose_library_section(ui),
            (InspCtx::Bone, InspTab::Expressions, Some(mi)) => self.morph_tab(ui, mi),
            (InspCtx::Bone, InspTab::Tools, Some(_)) => self.tools_panel(ui),
            (InspCtx::Bone, InspTab::Physics, Some(_)) => self.physics_tab(ui),
            (InspCtx::Accessory, _, Some(mi)) => {
                self.model_tab(ui, mi);
                self.accessory_inspector(ui, mi);
            }
            (InspCtx::Camera, InspTab::Camera, _) => self.camera_tab(ui),
            (InspCtx::Camera, InspTab::Light, _) => self.light_tab(ui),
            (InspCtx::Camera, InspTab::Stage, _) => self.stage_section(ui),
            (InspCtx::Camera, InspTab::Modifiers, _) => self.modifiers_section(ui, ModOwner::Camera),
            (InspCtx::Camera, InspTab::Tools, _) => {
                self.multiply_card(ui, true);
                self.operations_card(ui, ModOwner::Camera);
            }
            (InspCtx::Song, _, _) => self.audio_props(ui),
            (InspCtx::Light, _, _) => self.light_inspector(ui),
            _ => self.scene_tab(ui),
        });
    }

    /// Nothing selected: the stage and physics for the whole scene.
    fn scene_tab(&mut self, ui: &mut egui::Ui) {
        theme::empty_state(ui, crate::ui::icons::MODEL, "Nothing selected · pick something in the Scene list", None);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_has_a_model_tab_first_pose_stays_the_default_and_the_header_is_one_line() {
        // If this fails, the model's info block is back above every tab, the Model tab is gone
        // or not first, a model opens on it instead of Pose, or picking a bone leaves it there.
        let me = include_str!("anim.rs");
        let header = &me[me.find("pub fn model_header").unwrap()..me.find("pub fn model_tab").unwrap()];
        for gone in ["object_summary(", "load_dialog(", "Model settings", "checkbox("] {
            assert!(!header.contains(gone), "the header still has {gone}");
        }
        assert_eq!(tabs_for(InspCtx::Bone)[0], InspTab::Model);
        let ctx = egui::Context::default();
        let mut app = crate::selftest_tlperf::headless_app(&ctx);
        let mut d = crate::model::ModelData::default();
        d.bones.push(crate::model::Bone::new("センター", glam::Vec3::ZERO, -1));
        let mi = app.scene.add_model(d);
        app.scene.selected = Some(mi);
        app.sel_bone = None;
        assert_eq!(app.insp_tab(InspCtx::Bone), InspTab::Pose, "Pose is the default");
        app.set_insp_tab(InspCtx::Bone, InspTab::Model);
        let mut draw = |app: &mut App| {
            let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                egui::CentralPanel::default().show(ui, |ui| app.inspector(ui));
            });
        };
        draw(&mut app);
        assert_eq!(app.insp_tab(InspCtx::Bone), InspTab::Model, "the Model tab stays while nothing changes");
        app.sel_bone = Some(0);
        draw(&mut app);
        assert_eq!(app.insp_tab(InspCtx::Bone), InspTab::Pose, "picking a bone shows its values");
    }

    #[test]
    fn the_full_height_switch_sits_at_the_bottom_of_the_tab_column() {
        // If this fails, the full-height switch is no longer pinned at the bottom of the right
        // panel's tab column, or it runs into the tabs when the column is short.
        let strip = Rect::from_min_max(pos2(0.0, 0.0), pos2(STRIP_W, 700.0));
        let r = full_toggle_rect(strip, tabs_for(InspCtx::Bone).len());
        assert_eq!(r.bottom(), 700.0 - 8.0);
        assert!(strip.contains_rect(r));
        // a short column: the switch stays a gap below the last tab
        let short = Rect::from_min_max(pos2(0.0, 0.0), pos2(STRIP_W, 120.0));
        let n = tabs_for(InspCtx::Bone).len();
        let last_tab_bottom = 8.0 + (n - 1) as f32 * 32.0 + 28.0;
        assert!(full_toggle_rect(short, n).top() >= last_tab_bottom + FULL_TOGGLE_GAP - 0.01);
    }

    #[test]
    fn double_click_works_only_on_the_line_between_timeline_and_right_panel() {
        // If this fails, double-clicking other panel edges flips the right panel's height, or the
        // line between the timeline and the right panel stops doing it.
        use crate::ui::anim::on_timeline_panel_line as on;
        // above the timeline: the timeline's top edge, under the right panel only
        let tl = Rect::from_min_max(pos2(0.0, 600.0), pos2(1000.0, 800.0));
        let panel = Rect::from_min_max(pos2(700.0, 0.0), pos2(1000.0, 600.0));
        assert!(on(false, pos2(850.0, 601.0), tl, panel));
        assert!(!on(false, pos2(300.0, 601.0), tl, panel), "the line under the view isn't it");
        // full height: the panel's left edge, beside the timeline only
        let tl = Rect::from_min_max(pos2(0.0, 600.0), pos2(700.0, 800.0));
        let panel = Rect::from_min_max(pos2(700.0, 0.0), pos2(1000.0, 800.0));
        assert!(on(true, pos2(701.0, 700.0), tl, panel));
        assert!(!on(true, pos2(701.0, 300.0), tl, panel), "the edge beside the view isn't it");
    }

    #[test]
    fn full_height_has_its_own_free_shortcut_and_left_the_timeline_menu() {
        // If this fails, the full-height key is missing from Shortcuts & tips, is used twice, or
        // the switch is back in the timeline's ⋯ menu (or gone from View).
        let key = crate::ui::anim::FULL_HEIGHT_KEY;
        assert!(crate::app::SHORTCUTS.iter().any(|(k, what)| *k == key && what.contains("Right panel full height")));
        let app = include_str!("../app.rs");
        let handler = &app[app.find("fn handle_shortcuts").unwrap()..app.find("fn top_bar").unwrap()];
        assert_eq!(handler.matches(&format!("Key::{key} ")).count(), 1, "the key is bound more than once");
        assert!(app.contains("\"Right panel full height\""), "View menu");
        assert!(!include_str!("timeline.rs").contains("Right panel full height"));
    }
}
