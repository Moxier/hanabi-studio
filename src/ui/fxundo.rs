//! Undo for the look: the effects (values, order, on/off, presets, lighting style, the effect
//! graph and its keys), the Color page, the materials and the Shadow quality box. They are
//! edited in many places (sliders, typed values, menus, the graph, the AI tools), so instead of
//! each edit making its own step the app compares the look with how it was last seen: a change
//! starts an undo step holding the look as it was, and the rest of the same drag joins it (like
//! `watch_edits` does for the camera and lights).

use crate::app::App;
use crate::effects::{EffectGraph, PKind, PVal, ParamSpec};
use serde_json::Value;
use std::sync::Arc;

/// What an undo step keeps of the look. Steps share one copy (`Arc`) until the look changes,
/// so 80 pose edits cost one copy, not 80.
#[derive(Clone)]
pub struct Look {
    pub graph: EffectGraph,
    pub grade: crate::grade::ColorGrade,
    pub shadow_quality: crate::quality::ShadowQuality,
    pub shadow_distance: f32,
    /// Where the nodes are on the Graph page (by item).
    pub graph_pos: std::collections::HashMap<String, [f32; 2]>,
}

impl Look {
    pub fn of(app: &App) -> Self {
        let st = &app.scene.stage;
        Self { graph: app.graph.clone(), grade: app.grade.clone(), shadow_quality: st.shadow_quality.clone(), shadow_distance: st.shadow_distance, graph_pos: app.pg.pos.clone() }
    }

    /// The same as the app's look now. Not counted: the preset's name on its own and the
    /// before/after split (view state).
    pub fn matches(&self, app: &App) -> bool {
        let (a, b) = (&self.graph, &app.graph);
        let st = &app.scene.stage;
        a.nodes == b.nodes
            && a.links == b.links
            && a.keys == b.keys
            && a.mat_fx == b.mat_fx
            && a.materials == b.materials
            && a.model_looks == b.model_looks
            && a.groups == b.groups
            && a.next_id == b.next_id
            && a.version == b.version
            && a.lights == b.lights
            && a.credit == b.credit
            && same_grade(&self.grade, &app.grade)
            && self.shadow_quality == st.shadow_quality
            && self.shadow_distance == st.shadow_distance
            && self.graph_pos == app.pg.pos
    }

    /// Put this look on the app (the before/after split stays as it is).
    pub fn put(&self, app: &mut App) {
        let split = (app.grade.split_compare, app.grade.split_pos);
        app.graph = self.graph.clone();
        app.grade = self.grade.clone();
        (app.grade.split_compare, app.grade.split_pos) = split;
        app.scene.stage.shadow_quality = self.shadow_quality.clone();
        app.scene.stage.shadow_distance = self.shadow_distance;
        app.pg.pos.clone_from(&self.graph_pos);
    }
}

fn same_grade(a: &crate::grade::ColorGrade, b: &crate::grade::ColorGrade) -> bool {
    *a == crate::grade::ColorGrade { split_compare: a.split_compare, split_pos: a.split_pos, ..b.clone() }
}

impl App {
    /// Give a look edit not recorded yet its undo step (unless an open gesture's step or the
    /// edit's own step holds it), then take the look as seen.
    pub fn record_look(&mut self) {
        if self.look_seen.matches(self) {
            return;
        }
        if !self.obj_open && self.edit_rev == self.look_rev {
            self.push_step();
            self.look_step = self.edit_rev;
        }
        self.look_seen_now();
    }

    /// The look now is the one seen; the step a look edit made is named after what changed.
    pub(crate) fn look_seen_now(&mut self) {
        let now = Arc::new(Look::of(self));
        if self.look_step == self.edit_rev {
            if let Some(s) = self.undo.last_mut() {
                s.label = label(&s.look, &now);
            }
            self.label_pending = false;
        }
        self.look_seen = now;
        self.look_rev = self.edit_rev;
    }

    /// Take the look now as seen without a step (the edit made its own, or nobody made it).
    pub(crate) fn look_sync(&mut self) {
        if !self.look_seen.matches(self) {
            self.look_seen = Arc::new(Look::of(self));
        }
        self.look_rev = self.edit_rev;
    }

