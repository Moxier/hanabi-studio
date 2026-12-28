//! Picture quality: Low / Medium / High / Ultra, one level for the view (in the preferences:
//! it depends on the computer) and one for renders (in the project). Each level is a set of
//! numbers the renderer uses: shadow map sizes, how many samples blur and ray effects take, and
//! how many particles are drawn. High is the look the app had before levels existed, so
//! projects keep their look unless someone picks another level.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Tier {
    Low,
    Medium,
    #[default]
    High,
    Ultra,
}

impl Tier {
    pub const ALL: [Tier; 4] = [Tier::Low, Tier::Medium, Tier::High, Tier::Ultra];

    pub fn label(self) -> &'static str {
        match self {
            Tier::Low => "Low",
            Tier::Medium => "Medium",
            Tier::High => "High",
            Tier::Ultra => "Ultra",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Tier::Low => "Fastest: smaller shadow maps, fewer samples (a little grain or banding), fewer particles drawn",
            Tier::Medium => "Faster: fewer samples than High, the same shadow sizes",
            Tier::High => "The usual look",
            Tier::Ultra => "Sharpest shadows and 64 refinement samples: as quick as High while you work, smoothest once still and in renders",
        }
    }
}

/// The view's quality menu: three levels of its own, or the render's own picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ViewQuality {
    Low,
    Medium,
    #[default]
    High,
    /// The render's picture: its size, level, samples and effects (older versions' view
    /// "Ultra" opens as this).
    #[serde(alias = "Ultra")]
    SameAsRender,
}

impl ViewQuality {
    pub const ALL: [ViewQuality; 4] = [ViewQuality::Low, ViewQuality::Medium, ViewQuality::High, ViewQuality::SameAsRender];

    pub fn label(self) -> &'static str {
        match self.tier() {
            Some(t) => t.label(),
            None => "Same as Render",
        }
    }

    pub fn about(self) -> &'static str {
        match self.tier() {
            Some(t) => t.about(),
            None => "The view shows what the render will write: its size, level, samples and effects (slower while you work)",
        }
    }

    /// Its own level; None for Same as Render (the render's).
    pub fn tier(self) -> Option<Tier> {
        match self {
            ViewQuality::Low => Some(Tier::Low),
            ViewQuality::Medium => Some(Tier::Medium),
            ViewQuality::High => Some(Tier::High),
            ViewQuality::SameAsRender => None,
        }
    }

    /// From a word (MCP): low, medium, high, "same as render"; "ultra" gives Same as Render.
    pub fn parse(v: &str) -> Option<ViewQuality> {
        let w = v.trim().to_ascii_lowercase().replace(['_', '-'], " ");
        match w.as_str() {
            "ultra" | "same as render" => Some(ViewQuality::SameAsRender),
            _ => ViewQuality::ALL.into_iter().find(|q| q.label().eq_ignore_ascii_case(&w)),
        }
    }
}

/// The numbers the renderer uses for one level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Budget {
    /// The main light's shadow map size (pixels per side).
    pub shadow_map: i32,
    /// Shadow edge filter radius on models in taps (0: 1 sample, 1: 3×3, 2: 5×5, 3: 7×7); the floor
    /// uses one more.
    pub shadow_taps: i32,
    /// Extra lights: shadow map size per light, and their filter radius.
    pub light_tile: i32,
    pub light_taps: i32,
    /// Bloom blur levels (each half the size of the one before).
    pub bloom_levels: usize,
    /// Light Shafts: steps along each ray, and whether the start is jittered (grain instead of
    /// banding when there are few steps).
    pub shaft_steps: i32,
    pub shaft_jitter: bool,
    /// Ambient Occlusion samples per pixel.
    pub ao_samples: i32,
    /// Depth of Field samples per pixel.
    pub dof_samples: i32,
    /// Screen Reflections: steps along each ray.
    pub ssr_steps: i32,
    /// Motion Blur: most samples (the node's own Samples, at most this).
    pub blur_samples: i32,
    /// Samples the view adds up while still, and a render takes (1: no refinement).
    pub samples: u32,
    /// Share of the particles drawn (1: all), and the most drawn.
    pub particle_share: f32,
    pub particle_cap: usize,
}

