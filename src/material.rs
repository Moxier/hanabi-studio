//! Lights, materials and the material node graph, plus presets the user can save and reuse
//! across projects. Everything here is data; the renderer turns it into shader inputs.

use crate::effects::MatPreset;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

// ------------------------------------------------------------------ lights

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LightKind {
    Point,
    Spot,
    Directional,
}

impl LightKind {
    pub const ALL: [LightKind; 3] = [LightKind::Point, LightKind::Spot, LightKind::Directional];
    pub fn label(self) -> &'static str {
        match self {
            LightKind::Point => "Point light",
            LightKind::Spot => "Spotlight",
            LightKind::Directional => "Directional light",
        }
    }
}

/// An extra light placed in the scene (the main light / sun stays in Camera & Light).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SceneLight {
    pub name: String,
    pub kind: LightKind,
    pub enabled: bool,
    pub color: [f32; 3],
    pub intensity: f32,
    pub position: [f32; 3],
    /// Where it points (spot / directional), in degrees: pitch (down is negative) and yaw.
    pub pitch: f32,
    pub yaw: f32,
    pub range: f32,
    pub cone: f32,
    pub softness: f32,
}

impl SceneLight {
    pub fn new(kind: LightKind) -> Self {
        Self {
            name: kind.label().to_string(),
            kind,
            enabled: true,
            color: [1.0, 0.92, 0.8],
            intensity: match kind {
                LightKind::Directional => 0.6,
                _ => 2.0,
            },
            position: [8.0, 18.0, -10.0],
            pitch: -45.0,
            yaw: 30.0,
            range: 40.0,
            cone: 30.0,
            softness: 0.3,
        }
    }

    /// Direction the light travels (scene space).
    pub fn direction(&self) -> glam::Vec3 {
        let (p, y) = (self.pitch.to_radians(), self.yaw.to_radians());
        glam::Vec3::new(p.cos() * y.sin(), p.sin(), p.cos() * y.cos()).normalize_or(glam::Vec3::NEG_Y)
    }
}

// ------------------------------------------------------------------ materials

/// One colour of a toon ramp: at `at` (0 = the darkest side, 1 = facing the light) the lit
/// colour is multiplied by `colour`. Two stops at the same place make a hard edge.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RampStop {
    pub at: f32,
    pub colour: [f32; 3],
}

/// Most stops a ramp can have (the shaders' array size).
pub const RAMP_MAX: usize = 8;

/// The ready-made toon ramps (original), from the darkest side to the lit side.
pub fn builtin_ramps() -> Vec<(&'static str, Vec<RampStop>)> {
    let s = |at: f32, c: [f32; 3]| RampStop { at, colour: c };
    vec![
        ("Hard two-tone", vec![s(0.0, [0.62, 0.58, 0.66]), s(0.5, [0.62, 0.58, 0.66]), s(0.5, [1.0, 1.0, 1.0]), s(1.0, [1.0, 1.0, 1.0])]),
        ("Soft anime", vec![s(0.0, [0.66, 0.6, 0.7]), s(0.42, [0.7, 0.64, 0.74]), s(0.56, [1.0, 1.0, 1.0]), s(1.0, [1.0, 1.0, 1.0])]),
        ("Warm skin", vec![s(0.0, [0.78, 0.55, 0.52]), s(0.45, [0.86, 0.66, 0.62]), s(0.52, [1.0, 0.95, 0.92]), s(1.0, [1.0, 1.0, 1.0])]),
        ("Cool shade", vec![s(0.0, [0.48, 0.52, 0.7]), s(0.48, [0.55, 0.6, 0.78]), s(0.5, [1.0, 1.0, 1.0]), s(1.0, [1.0, 1.0, 1.0])]),
        ("Three bands", vec![s(0.0, [0.5, 0.48, 0.56]), s(0.33, [0.5, 0.48, 0.56]), s(0.33, [0.78, 0.76, 0.82]), s(0.62, [0.78, 0.76, 0.82]), s(0.62, [1.0, 1.0, 1.0]), s(1.0, [1.0, 1.0, 1.0])]),
        ("Painterly", vec![s(0.0, [0.45, 0.4, 0.55]), s(0.3, [0.62, 0.52, 0.6]), s(0.55, [0.92, 0.84, 0.82]), s(0.8, [1.0, 1.0, 0.97]), s(1.0, [1.05, 1.03, 1.0])]),
    ]
}

/// The colour a ramp gives at `x` (0–1), blending between its stops.
pub fn ramp_at(stops: &[RampStop], x: f32) -> [f32; 3] {
    let Some(first) = stops.first() else { return [1.0; 3] };
    if x <= first.at {
        return first.colour;
    }
    for w in stops.windows(2) {
        let (a, b) = (w[0], w[1]);
        if x <= b.at {
            let t = if b.at - a.at > 1e-5 { (x - a.at) / (b.at - a.at) } else { 1.0 };
            return [0, 1, 2].map(|i| a.colour[i] + (b.colour[i] - a.colour[i]) * t);
        }
    }
    stops.last().map(|s| s.colour).unwrap_or([1.0; 3])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Special {
    None,
    Glass,
    Water,
    Wet,
    Fur,
    Grass,
    Glow,
}

impl Special {
    pub const ALL: [Special; 7] = [Special::None, Special::Glass, Special::Water, Special::Wet, Special::Fur, Special::Grass, Special::Glow];
    pub fn label(self) -> &'static str {
        match self {
            Special::None => "Standard",
            Special::Glass => "Glass",
            Special::Water => "Water + ripples",
            Special::Wet => "Wet + rain",
            Special::Fur => "Fur",
            Special::Grass => "Grass",
            Special::Glow => "Glow / luminous",
        }
    }
    pub fn index(self) -> i32 {
        Special::ALL.iter().position(|s| *s == self).unwrap_or(0) as i32
    }
}