    /// Values the effect keys just put on the settings aren't edits.
    pub(crate) fn look_keyed_seen(&mut self) {
        let g = &self.graph;
        let differs = |seen: &Look| g.keys.keys().any(|id| g.node(*id).map(|n| &n.values) != seen.graph.node(*id).map(|n| &n.values));
        if !differs(&self.look_seen) {
            return;
        }
        let seen = Arc::make_mut(&mut self.look_seen);
        for id in g.keys.keys() {
            if let (Some(n), Some(s)) = (g.node(*id), seen.graph.node_mut(*id)) {
                s.values.clone_from(&n.values);
            }
        }
    }

    /// A project was opened, made or recovered: what is seen starts over (no undo step for
    /// what the file brought or the upgrade of old effect settings).
    pub fn edits_restart(&mut self) {
        self.graph.upgrade();
        if crate::lightobj::take_old_lights(&mut self.scene, &mut self.graph) > 0 {
            self.scene.sync_groups();
        }
        self.look_seen = Arc::new(Look::of(self));
        self.look_rev = self.edit_rev;
        self.look_step = 0;
        self.lights_seen = self.scene.lights.clone();
        self.obj_seen = self.scene.unkeyed();
        self.obj_rev = self.edit_rev;
        self.obj_open = false;
    }
}

/// The Undo history's name for the change from `a` to `b`.
pub fn label(a: &Look, b: &Look) -> String {
    let (ga, gb) = (&a.graph, &b.graph);
    if ga.preset_name != gb.preset_name && gb.preset_name != "Custom" && !gb.preset_name.ends_with("(edited)") && (ga.nodes != gb.nodes || ga.links != gb.links) {
        return format!("Preset: {}", gb.preset_name);
    }
    let nodes = node_change(ga, gb);
    // switching one effect on or off says so, even when it changes the style
    let switched = nodes.as_deref().is_some_and(|l| l.ends_with(" on") || l.ends_with(" off"));
    let (sa, sb) = (crate::ui::fxstack::lighting_style_name(ga), crate::ui::fxstack::lighting_style_name(gb));
    if sa != sb && !switched {
        return format!("Lighting style: {sb}");
    }
    if !same_grade(&a.grade, &b.grade) {
        let mut g = b.grade.clone();
        (g.split_compare, g.split_pos) = (a.grade.split_compare, a.grade.split_pos);
        return format!("Color: {}", json_change(&a.grade, &g).unwrap_or_else(|| "settings".into()));
    }
    if a.shadow_quality != b.shadow_quality {
        return format!("Shadow quality: {}", json_change(&a.shadow_quality, &b.shadow_quality).unwrap_or_else(|| "settings".into()));
    }
    if a.shadow_distance != b.shadow_distance {
        return format!("Shadow distance {:.0} → {:.0}", a.shadow_distance, b.shadow_distance);
    }
    if let Some(l) = nodes {
        return l;
    }
    if ga.links != gb.links {
        let same_nodes = ga.nodes.len() == gb.nodes.len();
        return match ga.links.len().cmp(&gb.links.len()) {
            _ if same_nodes && ga.links.len() == gb.links.len() => "Reordered effects".into(),
            std::cmp::Ordering::Less => "Linked nodes".into(),
            _ => "Removed a link".into(),
        };
    }
    if ga.groups != gb.groups {
        return match ga.groups.len().cmp(&gb.groups.len()) {
            std::cmp::Ordering::Less => "Grouped nodes".into(),
            std::cmp::Ordering::Greater => "Ungrouped nodes".into(),
            _ => "Changed a group".into(),
        };
    }
    if let Some(l) = moved_nodes(ga, gb) {
        return l;
    }
    for name in ga.mat_fx.keys().chain(gb.mat_fx.keys()) {
        let (x, y) = (ga.mat_fx.get(name), gb.mat_fx.get(name));
        if x != y {
            let what = match (x, y) {
                (Some(x), Some(y)) => json_change(x, y).unwrap_or_else(|| "settings".into()),
                (None, _) => "own settings".into(),
                (_, None) => "back to automatic".into(),
            };
            return format!("Material {name}: {what}");
        }
    }
    for name in ga.materials.keys().chain(gb.materials.keys()) {
        if ga.materials.get(name) != gb.materials.get(name) {
            return format!("Material {name}: {}", gb.materials.get(name).map(|p| format!("{p:?}")).unwrap_or_else(|| "Auto".into()));
        }
    }
    for name in ga.model_looks.keys().chain(gb.model_looks.keys()) {
        if ga.model_looks.get(name) != gb.model_looks.get(name) {
            return format!("{name}: look {}", gb.model_looks.get(name).map(|p| format!("{p:?}")).unwrap_or_else(|| "as the scene".into()));
        }
    }
    if a.graph_pos != b.graph_pos {
        if b.graph_pos.is_empty() {
            return "Tidied the Graph page".into();
        }
        let n = b.graph_pos.iter().filter(|(k, p)| a.graph_pos.get(*k).is_some_and(|q| q != *p)).count();
        return if n > 1 { format!("Moved {n} nodes on the Graph page") } else { "Moved a node on the Graph page".into() };
    }
    if ga.keys != gb.keys {
        return "Effect keys".into();
    }
    "Effect settings".into()
}