pub fn budget(t: Tier) -> Budget {
    match t {
        Tier::Low => Budget {
            samples: 1,
            shadow_map: 1024,
            shadow_taps: 1,
            light_tile: 512,
            light_taps: 1,
            bloom_levels: 3,
            shaft_steps: 16,
            shaft_jitter: true,
            ao_samples: 4,
            dof_samples: 16,
            ssr_steps: 12,
            blur_samples: 6,
            particle_share: 0.25,
            particle_cap: usize::MAX,
        },
        Tier::Medium => Budget {
            samples: 8,
            shadow_map: 2048,
            shadow_taps: 1,
            light_tile: 1024,
            light_taps: 1,
            bloom_levels: 4,
            shaft_steps: 32,
            shaft_jitter: true,
            ao_samples: 8,
            dof_samples: 32,
            ssr_steps: 24,
            blur_samples: 12,
            particle_share: 0.5,
            particle_cap: usize::MAX,
        },
        // what the renderer drew before there were levels
        Tier::High => Budget {
            samples: 16,
            shadow_map: 2048,
            shadow_taps: 1,
            light_tile: 1024,
            light_taps: 1,
            bloom_levels: 6,
            shaft_steps: 48,
            shaft_jitter: false,
            ao_samples: 12,
            dof_samples: 64,
            ssr_steps: 40,
            blur_samples: 24,
            particle_share: 1.0,
            particle_cap: usize::MAX,
        },
        // each frame as High's (quick to draw while you work), sharper shadow maps, and 4× the
        // refinement samples for the smoothness
        Tier::Ultra => Budget {
            samples: 64,
            shadow_map: 4096,
            shadow_taps: 1,
            light_tile: 2048,
            light_taps: 1,
            bloom_levels: 6,
            shaft_steps: 48,
            shaft_jitter: false,
            ao_samples: 12,
            dof_samples: 64,
            ssr_steps: 40,
            blur_samples: MAX_BLUR_SAMPLES,
            particle_share: 1.0,
            particle_cap: usize::MAX,
        },
    }
}

/// Most Motion Blur samples (Ultra and Custom; the shader's loop goes this far).
pub const MAX_BLUR_SAMPLES: i32 = 128;
/// Most bloom levels any setting can ask for (the renderer keeps this many).
pub const BLOOM_MAX_LEVELS: usize = 8;

/// Shadow map sizes offered for Custom (the renderer uses at most what the graphics card
/// takes, GL_MAX_TEXTURE_SIZE).
pub const SHADOW_SIZES: [i32; 5] = [1024, 2048, 4096, 8192, 16384];
pub const SHADOW_SIZE_LABELS: &[&str] = &["1024", "2048", "4096", "8192", "16384"];
/// Extra lights' shadow map sizes (each light's tile of the atlas, four tiles wide).
pub const LIGHT_SIZES: [i32; 4] = [512, 1024, 2048, 4096];
/// Custom's widest filter radius (15×15 taps a frame; refinement samples add up beyond that).
pub const SHADOW_MAX_RADIUS: usize = 7;
/// Most refinement samples a setting can ask for.
pub const MAX_SAMPLES: u32 = 4096;

/// Stage → Shadow quality: follow the overall level, pick one, or set each number.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShadowQuality {
    /// 0 = the overall level, 1–4 = Low…Ultra, 5 = Custom.
    pub mode: usize,
    /// Custom: index into SHADOW_SIZES.
    pub size: usize,
    /// Custom: filter radius in taps (0: one sample, 1: 3×3 … SHADOW_MAX_RADIUS).
    pub samples: usize,
    /// Custom: refinement samples for the view and renders (0: the level's).
    pub refine: u32,
    /// Edge softness, 0–1 (0.5: the usual edge). Applies at every level.
    pub softness: f32,
    /// Extra lights' shadow map size: 0 = same as the sun's (half its size), else LIGHT_SIZES[n - 1].
    pub light_size: usize,
    /// Extra lights' filter: 0 = same as the sun's, else radius n - 1 (0: one sample, 1: 3×3…).
    pub light_filter: usize,
}

impl Default for ShadowQuality {
    fn default() -> Self {
        Self { mode: 0, size: 1, samples: 1, refine: 0, softness: 0.5, light_size: 0, light_filter: 0 }
    }
}

/// The level choices a setting that can follow the overall level offers.
pub const MODES: &[&str] = &["Overall", "Low", "Medium", "High", "Ultra", "Custom"];

/// The level a 0–5 mode picks: None for Custom, the overall level for 0.
pub fn mode_tier(mode: usize, overall: Tier) -> Option<Tier> {
    match mode {
        0 => Some(overall),
        1..=4 => Some(Tier::ALL[mode - 1]),
        _ => None,
    }
}