/// Everything about how one material is drawn.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MaterialFx {
    pub base: MatPreset,
    pub special: Special,
    pub rough: f32,
    pub metal: f32,
    pub spec: f32,
    pub sss: f32,
    pub tint: [f32; 3],
    pub emissive: f32,
    pub emissive_color: [f32; 3],
    /// Luminous: also light up the surroundings like a lamp.
    pub emit_light: bool,
    pub light_range: f32,
    pub normal_map: Option<String>,
    pub normal_strength: f32,
    pub height_map: Option<String>,
    pub height_scale: f32,
    pub metal_map: Option<String>,
    pub rough_map: Option<String>,
    pub uv_scale: f32,
    pub wet: f32,
    pub rain: f32,
    pub fur_length: f32,
    pub fur_density: f32,
    pub fur_layers: u32,
    pub fur_droop: f32,
    pub glass_opacity: f32,
    pub ripple_scale: f32,
    pub ripple_speed: f32,
    /// This part's own look (e.g. realistic skin on a toon-dressed model); None = the model's.
    pub look: Option<crate::effects::ModelLook>,
    /// Toon shading from light to shadow: 0 = the model's own toon texture, 1 = `ramp`.
    pub ramp_mode: usize,
    /// This part's toon ramp (stops in order, at most RAMP_MAX), used when `ramp_mode` is 1.
    pub ramp: Vec<RampStop>,
    /// Outline: 0 = as the model says, 1 = on, 2 = off.
    pub edge_mode: usize,
    /// Outline width, times the model's own (or 1 where the model has none).
    pub edge_width: f32,
    /// Use `edge_colour` instead of the model's outline colour.
    pub edge_own_colour: bool,
    pub edge_colour: [f32; 3],
    /// How much thinner the outline gets far from the camera (0 = the same width everywhere).
    pub edge_far_thin: f32,
    /// Sphere map / matcap: 0 = as the model says, 1 = none, 2 = multiply, 3 = add.
    pub sphere_mode: usize,
    /// A picture to use instead of the model's sphere map (None: the model's own).
    pub sphere_map: Option<String>,
    /// Face shading: 0 = from the surface like any part, 1 = flat (no shading), 2 = follows the
    /// head (light on the side of the face the light is on, drawn shapes instead of bumps).
    pub face_shadow: usize,
    /// Hair and face: 0 = neither, 1 = hair (shadows the face, eyes can show through it),
    /// 2 = face (gets the hair's shadow).
    pub hair_role: usize,
    /// Eyes and brows: how much they show through hair in front of them (0 = not at all).
    pub through_hair: f32,
    /// Keep the model's own colours: toon looks don't add their shadow tint, warm skin glow,
    /// rim light, brightening or saturation, and the shadow colour is the model's toon picture.
    pub keep_colours: bool,
    /// Built in the node editor; replaces parts of the settings above when present.
    pub graph: Option<MatGraph>,
    /// Who made this material setting (kept with saved material presets).
    #[serde(skip_serializing_if = "crate::effects::Credit::is_empty")]
    pub credit: crate::effects::Credit,
}

impl Default for MaterialFx {
    fn default() -> Self {
        Self::from_preset(MatPreset::Cloth, 0.55)
    }
}

impl MaterialFx {
    pub fn from_preset(p: MatPreset, default_rough: f32) -> Self {
        let mp = p.params(default_rough);
        let mut m = Self {
            base: p,
            special: Special::None,
            rough: mp.rough,
            metal: mp.metal,
            spec: mp.spec,
            sss: mp.sss,
            tint: [1.0; 3],
            emissive: mp.emissive,
            emissive_color: [1.0, 0.85, 0.6],
            emit_light: false,
            light_range: 25.0,
            normal_map: None,
            normal_strength: 1.0,
            height_map: None,
            height_scale: 0.03,
            metal_map: None,
            rough_map: None,
            uv_scale: 1.0,
            wet: 0.7,
            rain: 0.5,
            fur_length: 0.25,
            fur_density: 260.0,
            fur_layers: 16,
            fur_droop: 0.3,
            glass_opacity: 0.25,
            ripple_scale: 1.0,
            ripple_speed: 1.0,
            look: None,
            ramp_mode: 0,
            ramp: builtin_ramps().remove(1).1,
            edge_mode: 0,
            edge_width: 1.0,
            edge_own_colour: false,
            edge_colour: [0.12, 0.1, 0.14],
            edge_far_thin: 0.0,
            sphere_mode: 0,
            sphere_map: None,
            face_shadow: 0,
            hair_role: 0,
            through_hair: 0.0,
            keep_colours: false,
            graph: None,
            credit: Default::default(),
        };
        match p {
            MatPreset::Glass => m.special = Special::Glass,
            MatPreset::Emissive => {
                m.special = Special::Glow;
                m.emissive = 2.0;
            }
            _ => {}
        }
        m
    }

    pub fn is_toon(&self) -> bool {
        self.base == MatPreset::Toon
    }

