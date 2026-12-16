//! Parameter Registry: every setting of an effect node, a material, a material-graph node and an
//! extra light, each with a permanent ID, its type, its range and its default.
//!
//! The ID is what keyframes, the Basic panels and saved files will refer to, so an ID never
//! changes and is never reused once released, even when the label people see is renamed. The
//! full list is frozen in `params_ids.txt` (a test compares it): adding a setting means adding
//! its ID there; renaming or removing one is not allowed.
//!
//! IDs look like `fx.bloom.threshold`, `mat.rough`, `matnode.noise.scale`, `light.intensity`.

// The lookups are used by the keyframe and Basic-panel work of the next phases.
#![allow(dead_code)]

use crate::effects::{MatPreset, ModelLook, NodeKind, PKind};
use crate::material::{LightKind, MatNodeKind, Special};

/// What kind of value a setting holds, with its range.
#[derive(Clone, Debug, PartialEq)]
pub enum ParamType {
    /// A number between `min` and `max`.
    Float { min: f32, max: f32 },
    /// A whole number between `min` and `max`.
    Int { min: u32, max: u32 },
    /// An RGB colour (0–1 per channel; brighter than 1 allowed for light).
    Colour,
    /// Three numbers (a place or a direction).
    Vector,
    /// One of these options, stored as its position in the list.
    Choice(Vec<&'static str>),
    /// One item the scene provides (a model, a bone…), stored as its position in that list.
    Pick,
    /// On or off.
    Toggle,
    /// A picture file (or none).
    File,
}

/// A setting's default value.
#[derive(Clone, Debug, PartialEq)]
pub enum ParamValue {
    Float(f32),
    Int(u32),
    Colour([f32; 3]),
    Vector([f32; 3]),
    Choice(usize),
    Toggle(bool),
    File(Option<String>),
}

/// What a setting belongs to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Owner {
    /// A node of the effect graph (one value per node).
    Effect(NodeKind),
    /// A material's settings (one value per material).
    Material,
    /// The look chosen for one model.
    Model,
    /// A node of a material's own graph.
    MaterialNode(MatNodeKind),
    /// An extra light.
    Light,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParamDef {
    /// Permanent ID (see the module notes).
    pub id: String,
    /// The name people see (may change; the ID doesn't).
    pub label: &'static str,
    pub ty: ParamType,
    pub default: ParamValue,
    pub owner: Owner,
    /// For a material or light setting: the name of the saved field that holds it. For an effect
    /// setting: its place in the node's value list. For a material-graph node: its slot.
    pub slot: Slot,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slot {
    /// The value's position in an effect node's `values`.
    Index(usize),
    /// The field name in the saved material, light or model settings.
    Field(&'static str),
    /// A material-graph node's number `f[i]`.
    Number(usize),
    /// A material-graph node's colour (`f[0..3]`).
    Colour,
    /// A material-graph node's picture file (`path`).
    Path,
}

impl NodeKind {
    /// Permanent key of this node kind, used in its settings' IDs (`fx.<key>.<setting>`).
    pub fn key(self) -> &'static str {
        use NodeKind::*;
        match self {
            SceneRender => "scene_render",
            Output => "output",
            Bloom => "bloom",
            Tonemap => "tonemap",
            Vignette => "vignette",
            ChromaticAberration => "chromatic_aberration",
            FilmGrain => "film_grain",
            Sharpen => "sharpen",
            Fxaa => "fxaa",
            DepthOfField => "depth_of_field",
            Ssao => "ssao",
            LightShafts => "light_shafts",
            Fog => "fog",
            Outline => "outline",
            Letterbox => "letterbox",
            Posterize => "posterize",
            Mix => "mix",
            ShadingStyle => "shading_style",
            Particles => "particles",
            LightBeams => "light_beams",
            Water => "water",
            Sky => "sky",
            MirrorFloor => "mirror_floor",
            RayLighting => "ray_lighting",
            ScreenReflections => "screen_reflections",
            AutoExposure => "auto_exposure",
            MotionBlur => "motion_blur",
        }
    }
}

impl MatNodeKind {
    /// Permanent key of this material-graph node kind (`matnode.<key>.<setting>`).
    pub fn key(self) -> &'static str {
        use MatNodeKind::*;
        match self {
            Output => "output",
            BaseTexture => "base_texture",
            Texture => "texture",
            Color => "colour",
            Value => "value",
            Uv => "uv",
            Time => "time",
            Fresnel => "fresnel",
            Noise => "noise",
            FacingUp => "facing_up",
            Mix => "mix",
            Multiply => "multiply",
            Add => "add",
            Contrast => "ramp",
            Invert => "invert",
        }
    }

    /// Every material-graph node kind (the output and the ones people add).
    pub fn all() -> Vec<MatNodeKind> {
        std::iter::once(MatNodeKind::Output).chain(MatNodeKind::ADDABLE.iter().copied()).collect()
    }
}

/// A material-graph node's number setting key, from its label (the labels there are short and
/// were never renamed; the frozen ID list keeps them from changing from now on).
fn mat_key(label: &str) -> String {
    let mut k = String::new();
    for c in label.chars() {
        if c.is_ascii_alphanumeric() {
            k.push(c.to_ascii_lowercase());
        } else if !k.ends_with('_') && !k.is_empty() {
            k.push('_');
        }
    }
    k.trim_end_matches('_').to_string()
}

fn fx_defs() -> Vec<ParamDef> {
    let mut v = Vec::new();
    for &kind in NodeKind::ALL {
        for (i, p) in kind.info().params.iter().enumerate() {
            let (ty, default) = match &p.kind {
                PKind::Float(min, max, d) => (ParamType::Float { min: *min, max: *max }, ParamValue::Float(*d)),
                PKind::Color(c) => (ParamType::Colour, ParamValue::Colour(*c)),
                // a choice with no fixed options picks from the scene (DoF focus model / bone)
                PKind::Choice(o, d) if o.is_empty() => (ParamType::Pick, ParamValue::Choice(*d)),
                PKind::Choice(o, d) => (ParamType::Choice(o.to_vec()), ParamValue::Choice(*d)),
                PKind::Toggle(b) => (ParamType::Toggle, ParamValue::Toggle(*b)),
            };
            v.push(ParamDef { id: format!("fx.{}.{}", kind.key(), p.key), label: p.name, ty, default, owner: Owner::Effect(kind), slot: Slot::Index(i) });
        }
    }
    v
}

fn material_defs() -> Vec<ParamDef> {
    let d = crate::material::MaterialFx::default();
    let f = |key: &'static str, label: &'static str, min: f32, max: f32, val: f32| (key, label, ParamType::Float { min, max }, ParamValue::Float(val));
    let c = |key: &'static str, label: &'static str, val: [f32; 3]| (key, label, ParamType::Colour, ParamValue::Colour(val));
    let file = |key: &'static str, label: &'static str, val: &Option<String>| (key, label, ParamType::File, ParamValue::File(val.clone()));
    let made_of: Vec<&'static str> = MatPreset::ALL.iter().map(|p| p.label()).collect();
    let special: Vec<&'static str> = Special::ALL.iter().map(|s| s.label()).collect();
    let mut part_looks: Vec<&'static str> = vec!["Same as the model"];
    part_looks.extend(ModelLook::ALL.iter().map(|l| l.label()));
    let rows = vec![
        ("base", "Made of", ParamType::Choice(made_of), ParamValue::Choice(MatPreset::ALL.iter().position(|p| *p == d.base).unwrap_or(0))),
        ("special", "Special kind", ParamType::Choice(special), ParamValue::Choice(Special::ALL.iter().position(|s| *s == d.special).unwrap_or(0))),
        f("rough", "Roughness", 0.02, 1.0, d.rough),
        f("metal", "Metallic", 0.0, 1.0, d.metal),
        f("spec", "Specular", 0.0, 2.0, d.spec),
        f("sss", "Skin scattering", 0.0, 1.0, d.sss),
        c("tint", "Tint", d.tint),
        f("emissive", "Glow strength", 0.0, 10.0, d.emissive),
        c("emissive_color", "Glow colour", d.emissive_color),
        ("emit_light", "Light up the surroundings", ParamType::Toggle, ParamValue::Toggle(d.emit_light)),
        f("light_range", "Light range", 2.0, 150.0, d.light_range),
        file("normal_map", "Normal map", &d.normal_map),
        f("normal_strength", "Normal strength", 0.0, 3.0, d.normal_strength),
        file("height_map", "Height map", &d.height_map),
        f("height_scale", "Height depth", 0.0, 0.15, d.height_scale),
        file("metal_map", "Metal map", &d.metal_map),
        file("rough_map", "Roughness map", &d.rough_map),
        f("uv_scale", "Texture scale", 0.1, 20.0, d.uv_scale),
        f("wet", "Wetness", 0.0, 1.0, d.wet),
        f("rain", "Rain", 0.0, 1.0, d.rain),
        f("fur_length", "Fur length", 0.02, 3.0, d.fur_length),
        f("fur_density", "Fur density", 10.0, 800.0, d.fur_density),
        ("fur_layers", "Fur layers", ParamType::Int { min: 4, max: 48 }, ParamValue::Int(d.fur_layers)),
        f("fur_droop", "Fur droop", 0.0, 1.0, d.fur_droop),
        f("glass_opacity", "Glass opacity", 0.0, 1.0, d.glass_opacity),
        f("ripple_scale", "Ripple size", 0.1, 5.0, d.ripple_scale),
        f("ripple_speed", "Ripple speed", 0.0, 4.0, d.ripple_speed),
        ("look", "Look", ParamType::Choice(part_looks), ParamValue::Choice(0)),
        ("ramp_mode", "Toon ramp", ParamType::Choice(vec!["The model's own (toon texture)", "This part's ramp"]), ParamValue::Choice(0)),
        ("edge_mode", "Outline", ParamType::Choice(vec!["As the model says", "On", "Off"]), ParamValue::Choice(0)),
        f("edge_width", "Outline width", 0.0, 5.0, d.edge_width),
        ("edge_own_colour", "Own outline colour", ParamType::Toggle, ParamValue::Toggle(d.edge_own_colour)),
        c("edge_colour", "Outline colour", d.edge_colour),
        f("edge_far_thin", "Thinner far away", 0.0, 1.0, d.edge_far_thin),
        ("sphere_mode", "Sphere map / matcap", ParamType::Choice(vec!["As the model says", "None", "Multiply", "Add"]), ParamValue::Choice(0)),
        file("sphere_map", "Sphere map picture", &d.sphere_map),
        ("face_shadow", "Face shading", ParamType::Choice(vec!["Like any part", "Flat", "Follows the head"]), ParamValue::Choice(0)),
        ("hair_role", "Hair shadow", ParamType::Choice(vec!["Neither", "This is hair (shadows the face)", "This is the face (gets hair's shadow)"]), ParamValue::Choice(0)),
        f("through_hair", "Shows through hair", 0.0, 1.0, d.through_hair),
        ("keep_colours", "Keep the model's colours", ParamType::Toggle, ParamValue::Toggle(d.keep_colours)),
    ];
    let mut v: Vec<ParamDef> = rows.into_iter().map(|(key, label, ty, default)| ParamDef { id: format!("mat.{key}"), label, ty, default, owner: Owner::Material, slot: Slot::Field(key) }).collect();
    // the Ray Lighting material type per material (the "Made of" list in Effects → Materials,
    // where 0 = Auto: guessed from the material's name)
    let mut ray: Vec<&'static str> = vec!["Auto"];
    ray.extend(MatPreset::ALL.iter().map(|p| p.label()));
    v.push(ParamDef { id: "mat.ray_type".into(), label: "Material type (Ray Lighting)", ty: ParamType::Choice(ray), default: ParamValue::Choice(0), owner: Owner::Material, slot: Slot::Field("materials") });
    v
}

fn model_defs() -> Vec<ParamDef> {
    let mut looks: Vec<&'static str> = vec!["Same as scene"];
    looks.extend(ModelLook::ALL.iter().map(|l| l.label()));
    vec![ParamDef { id: "model.look".into(), label: "Look", ty: ParamType::Choice(looks), default: ParamValue::Choice(0), owner: Owner::Model, slot: Slot::Field("model_looks") }]
}

fn mat_node_defs() -> Vec<ParamDef> {
    let mut v = Vec::new();
    for kind in MatNodeKind::all() {
        let info = kind.info();
        // the values a new node of this kind starts with
        let mut g = crate::material::MatGraph { nodes: vec![], links: vec![], next_id: 1 };
        let nid = g.add(kind, [0.0, 0.0]);
        let defaults = g.node(nid).map(|n| n.f).unwrap_or_default();
        for (i, (label, min, max, _)) in info.params.iter().enumerate() {
            v.push(ParamDef { id: format!("matnode.{}.{}", kind.key(), mat_key(label)), label, ty: ParamType::Float { min: *min, max: *max }, default: ParamValue::Float(defaults[i]), owner: Owner::MaterialNode(kind), slot: Slot::Number(i) });
        }
        if info.color_param {
            v.push(ParamDef { id: format!("matnode.{}.colour", kind.key()), label: "Colour", ty: ParamType::Colour, default: ParamValue::Colour([defaults[0], defaults[1], defaults[2]]), owner: Owner::MaterialNode(kind), slot: Slot::Colour });
        }
        if kind == MatNodeKind::Texture {
            v.push(ParamDef { id: format!("matnode.{}.file", kind.key()), label: "Picture", ty: ParamType::File, default: ParamValue::File(None), owner: Owner::MaterialNode(kind), slot: Slot::Path });
        }
    }
    v
}

fn light_defs() -> Vec<ParamDef> {
    // a new light's values (the kind it starts as is a point light)
    let d = crate::material::SceneLight::new(LightKind::Point);
    let f = |key: &'static str, label: &'static str, min: f32, max: f32, val: f32| (key, label, ParamType::Float { min, max }, ParamValue::Float(val));
    let kinds: Vec<&'static str> = LightKind::ALL.iter().map(|k| k.label()).collect();
    let rows = vec![
        ("kind", "Kind", ParamType::Choice(kinds), ParamValue::Choice(LightKind::ALL.iter().position(|k| *k == d.kind).unwrap_or(0))),
        ("enabled", "On", ParamType::Toggle, ParamValue::Toggle(d.enabled)),
        ("color", "Colour", ParamType::Colour, ParamValue::Colour(d.color)),
        f("intensity", "Intensity", 0.0, 20.0, d.intensity),
        ("position", "Position", ParamType::Vector, ParamValue::Vector(d.position)),
        f("pitch", "Pitch", -90.0, 90.0, d.pitch),
        f("yaw", "Yaw", -180.0, 180.0, d.yaw),
        f("range", "Range", 2.0, 300.0, d.range),
        f("cone", "Spot angle", 2.0, 80.0, d.cone),
        f("softness", "Softness", 0.0, 1.0, d.softness),
    ];
    rows.into_iter().map(|(key, label, ty, default)| ParamDef { id: format!("light.{key}"), label, ty, default, owner: Owner::Light, slot: Slot::Field(key) }).collect()
}

/// Every registered setting, in a stable order (effect nodes in catalogue order, then
/// materials, models, material-graph nodes and lights).
pub fn all() -> Vec<ParamDef> {
    let mut v = fx_defs();
    v.extend(material_defs());
    v.extend(model_defs());
    v.extend(mat_node_defs());
    v.extend(light_defs());
    v
}

/// The setting with this ID.
pub fn find(id: &str) -> Option<ParamDef> {
    all().into_iter().find(|p| p.id == id)
}

/// The ID of an effect node's setting at this position in its values.
pub fn fx_id(kind: NodeKind, index: usize) -> Option<String> {
    kind.info().params.get(index).map(|p| format!("fx.{}.{}", kind.key(), p.key))
}

impl crate::effects::Node {
    /// This node's value for a registered setting ID (None: not one of this node's settings).
    pub fn get_param(&self, id: &str) -> Option<&crate::effects::PVal> {
        let i = self.param_index(id)?;
        self.values.get(i)
    }