/// Refinement samples to add up: `set` (a number chosen in the Quality popover) or the level's,
/// and at least what Custom shadows ask for.
pub fn target_samples(t: Tier, set: u32, shadow: &ShadowQuality) -> u32 {
    let base = if set > 0 { set } else { budget(t).samples };
    let sh = if shadow.mode == 5 { shadow.refine } else { 0 };
    base.max(sh).clamp(1, MAX_SAMPLES)
}

/// The numbers one effect uses: its Quality box's level (Overall: `overall`, the view's or the
/// render's), or its own numbers when Custom.
pub fn node_budget(node: &crate::effects::Node, overall: Tier) -> Budget {
    use crate::effects::NodeKind as K;
    if let Some(t) = mode_tier(node.i("Quality"), overall) {
        return budget(t);
    }
    let mut b = budget(overall);
    let n = |name: &str, lo: f32, hi: f32| node.f(name).round().clamp(lo, hi);
    match node.kind {
        K::Bloom => b.bloom_levels = n("Blur levels", 2.0, BLOOM_MAX_LEVELS as f32) as usize,
        K::LightShafts => {
            b.shaft_steps = n("Steps", 8.0, 256.0) as i32;
            b.shaft_jitter = node.b("Jitter");
        }
        K::Ssao => b.ao_samples = n("Samples", 4.0, 64.0) as i32,
        K::DepthOfField => b.dof_samples = n("Samples", 16.0, 256.0) as i32,
        K::ScreenReflections => b.ssr_steps = n("Ray steps", 8.0, 256.0) as i32,
        // its own Samples setting, up to the most there is
        K::MotionBlur => b.blur_samples = MAX_BLUR_SAMPLES,
        K::Particles => {
            b.particle_share = 1.0;
            b.particle_cap = n("Max drawn", 0.0, 1e7) as usize;
        }
        _ => {}
    }
    b
}

/// What a Quality box's level gives, in a few words ("48 steps"), for the line under it.
pub fn node_summary(node: &crate::effects::Node, overall: Tier) -> String {
    use crate::effects::NodeKind as K;
    let b = node_budget(node, overall);
    match node.kind {
        K::Bloom => format!("{} blur levels", b.bloom_levels),
        K::LightShafts => format!("{} steps{}", b.shaft_steps, if b.shaft_jitter { ", jittered" } else { "" }),
        K::Ssao => format!("{} samples", b.ao_samples),
        K::DepthOfField => format!("{} samples", b.dof_samples),
        K::ScreenReflections => format!("{} ray steps", b.ssr_steps),
        K::MotionBlur => format!("{} samples", (node.f("Samples") as i32).min(b.blur_samples)),
        K::Particles => {
            if b.particle_cap < usize::MAX {
                format!("at most {} drawn", b.particle_cap)
            } else if b.particle_share < 1.0 {
                format!("{:.0}% drawn", b.particle_share * 100.0)
            } else {
                "all drawn".into()
            }
        }
        _ => String::new(),
    }
}

/// How heavy an effect probably is, before it has been measured: by what it does, a step lighter
/// at Low or Medium and a step heavier at Ultra.
pub fn estimate(node: &crate::effects::Node, overall: Tier) -> crate::render::timing::Cost {
    use crate::effects::NodeKind as K;
    use crate::render::timing::Cost;
    let base = match node.kind {
        K::DepthOfField | K::ScreenReflections => Cost::Heavy,
        K::Particles if node.f("Amount") > 20000.0 => Cost::Heavy,
        K::Bloom | K::LightShafts | K::Ssao | K::MotionBlur | K::MirrorFloor | K::Water | K::Particles => Cost::Medium,
        _ => return Cost::Light,
    };
    match mode_tier(node.i("Quality"), overall) {
        Some(Tier::Low) | Some(Tier::Medium) => match base {
            Cost::Heavy => Cost::Medium,
            _ => Cost::Light,
        },
        Some(Tier::Ultra) => Cost::Heavy,
        _ => base,
    }
}

/// The shadow numbers the renderer uses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadows {
    pub map: i32,
    pub taps: i32,
    /// Filter spacing in shadow-map pixels (wider maps get a wider spacing so the edge keeps its
    /// width in the scene).
    pub spread: f32,
    pub light_tile: i32,
    pub light_taps: i32,
    pub light_spread: f32,
}