    /// Every texture file this material uses.
    pub fn texture_paths(&self) -> Vec<String> {
        let mut v: Vec<String> = [&self.normal_map, &self.height_map, &self.metal_map, &self.rough_map, &self.sphere_map].iter().filter_map(|x| (*x).clone()).collect();
        if let Some(g) = &self.graph {
            v.extend(g.texture_paths());
        }
        v
    }

    /// Take `src`'s toon settings (look, ramp, outline, sphere map, face shading, hair shadow,
    /// showing through hair, keep colours); everything else (roughness, maps, glow…) stays.
    pub fn copy_toon_from(&mut self, src: &MaterialFx) {
        self.look = src.look;
        self.ramp_mode = src.ramp_mode;
        self.ramp = src.ramp.clone();
        self.edge_mode = src.edge_mode;
        self.edge_width = src.edge_width;
        self.edge_own_colour = src.edge_own_colour;
        self.edge_colour = src.edge_colour;
        self.edge_far_thin = src.edge_far_thin;
        self.sphere_mode = src.sphere_mode;
        self.sphere_map = src.sphere_map.clone();
        self.face_shadow = src.face_shadow;
        self.hair_role = src.hair_role;
        self.through_hair = src.through_hair;
        self.keep_colours = src.keep_colours;
    }
}

/// What a part is to the toon tools, guessed from its name: "use for every … part" copies to
/// the parts of the same kind, and the Game toon setup gives each kind its settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToonPart {
    Face,
    Eyes,
    Hair,
    Skin,
    /// Anything else, grouped by its usual material kind (cloth, metal…).
    Other(MatPreset),
}

impl ToonPart {
    pub fn guess(name: &str) -> ToonPart {
        let n = name.to_lowercase();
        let has = |keys: &[&str]| keys.iter().any(|k| n.contains(k));
        // seams ("合わせ目", "縫い目") have 目 in them but aren't eyes
        let seam = has(&["合わせ目", "縫い目", "継ぎ目"]);
        if !seam && has(&["目", "瞳", "eye", "iris", "pupil", "ハイライト", "まつ", "睫", "眉", "brow", "lash"]) {
            ToonPart::Eyes
        } else if has(&["顔", "face", "kao", "頬", "cheek"]) {
            ToonPart::Face
        } else {
            match MatPreset::guess(name) {
                MatPreset::Hair => ToonPart::Hair,
                MatPreset::Skin => ToonPart::Skin,
                p => ToonPart::Other(p),
            }
        }
    }
    /// "every … part", for the button.
    pub fn label(self) -> &'static str {
        match self {
            ToonPart::Face => "face",
            ToonPart::Eyes => "eye and brow",
            ToonPart::Hair => "hair",
            ToonPart::Skin => "skin",
            ToonPart::Other(MatPreset::Cloth) => "cloth",
            ToonPart::Other(_) => "similar",
        }
    }
}

/// A game-style toon setup for one part: flat face shade that takes the hair's shadow, hair
/// that throws it, eyes and brows showing through the hair, hard two-tone shading and clean
/// outlines everywhere except the eyes. `base` is the part's current settings.
pub fn game_toon(name: &str, base: &MaterialFx) -> MaterialFx {
    let mut fx = base.clone();
    let part = ToonPart::guess(name);
    fx.ramp_mode = 1;
    fx.ramp = builtin_ramps().remove(0).1;
    fx.edge_mode = 1;
    fx.edge_width = 1.0;
    fx.edge_own_colour = true;
    fx.edge_colour = [0.16, 0.11, 0.13];
    fx.edge_far_thin = 0.5;
    fx.face_shadow = 0;
    fx.hair_role = 0;
    fx.through_hair = 0.0;
    match part {
        ToonPart::Face => {
            fx.face_shadow = 1;
            fx.hair_role = 2;
            fx.edge_width = 0.8;
        }
        ToonPart::Eyes => {
            // the iris, lashes and brows show; a pale eye white through hair looks like a smudge
            let n = name.to_lowercase();
            let white = ["white", "白目", "しろめ"].iter().any(|k| n.contains(k));
            fx.through_hair = if white { 0.0 } else { 0.6 };
            fx.edge_mode = 2;
        }
        ToonPart::Hair => {
            fx.hair_role = 1;
            fx.edge_width = 1.2;
            fx.edge_colour = [0.2, 0.1, 0.16];
        }
        _ => {}
    }
    fx
}