fn node_change(ga: &EffectGraph, gb: &EffectGraph) -> Option<String> {
    let title = |n: &crate::effects::Node| n.kind.info().title;
    let added: Vec<_> = gb.nodes.iter().filter(|n| ga.node(n.id).is_none()).collect();
    let removed: Vec<_> = ga.nodes.iter().filter(|n| gb.node(n.id).is_none()).collect();
    match (added.as_slice(), removed.as_slice()) {
        ([], []) => {}
        ([n], []) => return Some(format!("Added {}", title(n))),
        ([], [n]) => return Some(format!("Removed {}", title(n))),
        _ => return Some("Changed effects".into()),
    }
    for nb in &gb.nodes {
        let Some(na) = ga.node(nb.id) else { continue };
        let t = title(nb);
        if na.enabled != nb.enabled {
            return Some(format!("{t} {}", if nb.enabled { "on" } else { "off" }));
        }
        if let Some(i) = (0..na.values.len().max(nb.values.len())).find(|&i| na.values.get(i) != nb.values.get(i)) {
            let info = nb.kind.info();
            let spec = info.params.get(i);
            let name = spec.map(|p| p.name).unwrap_or("setting");
            return Some(match (na.values.get(i), nb.values.get(i)) {
                (Some(x), Some(y)) => format!("{t}: {name} {} → {}", val(spec, x), val(spec, y)),
                _ => format!("{t}: {name}"),
            });
        }
        if na.apply != nb.apply {
            return Some(format!("{t}: which part it changes"));
        }
    }
    None
}

/// Nodes moved (after the links: reordering effects moves them too).
fn moved_nodes(ga: &EffectGraph, gb: &EffectGraph) -> Option<String> {
    let moved: Vec<_> = gb.nodes.iter().filter(|n| ga.node(n.id).is_some_and(|a| a.pos != n.pos)).collect();
    match moved.as_slice() {
        [] => None,
        [n] => Some(format!("Moved {}", n.kind.info().title)),
        _ => Some(format!("Moved {} nodes", moved.len())),
    }
}

fn val(spec: Option<&ParamSpec>, v: &PVal) -> String {
    match v {
        PVal::F(x) => format!("{x:.2}"),
        PVal::B(b) => (if *b { "on" } else { "off" }).into(),
        PVal::C(c) => format!("#{:02X}{:02X}{:02X}", (c[0].clamp(0.0, 1.0) * 255.0).round() as u8, (c[1].clamp(0.0, 1.0) * 255.0).round() as u8, (c[2].clamp(0.0, 1.0) * 255.0).round() as u8),
        PVal::I(i) => match spec.map(|p| &p.kind) {
            Some(PKind::Choice(o, _)) => o.get(*i).map(|s| s.to_string()).unwrap_or_else(|| i.to_string()),
            _ => i.to_string(),
        },
    }
}

/// "name old → new" for the first field that differs (or just its name when it isn't a
/// number, switch or word).
fn json_change(a: &impl serde::Serialize, b: &impl serde::Serialize) -> Option<String> {
    let (Ok(Value::Object(a)), Ok(Value::Object(b))) = (serde_json::to_value(a), serde_json::to_value(b)) else { return None };
    let txt = |v: &Value| match v {
        Value::Number(n) => n.as_f64().map(|f| if f.fract() == 0.0 { format!("{f}") } else { format!("{f:.2}") }),
        Value::Bool(b) => Some((if *b { "on" } else { "off" }).into()),
        Value::String(s) => Some(s.clone()),
        Value::Null => Some("none".into()),
        _ => None,
    };
    let key = a.keys().chain(b.keys()).find(|k| a.get(*k) != b.get(*k))?;
    let name = key.replace('_', " ");
    Some(match (a.get(key).and_then(txt), b.get(key).and_then(txt)) {
        (Some(x), Some(y)) => format!("{name} {x} → {y}"),
        _ => name,
    })
}