    /// Set this node's value for a registered setting ID; false when it isn't this node's.
    pub fn set_param(&mut self, id: &str, v: crate::effects::PVal) -> bool {
        match self.param_index(id) {
            Some(i) if i < self.values.len() => {
                self.values[i] = v;
                true
            }
            _ => false,
        }
    }

    fn param_index(&self, id: &str) -> Option<usize> {
        let rest = id.strip_prefix("fx.")?.strip_prefix(self.kind.key())?.strip_prefix('.')?;
        self.kind.info().params.iter().position(|p| p.key == rest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_has_a_unique_well_formed_id_and_a_default_inside_its_range() {
        // If this fails, two settings share an ID (keyframes would drive the wrong one), an ID
        // has characters that break file names or scripts, or a default lies outside the range.
        let all = all();
        let mut seen = std::collections::HashSet::new();
        for p in &all {
            assert!(seen.insert(p.id.clone()), "duplicate ID {}", p.id);
            assert!(p.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.'), "ID {}", p.id);
            assert!(p.id.split('.').all(|s| !s.is_empty()) && p.id.split('.').count() >= 2, "ID {}", p.id);
            match (&p.ty, &p.default) {
                (ParamType::Float { min, max }, ParamValue::Float(d)) => assert!(min < max && *d >= *min && *d <= *max, "{}: {d} outside {min}..{max}", p.id),
                (ParamType::Int { min, max }, ParamValue::Int(d)) => assert!(*d >= *min && *d <= *max, "{}", p.id),
                (ParamType::Choice(o), ParamValue::Choice(d)) => assert!(*d < o.len(), "{}: option {d} of {}", p.id, o.len()),
                (ParamType::Pick, ParamValue::Choice(_)) | (ParamType::Toggle, ParamValue::Toggle(_)) | (ParamType::File, ParamValue::File(_)) => {}
                (ParamType::Colour, ParamValue::Colour(c)) | (ParamType::Vector, ParamValue::Vector(c)) => assert!(c.iter().all(|x| x.is_finite()), "{}", p.id),
                (t, d) => panic!("{}: type {t:?} with default {d:?}", p.id),
            }
        }
        assert!(all.len() > 150, "{} settings", all.len());
    }

    #[test]
    fn released_ids_are_never_renamed_or_removed() {
        // If this fails, a setting's ID changed or disappeared, or a new setting has no ID in
        // the frozen list. IDs are what saved keyframes and Basic panels point at: keep every ID
        // in src/params_ids.txt as it is and only add new lines.
        let frozen: Vec<&str> = include_str!("params_ids.txt").lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
        let now: Vec<String> = all().into_iter().map(|p| p.id).collect();
        let gone: Vec<&&str> = frozen.iter().filter(|id| !now.iter().any(|n| n == **id)).collect();
        assert!(gone.is_empty(), "IDs renamed or removed (keep them): {gone:?}");
        let new: Vec<&String> = now.iter().filter(|n| !frozen.contains(&n.as_str())).collect();
        assert!(new.is_empty(), "new settings: add their IDs to src/params_ids.txt: {new:?}");
    }

    #[test]
    fn effect_ids_cover_every_node_setting_and_reach_the_right_value() {
        // If this fails, an effect setting has no ID, an ID points at another setting's place
        // in the node, or the registry's default differs from what a new node gets.
        use crate::effects::{Node, PVal};
        for &kind in NodeKind::ALL {
            let mut n = Node::new(1, kind, [0.0, 0.0]);
            let info = kind.info();
            for (i, spec) in info.params.iter().enumerate() {
                let id = fx_id(kind, i).unwrap();
                let def = find(&id).unwrap_or_else(|| panic!("{id} missing"));
                assert_eq!((def.owner, def.slot, def.label), (Owner::Effect(kind), Slot::Index(i), spec.name));
                let got = n.get_param(&id).cloned().unwrap();
                let want = match def.default {
                    ParamValue::Float(f) => PVal::F(f),
                    ParamValue::Colour(c) => PVal::C(c),
                    ParamValue::Choice(c) => PVal::I(c),
                    ParamValue::Toggle(b) => PVal::B(b),
                    ref d => panic!("{id}: {d:?}"),
                };
                assert_eq!(got, want, "{id}: a new node's value is the default");
                assert!(n.set_param(&id, got.clone()));
            }
            assert!(!n.set_param("fx.not_a_node.amount", PVal::F(1.0)) && n.get_param("mat.rough").is_none());
        }
        let mut b = Node::new(1, NodeKind::Bloom, [0.0, 0.0]);
        assert!(b.set_param("fx.bloom.intensity", PVal::F(2.5)));
        assert_eq!(b.f("Intensity"), 2.5, "the ID and the label reach the same value");
    }

    #[test]
    fn material_and_light_ids_cover_every_saved_field_with_its_real_default() {
        // If this fails, a material or light setting is saved in projects but has no ID (it
        // couldn't be keyed or shown in Basic panels), an ID names a field that doesn't exist,
        // or the registry's default differs from a new material's or light's value.
        fn check(owner: Owner, saved: serde_json::Value, skip: &[&str]) {
            let obj = saved.as_object().unwrap();
            let defs: Vec<ParamDef> = all().into_iter().filter(|p| p.owner == owner).collect();
            for (field, val) in obj {
                if skip.contains(&field.as_str()) {
                    continue;
                }
                let def = defs.iter().find(|d| d.slot == Slot::Field(Box::leak(field.clone().into_boxed_str()))).unwrap_or_else(|| panic!("saved field {field} has no ID"));
                let same = match &def.default {
                    ParamValue::Float(f) => val.as_f64().map(|v| (v as f32 - f).abs() < 1e-6).unwrap_or(false),
                    ParamValue::Int(i) => val.as_u64() == Some(*i as u64),
                    ParamValue::Toggle(b) => val.as_bool() == Some(*b),
                    ParamValue::Colour(c) | ParamValue::Vector(c) => serde_json::from_value::<[f32; 3]>(val.clone()).ok() == Some(*c),
                    ParamValue::File(f) => serde_json::from_value::<Option<String>>(val.clone()).ok().as_ref() == Some(f),
                    ParamValue::Choice(_) => true,
                };
                assert!(same, "{}: default {:?}, a new one has {val}", def.id, def.default);
            }
            for d in defs.iter().filter(|d| matches!(d.slot, Slot::Field(f) if obj.contains_key(f))) {
                assert!(d.id.ends_with(match d.slot { Slot::Field(f) => f, _ => unreachable!() }));
            }
        }
        // (a ramp is edited as a whole in its gradient editor, not keyed)
        check(Owner::Material, serde_json::to_value(crate::material::MaterialFx::default()).unwrap(), &["graph", "credit", "ramp"]);
        check(Owner::Light, serde_json::to_value(crate::material::SceneLight::new(LightKind::Point)).unwrap(), &["name"]);
        // material type and model look live in the effect graph's per-name tables
        let g = serde_json::to_value(crate::effects::EffectGraph::empty()).unwrap();
        let m = serde_json::to_value(crate::material::MaterialFx::default()).unwrap();
        for d in all().into_iter().filter(|d| matches!(d.owner, Owner::Material | Owner::Model)) {
            if let Slot::Field(f) = d.slot {
                assert!(g.get(f).is_some() || m.get(f).is_some(), "{}: no field {f}", d.id);
            }
        }
    }

    #[test]
    fn material_graph_node_ids_cover_every_number_colour_and_picture() {
        // If this fails, a material-graph node's setting has no ID or the registry's default
        // differs from what a new node of that kind starts with.
        for kind in MatNodeKind::all() {
            let info = kind.info();
            let defs: Vec<ParamDef> = all().into_iter().filter(|p| p.owner == Owner::MaterialNode(kind)).collect();
            assert_eq!(defs.iter().filter(|d| matches!(d.slot, Slot::Number(_))).count(), info.params.len(), "{kind:?}");
            assert_eq!(defs.iter().any(|d| d.slot == Slot::Colour), info.color_param, "{kind:?}");
            let mut g = crate::material::MatGraph { nodes: vec![], links: vec![], next_id: 1 };
            let id = g.add(kind, [0.0, 0.0]);
            let n = g.node(id).unwrap();
            for d in &defs {
                match (d.slot, &d.default) {
                    (Slot::Number(i), ParamValue::Float(f)) => assert_eq!(n.f[i], *f, "{}", d.id),
                    (Slot::Colour, ParamValue::Colour(c)) => assert_eq!([n.f[0], n.f[1], n.f[2]], *c, "{}", d.id),
                    (Slot::Path, ParamValue::File(None)) => assert!(n.path.is_none()),
                    other => panic!("{}: {other:?}", d.id),
                }
            }
        }
    }
}