/// Built-in material looks to start from.
pub fn builtin_material_presets() -> Vec<(&'static str, MaterialFx)> {
    let d = |p| MaterialFx::from_preset(p, 0.55);
    let mut list = vec![
        ("Matte cloth", d(MatPreset::Cloth)),
        ("Silk / satin", MaterialFx { rough: 0.28, spec: 1.1, ..d(MatPreset::Cloth) }),
        ("Skin", d(MatPreset::Skin)),
        ("Hair", d(MatPreset::Hair)),
        ("Glossy eyes", d(MatPreset::Eyes)),
        ("Plastic", d(MatPreset::Plastic)),
        ("Leather", d(MatPreset::Leather)),
        ("Brushed metal", MaterialFx { rough: 0.38, ..d(MatPreset::Metal) }),
        ("Chrome", MaterialFx { rough: 0.06, ..d(MatPreset::Metal) }),
        // gold's own reflectance (linear 1.0, 0.71, 0.29): without it, white cloth became grey metal
        ("Gold", MaterialFx { tint: [1.0, 0.86, 0.57], ..d(MatPreset::Gold) }),
        ("Clear glass", MaterialFx { glass_opacity: 0.15, ..d(MatPreset::Glass) }),
        ("Tinted crystal", MaterialFx { glass_opacity: 0.45, tint: [0.75, 0.85, 1.0], ..d(MatPreset::Glass) }),
        ("Water + ripples", MaterialFx { special: Special::Water, rough: 0.04, ..d(MatPreset::Plastic) }),
        ("Wet in rain", MaterialFx { special: Special::Wet, ..d(MatPreset::Cloth) }),
        ("Wet skin", MaterialFx { special: Special::Wet, wet: 0.5, rain: 0.0, ..d(MatPreset::Skin) }),
        ("Short fur", MaterialFx { special: Special::Fur, rough: 0.7, ..d(MatPreset::Cloth) }),
        ("Long fluffy fur", MaterialFx { special: Special::Fur, fur_length: 0.55, fur_density: 180.0, fur_layers: 24, fur_droop: 0.6, ..d(MatPreset::Cloth) }),
        ("Grass", MaterialFx { special: Special::Grass, fur_length: 0.9, fur_density: 90.0, fur_layers: 20, fur_droop: 0.15, tint: [0.55, 0.85, 0.4], ..d(MatPreset::Cloth) }),
        ("Soft glow", MaterialFx { special: Special::Glow, emissive: 1.2, ..d(MatPreset::Plastic) }),
        ("Neon tube", MaterialFx { special: Special::Glow, emissive: 4.0, emissive_color: [1.0, 0.3, 0.7], ..d(MatPreset::Plastic) }),
        ("Light bulb (lights the scene)", MaterialFx { special: Special::Glow, emissive: 3.0, emit_light: true, ..d(MatPreset::Plastic) }),
        ("Keep toon look", d(MatPreset::Toon)),
    ];
    list.iter_mut().for_each(|(_, m)| {
        if m.special == Special::Glow && m.emissive == 0.0 {
            m.emissive = 1.5;
        }
    });
    list
}

// ------------------------------------------------------------------ material node graph

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatNodeKind {
    Output,
    BaseTexture,
    Texture,
    Color,
    Value,
    Uv,
    Time,
    Fresnel,
    Noise,
    FacingUp,
    Mix,
    Multiply,
    Add,
    Contrast,
    Invert,
}

pub struct MatNodeInfo {
    pub title: &'static str,
    pub about: &'static str,
    pub inputs: &'static [&'static str],
    pub output: bool,
    /// (name, min, max, default) for params f[0..]
    pub params: &'static [(&'static str, f32, f32, f32)],
    pub color_param: bool,
}