impl Shadows {
    /// Keep the maps within what the graphics card takes (`max_tex`; the extra lights' atlas is
    /// four tiles wide), and their filter spacing in step with the smaller maps (the spacing is
    /// in map pixels, so a map halved needs half the spacing for the same edge in the scene).
    pub fn fit_card(&mut self, max_tex: i32) {
        let (map, tile) = (self.map.min(max_tex), self.light_tile.min(max_tex / 4));
        self.spread = (self.spread * map as f32 / self.map as f32).max(0.25);
        self.light_spread = (self.light_spread * tile as f32 / self.light_tile as f32).max(0.25);
        (self.map, self.light_tile) = (map, tile);
    }
}

pub fn shadows(q: &ShadowQuality, overall: Tier) -> Shadows {
    let (map, taps, mut tile, mut ltaps) = match mode_tier(q.mode, overall) {
        Some(t) => {
            let b = budget(t);
            (b.shadow_map, b.shadow_taps, b.light_tile, b.light_taps)
        }
        None => {
            let map = SHADOW_SIZES[q.size.min(SHADOW_SIZES.len() - 1)];
            let taps = q.samples.min(SHADOW_MAX_RADIUS) as i32;
            (map, taps, map / 2, taps)
        }
    };
    // the extra lights' own size and filter, at any level
    if q.light_size > 0 {
        tile = LIGHT_SIZES[(q.light_size - 1).min(LIGHT_SIZES.len() - 1)];
    }
    if q.light_filter > 0 {
        ltaps = (q.light_filter - 1).min(SHADOW_MAX_RADIUS) as i32;
    }
    // softness 0.5 = 1.5 pixels of a 2048 map (the usual edge); never below a quarter pixel
    let s = q.softness.clamp(0.0, 1.0) * 3.0;
    Shadows {
        map,
        taps,
        spread: (s * map as f32 / 2048.0).max(0.25),
        light_tile: tile,
        light_taps: ltaps,
        light_spread: (s * tile as f32 / 1024.0).max(0.25),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn high_quality_is_the_look_the_app_had_before_quality_levels() {
        // If this fails, projects change their look when they open: High (the default) must draw
        // what the renderer drew before (2048 shadow map, 3×3 filter 1.5 pixels apart, 1024 light
        // tiles, 6 bloom levels, 48 shaft steps, 12 AO / 64 DoF samples, 40 reflection steps).
        assert_eq!(Tier::default(), Tier::High);
        let s = shadows(&ShadowQuality::default(), Tier::High);
        assert_eq!((s.map, s.taps, s.light_tile, s.light_taps), (2048, 1, 1024, 1));
        assert!((s.spread - 1.5).abs() < 1e-6 && (s.light_spread - 1.5).abs() < 1e-6);
        let b = budget(Tier::High);
        assert_eq!((b.bloom_levels, b.shaft_steps, b.shaft_jitter, b.ao_samples, b.dof_samples, b.ssr_steps), (6, 48, false, 12, 64, 40));
        assert_eq!((b.blur_samples, b.particle_share), (24, 1.0));
    }

    #[test]
    fn each_level_up_costs_at_least_as_much_as_the_one_below() {
        // If this fails, a higher level is cheaper somewhere than a lower one (a level setting
        // that doesn't mean what it says).
        for w in Tier::ALL.windows(2) {
            let (a, b) = (budget(w[0]), budget(w[1]));
            assert!(a.shadow_map <= b.shadow_map && a.shadow_taps <= b.shadow_taps && a.light_tile <= b.light_tile);
            assert!(a.bloom_levels <= b.bloom_levels && a.shaft_steps <= b.shaft_steps && a.ao_samples <= b.ao_samples);
            assert!(a.dof_samples <= b.dof_samples && a.ssr_steps <= b.ssr_steps && a.blur_samples <= b.blur_samples);
            assert!(a.particle_share <= b.particle_share);
            assert!(b.bloom_levels <= BLOOM_MAX_LEVELS);
        }
        let (lo, ul) = (budget(Tier::Low), budget(Tier::Ultra));
        assert!(lo.shadow_map * 4 == ul.shadow_map && lo.samples * 64 == ul.samples, "Low and Ultra far apart");
        let hi = budget(Tier::High);
        assert_eq!((ul.dof_samples, ul.ao_samples, ul.shadow_taps), (hi.dof_samples, hi.ao_samples, hi.shadow_taps), "Ultra draws each frame like High (quick while working); its extra comes from samples");
    }

    #[test]
    fn an_effects_quality_box_overrides_the_overall_level_and_custom_uses_its_own_numbers() {
        // If this fails, an effect's Quality box is ignored: Overall must follow the view's or
        // render's level, a level must hold whatever the overall one, Custom must use the box's
        // numbers, and every heavy effect must have the box.
        use crate::effects::{Node, NodeKind, PVal};
        let has_quality_box = |k: NodeKind| k.info().params.iter().any(|p| p.quality);
        for k in [NodeKind::Bloom, NodeKind::LightShafts, NodeKind::Ssao, NodeKind::DepthOfField, NodeKind::ScreenReflections, NodeKind::MotionBlur, NodeKind::Particles] {
            assert!(has_quality_box(k), "{k:?} has a Quality box");
            let info = k.info();
            let first_q = info.params.iter().position(|p| p.quality).unwrap();
            assert_eq!(info.params[first_q].name, "Quality", "{k:?}: the level comes first in the box");
            // values are stored by position: the box was added at the end, and settings added
            // later come after it (Ambient Occlusion's lighting settings), never inside it
            let n_q = info.params.iter().filter(|p| p.quality).count();
            assert!(info.params[first_q..first_q + n_q].iter().all(|p| p.quality), "{k:?}: the box's settings are together");
        }
        assert!(!has_quality_box(NodeKind::Vignette), "light effects have no box");
        let mut n = Node::new(1, NodeKind::LightShafts, [0.0, 0.0]);
        assert_eq!(node_budget(&n, Tier::Low).shaft_steps, 16, "Overall follows the level");
        assert_eq!(node_budget(&n, Tier::Medium).shaft_steps, 32);
        n.set("Quality", PVal::I(1));
        assert_eq!(node_budget(&n, Tier::Ultra).shaft_steps, 16, "Low whatever the overall level");
        n.set("Quality", PVal::I(5));
        n.set("Steps", PVal::F(100.0));
        n.set("Jitter", PVal::B(true));
        let b = node_budget(&n, Tier::Low);
        assert_eq!((b.shaft_steps, b.shaft_jitter), (100, true), "Custom uses the box's numbers");
        assert_eq!(node_summary(&n, Tier::Low), "100 steps, jittered");
        let mut p = Node::new(2, NodeKind::Particles, [0.0, 0.0]);
        p.set("Quality", PVal::I(5));
        p.set("Max drawn", PVal::F(500.0));
        assert_eq!((node_budget(&p, Tier::Low).particle_cap, node_budget(&p, Tier::Low).particle_share), (500, 1.0));
    }

    #[test]
    fn custom_values_reach_past_the_levels_and_set_the_refinement_count() {
        // If this fails, Custom is capped below what it offers (the old hidden 3-tap limit, a
        // 4096 map at most) or its sample count is ignored.
        let q = ShadowQuality { mode: 5, size: 4, samples: SHADOW_MAX_RADIUS, refine: 512, softness: 0.5, ..ShadowQuality::default() };
        let s = shadows(&q, Tier::Low);
        assert_eq!((s.map, s.taps), (16384, 7));
        assert_eq!(target_samples(Tier::Low, 0, &q), 512, "Custom shadows' samples win over Low's 1");
        assert_eq!(target_samples(Tier::High, 0, &ShadowQuality::default()), 16);
        assert_eq!(target_samples(Tier::High, 300, &ShadowQuality::default()), 300, "a chosen count");
        assert_eq!(target_samples(Tier::High, 1 << 20, &ShadowQuality::default()), MAX_SAMPLES);
    }

    #[test]
    fn maps_cut_down_to_the_cards_limit_keep_their_edge_in_the_scene() {
        // If this fails, on a card that takes smaller textures than asked for, the extra lights'
        // (or main light's) shadow edges come out wider or blurrier than set.
        let q = ShadowQuality { mode: 5, size: 4, samples: 1, refine: 0, softness: 0.5, ..ShadowQuality::default() };
        let mut s = shadows(&q, Tier::High);
        let (map, tile, spread, lspread) = (s.map, s.light_tile, s.spread, s.light_spread);
        s.fit_card(8192);
        assert_eq!((s.map, s.light_tile), (8192, 2048));
        assert!((s.spread / s.map as f32 - spread / map as f32).abs() < 1e-6, "same edge width");
        assert!((s.light_spread / s.light_tile as f32 - lspread / tile as f32).abs() < 1e-6, "same edge width for extra lights");
        let before = s;
        s.fit_card(16384);
        assert_eq!(s, before, "a card that takes it all changes nothing");
    }

    #[test]
    fn shadow_quality_follows_the_overall_level_unless_set() {
        // If this fails, Stage → Shadow quality ignores its own setting or the overall level.
        let mut q = ShadowQuality::default();
        assert_eq!(shadows(&q, Tier::Low).map, 1024, "Overall follows the level");
        assert_eq!(shadows(&q, Tier::Ultra).map, 4096);
        q.mode = 4;
        assert_eq!(shadows(&q, Tier::Low).map, 4096, "Ultra whatever the overall level");
        q.mode = 5;
        q.size = 0;
        q.samples = 3;
        let s = shadows(&q, Tier::Ultra);
        assert_eq!((s.map, s.taps, s.light_tile, s.light_taps), (1024, 3, 512, 3), "Custom uses its own numbers");
        // the edge keeps its width in the scene whatever the map size
        assert!((s.spread / s.map as f32 - shadows(&ShadowQuality::default(), Tier::Ultra).spread / 4096.0).abs() < 1e-6);
        q.softness = 0.0;
        assert_eq!(shadows(&q, Tier::High).spread, 0.25, "softness 0 is a hard edge, not a broken filter");
    }
    #[test]
    fn motion_blur_reaches_128_samples_at_ultra_and_custom_and_its_line_shows_what_is_used() {
        // If this fails, Motion Blur's 128 samples don't reach the picture (the shader's loop or
        // a level's cap stops earlier), High's picture changes (it stays at 24), or the line under
        // Quality shows the slider's number instead of the level's cap.
        use crate::effects::{Node, NodeKind, PVal};
        assert!(crate::render::shaders::FX_FS.contains("for (int i = 1; i < 128; i++) {"), "the blur loop goes to 128");
        let mut n = Node::new(1, NodeKind::MotionBlur, [0.0, 0.0]);
        n.set("Samples", PVal::F(100.0));
        assert_eq!(node_summary(&n, Tier::High), "24 samples", "High caps at 24, and the line says so");
        assert_eq!(node_summary(&n, Tier::Ultra), "100 samples");
        n.set("Quality", PVal::I(5));
        n.set("Samples", PVal::F(128.0));
        assert_eq!(node_budget(&n, Tier::Low).blur_samples, MAX_BLUR_SAMPLES, "Custom: up to 128 whatever the overall level");
        assert_eq!(node_summary(&n, Tier::Low), "128 samples");
        assert_eq!(budget(Tier::High).blur_samples, 24, "High's picture as before");
        let p = NodeKind::MotionBlur.info().params.into_iter().find(|p| p.name == "Samples").unwrap();
        assert!(matches!(p.kind, crate::effects::PKind::Float(_, max, _) if max == MAX_BLUR_SAMPLES as f32), "the slider reaches 128");
    }

    #[test]
    fn extra_lights_shadows_are_the_suns_unless_set_and_old_projects_keep_theirs() {
        // If this fails, extra lights' shadows change size or edge in projects that never set
        // them (Same as sun: half the sun's map, its filter), or their own size / filter is ignored.
        let old: ShadowQuality = serde_json::from_str(r#"{"mode":5,"size":2,"samples":2,"refine":0,"softness":0.5}"#).unwrap();
        assert_eq!((old.light_size, old.light_filter), (0, 0), "a project saved before has Same as sun");
        for t in Tier::ALL {
            let b = budget(t);
            let s = shadows(&ShadowQuality::default(), t);
            assert_eq!((s.light_tile, s.light_taps), (b.light_tile, b.light_taps), "{t:?}: the level's numbers");
        }
        let s = shadows(&old, Tier::High);
        assert_eq!((s.light_tile, s.light_taps), (2048, 2), "Custom: half the sun's 4096 and its filter");
        let mut q = ShadowQuality { light_size: 4, light_filter: 1, ..ShadowQuality::default() };
        let s = shadows(&q, Tier::Low);
        assert_eq!((s.light_tile, s.light_taps), (4096, 0), "own size and a one-sample filter at any level");
        assert_eq!((s.map, s.taps), (1024, 1), "the sun keeps the level's");
        q.light_filter = 99;
        assert_eq!(shadows(&q, Tier::High).light_taps, SHADOW_MAX_RADIUS as i32, "never past the widest filter");
    }
}