impl MatNodeKind {
    pub const ADDABLE: &'static [MatNodeKind] = &[
        MatNodeKind::BaseTexture,
        MatNodeKind::Texture,
        MatNodeKind::Color,
        MatNodeKind::Value,
        MatNodeKind::Uv,
        MatNodeKind::Time,
        MatNodeKind::Fresnel,
        MatNodeKind::Noise,
        MatNodeKind::FacingUp,
        MatNodeKind::Mix,
        MatNodeKind::Multiply,
        MatNodeKind::Add,
        MatNodeKind::Contrast,
        MatNodeKind::Invert,
    ];
    pub fn info(self) -> MatNodeInfo {
        use MatNodeKind::*;
        let (title, about, inputs, output, params, color_param): (_, _, &'static [&'static str], _, &'static [(&'static str, f32, f32, f32)], _) = match self {
            Output => ("Material Output", "What the surface becomes.", &["Base colour", "Roughness", "Metallic", "Emission", "Alpha", "Normal map"], false, &[], false),
            BaseTexture => ("Model Texture", "The model's own texture and colour.", &[], true, &[], false),
            Texture => ("Image Texture", "A picture file (PNG, JPG, BMP, TGA, DDS).", &["UV"], true, &[], false),
            Color => ("Colour", "A fixed colour.", &[], true, &[], true),
            Value => ("Value", "A fixed number.", &[], true, &[("Value", 0.0, 4.0, 0.5)], false),
            Uv => ("UV", "Texture coordinates, scaled and scrolling.", &[], true, &[("Scale", 0.05, 50.0, 1.0), ("Scroll X", -2.0, 2.0, 0.0), ("Scroll Y", -2.0, 2.0, 0.0)], false),
            Time => ("Time", "Seconds since the start, for animation.", &[], true, &[("Speed", -10.0, 10.0, 1.0)], false),
            Fresnel => ("Fresnel", "Bright at grazing angles (edges).", &[], true, &[("Power", 0.5, 10.0, 3.0)], false),
            Noise => ("Noise", "Smooth random pattern.", &["UV"], true, &[("Scale", 0.5, 200.0, 12.0), ("Speed", 0.0, 5.0, 0.0)], false),
            FacingUp => ("Facing Up", "1 where the surface points at the sky (snow, wetness on top).", &[], true, &[("Sharpness", 0.5, 8.0, 2.0)], false),
            Mix => ("Mix", "Blend A to B by Factor.", &["A", "B", "Factor"], true, &[("Factor", 0.0, 1.0, 0.5)], false),
            Multiply => ("Multiply", "A × B.", &["A", "B"], true, &[], false),
            Add => ("Add", "A + B.", &["A", "B"], true, &[], false),
            Contrast => ("Ramp", "Remap: below Low is 0, above High is 1.", &["A"], true, &[("Low", 0.0, 1.0, 0.3), ("High", 0.0, 1.0, 0.7)], false),
            Invert => ("Invert", "1 − A.", &["A"], true, &[], false),
        };
        MatNodeInfo { title, about, inputs, output, params, color_param }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MatNode {
    pub id: u32,
    pub kind: MatNodeKind,
    pub pos: [f32; 2],
    pub f: [f32; 4],
    pub path: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MatLink {
    pub from: u32,
    pub to: u32,
    pub slot: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MatGraph {
    pub nodes: Vec<MatNode>,
    pub links: Vec<MatLink>,
    pub next_id: u32,
}

impl MatGraph {
    /// A starting graph: the model's texture straight into the output.
    pub fn starter() -> Self {
        let mut g = Self { nodes: vec![], links: vec![], next_id: 1 };
        let b = g.add(MatNodeKind::BaseTexture, [20.0, 60.0]);
        let o = g.add(MatNodeKind::Output, [360.0, 40.0]);
        g.connect(b, o, 0);
        g
    }

    pub fn add(&mut self, kind: MatNodeKind, pos: [f32; 2]) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        let mut f = [0.0; 4];
        let info = kind.info();
        for (i, p) in info.params.iter().enumerate() {
            f[i] = p.3;
        }
        if info.color_param {
            f = [0.9, 0.6, 0.3, 1.0];
        }
        self.nodes.push(MatNode { id, kind, pos, f, path: None });
        id
    }

    pub fn node(&self, id: u32) -> Option<&MatNode> {
        self.nodes.iter().find(|n| n.id == id)
    }
    pub fn node_mut(&mut self, id: u32) -> Option<&mut MatNode> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }

    fn reaches(&self, a: u32, b: u32) -> bool {
        let mut stack = vec![a];
        let mut seen = vec![];
        while let Some(n) = stack.pop() {
            if n == b {
                return true;
            }
            if seen.contains(&n) {
                continue;
            }
            seen.push(n);
            stack.extend(self.links.iter().filter(|l| l.from == n).map(|l| l.to));
        }
        false
    }

    pub fn connect(&mut self, from: u32, to: u32, slot: usize) {
        let (Some(f), Some(t)) = (self.node(from), self.node(to)) else { return };
        if !f.kind.info().output || slot >= t.kind.info().inputs.len() || from == to || self.reaches(to, from) {
            return;
        }
        self.links.retain(|l| !(l.to == to && l.slot == slot));
        self.links.push(MatLink { from, to, slot });
    }

    pub fn remove(&mut self, id: u32) {
        if self.node(id).map(|n| n.kind) == Some(MatNodeKind::Output) {
            return;
        }
        self.nodes.retain(|n| n.id != id);
        self.links.retain(|l| l.from != id && l.to != id);
    }

    pub fn texture_paths(&self) -> Vec<String> {
        self.nodes.iter().filter(|n| n.kind == MatNodeKind::Texture).filter_map(|n| n.path.clone()).collect()
    }

    /// GLSL for `custom_material(...)` and the texture files bound to u_ctex0..3, in order.
    pub fn compile(&self) -> (String, Vec<String>) {
        let mut code = String::new();
        let mut textures: Vec<String> = Vec::new();
        let mut done: Vec<u32> = Vec::new();
        let Some(out) = self.nodes.iter().find(|n| n.kind == MatNodeKind::Output) else {
            return (EMPTY_CUSTOM.to_string(), vec![]);
        };
        let mut body = String::new();
        let input_of = |id: u32, slot: usize| self.links.iter().find(|l| l.to == id && l.slot == slot).map(|l| l.from);
        fn emit(g: &MatGraph, id: u32, body: &mut String, done: &mut Vec<u32>, textures: &mut Vec<String>, depth: usize) {
            if done.contains(&id) || depth > 64 {
                return;
            }
            let Some(n) = g.node(id) else { return };
            let ins: Vec<Option<u32>> = (0..n.kind.info().inputs.len()).map(|s| g.links.iter().find(|l| l.to == id && l.slot == s).map(|l| l.from)).collect();
            for i in ins.iter().flatten() {
                emit(g, *i, body, done, textures, depth + 1);
            }
            let inp = |s: usize, def: &str| ins.get(s).copied().flatten().map(|i| format!("n{i}")).unwrap_or_else(|| def.to_string());
            let f = n.f;
            let expr = match n.kind {
                MatNodeKind::Output => return,
                MatNodeKind::BaseTexture => "vec4(base, alpha)".to_string(),
                MatNodeKind::Texture => {
                    let slot = match &n.path {
                        Some(p) if textures.len() < 4 || textures.contains(p) => {
                            if !textures.contains(p) {
                                textures.push(p.clone());
                            }
                            textures.iter().position(|t| t == p).unwrap_or(0) as i32
                        }
                        _ => -1,
                    };
                    let uv = inp(0, "vec4(uv, 0.0, 0.0)");
                    if slot >= 0 { format!("cm_ta(texture(u_ctex{slot}, ({uv}).xy), u_ctexa{slot})") } else { "vec4(1.0, 0.0, 1.0, 1.0)".to_string() }
                }
                MatNodeKind::Color => format!("vec4({:.4}, {:.4}, {:.4}, 1.0)", f[0], f[1], f[2]),
                MatNodeKind::Value => format!("vec4({:.4})", f[0]),
                MatNodeKind::Uv => format!("vec4(uv * {:.4} + vec2({:.4}, {:.4}) * t, 0.0, 0.0)", f[0], f[1], f[2]),
                MatNodeKind::Time => format!("vec4(t * {:.4})", f[0]),
                MatNodeKind::Fresnel => format!("vec4(pow(1.0 - max(dot(n, v), 0.0), {:.4}))", f[0]),
                MatNodeKind::Noise => format!("vec4(cm_noise(({}).xy * {:.4} + vec2(t * {:.4})))", inp(0, "vec4(uv, 0.0, 0.0)"), f[0], f[1]),
                MatNodeKind::FacingUp => format!("vec4(pow(clamp(n.y, 0.0, 1.0), {:.4}))", f[0]),
                MatNodeKind::Mix => format!("mix({}, {}, ({}).x)", inp(0, "vec4(0.0)"), inp(1, "vec4(1.0)"), inp(2, &format!("vec4({:.4})", f[0]))),
                MatNodeKind::Multiply => format!("({}) * ({})", inp(0, "vec4(1.0)"), inp(1, "vec4(1.0)")),
                MatNodeKind::Add => format!("({}) + ({})", inp(0, "vec4(0.0)"), inp(1, "vec4(0.0)")),
                MatNodeKind::Contrast => format!("smoothstep(vec4({:.4}), vec4(max({:.4}, {:.4} + 0.001)), {})", f[0], f[1], f[0], inp(0, "vec4(0.5)")),
                MatNodeKind::Invert => format!("vec4(1.0) - ({})", inp(0, "vec4(0.0)")),
            };
            body.push_str(&format!("    vec4 n{id} = {expr};\n"));
            done.push(id);
        }
        for s in 0..6 {
            if let Some(src) = input_of(out.id, s) {
                emit(self, src, &mut body, &mut done, &mut textures, 0);
            }
        }
        let assign = [
            "    base = n{}.rgb;\n",
            "    rough = clamp(n{}.x, 0.02, 1.0);\n",
            "    metal = clamp(n{}.x, 0.0, 1.0);\n",
            "    emis += n{}.rgb;\n",
            "    alpha *= clamp(n{}.a, 0.0, 1.0);\n",
            "    nmap = n{}.rgb; use_nmap = 1.0;\n",
        ];
        for (s, a) in assign.iter().enumerate() {
            if let Some(src) = input_of(out.id, s) {
                body.push_str(&a.replace("{}", &src.to_string()));
            }
        }
        for i in 0..4 {
            code.push_str(&format!("uniform sampler2D u_ctex{i};\nuniform float u_ctexa{i};\n"));
        }
        // a picture's alpha: its own alpha channel, or (a file without one, e.g. a black-and-white
        // mask) its red, as the Alpha socket read before
        code.push_str("vec4 cm_ta(vec4 c, float has_alpha) { return vec4(c.rgb, has_alpha > 0.5 ? c.a : c.r); }\n");
        code.push_str("float cm_hash(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }\n");
        code.push_str("float cm_noise(vec2 p) { vec2 i = floor(p); vec2 f = fract(p); f = f * f * (3.0 - 2.0 * f);\n  return mix(mix(cm_hash(i), cm_hash(i + vec2(1, 0)), f.x), mix(cm_hash(i + vec2(0, 1)), cm_hash(i + vec2(1, 1)), f.x), f.y); }\n");
        code.push_str("void custom_material(inout vec3 base, inout float rough, inout float metal, inout vec3 emis, inout float alpha, inout vec3 nmap, inout float use_nmap, vec2 uv, vec3 n, vec3 v, float t) {\n");
        code.push_str(&body);
        code.push_str("}\n");
        (code, textures)
    }
}

pub const EMPTY_CUSTOM: &str = "void custom_material(inout vec3 base, inout float rough, inout float metal, inout vec3 emis, inout float alpha, inout vec3 nmap, inout float use_nmap, vec2 uv, vec3 n, vec3 v, float t) {}\n";

// ------------------------------------------------------------------ user presets on disk

/// Presets the person saved themselves: reused in every project.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UserPresets {
    pub materials: Vec<(String, MaterialFx)>,
    pub light_rigs: Vec<(String, Vec<SceneLight>)>,
    pub screen_stacks: Vec<(String, crate::effects::EffectGraph)>,
    /// Who made each saved light rig, by rig name (materials and screen stacks carry theirs).
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub light_rig_credits: std::collections::BTreeMap<String, crate::effects::Credit>,
}

pub fn presets_path() -> PathBuf {
    crate::ui::home::config_dir().join("presets.json")
}

impl UserPresets {
    pub fn load() -> Self {
        std::fs::read_to_string(presets_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }
    pub fn save(&self) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        crate::prefs::write_atomic(&presets_path(), &text)
    }
}

/// Built-in light rigs.
pub fn builtin_light_rigs() -> Vec<(&'static str, Vec<SceneLight>)> {
    let l = |kind, name: &str, color: [f32; 3], intensity, position: [f32; 3], pitch, yaw, cone| SceneLight {
        name: name.to_string(),
        kind,
        enabled: true,
        color,
        intensity,
        position,
        pitch,
        yaw,
        range: 60.0,
        cone,
        softness: 0.35,
    };
    vec![
        (
            "Studio three-point",
            vec![
                l(LightKind::Spot, "Key", [1.0, 0.95, 0.88], 3.0, [-14.0, 24.0, -18.0], -40.0, 35.0, 35.0),
                l(LightKind::Point, "Fill", [0.7, 0.8, 1.0], 1.0, [16.0, 12.0, -14.0], 0.0, 0.0, 30.0),
                l(LightKind::Spot, "Rim", [1.0, 1.0, 1.0], 3.5, [0.0, 22.0, 16.0], -40.0, 180.0, 40.0),
            ],
        ),
        (
            "Concert spots",
            vec![
                l(LightKind::Spot, "Pink spot", [1.0, 0.3, 0.6], 5.0, [-12.0, 34.0, -6.0], -65.0, 60.0, 18.0),
                l(LightKind::Spot, "Blue spot", [0.3, 0.5, 1.0], 5.0, [12.0, 34.0, -6.0], -65.0, -60.0, 18.0),
                l(LightKind::Spot, "Back white", [1.0, 1.0, 1.0], 4.0, [0.0, 30.0, 14.0], -55.0, 180.0, 25.0),
            ],
        ),
        (
            "Warm room",
            vec![
                l(LightKind::Point, "Lamp", [1.0, 0.7, 0.4], 2.5, [-10.0, 14.0, -6.0], 0.0, 0.0, 30.0),
                l(LightKind::Point, "Window bounce", [0.6, 0.75, 1.0], 0.8, [12.0, 18.0, 8.0], 0.0, 0.0, 30.0),
            ],
        ),
        (
            "Night city",
            vec![
                l(LightKind::Point, "Neon magenta", [1.0, 0.2, 0.7], 3.0, [-10.0, 8.0, 4.0], 0.0, 0.0, 30.0),
                l(LightKind::Point, "Neon cyan", [0.2, 0.9, 1.0], 3.0, [10.0, 10.0, 2.0], 0.0, 0.0, 30.0),
                l(LightKind::Directional, "Moon", [0.5, 0.6, 1.0], 0.3, [0.0, 30.0, 0.0], -50.0, 150.0, 30.0),
            ],
        ),
    ]
}

/// A part's outline: (width in the model's units, colour) or None for no outline. `pmx_on`,
/// `pmx_size` and `pmx_colour` are the model's own (after morphs); `alpha` is the part's
/// opacity now, so a part a morph hides loses its outline too.
pub fn part_outline(pmx_on: bool, pmx_size: f32, pmx_colour: [f32; 4], alpha: f32, fx: &MaterialFx) -> Option<(f32, [f32; 4])> {
    if alpha <= 0.001 || matches!(fx.special, Special::Glass | Special::Water) {
        return None;
    }
    let size = match fx.edge_mode {
        0 if pmx_on && pmx_size > 0.0 => pmx_size,
        1 => if pmx_size > 0.0 { pmx_size } else { 1.0 },
        _ => return None,
    } * fx.edge_width;
    if size <= 0.0 {
        return None;
    }
    let c = if fx.edge_own_colour { [fx.edge_colour[0], fx.edge_colour[1], fx.edge_colour[2], 1.0] } else { pmx_colour };
    Some((size, c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_material_settings_open_with_the_new_toon_settings_left_as_the_model_has_them() {
        // If this fails, a project saved before per-part looks, ramps, outlines and face
        // settings existed changes how its materials look when opened, or a part's own look
        // isn't saved.
        let old: MaterialFx = serde_json::from_str(r#"{"base":"Skin","rough":0.4}"#).unwrap();
        assert_eq!(old.look, None, "the part follows its model's look");
        assert_eq!(old.ramp_mode, 0, "the model's own toon texture");
        assert_eq!((old.edge_mode, old.edge_width, old.edge_own_colour, old.edge_far_thin), (0, 1.0, false, 0.0), "the model's own outline");
        assert_eq!((old.sphere_mode, old.sphere_map.clone()), (0, None), "the model's own sphere map");
        assert_eq!(old.face_shadow, 0, "shaded like any part");
        assert_eq!((old.hair_role, old.through_hair), (0, 0.0), "no hair shadow, nothing through hair");
        assert!(!old.keep_colours, "the look's own colours");
        let mut m = MaterialFx::from_preset(MatPreset::Skin, 0.55);
        m.look = Some(crate::effects::ModelLook::Realistic);
        let back: MaterialFx = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert_eq!(back, m);
    }

    #[test]
    fn game_toon_marks_the_face_hair_and_eyes_by_name_and_copying_keeps_the_rest_of_the_part() {
        // If this fails, the Game toon button gives the wrong part the face's flat shade or
        // hair shadow, eyes don't show through the fringe (or eye whites smudge it), a seam named
        // with 目 counts as an eye, or "Use for every … part" overwrites a part's roughness and maps.
        use ToonPart as T;
        for (n, k) in [("face1", T::Face), ("顔", T::Face), ("eyes", T::Eyes), ("eyelashes", T::Eyes), ("眉", T::Eyes), ("hair 3", T::Hair), ("前髪", T::Hair), ("肌", T::Skin), ("首", T::Skin)] {
            assert_eq!(T::guess(n), k, "{n}");
        }
        assert_ne!(T::guess("tops合わせ目"), T::Eyes, "a seam isn't an eye");
        let base = MaterialFx::default();
        let face = game_toon("face1", &base);
        assert_eq!((face.face_shadow, face.hair_role, face.edge_mode), (1, 2, 1));
        let hair = game_toon("hair", &base);
        assert_eq!((hair.hair_role, hair.ramp_mode, hair.edge_mode), (1, 1, 1));
        let eyes = game_toon("eyes", &base);
        assert!(eyes.through_hair > 0.0 && eyes.edge_mode == 2 && eyes.hair_role == 0);
        assert_eq!(game_toon("eyeWhite", &base).through_hair, 0.0);
        let cloth = game_toon("socks", &base);
        assert_eq!((cloth.face_shadow, cloth.hair_role, cloth.through_hair), (0, 0, 0.0));
        let mut other = MaterialFx { rough: 0.9, normal_map: Some("n.png".into()), ..MaterialFx::from_preset(MatPreset::Skin, 0.55) };
        other.copy_toon_from(&MaterialFx { keep_colours: true, ..face.clone() });
        assert_eq!((other.face_shadow, other.hair_role, other.keep_colours, other.ramp.clone()), (1, 2, true, face.ramp.clone()));
        assert_eq!((other.rough, other.normal_map.as_deref(), other.base), (0.9, Some("n.png"), MatPreset::Skin));
    }

    #[test]
    fn a_toon_ramp_blends_between_stops_and_two_stops_in_one_place_make_a_hard_edge() {
        // If this fails, a toon ramp shades parts with the wrong colours, or a "hard" ramp
        // fades softly from shadow to light.
        let (_, hard) = builtin_ramps().into_iter().next().unwrap();
        assert_eq!(ramp_at(&hard, 0.49), [0.62, 0.58, 0.66]);
        assert_eq!(ramp_at(&hard, 0.51), [1.0, 1.0, 1.0]);
        let soft = [RampStop { at: 0.0, colour: [0.0; 3] }, RampStop { at: 1.0, colour: [1.0; 3] }];
        assert_eq!(ramp_at(&soft, 0.25), [0.25; 3]);
        assert_eq!(ramp_at(&soft, -1.0), [0.0; 3]);
        assert_eq!(ramp_at(&soft, 2.0), [1.0; 3]);
        for (n, r) in builtin_ramps() {
            assert!(r.len() <= RAMP_MAX && r.windows(2).all(|w| w[0].at <= w[1].at), "{n}");
        }
    }

    #[test]
    fn a_picture_wired_into_alpha_gives_its_transparency_and_a_mask_without_alpha_its_grey() {
        // If this fails, a texture with see-through parts plugged into a node material's Alpha
        // gives its red channel instead of its transparency, or a black-and-white mask (a file
        // without an alpha channel) stops masking.
        let mut g = MatGraph { nodes: vec![], links: vec![], next_id: 1 };
        let t = g.add(MatNodeKind::Texture, [0.0, 0.0]);
        g.nodes.iter_mut().find(|n| n.id == t).unwrap().path = Some("lace.png".into());
        let o = g.add(MatNodeKind::Output, [300.0, 0.0]);
        g.connect(t, o, 4);
        let (code, texs) = g.compile();
        assert_eq!(texs, vec!["lace.png".to_string()]);
        assert!(code.contains(&format!("vec4 n{t} = cm_ta(texture(u_ctex0,")), "{code}");
        assert!(code.contains(&format!("alpha *= clamp(n{t}.a, 0.0, 1.0);")), "{code}");
        // the per-file switch: alpha channel, else red (the old reading)
        assert!(code.contains("has_alpha > 0.5 ? c.a : c.r") && code.contains("uniform float u_ctexa0;"));
        // a single number (Value) is the same in every channel, so Alpha reads it as before
        let mut g = MatGraph { nodes: vec![], links: vec![], next_id: 1 };
        let v = g.add(MatNodeKind::Value, [0.0, 0.0]);
        let o = g.add(MatNodeKind::Output, [300.0, 0.0]);
        g.connect(v, o, 4);
        let (code, _) = g.compile();
        assert!(code.contains(&format!("vec4 n{v} = vec4(")) && code.contains(&format!("alpha *= clamp(n{v}.a, 0.0, 1.0);")), "{code}");
    }

    #[test]
    fn each_part_can_have_its_own_outline_and_a_part_a_morph_hides_has_none() {
        // If this fails, a part's outline ignores its own on/off, width or colour, an outline
        // turned on where the model had none is invisible, or a part hidden by a morph (or
        // glass) still draws its outline.
        let mut fx = MaterialFx::default();
        let pmx = [0.0, 0.0, 0.0, 1.0];
        assert_eq!(part_outline(true, 0.8, pmx, 1.0, &fx), Some((0.8, pmx)), "as the model says");
        assert_eq!(part_outline(false, 0.8, pmx, 1.0, &fx), None);
        fx.edge_mode = 2;
        assert_eq!(part_outline(true, 0.8, pmx, 1.0, &fx), None, "turned off");
        fx.edge_mode = 1;
        fx.edge_width = 2.0;
        fx.edge_own_colour = true;
        fx.edge_colour = [1.0, 0.0, 0.0];
        assert_eq!(part_outline(false, 0.0, pmx, 1.0, &fx), Some((2.0, [1.0, 0.0, 0.0, 1.0])), "on where the model had none");
        assert_eq!(part_outline(true, 0.8, pmx, 0.0, &fx), None, "hidden by a morph");
        fx.special = Special::Glass;
        assert_eq!(part_outline(true, 0.8, pmx, 1.0, &fx), None);
    }
}
