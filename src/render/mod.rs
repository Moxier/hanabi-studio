//! The renderer: shadows, reflections, toon/realistic characters, stage, particles, beams,
//! the effect-node post chain and the final colour grade. OpenGL 3.3 through glow.

pub mod gl;
pub mod pick;
pub mod shaders;
pub mod timing;

use crate::effects::{EffectGraph, MatPreset, Node, NodeKind, ParticleInstance, ParticleSim, SCENE};
use crate::material::{LightKind, MaterialFx, Special};
use crate::grade::ColorGrade;
use crate::model::{SphereMode, Toon};
use crate::scene::{ModelInstance, Scene};
use gl::{as_bytes, compile, MsTarget, Program, Target};
use glam::{Mat4, Vec2, Vec3, Vec4};
use glow::HasContext;
use rayon::prelude::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

struct GpuModel {
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    dyn_vbo: glow::Buffer,
    ebo: glow::Buffer,
    bone_tex: glow::Texture,
    nbones: i32,
    textures: Vec<Option<glow::Texture>>,
    toon_rows: Vec<f32>,
    /// Per material: centre in bind pose and the bone that carries it (for luminous lights).
    centroids: Vec<(Vec3, usize)>,
    /// Vertex, index and bone counts of the model it was made from, to catch a mix-up.
    shape: (usize, usize, usize),
}

/// Inputs shared by every draw of one pass.
struct DrawCtx<'a> {
    view: Mat4,
    proj: Mat4,
    light_vp: Mat4,
    eye: Vec3,
    vp: Vec2,
    mirror: Mat4,
    clip: Vec4,
    style: &'a Node,
    use_shadow: bool,
    mode: i32,
    light_dir: Vec3,
    light_color: Vec3,
}

#[derive(Default)]
struct TargetSet {
    ms: Option<MsTarget>,
    scene_t: Option<Target>,
    reflect: Option<Target>,
    pool: Vec<Target>,
    bloom: Vec<Target>,
    output: Option<Target>,
    // each slot has its own shadow maps, so the view never draws over a render's between its
    // samples (and their sizes may differ)
    shadow: Option<Target>,
    xshadow: Option<Target>,
    xshadow_layout: (i32, i32, i32),
}

/// Uniforms for the physically based Ray Lighting path.
#[derive(Clone, Copy, Debug)]
struct RayUniforms {
    /// The sun's strength per colour (Manual: Sun strength in all three).
    sun: Vec3,
    skylight: f32,
    /// Sky light left in the sun's shadow (after Shadow strength), and the sky's two parts.
    sky_shade: f32,
    sky_diff: f32,
    sky_refl: f32,
    /// What reaches a part in full shadow, per colour (0: nothing, the usual shadow).
    shadow_fill: Vec3,
    sky_top: Vec3,
    sky_hor: Vec3,
    ground: Vec3,
    spec: f32,
    emissive: f32,
}

/// The floor's shadow: how dark it gets in full shadow (at most 0.55, at Shadow strength 1) and
/// the colour that still reaches it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct FloorShadow {
    dark: f32,
    colour: Vec3,
}

impl RayUniforms {
    /// From a Ray Lighting node, the light's direction and the sky's colours.
    fn of(r: &Node, light_dir: Vec3, sky_top: Vec3, sky_hor: Vec3, ground: Vec3) -> Self {
        let sun = match r.i("Sun mode") {
            1 => sun_through_air(light_dir, r.f("Haze")) * r.f("Sun strength"),
            _ => Vec3::splat(r.f("Sun strength")),
        };
        let k = r.f("Shadow strength").clamp(0.0, 1.0);
        let shade = r.f("Sky light in shade");
        RayUniforms {
            sun,
            skylight: r.f("Sky light"),
            // weaker shadows leave more sky light in them too (all of it at 0)
            sky_shade: shade + (1.0 - shade) * (1.0 - k),
            sky_diff: r.f("Sky diffuse"),
            sky_refl: r.f("Sky reflection"),
            shadow_fill: Vec3::ONE.lerp(r.c("Shadow colour"), k),
            sky_top,
            sky_hor,
            ground,
            spec: r.f("Specular"),
            emissive: r.f("Emissive"),
        }
    }
}

/// How much of the usual shadow the sun throws, 0 to 1, with `sun` and `sky` against Ray Lighting's
/// defaults (1). A shadow is what the sun adds and the sky doesn't fill: the floor's is 0.55 dark at
/// the defaults (0.45 left, 0.1725 in linear light), lighter with less sun or more sky, none
/// without a sun.
fn shadow_share(sun: f32, sky: f32) -> f32 {
    const SKY: f32 = 0.1725;
    let (sun, sky) = (sun.max(0.0) * (1.0 - SKY), sky.max(0.0) * SKY);
    if sun <= 0.0 {
        return 0.0;
    }
    ((1.0 - (sky / (sun + sky)).powf(1.0 / 2.2)) / 0.55).min(1.0)
}

impl FloorShadow {
    /// `sun` and `sky`: see `shadow_share`.
    fn of(strength: f32, colour: Vec3, sun: f32, sky: f32) -> Self {
        Self { dark: 0.55 * shadow_share(sun, sky) * strength.clamp(0.0, 1.0), colour }
    }
}

/// By sun height: the sun's colour and brightness after its way through the air, 1 in each colour
/// straight overhead (so Sun strength is the noon sun). Relative air mass from Kasten & Young
/// (1989); the air's optical depth at 680 / 550 / 440 nm from Rayleigh scattering (Bucholtz 1995)
/// and haze (Ångström's formula, α = 1.3, turbidity β = 0.4 × Haze). Fades out just below the
/// horizon. `dir` is the way the light travels.
pub fn sun_through_air(dir: Vec3, haze: f32) -> Vec3 {
    let up = -dir.normalize_or(Vec3::NEG_Y).y;
    let el = up.clamp(-1.0, 1.0).asin().to_degrees();
    let air = |h: f32| 1.0 / (h.to_radians().sin() + 0.50572 * (h + 6.07995).powf(-1.6364));
    // the air above the noon sun is already in Sun strength
    let mass = air(el.max(0.0)) - air(90.0);
    let beta = 0.4 * haze.clamp(0.0, 1.0);
    let t = |l: f32| {
        let rayleigh = 0.008569 * l.powi(-4) * (1.0 + 0.0113 * l.powi(-2) + 0.00013 * l.powi(-4));
        let aerosol = beta * l.powf(-1.3);
        (-(rayleigh + aerosol) * mass).exp()
    };
    let fade = ((el + 2.0) / 2.0).clamp(0.0, 1.0);
    Vec3::new(t(0.68), t(0.55), t(0.44)) * fade * fade * (3.0 - 2.0 * fade)
}

#[derive(Default, Clone, Debug)]
pub struct RenderStats {
    pub draw_calls: u32,
    pub triangles: u64,
    pub particles: usize,
    pub gpu_ms: f32,
}

pub struct FrameParams<'a> {
    pub scene: &'a Scene,
    pub graph: &'a EffectGraph,
    pub grade: &'a ColorGrade,
    pub width: i32,
    pub height: i32,
    /// Seconds since the previous rendered frame (drives particles).
    pub dt: f32,
    /// Absolute scene time in seconds (drives water and beams).
    pub time: f32,
    pub msaa: bool,
    pub show_floor: bool,
    /// The floor grid (the view's Grid setting; in renders only with "Grid in renders").
    pub show_grid: bool,
    /// Grid line strength, 0–2 (Preferences → Grid strength; 1 = the usual look).
    pub grid_strength: f32,
    /// 0 = interactive viewport, 1 = offline render (separate buffers).
    pub slot: usize,
    /// Squeeze of the camera's framing (render-area guide in the viewport): the frame shown
    /// smaller inside a wider view. None: the camera's own framing.
    pub frame_scale: Option<Vec2>,
    /// Onion-skin ghosts (viewport only).
    pub ghosts: &'a [Ghost],
    /// On-mesh picking: tint this model's surface driven by the masked bones (viewport only).
    pub pick_tint: Option<(u64, &'a [u32])>,
    /// Materials page: whole parts to tint, (model id, material) (view only).
    pub mat_tint: &'a [(u64, usize)],
    /// Parts hidden in the view to see what's what (Materials page eye / Solo): never in
    /// renders, never saved.
    pub hidden: &'a std::collections::HashSet<(u64, usize)>,
    /// The background picture or video frame (None: the background colour only).
    pub backdrop: Option<BackdropFrame>,
    /// Half the size of the render area in clip space: (1, 1), or smaller in the viewport while
    /// it shows the render area inside a wider view (so the background sits where the render
    /// will have it).
    pub frame_area: Vec2,
    /// Picture quality: the view's level or the render's (Low…Ultra).
    pub quality: crate::quality::Tier,
    /// Progressive refinement: None draws one plain frame; Some(k) draws sample k of the same
    /// picture (jittered; 0 is the plain frame and starts over) and shows the average so far.
    pub sample: Option<u32>,
    /// Motion Blur from this camera (Same as Render: the camera one video frame earlier, or the
    /// camera itself for none). None: from the last picture drawn in this slot (a video's frames).
    pub prev_camera: Option<crate::scene::CameraState>,
    /// Auto Exposure takes this picture's brightness at once instead of easing to it.
    pub adapt_now: bool,
    /// The view's aids the user switched on (Show focus, the before / after split): never in a
    /// render, nor on the Render page.
    pub aids: bool,
}

/// The Color page's before / after split is an aid for the view (see `FrameParams::aids`).
fn split_shown(g: &ColorGrade, aids: bool) -> bool {
    g.split_compare && aids
}

/// A background picture or video frame to draw (see backdrop.rs).
#[derive(Clone)]
pub struct BackdropFrame {
    /// What the pixels are (the file and the video frame), to upload them only when they change.
    pub key: (PathBuf, i64),
    pub image: std::sync::Arc<crate::backdrop::Image>,
    pub fit: crate::backdrop::BgFit,
    pub opacity: f32,
    /// Over the finished picture (a reference to match poses against) instead of behind it.
    pub overlay: bool,
}

/// A see-through copy of a model in another pose (onion skin).
pub struct Ghost {
    pub model_id: u64,
    pub skin: Vec<Mat4>,
    /// Tint and strength.
    pub color: Vec4,
}

pub struct Renderer {
    /// The render area's height as a share of the picture (`FrameParams::frame_area`, 1 in a
    /// render): model outlines are as thick as in a render of the area alone.
    area_y: f32,
    /// A small copy of the picture for the Color page's histogram (see `read_output_small`).
    small_out: Option<Target>,
    model: Program,
    floor: Program,
    water: Program,
    sky: Program,
    backdrop: Program,
    /// The background picture on the GPU: what it shows (file, frame), its size and the texture.
    bg_tex: Option<((PathBuf, i64), (u32, u32), glow::Texture)>,
    particle: Program,
    beam: Program,
    copy: Program,
    bright: Program,
    down: Program,
    up: Program,
    bloom_mix: Program,
    fx: Program,
    grade: Program,
    empty_vao: glow::VertexArray,
    plane_vao: glow::VertexArray,
    _plane_vbo: glow::Buffer,
    quad_vbo: glow::Buffer,
    particle_vao: glow::VertexArray,
    particle_inst: glow::Buffer,
    beam_vao: glow::VertexArray,
    beam_inst: glow::Buffer,
    white: glow::Texture,
    black: glow::Texture,
    toon_atlas: glow::Texture,
    toon_pixels: Vec<u8>,
    toon_rows_used: usize,
    toon_lookup: HashMap<PathBuf, f32>,
    shadow: Option<Target>,
    /// Shadow maps of extra lights with shadows on: a 2×2 atlas, one tile per light.
    xshadow: Option<Target>,
    /// Each shadowed extra light's view and projection (its atlas tile is its place here).
    xshadow_vp: Vec<(Mat4, Mat4)>,
    /// The atlas's columns, rows and tile size (pixels) as allocated.
    xshadow_layout: (i32, i32, i32),
    /// This frame's shadow sizes and filters (Stage → Shadow quality and the overall level).
    shadow_q: crate::quality::Shadows,
    /// One pixel of this frame's sun shadow map in world units.
    shadow_px: f32,
    /// Half the blur of this frame's shadow edges in world units (sun and directional lights).
    shadow_soft: f32,
    /// The corners of the part of the view this frame shows (near to far plane, world space):
    /// shadow maps are fitted to it.
    seen_corners: Option<[Vec3; 8]>,
    /// The corners of the built-in floor the camera sees (empty: none drawn).
    seen_floor: Vec<Vec3>,
    /// Material-node picture files: whether each has an alpha channel (its node's alpha is that
    /// channel, else its red).
    file_has_alpha: HashMap<PathBuf, bool>,
    /// This frame's hidden parts (the view's `FrameParams::hidden`; none in renders).
    hidden: std::collections::HashSet<(u64, usize)>,
    /// GPU time of the view's frames, per part (for the effects' heaviness labels), and of
    /// rendered frames (pictures and videos, kept apart so the labels stay the view's).
    pub timer: timing::GpuTimer,
    pub render_timer: timing::GpuTimer,
    /// The graphics card's name (GL_RENDERER), and whether the driver reports its memory
    /// (NVIDIA's GL_NVX_gpu_memory_info; AMD and Intel on Linux report it elsewhere, see sysmon).
    pub gl_renderer: String,
    gl_vendor: String,
    /// The largest texture the graphics card takes (shadow maps stop there).
    pub max_texture: i32,
    nvx_memory: bool,
    /// Hair depth from the camera (see the model shader's u_hairmask), one per render slot
    /// (the viewport and a render can differ in size).
    hairmask: [Option<Target>; 2],
    /// Which model covers each pixel (place in the scene + 1), for "Apply to".
    objid: [Option<Target>; 2],
    /// Per slot: the running average of the samples drawn so far (RGBA32F, HDR before the grade),
    /// and the previous frame's view × projection that motion blur uses for every sample.
    accum: [Option<Target>; 2],
    mb_prev: [Option<Mat4>; 2],
    /// This frame's sample number (0: the plain frame), for the shaders' jitter.
    pub sample_k: u32,
    apply_mix: Program,
    /// The hair depth of `hair_slot` is ready for the main colour pass now.
    hairmask_live: bool,
    hair_slot: usize,
    models: HashMap<u64, GpuModel>,
    tex_cache: HashMap<PathBuf, Option<glow::Texture>>,
    /// The loaded colour LUT: (file, 3D texture, size, domain min, domain max).
    lut_tex: Option<(PathBuf, glow::Texture, usize, Vec3, Vec3)>,
    /// A LUT that couldn't be read, and why (shown on the Color page).
    pub lut_error: Option<(PathBuf, String)>,
    pub lut_title: String,
    ms: Option<MsTarget>,
    scene_t: Option<Target>,
    reflect: Option<Target>,
    pool: Vec<Target>,
    bloom: Vec<Target>,
    output: Option<Target>,
    spare: TargetSet,
    slot: usize,
    /// When the export target set (slot 1) was last used; freed again shortly after.
    export_used: Option<std::time::Instant>,
    pub particles: HashMap<u32, ParticleSim>,
    pub stats: RenderStats,
    bone_scratch: Vec<f32>,
    pub front_ccw: bool,
    lum: Option<Target>,
    adapt: [Option<(Target, Target)>; 2],
    adapt_first: [bool; 2],
    prev_vp: [Option<Mat4>; 2],
    /// What each slot's last frame was drawn with (view × projection, near/far planes, ortho):
    /// picking and depth reads use these, never a camera that may have moved since.
    shown: [Option<(Mat4, crate::depthfit::DepthRange, bool)>; 2],
    ray: Option<RayUniforms>,
    floor_shadow: FloorShadow,
    mat_table: HashMap<u64, Vec<MaterialFx>>,
    /// Compiled material node graphs (key = hash of generated code) and their texture files.
    variants: HashMap<u64, (Program, Vec<String>)>,
    mat_variant: HashMap<u64, Vec<Option<u64>>>,
    /// Problems compiling node-editor materials, shown in the Materials panel.
    pub material_errors: HashMap<u64, String>,
    light_u: [Vec<f32>; 4],
    n_lights: i32,
    frame_time: f32,
    /// Shader style for the whole scene and per-model overrides ("Assign looks").
    global_style: i32,
    model_style: HashMap<u64, i32>,
    lum_prog: Program,
    adapt_prog: Program,
    /// On-mesh bone picking (made on first use).
    picker: Option<pick::Picker>,
    picker_failed: bool,
}

fn toon_row(i: usize) -> [u8; 256 * 4] {
    // Ten original shading ramps: (shadow colour, softness, threshold)
    let ramps: [([f32; 3], f32, f32); 11] = [
        ([0.80, 0.80, 0.84], 0.04, 0.50),
        ([0.86, 0.76, 0.74], 0.06, 0.48),
        ([0.70, 0.72, 0.86], 0.05, 0.50),
        ([0.88, 0.70, 0.78], 0.10, 0.46),
        ([0.62, 0.58, 0.72], 0.04, 0.52),
        ([0.90, 0.86, 0.80], 0.20, 0.45),
        ([0.75, 0.75, 0.75], 0.02, 0.50),
        ([0.82, 0.66, 0.62], 0.12, 0.47),
        ([0.66, 0.78, 0.80], 0.08, 0.50),
        ([0.94, 0.90, 0.92], 0.25, 0.44),
        ([1.0, 1.0, 1.0], 0.0, 0.5),
    ];
    let (c, s, t) = ramps[i.min(10)];
    let mut row = [0u8; 1024];
    for x in 0..256 {
        let u = x as f32 / 255.0;
        let k = if s <= 0.0 { 1.0 } else { ((u - (t - s)) / (2.0 * s)).clamp(0.0, 1.0) };
        let k = k * k * (3.0 - 2.0 * k);
        for ch in 0..3 {
            row[x * 4 + ch] = ((c[ch] + (1.0 - c[ch]) * k) * 255.0) as u8;
        }
        row[x * 4 + 3] = 255;
    }
    row
}

pub use crate::findfile::find_texture;

pub fn decode_image(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    decode_image_alpha(path).map(|(w, h, px, _)| (w, h, px))
}

/// `decode_image`, and whether the file has an alpha channel of its own.
pub fn decode_image_alpha(path: &Path) -> Option<(u32, u32, Vec<u8>, bool)> {
    let bytes = std::fs::read(path).ok()?;
    let img = image::load_from_memory(&bytes).ok().or_else(|| {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        let fmt = match ext.as_str() {
            "tga" => image::ImageFormat::Tga,
            "dds" => image::ImageFormat::Dds,
            "bmp" | "sph" | "spa" => image::ImageFormat::Bmp,
            "png" => image::ImageFormat::Png,
            "jpg" | "jpeg" => image::ImageFormat::Jpeg,
            _ => return None,
        };
        image::load_from_memory_with_format(&bytes, fmt).ok()
    })?;
    let has_alpha = img.color().has_alpha();
    let rgba = img.to_rgba8();
    Some((rgba.width(), rgba.height(), rgba.into_raw(), has_alpha))
}

impl Renderer {
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        use shaders::*;
        let model = compile(gl, "model", MODEL_VS, &MODEL_FS.replace("//@CUSTOM_MATERIAL", crate::material::EMPTY_CUSTOM))?;
        let floor = compile(gl, "floor", FLOOR_VS, FLOOR_FS)?;
        let water = compile(gl, "water", FLOOR_VS, WATER_FS)?;
        let sky = compile(gl, "sky", FS_VS, SKY_FS)?;
        let backdrop = compile(gl, "backdrop", FS_VS, BACKDROP_FS)?;
        let particle = compile(gl, "particle", PARTICLE_VS, PARTICLE_FS)?;
        let beam = compile(gl, "beam", BEAM_VS, BEAM_FS)?;
        let copy = compile(gl, "copy", FS_VS, COPY_FS)?;
        let bright = compile(gl, "bright", FS_VS, BRIGHT_FS)?;
        let down = compile(gl, "down", FS_VS, DOWN_FS)?;
        let up = compile(gl, "up", FS_VS, UP_FS)?;
        let bloom_mix = compile(gl, "bloom_mix", FS_VS, BLOOM_MIX_FS)?;
        let apply_mix = compile(gl, "apply_mix", FS_VS, APPLY_MIX_FS)?;
        let fx = compile(gl, "fx", FS_VS, FX_FS)?;
        let grade = compile(gl, "grade", FS_VS, GRADE_FS)?;
        let lum_prog = compile(gl, "lum", FS_VS, LUM_FS)?;
        let adapt_prog = compile(gl, "adapt", FS_VS, ADAPT_FS)?;
        unsafe {
            let empty_vao = gl.create_vertex_array()?;
            // ground plane
            let plane_vao = gl.create_vertex_array()?;
            gl.bind_vertex_array(Some(plane_vao));
            let plane_vbo = gl.create_buffer()?;
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(plane_vbo));
            let verts: [f32; 18] = [-1.0, 0.0, -1.0, 1.0, 0.0, -1.0, 1.0, 0.0, 1.0, -1.0, 0.0, -1.0, 1.0, 0.0, 1.0, -1.0, 0.0, 1.0];
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, as_bytes(&verts), glow::STATIC_DRAW);
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, 12, 0);
            // instanced corner quad
            let quad_vbo = gl.create_buffer()?;
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(quad_vbo));
            let corners: [f32; 8] = [-1.0, -1.0, 1.0, -1.0, -1.0, 1.0, 1.0, 1.0];
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, as_bytes(&corners), glow::STATIC_DRAW);

            let particle_vao = gl.create_vertex_array()?;
            gl.bind_vertex_array(Some(particle_vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(quad_vbo));
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 8, 0);
            let particle_inst = gl.create_buffer()?;
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(particle_inst));
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(1, 4, glow::FLOAT, false, 32, 0);
            gl.vertex_attrib_divisor(1, 1);
            gl.enable_vertex_attrib_array(2);
            gl.vertex_attrib_pointer_f32(2, 4, glow::FLOAT, false, 32, 16);
            gl.vertex_attrib_divisor(2, 1);

            let beam_vao = gl.create_vertex_array()?;
            gl.bind_vertex_array(Some(beam_vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(quad_vbo));
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 8, 0);
            let beam_inst = gl.create_buffer()?;
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(beam_inst));
            for k in 0..3u32 {
                gl.enable_vertex_attrib_array(1 + k);
                gl.vertex_attrib_pointer_f32(1 + k, 4, glow::FLOAT, false, 48, (k * 16) as i32);
                gl.vertex_attrib_divisor(1 + k, 1);
            }
            gl.bind_vertex_array(None);

            let white = gl::texture_rgba8(gl, 1, 1, &[255, 255, 255, 255], true, false);
            let black = gl::texture_rgba8(gl, 1, 1, &[0, 0, 0, 255], true, false);
            let mut toon_pixels = vec![255u8; 256 * 64 * 4];
            for i in 0..11 {
                toon_pixels[i * 1024..(i + 1) * 1024].copy_from_slice(&toon_row(i));
            }
            let toon_atlas = gl::texture_rgba8(gl, 256, 64, &toon_pixels, false, false);
            gl.bind_texture(glow::TEXTURE_2D, Some(toon_atlas));
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::NEAREST as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);

            // Shadow map
            let shadow = Target::new(gl, 4, 4, glow::R8, true);
            let shadow = {
                shadow.delete(gl);
                Target::new(gl, 2048, 2048, glow::R8, true)
            };
            let grid0 = xshadow_grid(1);
            let xshadow = Target::new(gl, grid0.0 * XSHADOW_TILE, grid0.1 * XSHADOW_TILE, glow::R8, true);
            Ok(Self {
                model,
                floor,
                water,
                sky,
                backdrop,
                bg_tex: None,
                particle,
                beam,
                copy,
                bright,
                down,
                up,
                bloom_mix,
                apply_mix,
                fx,
                grade,
                empty_vao,
                plane_vao,
                _plane_vbo: plane_vbo,
                quad_vbo,
                particle_vao,
                particle_inst,
                beam_vao,
                beam_inst,
                white,
                black,
                toon_atlas,
                toon_pixels,
                toon_rows_used: 11,
                toon_lookup: HashMap::new(),
                shadow: Some(shadow),
                xshadow: Some(xshadow),
                xshadow_vp: Vec::new(),
                xshadow_layout: (grid0.0, grid0.1, XSHADOW_TILE),
                shadow_q: crate::quality::shadows(&Default::default(), Default::default()),
                seen_corners: None,
                seen_floor: Vec::new(),
                shadow_px: 0.0,
                shadow_soft: 0.0,
                timer: timing::GpuTimer::new(),
                hidden: Default::default(),
                file_has_alpha: HashMap::new(),
                render_timer: timing::GpuTimer::new(),
                gl_renderer: gl.get_parameter_string(glow::RENDERER),
                gl_vendor: gl.get_parameter_string(glow::VENDOR),
                max_texture: gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE).max(2048),
                nvx_memory: gl.supported_extensions().contains("GL_NVX_gpu_memory_info"),
                hairmask: [None, None],
                objid: [None, None],
                accum: [None, None],
                mb_prev: [None, None],
                area_y: 1.0,
                small_out: None,
                sample_k: 0,
                hairmask_live: false,
                hair_slot: 0,
                models: HashMap::new(),
                tex_cache: HashMap::new(),
                lut_tex: None,
                lut_error: None,
                lut_title: String::new(),
                ms: None,
                scene_t: None,
                reflect: None,
                pool: Vec::new(),
                bloom: Vec::new(),
                output: None,
                spare: TargetSet::default(),
                export_used: None,
                slot: 0,
                particles: HashMap::new(),
                stats: RenderStats::default(),
                bone_scratch: Vec::new(),
                front_ccw: false,
                lum: None,
                adapt: [None, None],
                adapt_first: [true, true],
                prev_vp: [None, None],
                shown: [None, None],
                ray: None,
                floor_shadow: FloorShadow::of(1.0, Vec3::ZERO, 1.0, 1.0),
                mat_table: HashMap::new(),
                variants: HashMap::new(),
                mat_variant: HashMap::new(),
                material_errors: HashMap::new(),
                light_u: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
                n_lights: 0,
                frame_time: 0.0,
                global_style: 0,
                model_style: HashMap::new(),
                lum_prog,
                adapt_prog,
                picker: None,
                picker_failed: false,
            })
        }
    }

    fn toon_row_for(&mut self, gl: &glow::Context, path: &Path) -> f32 {
        if let Some(r) = self.toon_lookup.get(path) {
            return *r;
        }
        let row = if self.toon_rows_used < 64 {
            if let Some((w, h, px)) = decode_image(path) {
                let r = self.toon_rows_used;
                self.toon_rows_used += 1;
                // Toon images are vertical (lit at top): resample the centre column into a row.
                for x in 0..256 {
                    let y = ((1.0 - x as f32 / 255.0) * (h as f32 - 1.0)) as u32;
                    let o = ((y * w + w / 2) * 4) as usize;
                    for c in 0..4 {
                        self.toon_pixels[r * 1024 + x * 4 + c] = px.get(o + c).copied().unwrap_or(255);
                    }
                }
                unsafe {
                    gl.bind_texture(glow::TEXTURE_2D, Some(self.toon_atlas));
                    gl.tex_sub_image_2d(
                        glow::TEXTURE_2D,
                        0,
                        0,
                        r as i32,
                        256,
                        1,
                        glow::RGBA,
                        glow::UNSIGNED_BYTE,
                        glow::PixelUnpackData::Slice(Some(&self.toon_pixels[r * 1024..(r + 1) * 1024])),
                    );
                }
                (r as f32 + 0.5) / 64.0
            } else {
                10.5 / 64.0
            }
        } else {
            10.5 / 64.0
        };
        self.toon_lookup.insert(path.to_path_buf(), row);
        row
    }

    fn upload_model(&mut self, gl: &glow::Context, m: &ModelInstance) {
        let d = &m.data;
        let n = d.vertices.len();
        // pos3 normal3 uv2 bones4(i32) weights4 edge1 = 17 * 4 bytes
        let mut buf: Vec<u8> = Vec::with_capacity(n * 68);
        for v in &d.vertices {
            for f in v.pos.to_array().iter().chain(v.normal.to_array().iter()).chain(v.uv.to_array().iter()) {
                buf.extend_from_slice(&f.to_le_bytes());
            }
            for b in v.bones {
                buf.extend_from_slice(&b.max(0).to_le_bytes());
            }
            for w in v.weights {
                buf.extend_from_slice(&w.to_le_bytes());
            }
            buf.extend_from_slice(&v.edge_scale.to_le_bytes());
        }
        let base_dir = d.path.as_ref().and_then(|p| p.parent()).map(|p| p.to_path_buf());
        // Decode textures in parallel.
        let paths: Vec<Option<PathBuf>> = d
            .textures
            .iter()
            .map(|t| base_dir.as_ref().and_then(|b| find_texture(b, t)))
            .collect();
        let missing: Vec<PathBuf> = paths.iter().flatten().filter(|p| !self.tex_cache.contains_key(*p)).cloned().collect();
        let decoded: Vec<(PathBuf, Option<(u32, u32, Vec<u8>)>)> = missing.into_par_iter().map(|p| {
            let img = decode_image(&p);
            (p, img)
        }).collect();
        for (p, img) in decoded {
            let t = img.map(|(w, h, px)| gl::texture_rgba8(gl, w, h, &px, true, true));
            self.tex_cache.insert(p, t);
        }
        let mut textures: Vec<Option<glow::Texture>> = paths.iter().map(|p| p.as_ref().and_then(|p| self.tex_cache.get(p).copied().flatten())).collect();
        for (i, e) in d.embedded_textures.iter().enumerate() {
            if let Some((w, h, px)) = e {
                if i < textures.len() {
                    textures[i] = Some(gl::texture_rgba8(gl, *w, *h, px, true, true));
                }
            }
        }
        let toon_rows: Vec<f32> = d
            .materials
            .iter()
            .map(|mat| match &mat.toon {
                Toon::None => 10.5 / 64.0,
                Toon::Shared(i) => (*i as f32).min(9.0) / 64.0 + 0.5 / 64.0,
                Toon::Texture(t) => {
                    let p = paths.get(*t as usize).cloned().flatten();
                    match p {
                        Some(p) => self.toon_row_for(gl, &p),
                        None => {
                            // "toon01.bmp".."toon10.bmp" style names map to the built-in ramps.
                            let name = d.textures.get(*t as usize).map(|s| s.to_lowercase()).unwrap_or_default();
                            let num: String = name.chars().filter(|c| c.is_ascii_digit()).collect();
                            match num.parse::<usize>() {
                                Ok(k) if (1..=10).contains(&k) => (k as f32 - 1.0 + 0.5) / 64.0,
                                _ => 10.5 / 64.0,
                            }
                        }
                    }
                }
            })
            .collect();
        unsafe {
            let vao = gl.create_vertex_array().unwrap();
            gl.bind_vertex_array(Some(vao));
            let vbo = gl.create_buffer().unwrap();
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &buf, glow::STATIC_DRAW);
            let st = 68;
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, st, 0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, st, 12);
            gl.enable_vertex_attrib_array(2);
            gl.vertex_attrib_pointer_f32(2, 2, glow::FLOAT, false, st, 24);
            gl.enable_vertex_attrib_array(3);
            gl.vertex_attrib_pointer_i32(3, 4, glow::INT, st, 32);
            gl.enable_vertex_attrib_array(4);
            gl.vertex_attrib_pointer_f32(4, 4, glow::FLOAT, false, st, 48);
            gl.enable_vertex_attrib_array(5);
            gl.vertex_attrib_pointer_f32(5, 1, glow::FLOAT, false, st, 64);
            let dyn_vbo = gl.create_buffer().unwrap();
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(dyn_vbo));
            gl.buffer_data_size(glow::ARRAY_BUFFER, (n * 20) as i32, glow::DYNAMIC_DRAW);
            gl.enable_vertex_attrib_array(6);
            gl.vertex_attrib_pointer_f32(6, 3, glow::FLOAT, false, 20, 0);
            gl.enable_vertex_attrib_array(7);
            gl.vertex_attrib_pointer_f32(7, 2, glow::FLOAT, false, 20, 12);
            let ebo = gl.create_buffer().unwrap();
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
            gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, as_bytes(&d.indices), glow::STATIC_DRAW);
            gl.bind_vertex_array(None);
            let bone_tex = gl.create_texture().unwrap();
            gl.bind_texture(glow::TEXTURE_2D, Some(bone_tex));
            let nb = d.bones.len().max(1) as i32;
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA32F as i32, 4, nb, 0, glow::RGBA, glow::FLOAT, glow::PixelUnpackData::Slice(None));
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::NEAREST as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::NEAREST as i32);
            let mut centroids = Vec::new();
            let mut start = 0usize;
            for mat in &d.materials {
                let end = (start + mat.index_count as usize).min(d.indices.len());
                let mut c = Vec3::ZERO;
                let mut votes: HashMap<usize, u32> = HashMap::new();
                for &i in &d.indices[start..end] {
                    if let Some(v) = d.vertices.get(i as usize) {
                        c += v.pos;
                        *votes.entry(v.bones[0].max(0) as usize).or_default() += 1;
                    }
                }
                let n = (end - start).max(1) as f32;
                let bone = votes.into_iter().max_by_key(|(_, k)| *k).map(|(b, _)| b).unwrap_or(0);
                centroids.push((c / n, bone));
                start = end;
            }
            self.models.insert(m.id, GpuModel { vao, vbo, dyn_vbo, ebo, bone_tex, nbones: nb, textures, toon_rows, centroids, shape: Self::shape_of(m) });
        }
    }

    /// Free GPU data for models that left the scene.
    fn gc_models(&mut self, gl: &glow::Context, scene: &Scene) {
        let alive: Vec<u64> = scene.models.iter().map(|m| m.id).collect();
        let dead: Vec<u64> = self.models.keys().filter(|k| !alive.contains(k)).copied().collect();
        for k in dead {
            if let Some(g) = self.models.remove(&k) {
                unsafe {
                    gl.delete_vertex_array(g.vao);
                    gl.delete_buffer(g.vbo);
                    gl.delete_buffer(g.dyn_vbo);
                    gl.delete_buffer(g.ebo);
                    gl.delete_texture(g.bone_tex);
                }
            }
        }
    }

    fn shape_of(m: &ModelInstance) -> (usize, usize, usize) {
        (m.data.vertices.len(), m.data.indices.len(), m.data.bones.len())
    }

    fn sync_model(&mut self, gl: &glow::Context, m: &ModelInstance) {
        // GPU data made for a different model under this id: drop it and upload this one.
        if self.models.get(&m.id).is_some_and(|g| g.shape != Self::shape_of(m)) {
            self.invalidate_model(gl, m.id);
        }
        if !self.models.contains_key(&m.id) {
            self.upload_model(gl, m);
        }
        self.upload_bones(gl, m.id, &m.skin);
    }

    /// Write skinning matrices into a model's bone texture.
    fn upload_bones(&mut self, gl: &glow::Context, id: u64, skin: &[Mat4]) {
        let Some(g) = self.models.get(&id) else { return };
        self.bone_scratch.clear();
        for mat in skin {
            self.bone_scratch.extend_from_slice(&mat.to_cols_array());
        }
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(g.bone_tex));
            let nb = (skin.len() as i32).min(g.nbones);
            if nb > 0 {
                gl.tex_sub_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    0,
                    0,
                    4,
                    nb,
                    glow::RGBA,
                    glow::FLOAT,
                    glow::PixelUnpackData::Slice(Some(as_bytes(&self.bone_scratch[..(nb as usize * 16)]))),
                );
            }
        }
    }

    fn upload_morphs(gl: &glow::Context, g: &GpuModel, m: &ModelInstance) {
        let mut buf: Vec<f32> = Vec::with_capacity(m.morph_offsets.len() * 5);
        for (o, u) in m.morph_offsets.iter().zip(m.uv_offsets.iter()) {
            buf.extend_from_slice(&[o.x, o.y, o.z, u.x, u.y]);
        }
        unsafe {
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(g.dyn_vbo));
            gl.buffer_sub_data_u8_slice(glow::ARRAY_BUFFER, 0, as_bytes(&buf));
        }
    }

    /// Free the export targets (sized for stills and video renders, up to 8K) once they have
    /// been idle for a moment. Keeping them, and re-creating them at every new export size, used
    /// up GPU memory until the driver gave up.
    pub fn release_idle_export_targets(&mut self, gl: &glow::Context) {
        let Some(t) = self.export_used else { return };
        if t.elapsed().as_secs_f32() < 1.0 {
            return;
        }
        if self.slot == 1 {
            self.select_slot(0);
        }
        let set = std::mem::take(&mut self.spare);
        if let Some(t) = set.ms {
            t.delete(gl);
        }
        for t in [set.scene_t, set.reflect, set.output, set.shadow, set.xshadow].into_iter().flatten() {
            t.delete(gl);
        }
        for t in set.pool.into_iter().chain(set.bloom) {
            t.delete(gl);
        }
        if let Some((a, b)) = self.adapt[1].take() {
            a.delete(gl);
            b.delete(gl);
        }
        // the render's refinement average (RGBA32F, ~130 MB at 4K), hair mask and object ids
        for t in [self.accum[1].take(), self.hairmask[1].take(), self.objid[1].take()].into_iter().flatten() {
            t.delete(gl);
        }
        self.prev_vp[1] = None;
        self.mb_prev[1] = None;
        self.export_used = None;
        unsafe {
            gl.flush();
        }
    }

    /// A video or a still starts: nothing of the last render carries over (its camera would
    /// blur the first frame, its brightness would hold Auto Exposure). Not between a video's
    /// own frames: those blur from and ease after the frame before.
    pub fn start_render(&mut self) {
        self.prev_vp[1] = None;
        self.mb_prev[1] = None;
        self.adapt_first[1] = true;
    }

    fn select_slot(&mut self, slot: usize) {
        if slot == self.slot {
            return;
        }
        std::mem::swap(&mut self.ms, &mut self.spare.ms);
        std::mem::swap(&mut self.scene_t, &mut self.spare.scene_t);
        std::mem::swap(&mut self.reflect, &mut self.spare.reflect);
        std::mem::swap(&mut self.pool, &mut self.spare.pool);
        std::mem::swap(&mut self.bloom, &mut self.spare.bloom);
        std::mem::swap(&mut self.output, &mut self.spare.output);
        std::mem::swap(&mut self.shadow, &mut self.spare.shadow);
        std::mem::swap(&mut self.xshadow, &mut self.spare.xshadow);
        std::mem::swap(&mut self.xshadow_layout, &mut self.spare.xshadow_layout);
        self.slot = slot;
    }

    /// The graphics card's own memory and how much of it is free (bytes), where the driver
    /// reports them through OpenGL (GL_NVX_gpu_memory_info). Only NVIDIA's free figure is the
    /// card's own memory (Mesa counts shared system memory in it), so elsewhere only the size.
    pub fn gl_vram(&self, gl: &glow::Context) -> (Option<u64>, Option<u64>) {
        if !self.nvx_memory {
            return (None, None);
        }
        // SAFETY: plain state queries, only made when the driver lists the extension
        // (GPU_MEMORY_INFO_DEDICATED_VIDMEM_NVX and _CURRENT_AVAILABLE_VIDMEM_NVX, in KiB).
        let (total, free) = unsafe { (gl.get_parameter_i32(0x9047).max(0) as u64 * 1024, gl.get_parameter_i32(0x9049).max(0) as u64 * 1024) };
        let total = (total > 0).then_some(total);
        let nvidia = self.gl_vendor.to_ascii_uppercase().contains("NVIDIA");
        (total, total.filter(|_| nvidia).map(|t| free.min(t)))
    }

    /// The size in pixels of the slot's last picture.
    pub fn shown_size(&self, slot: usize) -> Option<[i32; 2]> {
        let t = if slot.min(1) == self.slot { self.output.as_ref() } else { self.spare.output.as_ref() };
        t.map(|t| [t.w, t.h])
    }

    /// The view × projection the slot's last frame was drawn with (for picking and overlays on
    /// the picture as it is on screen).
    pub fn shown_view_proj(&self, slot: usize) -> Option<Mat4> {
        self.shown[slot.min(1)].map(|s| s.0)
    }

    /// The viewport's output texture (stable across resizes).
    pub fn viewport_texture(&self) -> Option<glow::Texture> {
        if self.slot == 0 { self.output.as_ref().map(|o| o.color) } else { self.spare.output.as_ref().map(|o| o.color) }
    }

    fn ensure_targets(&mut self, gl: &glow::Context, w: i32, h: i32, msaa: bool) {
        let samples = if msaa { 4 } else { 0 };
        let need = match &self.scene_t {
            Some(t) => t.w != w || t.h != h,
            None => true,
        } || (self.ms.is_some() != (samples > 0));
        if !need {
            return;
        }
        if let Some(t) = self.ms.take() {
            t.delete(gl);
        }
        for t in [self.scene_t.take(), self.reflect.take()].into_iter().flatten() {
            t.delete(gl);
        }
        for t in self.pool.drain(..) {
            t.delete(gl);
        }
        for t in self.bloom.drain(..) {
            t.delete(gl);
        }
        if samples > 0 {
            self.ms = Some(MsTarget::new(gl, w, h, samples));
        }
        let mut st = Target::new(gl, w, h, glow::RGBA16F, true);
        st.add_gbuffer(gl);
        self.scene_t = Some(st);
        self.reflect = Some(Target::new(gl, (w / 2).max(1), (h / 2).max(1), glow::RGBA16F, true));
        match &mut self.output {
            Some(o) => o.resize(gl, w, h),
            None => self.output = Some(Target::new(gl, w, h, glow::RGBA8, false)),
        }
        let (mut bw, mut bh) = (w / 2, h / 2);
        for _ in 0..crate::quality::BLOOM_MAX_LEVELS {
            if bw < 4 || bh < 4 {
                break;
            }
            self.bloom.push(Target::new(gl, bw, bh, glow::RGBA16F, false));
            bw /= 2;
            bh /= 2;
        }
    }

    fn pool_target(&mut self, gl: &glow::Context, i: usize) -> usize {
        let (w, h) = self.scene_t.as_ref().map(|t| (t.w, t.h)).unwrap_or((4, 4));
        while self.pool.len() <= i {
            self.pool.push(Target::new(gl, w, h, glow::RGBA16F, false));
        }
        i
    }

    /// Draw a background picture into the bound target (blended at its opacity), placed in the
    /// render area by its fit; outside the picture the target shows through.
    fn draw_backdrop(&mut self, gl: &glow::Context, b: &BackdropFrame, w: i32, h: i32, area: Vec2) {
        let img = &b.image;
        if img.w == 0 || img.h == 0 || img.rgba.len() < (img.w * img.h * 4) as usize {
            return;
        }
        let same = self.bg_tex.as_ref().map(|t| t.0 == b.key).unwrap_or(false);
        if !same {
            unsafe {
                gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
                match &self.bg_tex {
                    // same size (the next video frame): replace the pixels in place
                    Some((_, size, t)) if *size == (img.w, img.h) => {
                        gl.bind_texture(glow::TEXTURE_2D, Some(*t));
                        gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, img.w as i32, img.h as i32, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&img.rgba)));
                    }
                    _ => {
                        if let Some((_, _, old)) = self.bg_tex.take() {
                            gl.delete_texture(old);
                        }
                        let t = gl::texture_rgba8(gl, img.w, img.h, &img.rgba, false, false);
                        gl.bind_texture(glow::TEXTURE_2D, Some(t));
                        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
                        self.bg_tex = Some((b.key.clone(), (img.w, img.h), t));
                    }
                }
                gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
            }
            if let Some(t) = self.bg_tex.as_mut() {
                t.0 = b.key.clone();
            }
        }
        let Some((_, _, tex)) = &self.bg_tex else { return };
        let area = Vec2::new(area.x.clamp(0.01, 1.0), area.y.clamp(0.01, 1.0));
        let frame_aspect = (w as f32 * area.x) / (h as f32 * area.y).max(1.0);
        let s = crate::backdrop::uv_scale(b.fit, frame_aspect, img.w as f32 / img.h as f32);
        let p = &self.backdrop;
        p.use_(gl);
        p.tex(gl, "u_tex", 0, Some(*tex));
        p.v2(gl, "u_area", area);
        p.v2(gl, "u_scale", Vec2::new(s[0], s[1]));
        p.f(gl, "u_opacity", b.opacity.clamp(0.0, 1.0));
        unsafe {
            gl.disable(glow::DEPTH_TEST);
            gl.enable(glow::BLEND);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
        }
        self.draw_fullscreen(gl);
        unsafe {
            gl.disable(glow::BLEND);
        }
        self.stats.draw_calls += 1;
    }

    fn draw_fullscreen(&self, gl: &glow::Context) {
        unsafe {
            gl.bind_vertex_array(Some(self.empty_vao));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
    }

    fn set_common(&self, gl: &glow::Context, p: &Program, c: &DrawCtx) {
        p.use_(gl);
        p.m4(gl, "u_view", &c.view);
        p.m4(gl, "u_proj", &c.proj);
        p.m4(gl, "u_light_vp", &c.light_vp);
        p.v3(gl, "u_light_dir", c.light_dir);
        p.v3(gl, "u_light_color", c.light_color);
        p.v3(gl, "u_eye", c.eye);
        p.v2(gl, "u_viewport", c.vp);
        p.m4(gl, "u_mirror", &c.mirror);
        p.v4(gl, "u_clip", c.clip);
        p.i(gl, "u_style", self.global_style);
        // hair's shadow and eyes through hair: only in the main view
        let hm = self.hairmask[self.hair_slot].as_ref().filter(|_| self.hairmask_live && c.mode == 0 && c.mirror == Mat4::IDENTITY);
        p.i(gl, "u_hairmask_on", hm.is_some() as i32);
        p.tex(gl, "u_hairmask", HAIRMASK_UNIT, Some(hm.map(|t| t.color).unwrap_or(self.white)));
        if let Some(r) = &self.ray {
            p.v3(gl, "u_sun", r.sun);
            p.f(gl, "u_skylight", r.skylight);
            p.f(gl, "u_sky_shade", r.sky_shade);
            p.f(gl, "u_sky_diff", r.sky_diff);
            p.f(gl, "u_sky_refl", r.sky_refl);
            p.v3(gl, "u_shadow_fill", r.shadow_fill);
            p.v3(gl, "u_sky_top", r.sky_top);
            p.v3(gl, "u_sky_hor", r.sky_hor);
            p.v3(gl, "u_ground", r.ground);
        }
        let st = c.style;
        p.f(gl, "u_rim", st.f("Rim light"));
        p.v3(gl, "u_rim_color", st.c("Rim colour"));
        p.f(gl, "u_spec_boost", st.f("Specular boost"));
        p.f(gl, "u_softness", st.f("Shadow softness"));
        p.v3(gl, "u_shadow_tint", st.c("Shadow tint"));
        p.f(gl, "u_skin", st.f("Skin glow"));
        p.f(gl, "u_sat", st.f("Saturation"));
        p.f(gl, "u_ambient_k", st.f("Ambient light"));
        p.tex(gl, "u_toon", 2, Some(self.toon_atlas));
        p.tex(gl, "u_shadow", 3, self.shadow.as_ref().and_then(|t| t.depth));
        p.i(gl, "u_shadow_r", self.shadow_q.taps);
        p.f(gl, "u_shadow_spread", self.shadow_q.spread);
        p.f(gl, "u_shadow_px", self.shadow_px);
        p.v2(gl, "u_shadow_jit", shadow_jitter(self.sample_k));
        p.i(gl, "u_use_shadow", c.use_shadow as i32);
        p.i(gl, "u_has_toon", 1);
        p.f(gl, "u_time", self.frame_time);
        p.i(gl, "u_nlights", if c.mode == 2 { 0 } else { self.n_lights });
        p.v4_array(gl, "u_lpos", &self.light_u[0]);
        p.v4_array(gl, "u_ldir", &self.light_u[1]);
        p.v4_array(gl, "u_lcol", &self.light_u[2]);
        p.v4_array(gl, "u_lcone", &self.light_u[3]);
        if c.mode == 2 {
            // drawing a shadow map: never read one at the same time
            p.tex(gl, "u_xshadow", XSHADOW_UNIT, Some(self.white));
        } else {
            self.set_xshadow(gl, p);
        }
    }

    /// The extra lights' shadow atlas and matrices, for a program that lights with them.
    fn set_xshadow(&self, gl: &glow::Context, p: &Program) {
        p.tex(gl, "u_xshadow", XSHADOW_UNIT, self.xshadow.as_ref().and_then(|t| t.depth));
        p.v2(gl, "u_xshadow_grid", Vec2::new(self.xshadow_layout.0 as f32, self.xshadow_layout.1 as f32));
        p.i(gl, "u_xshadow_r", self.shadow_q.light_taps);
        p.f(gl, "u_xshadow_spread", self.shadow_q.light_spread);
        let soft = self.shadow_soft;
        for (i, (v, pr)) in self.xshadow_vp.iter().enumerate() {
            p.m4(gl, &format!("u_xshadow_vp[{i}]"), &(*pr * *v));
            p.v4(gl, &format!("u_xshadow_k[{i}]"), xshadow_k(pr, self.xshadow_layout.2, soft, self.shadow_q.light_taps));
        }
    }

    fn set_model(&self, gl: &glow::Context, p: &Program, m: &ModelInstance, g: &GpuModel, mode: i32) {
        p.m4(gl, "u_model", &m.world);
        p.i(gl, "u_style", if mode == 2 { self.global_style } else { self.model_style.get(&m.id).copied().unwrap_or(self.global_style) });
        p.tex(gl, "u_bones", 4, Some(g.bone_tex));
        p.f(gl, "u_alpha_mul", if m.is_accessory() { m.acc_opacity } else { 1.0 });
        p.i(gl, "u_mode", if mode == 2 { 2 } else { 0 });
    }

    fn map_tex(&self, path: &Option<String>) -> Option<glow::Texture> {
        path.as_ref().and_then(|p| self.tex_cache.get(&PathBuf::from(p)).copied().flatten())
    }

    #[allow(clippy::too_many_arguments)]
    fn set_material(&self, gl: &glow::Context, p: &Program, m: &ModelInstance, g: &GpuModel, mi: usize, use_shadow: bool, variant: Option<u64>) {
        let mat = &m.data.materials[mi];
        let ms = &m.materials[mi];
        p.v4(gl, "u_diffuse", ms.diffuse);
        p.v3(gl, "u_ambient", ms.ambient);
        p.v3(gl, "u_specular", ms.specular);
        p.f(gl, "u_spec_power", ms.specular_power);
        p.v4(gl, "u_tex_tint", ms.texture_tint);
        let fx = self.mat_table.get(&m.id).and_then(|v| v.get(mi)).cloned().unwrap_or_default();
        let (rs, re) = self.ray.map(|r| (r.spec, r.emissive.max(0.0))).unwrap_or((1.0, 1.0));
        p.f(gl, "u_rough", fx.rough);
        p.f(gl, "u_metal", fx.metal);
        p.f(gl, "u_sss", fx.sss);
        p.f(gl, "u_emis", fx.emissive * if self.ray.is_some() { re / 2.0 } else { 1.0 });
        p.v3(gl, "u_emis_col", Vec3::from(fx.emissive_color));
        p.f(gl, "u_matspec", fx.spec * rs);
        p.i(gl, "u_mat_toon", fx.is_toon() as i32);
        p.i(gl, "u_special", fx.special.index());
        p.v3(gl, "u_mat_tint", Vec3::from(fx.tint));
        p.f(gl, "u_glass_op", fx.glass_opacity);
        p.f(gl, "u_wet", fx.wet);
        p.f(gl, "u_rain", fx.rain);
        p.f(gl, "u_ripple_scale", fx.ripple_scale);
        p.f(gl, "u_ripple_speed", fx.ripple_speed);
        p.f(gl, "u_fur_density", fx.fur_density);
        p.f(gl, "u_uv_scale", fx.uv_scale);
        p.f(gl, "u_shell", 0.0);
        p.f(gl, "u_shell_len", fx.fur_length);
        p.f(gl, "u_shell_droop", fx.fur_droop);
        for (name, flag, unit, path) in [
            ("u_nmap", "u_has_nmap", 6u32, &fx.normal_map),
            ("u_hmap", "u_has_hmap", 7, &fx.height_map),
            ("u_mmap", "u_has_mmap", 8, &fx.metal_map),
            ("u_rmap", "u_has_rmap", 9, &fx.rough_map),
        ] {
            let t = self.map_tex(path);
            p.i(gl, flag, t.is_some() as i32);
            p.tex(gl, name, unit, Some(t.unwrap_or(self.white)));
        }
        p.f(gl, "u_nmap_k", fx.normal_strength);
        p.f(gl, "u_hmap_k", fx.height_scale);
        if let Some((_, texs)) = variant.and_then(|k| self.variants.get(&k)) {
            for i in 0..4 {
                let path = texs.get(i).map(PathBuf::from);
                let t = path.as_ref().and_then(|t| self.tex_cache.get(t).copied().flatten());
                p.tex(gl, &format!("u_ctex{i}"), 10 + i as u32, Some(t.unwrap_or(self.white)));
                // the node's alpha: the file's own, or (no alpha channel) its red as before
                let a = path.as_ref().and_then(|t| self.file_has_alpha.get(t)).copied().unwrap_or(false);
                p.f(gl, &format!("u_ctexa{i}"), a as i32 as f32);
            }
        }
        let tex = if mat.texture >= 0 { g.textures.get(mat.texture as usize).copied().flatten() } else { None };
        p.i(gl, "u_has_tex", tex.is_some() as i32);
        p.tex(gl, "u_tex", 0, Some(tex.unwrap_or(self.white)));
        // the part's own sphere map / matcap picture, else the model's
        let sph = self.map_tex(&fx.sphere_map).or_else(|| if mat.sphere >= 0 { g.textures.get(mat.sphere as usize).copied().flatten() } else { None });
        let smode = match (sph, fx.sphere_mode, mat.sphere_mode) {
            (None, ..) | (_, 1, _) => 0,
            (Some(_), 2, _) | (Some(_), 0, SphereMode::Multiply) => 1,
            (Some(_), 3, _) | (Some(_), 0, SphereMode::Add) => 2,
            _ => 0,
        };
        p.i(gl, "u_sphere_mode", smode);
        p.tex(gl, "u_sphere", 1, Some(sph.unwrap_or(self.black)));
        p.f(gl, "u_toon_row", g.toon_rows.get(mi).copied().unwrap_or(10.5 / 64.0));
        p.i(gl, "u_hair_role", fx.hair_role.min(2) as i32);
        p.f(gl, "u_through", fx.through_hair);
        p.i(gl, "u_keep", fx.keep_colours as i32);
        // face shading, from the head bone
        p.i(gl, "u_face_mode", fx.face_shadow.min(2) as i32);
        if fx.face_shadow == 2 {
            p.m4(gl, "u_head_inv", &m.bone_world(crate::focus::focus_bone(m, 0)).inverse());
        }
        // the part's own toon ramp
        let n = if fx.ramp_mode == 1 { fx.ramp.len().min(crate::material::RAMP_MAX) } else { 0 };
        p.i(gl, "u_ramp_n", n as i32);
        if n > 0 {
            let r: Vec<f32> = fx.ramp.iter().take(n).flat_map(|s| [s.at, s.colour[0], s.colour[1], s.colour[2]]).collect();
            p.v4_array(gl, "u_ramp", &r);
        }
        // the part's own look, else the model's, else the scene's
        let style = fx.look.map(|l| l.style()).or_else(|| self.model_style.get(&m.id).copied()).unwrap_or(self.global_style);
        p.i(gl, "u_style", style);
        p.i(gl, "u_use_shadow", (use_shadow && mat.receive_shadow) as i32);
    }

    /// Draw every visible model for one pass (0 colour, 2 shadow). Returns (draw calls, triangles).
    #[allow(clippy::too_many_arguments)]
    fn draw_models(
        &mut self,
        gl: &glow::Context,
        scene: &Scene,
        view: &Mat4,
        proj: &Mat4,
        light_vp: &Mat4,
        eye: Vec3,
        vp: Vec2,
        mode: i32,
        mirror: Option<(Mat4, Vec4)>,
        style: &Node,
        use_shadow: bool,
    ) {
        let (mirror_m, clip) = mirror.unwrap_or((Mat4::IDENTITY, Vec4::new(0.0, 0.0, 0.0, 1.0)));
        let ctx = DrawCtx {
            view: *view,
            proj: *proj,
            light_vp: *light_vp,
            eye,
            vp,
            mirror: mirror_m,
            clip,
            style,
            use_shadow,
            mode,
            light_dir: scene.light.direction.normalize_or(Vec3::NEG_Y),
            light_color: scene.light.color,
        };
        let (mut calls, mut tris) = (0u32, 0u64);
        self.set_common(gl, &self.model, &ctx);
        let mut prepared: Vec<u64> = Vec::new();
        unsafe {
            gl.front_face(if self.front_ccw { glow::CCW } else { glow::CW });
        }
        // in the scene's draw order (it decides how see-through parts of models overlap)
        for m in scene.draw_sequence().into_iter().map(|i| &scene.models[i]) {
            // the shadow maps (sun, ground, extra lights) leave out objects that cast none
            if !m.shown() || (mode == 2 && !m.in_shadow_maps()) {
                continue;
            }
            let Some(g) = self.models.get(&m.id) else { continue };
            let mut cur: Option<Option<u64>> = None;
            unsafe {
                gl.bind_vertex_array(Some(g.vao));
            }
            let d = &m.data;
            let mut offset = 0u32;
            for (mi, mat) in d.materials.iter().enumerate() {
                let count = mat.index_count;
                let ms = &m.materials[mi];
                // parts hidden in the view vanish from the picture and the shadows alike
                let skip = count == 0 || ms.diffuse.w <= 0.001 || (mode == 2 && !m.part_casts(mi, mat.cast_shadow)) || !self.mat_shown(m.id, mi);
                if !skip {
                    let key = if mode == 2 { None } else { self.mat_variant.get(&m.id).and_then(|v| v.get(mi)).copied().flatten() };
                    let p: &Program = key.and_then(|k| self.variants.get(&k).map(|v| &v.0)).unwrap_or(&self.model);
                    if cur != Some(key) {
                        if let Some(k) = key {
                            if !prepared.contains(&k) {
                                self.set_common(gl, p, &ctx);
                                prepared.push(k);
                            }
                        }
                        p.use_(gl);
                        self.set_model(gl, p, m, g, mode);
                        cur = Some(key);
                    }
                    unsafe {
                        if mat.double_sided || mirror.is_some() || mode == 2 {
                            gl.disable(glow::CULL_FACE);
                        } else {
                            gl.enable(glow::CULL_FACE);
                            gl.cull_face(glow::BACK);
                        }
                    }
                    if mode != 2 {
                        self.set_material(gl, p, m, g, mi, use_shadow, key);
                    } else {
                        // shadow maps only need the texture's see-through parts (material
                        // opacity keeps its own rule above)
                        let tex = if mat.texture >= 0 { g.textures.get(mat.texture as usize).copied().flatten() } else { None };
                        p.i(gl, "u_has_tex", tex.is_some() as i32);
                        p.tex(gl, "u_tex", 0, Some(tex.unwrap_or(self.white)));
                        p.v4(gl, "u_tex_tint", ms.texture_tint);
                    }
                    // two-sided glass and water: its far side first, then its near side. In one go the
                    // file's triangle order decides which side shows, in patches.
                    let glass = mode == 0 && mirror.is_none() && mat.double_sided && self.mat_table.get(&m.id).and_then(|v| v.get(mi)).is_some_and(|fx| matches!(fx.special, Special::Glass | Special::Water));
                    if glass {
                        unsafe {
                            gl.enable(glow::CULL_FACE);
                            gl.cull_face(glow::FRONT);
                            gl.draw_elements(glow::TRIANGLES, count as i32, glow::UNSIGNED_INT, (offset * 4) as i32);
                            gl.cull_face(glow::BACK);
                        }
                        calls += 1;
                        tris += count as u64 / 3;
                    }
                    unsafe {
                        gl.draw_elements(glow::TRIANGLES, count as i32, glow::UNSIGNED_INT, (offset * 4) as i32);
                    }
                    calls += 1;
                    tris += count as u64 / 3;
                    // fur and grass: extra shells pushed out along the surface
                    if mode == 0 && mirror.is_none() {
                        if let Some(fx) = self.mat_table.get(&m.id).and_then(|v| v.get(mi)) {
                            if matches!(fx.special, Special::Fur | Special::Grass) {
                                let layers = fx.fur_layers.clamp(2, 48);
                                unsafe {
                                    gl.disable(glow::CULL_FACE);
                                }
                                for k in 1..=layers {
                                    p.f(gl, "u_shell", k as f32 / layers as f32);
                                    unsafe {
                                        gl.draw_elements(glow::TRIANGLES, count as i32, glow::UNSIGNED_INT, (offset * 4) as i32);
                                    }
                                    calls += 1;
                                    tris += count as u64 / 3;
                                }
                                p.f(gl, "u_shell", 0.0);
                            }
                        }
                    }
                }
                offset += count;
            }
            // Outline (edge) pass, always with the standard program
            if mode == 0 && scene.stage.edges && mirror.is_none() && !m.is_accessory() {
                let p = &self.model;
                p.use_(gl);
                self.set_model(gl, p, m, g, mode);
                p.i(gl, "u_mode", 1);
                unsafe {
                    gl.enable(glow::CULL_FACE);
                    gl.cull_face(glow::FRONT);
                }
                let mut offset = 0u32;
                for (mi, mat) in d.materials.iter().enumerate() {
                    let ms = &m.materials[mi];
                    let fx = self.mat_table.get(&m.id).and_then(|v| v.get(mi)).cloned().unwrap_or_default();
                    let outline = crate::material::part_outline(mat.edge, ms.edge_size, ms.edge_color.to_array(), ms.diffuse.w, &fx);
                    if let Some((size, colour)) = outline.filter(|_| mat.index_count > 0 && self.mat_shown(m.id, mi)) {
                        p.v4(gl, "u_edge_color", Vec4::from(colour));
                        p.f(gl, "u_edge_far", fx.edge_far_thin);
                        p.f(gl, "u_edge_px", size * m.edge_width * (vp.y * self.area_y / 720.0).max(0.5) * 1.7);
                        unsafe {
                            gl.draw_elements(glow::TRIANGLES, mat.index_count as i32, glow::UNSIGNED_INT, (offset * 4) as i32);
                        }
                        calls += 1;
                    }
                    offset += mat.index_count;
                }
                unsafe {
                    gl.cull_face(glow::BACK);
                }
                p.i(gl, "u_mode", 0);
            }
            // eyes and brows over the hair in front of them (main view, the face toward us)
            if mode == 0 && mirror.is_none() && self.hairmask_live {
                let fxs = self.mat_table.get(&m.id);
                let through: Vec<usize> = (0..d.materials.len()).filter(|&i| fxs.and_then(|v| v.get(i)).is_some_and(|f| f.through_hair > 0.0)).collect();
                let head = m.bone_world(crate::focus::focus_bone(m, 0));
                let facing = head.transform_vector3(Vec3::NEG_Z).normalize_or_zero().dot((eye - head.w_axis.truncate()).normalize_or_zero());
                if !through.is_empty() && facing > 0.15 {
                    let p = &self.model;
                    p.use_(gl);
                    self.set_model(gl, p, m, g, mode);
                    unsafe {
                        gl.disable(glow::DEPTH_TEST);
                        gl.disable(glow::CULL_FACE);
                        gl.depth_mask(false);
                        aux_mask(gl, false);
                    }
                    let starts: Vec<u32> = d.materials.iter().scan(0u32, |acc, x| {
                        let s = *acc;
                        *acc += x.index_count;
                        Some(s)
                    }).collect();
                    for mi in through {
                        if m.materials[mi].diffuse.w <= 0.001 || d.materials[mi].index_count == 0 || !self.mat_shown(m.id, mi) {
                            continue;
                        }
                        self.set_material(gl, p, m, g, mi, use_shadow, None);
                        p.i(gl, "u_mode", 5);
                        unsafe {
                            gl.draw_elements(glow::TRIANGLES, d.materials[mi].index_count as i32, glow::UNSIGNED_INT, (starts[mi] * 4) as i32);
                        }
                        calls += 1;
                    }
                    p.i(gl, "u_mode", 0);
                    unsafe {
                        gl.enable(glow::DEPTH_TEST);
                        gl.depth_mask(true);
                        aux_mask(gl, true);
                    }
                }
            }
        }
        unsafe {
            gl.disable(glow::CULL_FACE);
        }
        self.stats.draw_calls += calls;
        self.stats.triangles += tris;
    }

    /// Hair depth from the camera into this slot's hair mask: the red channel with the hair
    /// pushed `push` along the light (where its shadow falls), the green one where it is.
    #[allow(clippy::too_many_arguments)]
    fn draw_hair_mask(&mut self, gl: &glow::Context, scene: &Scene, view: &Mat4, proj: &Mat4, eye: Vec3, vp: Vec2, style: &Node, w: i32, h: i32, push: Vec3) {
        let slot = self.hair_slot;
        if self.hairmask[slot].as_ref().is_some_and(|t| t.w != w || t.h != h) {
            if let Some(t) = self.hairmask[slot].take() {
                t.delete(gl);
            }
        }
        if self.hairmask[slot].is_none() {
            // camera distances: 32-bit so they stay exact far from the camera (half floats are
            // about 1 unit apart at 1,300)
            self.hairmask[slot] = Some(Target::new(gl, w, h, glow::RGBA32F, true));
        }
        let ctx = DrawCtx {
            view: *view,
            proj: *proj,
            light_vp: Mat4::IDENTITY,
            eye,
            vp,
            mirror: Mat4::IDENTITY,
            clip: Vec4::new(0.0, 0.0, 0.0, 1.0),
            style,
            use_shadow: false,
            mode: 0,
            light_dir: scene.light.direction.normalize_or(Vec3::NEG_Y),
            light_color: scene.light.color,
        };
        let t = self.hairmask[slot].as_ref().unwrap();
        t.bind(gl);
        unsafe {
            gl.disable(glow::BLEND);
            gl.disable(glow::CULL_FACE);
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LESS);
            gl.color_mask(true, true, true, true);
            gl.clear_color(1.0e4, 1.0e4, 0.0, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
        }
        let p = &self.model;
        self.set_common(gl, p, &ctx);
        for (pass, offset) in [(0, push), (1, Vec3::ZERO)] {
            unsafe {
                if pass == 1 {
                    gl.clear(glow::DEPTH_BUFFER_BIT);
                }
                gl.color_mask(pass == 0, pass == 1, false, false);
            }
            p.v3(gl, "u_hair_push", offset);
            for m in scene.models.iter().filter(|m| m.shown()) {
                let (Some(g), Some(fxs)) = (self.models.get(&m.id), self.mat_table.get(&m.id)) else { continue };
                if !fxs.iter().any(|f| f.hair_role == 1) {
                    continue;
                }
                unsafe {
                    gl.bind_vertex_array(Some(g.vao));
                }
                self.set_model(gl, p, m, g, 0);
                let mut start = 0u32;
                for (mi, mat) in m.data.materials.iter().enumerate() {
                    if fxs.get(mi).is_some_and(|f| f.hair_role == 1) && mat.index_count > 0 && m.materials[mi].diffuse.w > 0.001 && self.mat_shown(m.id, mi) {
                        self.set_material(gl, p, m, g, mi, false, None);
                        p.i(gl, "u_mode", 4);
                        unsafe {
                            gl.draw_elements(glow::TRIANGLES, mat.index_count as i32, glow::UNSIGNED_INT, (start * 4) as i32);
                        }
                        self.stats.draw_calls += 1;
                    }
                    start += mat.index_count;
                }
            }
        }
        p.v3(gl, "u_hair_push", Vec3::ZERO);
        p.i(gl, "u_mode", 0);
        unsafe {
            gl.color_mask(true, true, true, true);
        }
    }

    /// Which model covers each pixel: model k of the scene writes (k + 1) / 255, the background
    /// stays 0. Hidden parts and see-through edges (alpha under half) don't count.
    #[allow(clippy::too_many_arguments)]
    fn draw_object_ids(&mut self, gl: &glow::Context, scene: &Scene, view: &Mat4, proj: &Mat4, eye: Vec3, vp: Vec2, style: &Node, w: i32, h: i32, slot: usize) {
        if self.objid[slot].as_ref().is_some_and(|t| t.w != w || t.h != h) {
            if let Some(t) = self.objid[slot].take() {
                t.delete(gl);
            }
        }
        if self.objid[slot].is_none() {
            self.objid[slot] = Some(Target::new(gl, w, h, glow::RGBA8, true));
        }
        let ctx = DrawCtx {
            view: *view,
            proj: *proj,
            light_vp: Mat4::IDENTITY,
            eye,
            vp,
            mirror: Mat4::IDENTITY,
            clip: Vec4::new(0.0, 0.0, 0.0, 1.0),
            style,
            use_shadow: false,
            mode: 0,
            light_dir: scene.light.direction.normalize_or(Vec3::NEG_Y),
            light_color: scene.light.color,
        };
        let t = self.objid[slot].as_ref().unwrap();
        t.bind(gl);
        unsafe {
            gl.disable(glow::BLEND);
            gl.disable(glow::CULL_FACE);
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LESS);
            gl.depth_mask(true);
            gl.color_mask(true, true, true, true);
            gl.clear_color(0.0, 0.0, 0.0, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
        }
        let p = &self.model;
        self.set_common(gl, p, &ctx);
        p.v3(gl, "u_hair_push", Vec3::ZERO);
        for (k, m) in scene.models.iter().enumerate().take(crate::effects::APPLY_MAX_MODELS) {
            if !m.shown() {
                continue;
            }
            let Some(g) = self.models.get(&m.id) else { continue };
            unsafe {
                gl.bind_vertex_array(Some(g.vao));
            }
            self.set_model(gl, p, m, g, 0);
            p.f(gl, "u_obj_id", (k + 1) as f32 / 255.0);
            let mut start = 0u32;
            for (mi, mat) in m.data.materials.iter().enumerate() {
                if mat.index_count > 0 && m.materials[mi].diffuse.w > 0.001 && self.mat_shown(m.id, mi) {
                    self.set_material(gl, p, m, g, mi, false, None);
                    p.i(gl, "u_mode", 6);
                    unsafe {
                        gl.draw_elements(glow::TRIANGLES, mat.index_count as i32, glow::UNSIGNED_INT, (start * 4) as i32);
                    }
                    self.stats.draw_calls += 1;
                }
                start += mat.index_count;
            }
        }
        p.i(gl, "u_mode", 0);
        unsafe {
            gl.disable(glow::DEPTH_TEST);
        }
    }

    /// Onion skin: each ghost is drawn see-through in its own pose. A depth-only pass first keeps
    /// only the ghost's nearest surface, so it reads as one clean silhouette.
    #[allow(clippy::too_many_arguments)]
    fn draw_ghosts(&mut self, gl: &glow::Context, scene: &Scene, ghosts: &[Ghost], view: &Mat4, proj: &Mat4, light_vp: &Mat4, eye: Vec3, vp: Vec2, style: &Node) {
        let ctx = DrawCtx {
            view: *view,
            proj: *proj,
            light_vp: *light_vp,
            eye,
            vp,
            mirror: Mat4::IDENTITY,
            clip: Vec4::new(0.0, 0.0, 0.0, 1.0),
            style,
            use_shadow: false,
            mode: 0,
            light_dir: scene.light.direction.normalize_or(Vec3::NEG_Y),
            light_color: scene.light.color,
        };
        self.model.use_(gl);
        self.set_common(gl, &self.model, &ctx);
        unsafe {
            gl.disable(glow::CULL_FACE);
            gl.depth_func(glow::LEQUAL);
            aux_mask(gl, false);
        }
        for gh in ghosts {
            let Some(m) = scene.models.iter().find(|m| m.id == gh.model_id && m.shown()) else { continue };
            if !self.models.contains_key(&m.id) {
                continue;
            }
            self.upload_bones(gl, m.id, &gh.skin);
            let g = &self.models[&m.id];
            let p = &self.model;
            self.set_model(gl, p, m, g, 0);
            p.i(gl, "u_mode", 3);
            p.v4(gl, "u_edge_color", gh.color);
            unsafe {
                gl.bind_vertex_array(Some(g.vao));
            }
            for pass in 0..2 {
                unsafe {
                    if pass == 0 {
                        gl.color_mask_draw_buffer(0, false, false, false, false);
                        gl.depth_mask(true);
                    } else {
                        gl.color_mask_draw_buffer(0, true, true, true, true);
                        gl.depth_mask(false);
                    }
                }
                let mut offset = 0u32;
                for (mi, mat) in m.data.materials.iter().enumerate() {
                    let count = mat.index_count;
                    if count > 0 && m.materials[mi].diffuse.w > 0.001 && self.mat_shown(m.id, mi) {
                        unsafe {
                            gl.draw_elements(glow::TRIANGLES, count as i32, glow::UNSIGNED_INT, (offset * 4) as i32);
                        }
                        self.stats.draw_calls += 1;
                    }
                    offset += count;
                }
            }
            // back to the live pose for everything drawn after
            self.upload_bones(gl, m.id, &m.skin);
        }
        self.model.i(gl, "u_mode", 0);
        unsafe {
            gl.depth_mask(true);
            gl.color_mask_draw_buffer(0, true, true, true, true);
            aux_mask(gl, true);
        }
    }

    /// Load a picture file used by a material (normal / height / metal / roughness / node textures).
    fn ensure_file_tex(&mut self, gl: &glow::Context, path: &str) {
        let pb = PathBuf::from(path);
        if self.tex_cache.contains_key(&pb) {
            return;
        }
        let t = decode_image_alpha(&pb).map(|(w, h, px, a)| {
            self.file_has_alpha.insert(pb.clone(), a);
            gl::texture_rgba8(gl, w, h, &px, true, true)
        });
        self.tex_cache.insert(pb, t);
    }

    /// Resolve materials, compile node-editor materials, load maps and gather lights for this frame.
    fn prepare_materials(&mut self, gl: &glow::Context, scene: &Scene, graph: &EffectGraph, default_rough: f32, auto: bool, skin_k: f32, time: f32) {
        self.frame_time = time;
        self.mat_table.clear();
        self.mat_variant.clear();
        let mut paths: Vec<String> = Vec::new();
        let mut graphs: Vec<(u64, usize, crate::material::MatGraph)> = Vec::new();
        for m in &scene.models {
            let mut v = Vec::new();
            for (mi, mat) in m.data.materials.iter().enumerate() {
                let fx = match graph.mat_fx.get(&mat.name) {
                    Some(f) => f.clone(),
                    None => {
                        let preset = graph.materials.get(&mat.name).copied().unwrap_or(if auto { MatPreset::guess(&mat.name) } else { MatPreset::Cloth });
                        let mut f = MaterialFx::from_preset(preset, default_rough);
                        f.sss *= skin_k;
                        if !graph.materials.contains_key(&mat.name) && preset == MatPreset::Cloth {
                            let shine = (mat.specular_power / 100.0).clamp(0.0, 1.0) * mat.specular.length().min(1.0);
                            f.rough = (f.rough - shine * 0.3).max(0.15);
                        }
                        f
                    }
                };
                paths.extend(fx.texture_paths());
                if let Some(gr) = &fx.graph {
                    graphs.push((m.id, mi, gr.clone()));
                }
                v.push(fx);
            }
            self.mat_table.insert(m.id, v);
        }
        for p in paths {
            self.ensure_file_tex(gl, &p);
        }
        for (mid, mi, gr) in graphs {
            let (code, texs) = gr.compile();
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            code.hash(&mut h);
            let key = h.finish();
            if !self.variants.contains_key(&key) && !self.material_errors.contains_key(&key) {
                let fs = shaders::MODEL_FS.replace("//@CUSTOM_MATERIAL", &code);
                match compile(gl, "custom material", shaders::MODEL_VS, &fs) {
                    Ok(p) => {
                        self.variants.insert(key, (p, texs.clone()));
                    }
                    Err(e) => {
                        self.material_errors.insert(key, e);
                    }
                }
            }
            for t in &texs {
                self.ensure_file_tex(gl, t);
            }
            let slot = self.mat_variant.entry(mid).or_insert_with(Vec::new);
            if slot.len() <= mi {
                slot.resize(mi + 1, None);
            }
            if self.variants.contains_key(&key) {
                slot[mi] = Some(key);
            }
        }
        // Lights: placed lights, then glowing materials that light their surroundings.
        let mut lp = Vec::new();
        let mut ld = Vec::new();
        let mut lc = Vec::new();
        let mut lk = Vec::new();
        self.xshadow_vp.clear();
        let casters = shadow_casters(scene);
        self.shadow_soft = scene.stage.shadow_quality.softness.clamp(0.0, 1.0) * SHADOW_SOFT;
        for o in scene.lights.iter().filter(|l| l.shown()) {
            if lp.len() >= 32 {
                break;
            }
            let l = &o.light;
            let (pos, dir) = o.world(scene);
            // its shadow map's tile, if it casts shadows (-1: none)
            let mut slot = -1.0;
            if o.shadows && l.enabled && self.xshadow_vp.len() < XSHADOW_MAX {
                slot = self.xshadow_vp.len() as f32;
                let (seen, tile) = (self.seen_corners, self.shadow_q.light_tile);
                self.xshadow_vp.push(light_shadow_view_proj(l.kind, pos, dir, l.cone, l.range, scene.camera.target, scene.stage.shadow_distance.max(10.0), seen.as_ref(), &self.seen_floor, &casters, tile));
            }
            let ty = match l.kind {
                LightKind::Point => 0.0,
                LightKind::Spot => 1.0,
                LightKind::Directional => 2.0,
            };
            let outer = l.cone.clamp(1.0, 89.0).to_radians();
            let inner = (l.cone * (1.0 - l.softness.clamp(0.0, 1.0))).clamp(0.5, 89.0).to_radians();
            let c = Vec3::from(l.color) * l.intensity;
            lp.extend_from_slice(&[pos.x, pos.y, pos.z, ty]);
            ld.extend_from_slice(&[dir.x, dir.y, dir.z, l.range]);
            lc.extend_from_slice(&[c.x, c.y, c.z, outer.cos()]);
            lk.extend_from_slice(&[inner.cos(), slot, 0.0, 0.0]);
        }
        for m in &scene.models {
            let (Some(g), Some(fxs)) = (self.models.get(&m.id), self.mat_table.get(&m.id)) else { continue };
            for (mi, fx) in fxs.iter().enumerate() {
                if !fx.emit_light || fx.emissive <= 0.0 || lp.len() >= 32 || !m.shown() {
                    continue;
                }
                let Some(&(c0, bone)) = g.centroids.get(mi) else { continue };
                let skin = m.skin.get(bone).copied().unwrap_or(Mat4::IDENTITY);
                let pos = (m.world * skin).transform_point3(c0);
                let c = Vec3::from(fx.emissive_color) * fx.emissive;
                lp.extend_from_slice(&[pos.x, pos.y, pos.z, 0.0]);
                ld.extend_from_slice(&[0.0, -1.0, 0.0, fx.light_range]);
                lc.extend_from_slice(&[c.x, c.y, c.z, 0.0]);
                lk.extend_from_slice(&[1.0, -1.0, 0.0, 0.0]);
            }
        }
        self.n_lights = (lp.len() / 4) as i32;
        self.light_u = [lp, ld, lc, lk];
    }

    fn beam_instances(node: &Node, time: f32) -> Vec<[f32; 12]> {
        let count = node.f("Count").round().max(1.0) as usize;
        let color = node.c("Colour");
        let len = node.f("Length");
        let width = node.f("Width");
        let speed = node.f("Sweep speed");
        let spread = node.f("Spread");
        let bright = node.f("Brightness");
        let oh = node.f("Origin height");
        let pattern = node.i("Pattern");
        let rainbow = node.b("Rainbow");
        let mut v = Vec::with_capacity(count);
        for i in 0..count {
            let k = i as f32 / count as f32;
            let ph = time * speed + k * std::f32::consts::TAU;
            let (start, dir) = match pattern {
                1 => {
                    let x = (k - 0.5) * 50.0;
                    (Vec3::new(x, 0.0, 25.0), Vec3::new((ph).sin() * spread, 1.0, (ph * 0.7).cos() * spread * 0.5 - 0.2))
                }
                2 => {
                    let x = (k - 0.5) * 70.0;
                    (Vec3::new(x, oh * 0.4 + (i % 3) as f32 * 4.0, 40.0), Vec3::new((ph * 1.3).sin() * spread * 0.6, (ph * 0.9).cos() * 0.25, -1.0))
                }
                3 => {
                    let a = k * std::f32::consts::TAU + time * speed * 0.3;
                    (Vec3::new(a.cos() * 30.0, oh, a.sin() * 30.0), Vec3::new(-a.cos() * spread * 0.6, -1.0, -a.sin() * spread * 0.6))
                }
                _ => {
                    let x = (k - 0.5) * 60.0;
                    (Vec3::new(x, oh, 20.0), Vec3::new((ph).sin() * spread - x * 0.01, -1.0, (ph * 0.8).cos() * spread * 0.7 - 0.25))
                }
            };
            let end = start + dir.normalize() * len;
            let c = if rainbow {
                let h = (k + time * 0.1).fract() * 6.0;
                let x = 1.0 - ((h % 2.0) - 1.0).abs();
                let rgb = match h as i32 {
                    0 => Vec3::new(1.0, x, 0.0),
                    1 => Vec3::new(x, 1.0, 0.0),
                    2 => Vec3::new(0.0, 1.0, x),
                    3 => Vec3::new(0.0, x, 1.0),
                    4 => Vec3::new(x, 0.0, 1.0),
                    _ => Vec3::new(1.0, 0.0, x),
                };
                rgb * 0.7 + color * 0.3
            } else {
                color
            };
            v.push([start.x, start.y, start.z, width, end.x, end.y, end.z, 0.0, c.x, c.y, c.z, bright * 0.25]);
        }
        v
    }

    /// Render one frame of the stage at `width x height`; returns the 8-bit output texture.
    /// How many textures are loaded, and which LUT: a picture drawn before one arrived is old.
    pub fn loaded(&self) -> (usize, Option<&std::path::Path>, bool) {
        (self.tex_cache.len(), self.lut_tex.as_ref().map(|l| l.0.as_path()), self.lut_error.is_some())
    }

    pub fn render(&mut self, gl: &glow::Context, fp: &FrameParams) -> glow::Texture {
        let t0 = std::time::Instant::now();
        self.stats = RenderStats::default();
        let (w, h) = (fp.width.max(16), fp.height.max(16));
        self.select_slot(fp.slot);
        self.area_y = fp.frame_area.y;
        // a render's frame is timed apart from the view's (swapped back at the end)
        if fp.slot == 1 {
            std::mem::swap(&mut self.timer, &mut self.render_timer);
        }
        self.timer.begin_frame(gl, true);
        // parts hidden in the view only (the view's frames), and parts hidden everywhere (every
        // frame: the view, renders, pictures, thumbnails)
        self.hidden.clone_from(if fp.slot == 0 { fp.hidden } else { &EMPTY_HIDDEN });
        for m in &fp.scene.models {
            self.hidden.extend(m.parts.iter().enumerate().filter(|(_, p)| p.hidden).map(|(mi, _)| (m.id, mi)));
        }
        if fp.slot == 1 {
            self.export_used = Some(std::time::Instant::now());
        }
        self.gc_models(gl, fp.scene);
        self.ensure_targets(gl, w, h, fp.msaa);
        for m in &fp.scene.models {
            self.sync_model(gl, m);
            if m.morph_dirty {
                Self::upload_morphs(gl, &self.models[&m.id], m);
            }
        }
        let scene = fp.scene;
        let graph = fp.graph;
        self.shadow_q = crate::quality::shadows(&scene.stage.shadow_quality, fp.quality);
        self.shadow_q.fit_card(self.max_texture);
        // the camera's own aspect: the render area's when Guide mode squeezes it into the view
        let aspect = camera_aspect(w as f32, h as f32, fp.frame_scale);
        let view = scene.camera.view();
        // near and far planes fitted to what's in view (models, props, ghosts, and their mirror
        // images when the floor or water reflects), so far-away telephoto shots keep fine depth
        let frame_m = Mat4::from_scale(fp.frame_scale.unwrap_or(Vec2::ONE).extend(1.0));
        let reflects = graph.fx_of(NodeKind::Water).is_some_and(|w| w.f("Reflection") > 0.0) || graph.fx_of(NodeKind::MirrorFloor).is_some_and(|m| m.f("Reflection") > 0.0);
        let fit_t0 = std::time::Instant::now();
        let range = {
            let mut items: Vec<crate::depthfit::Item> = scene.models.iter().filter(|m| m.shown()).map(|m| crate::depthfit::Item { world: m.world, skin: &m.skin, bounds: &m.depth_bounds }).collect();
            for g in fp.ghosts.iter() {
                if let Some(m) = scene.models.iter().find(|m| m.id == g.model_id) {
                    items.push(crate::depthfit::Item { world: m.world, skin: &g.skin, bounds: &m.depth_bounds });
                }
            }
            let ph = graph.fx_of(NodeKind::Water).map(|w| w.f("Level")).unwrap_or(0.0);
            let mut copies = vec![Mat4::IDENTITY];
            if reflects {
                copies.push(Mat4::from_translation(Vec3::new(0.0, ph, 0.0)) * Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0)) * Mat4::from_translation(Vec3::new(0.0, -ph, 0.0)));
            }
            // research: HANABI_DEPTH_FIXED=1 draws with the old fixed 0.5 / 4000 planes (to compare)
            if std::env::var_os("HANABI_DEPTH_FIXED").is_some() {
                crate::depthfit::DepthRange::default()
            } else {
                crate::depthfit::fit(&items, &copies, view, frame_m * scene.camera.proj(aspect))
            }
        };
        let proj_plain = frame_m * scene.camera.proj_range(aspect, range);
        self.seen_corners = Some(view_corners(proj_plain * view));
        // the fitted planes stop at the models; the floor, and the shadows on it, go on past them
        let water = graph.fx_of(NodeKind::Water).is_some();
        self.seen_floor = if fp.show_floor && !water { floor_corners(frame_m * scene.camera.proj(aspect) * view) } else { Vec::new() };
        self.shown[fp.slot.min(1)] = Some((proj_plain * view, range, scene.camera.ortho));
        // a refinement sample moves the whole picture by less than a pixel (smooth edges)
        self.sample_k = fp.sample.unwrap_or(0);
        let jit = sample_jitter(self.sample_k);
        let jitter_m = Mat4::from_translation(Vec3::new(jit.x * 2.0 / w as f32, jit.y * 2.0 / h as f32, 0.0));
        let proj = jitter_m * proj_plain;
        // research: HANABI_DEPTH_LOG=1 prints each render's planes (the depth-precision checks)
        if fp.slot == 1 && std::env::var_os("HANABI_DEPTH_LOG").is_some() {
            eprintln!("depth-range frame {} near {:.2} far {:.2} fit {} us", scene.frame, range.near, range.far, fit_t0.elapsed().as_micros());
        }
        let eye = scene.camera.eye();
        let vp_size = Vec2::new(w as f32, h as f32);
        let default_style = Node::new(0, NodeKind::ShadingStyle, [0.0, 0.0]);
        let mut style = graph.fx_of(NodeKind::ShadingStyle).cloned().unwrap_or(default_style);
        if graph.fx_of(NodeKind::ShadingStyle).is_none() {
            // Classic toon for the scene; rim and skin glow keep their defaults for models
            // assigned a polished or bright look.
            style.set("Style", crate::effects::PVal::I(0));
        }

        // Ray Lighting: light energy, sky light and the material table for this frame.
        let ray_node = graph.fx_of(NodeKind::RayLighting).cloned();
        let sky_node = graph.fx_of(NodeKind::Sky).cloned();
        self.global_style = if ray_node.is_some() { 4 } else { style.i("Style") as i32 };
        self.model_style.clear();
        for m in &scene.models {
            if let Some(look) = graph.model_looks.get(m.name()) {
                self.model_style.insert(m.id, look.style());
            }
        }
        // A model can be "Realistic" even without a Ray Lighting node: use its default settings.
        let any_pbr = self.global_style == 4 || self.model_style.values().any(|&s| s == 4) || graph.mat_fx.values().any(|f| f.look == Some(crate::effects::ModelLook::Realistic));
        let ray_src = ray_node.clone().or_else(|| any_pbr.then(|| Node::new(0, NodeKind::RayLighting, [0.0, 0.0])));
        self.ray = ray_src.as_ref().map(|r| {
            let (top, hor, ground) = match &sky_node {
                Some(s) => (s.c("Top"), s.c("Horizon"), s.c("Bottom").lerp(r.c("Ground colour"), 0.5)),
                None => (r.c("Sky colour"), r.c("Sky colour").lerp(Vec3::splat(0.85), 0.45), r.c("Ground colour")),
            };
            RayUniforms::of(r, scene.light.direction, top, hor, ground)
        });
        // the main light against its default colour, and against Ray Lighting's default Sun strength
        let luma = |c: Vec3| c.dot(Vec3::new(0.2126, 0.7152, 0.0722));
        let sun_k = match (&ray_node, &self.ray) {
            (Some(_), Some(u)) => u.sun / 3.0,
            _ => Vec3::ONE,
        };
        let sun = luma(scene.light.color / 0.6 * sun_k);
        // the sky light that a sun's shadow takes away on models: nothing without a sun
        if let Some(u) = &mut self.ray {
            let sun = luma(scene.light.color / 0.6 * u.sun / 3.0);
            u.sky_shade = 1.0 - (1.0 - u.sky_shade) * shadow_share(sun, 1.0);
        }
        // the floor's shadow: black, or Ray Lighting's Shadow strength and colour
        self.floor_shadow = match &ray_node {
            Some(r) => FloorShadow::of(r.f("Shadow strength"), r.c("Shadow colour"), sun, r.f("Sky light") * r.f("Sky diffuse")),
            None => FloorShadow::of(1.0, Vec3::ZERO, sun, 1.0),
        };
        let default_rough = ray_node.as_ref().map(|r| r.f("Roughness")).unwrap_or(0.55);
        let auto = ray_node.as_ref().map(|r| r.b("Auto materials")).unwrap_or(true);
        let skin_k = ray_node.as_ref().map(|r| r.f("Skin scattering")).unwrap_or(0.6);
        self.prepare_materials(gl, scene, graph, default_rough, auto, skin_k, fp.time);

        unsafe {
            gl.disable(glow::SCISSOR_TEST);
            gl.color_mask(true, true, true, true);
            gl.depth_mask(true);
            gl.disable(glow::BLEND);
        }

        // ---- shadow map
        self.timer.start(gl, timing::Part::Shadows);
        let ldir = scene.light.direction.normalize_or(Vec3::NEG_Y);
        let center = Vec3::new(scene.camera.target.x, 8.0, scene.camera.target.z);
        let ext = scene.stage.shadow_distance.max(10.0);
        let lup = if ldir.y.abs() > 0.95 { Vec3::Z } else { Vec3::Y };
        let light_view = Mat4::look_at_rh(center - ldir * 300.0, center, lup);
        // the map covers the models that throw shadows; with a big stage among them, what the
        // camera sees within ±Shadow range round its target
        let light_proj = fit_shadow_casters(light_view, self.seen_corners.as_ref(), &self.seen_floor, &shadow_casters(scene), ext, self.shadow_q.map);
        let light_vp = light_proj * light_view;
        self.shadow_px = 2.0 / light_proj.x_axis.x / self.shadow_q.map as f32;
        // Edge softness is a width on the model, whatever area the map covers
        self.shadow_q.spread = soft_spread(self.shadow_soft, self.shadow_px, self.shadow_q.taps);
        let use_shadow = scene.stage.self_shadow || scene.stage.ground_shadow;
        // a later sample of the same picture keeps the maps its first sample drew (the same
        // lights, pose and box; the samples' jitter is applied when the maps are read)
        let again = self.sample_k > 0;
        if use_shadow {
            let size = self.shadow_q.map;
            let fresh = self.shadow.as_ref().is_none_or(|t| t.w != size);
            if fresh {
                if let Some(t) = self.shadow.take() {
                    t.delete(gl);
                }
                self.shadow = Some(Target::new(gl, size, size, glow::R8, true));
            }
            if !again || fresh {
                self.shadow.as_ref().unwrap().bind(gl);
                unsafe {
                    gl.enable(glow::DEPTH_TEST);
                    gl.depth_func(glow::LESS);
                    gl.clear_color(1.0, 1.0, 1.0, 1.0);
                    gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
                    gl.enable(glow::POLYGON_OFFSET_FILL);
                    gl.polygon_offset(1.5, 3.0);
                }
                self.draw_models(gl, scene, &light_view, &light_proj, &light_vp, eye, vp_size, 2, None, &style, false);
                unsafe {
                    gl.disable(glow::POLYGON_OFFSET_FILL);
                }
            }
        }
        // ---- extra lights' shadow maps (one atlas tile each)
        let mut xfresh = false;
        if !self.xshadow_vp.is_empty() {
            let (cols, rows) = xshadow_grid(self.xshadow_vp.len());
            let tile = self.shadow_q.light_tile;
            xfresh = self.xshadow.is_none() || self.xshadow_layout != (cols, rows, tile);
            if xfresh {
                if let Some(t) = self.xshadow.take() {
                    t.delete(gl);
                }
                self.xshadow = Some(Target::new(gl, cols * tile, rows * tile, glow::R8, true));
                self.xshadow_layout = (cols, rows, tile);
            }
        }
        if !self.xshadow_vp.is_empty() && (!again || xfresh) {
            let (cols, _) = xshadow_grid(self.xshadow_vp.len());
            let tile = self.xshadow_layout.2;
            self.xshadow.as_ref().unwrap().bind(gl);
            unsafe {
                gl.enable(glow::DEPTH_TEST);
                gl.depth_func(glow::LESS);
                gl.clear_color(1.0, 1.0, 1.0, 1.0);
                gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
                gl.enable(glow::POLYGON_OFFSET_FILL);
                gl.polygon_offset(1.5, 3.0);
            }
            for (i, (v, pr)) in self.xshadow_vp.clone().into_iter().enumerate() {
                unsafe {
                    gl.viewport((i as i32 % cols) * tile, (i as i32 / cols) * tile, tile, tile);
                }
                self.draw_models(gl, scene, &v, &pr, &(pr * v), eye, vp_size, 2, None, &style, false);
            }
            unsafe {
                gl.disable(glow::POLYGON_OFFSET_FILL);
            }
        }
        self.timer.stop(gl, timing::Part::Shadows);

        let water = graph.fx_of(NodeKind::Water).cloned();
        let mirror_floor = graph.fx_of(NodeKind::MirrorFloor).cloned();
        let sky = graph.fx_of(NodeKind::Sky).cloned();
        let bg = Vec3::from(scene.stage.background);
        let (sky_top, sky_hor, sky_bot, stars) = match &sky {
            Some(s) => (s.c("Top"), s.c("Horizon"), s.c("Bottom"), s.f("Stars")),
            None => (bg * 1.15, bg, bg * 0.8, 0.0),
        };
        let inv_vp = (proj * view).inverse();

        // ---- planar reflection (water or mirror floor)
        let plane_h = water.as_ref().map(|w| w.f("Level")).unwrap_or(0.0);
        let want_reflect = water.as_ref().map(|w| w.f("Reflection") > 0.0).unwrap_or(false)
            || mirror_floor.as_ref().map(|m| m.f("Reflection") > 0.0).unwrap_or(false);
        if want_reflect {
            self.timer.start(gl, timing::Part::Reflection);
            let r = self.reflect.as_ref().unwrap();
            r.bind(gl);
            unsafe {
                gl.clear_color(0.0, 0.0, 0.0, 0.0);
                gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
                gl.enable(glow::DEPTH_TEST);
                gl.enable(glow::BLEND);
                gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            }
            let mirror = Mat4::from_translation(Vec3::new(0.0, plane_h, 0.0))
                * Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0))
                * Mat4::from_translation(Vec3::new(0.0, -plane_h, 0.0));
            let rvp = Vec2::new(r.w as f32, r.h as f32);
            // from above, the surface mirrors what stands over it; from under water, what is in it
            let side = if water.is_some() && eye.y < plane_h { 1.0 } else { -1.0 };
            let clip = Vec4::new(0.0, side, 0.0, 0.05 - side * plane_h);
            self.draw_models(gl, scene, &view, &proj, &light_vp, eye, rvp, 0, Some((mirror, clip)), &style, false);
            unsafe {
                gl.disable(glow::BLEND);
            }
            self.timer.stop(gl, timing::Part::Reflection);
        }

        // ---- hair depth, for hair's shadow on the face and eyes showing through hair
        self.hair_slot = fp.slot.min(1);
        let roles: Vec<&MaterialFx> = self.mat_table.values().flatten().collect();
        let hair = roles.iter().any(|f| f.hair_role == 1) && roles.iter().any(|f| f.hair_role == 2 || f.through_hair > 0.0);
        if hair {
            let push = scene.light.direction.normalize_or(Vec3::NEG_Y) * 0.4;
            self.draw_hair_mask(gl, scene, &view, &proj, eye, vp_size, &style, w, h, push);
        }

        // ---- main scene
        // the sky share (each colour's part of sky light per pixel) only while an Ambient
        // Occlusion darkens sky light only: otherwise nothing more is drawn or kept
        let share = graph.plan().iter().any(|p| graph.nodes[p.node].kind == NodeKind::Ssao && graph.nodes[p.node].i("AO affects") == 1);
        if let Some(t) = self.scene_t.as_mut() {
            t.set_share(gl, share);
        }
        if let Some(ms) = self.ms.as_mut() {
            ms.set_share(gl, share);
        }
        match &self.ms {
            Some(ms) => ms.bind(gl),
            None => self.scene_t.as_ref().unwrap().bind(gl),
        }
        unsafe {
            gl.clear_color(bg.x, bg.y, bg.z, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
            gl.clear_buffer_f32_slice(glow::COLOR, 1, &[0.0, 0.0, 0.0, 1.0]);
            if share {
                gl.clear_buffer_f32_slice(glow::COLOR, 2, &[1.0, 1.0, 1.0, 1.0]);
            }
            gl.disable(glow::DEPTH_TEST);
            aux_mask(gl, false);
        }
        // sky
        self.sky.use_(gl);
        self.sky.m4(gl, "u_inv_vp", &inv_vp);
        self.sky.v3(gl, "u_top", sky_top);
        self.sky.v3(gl, "u_horizon", sky_hor);
        self.sky.v3(gl, "u_bottom", sky_bot);
        self.sky.f(gl, "u_stars", stars);
        self.draw_fullscreen(gl);
        // the background picture / video, behind everything (graded with the scene)
        if let Some(b) = fp.backdrop.as_ref().filter(|b| !b.overlay) {
            self.draw_backdrop(gl, b, w, h, fp.frame_area);
        }
        unsafe {
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            gl.enable(glow::BLEND);
            gl.disable_draw_buffer(glow::BLEND, 1);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            aux_mask(gl, true);
        }
        // floor
        if fp.show_floor && water.is_none() {
            let f = &self.floor;
            f.use_(gl);
            f.m4(gl, "u_view", &view);
            f.m4(gl, "u_proj", &proj);
            f.m4(gl, "u_light_vp", &light_vp);
            f.f(gl, "u_size", 400.0);
            f.f(gl, "u_height", 0.0);
            f.i(gl, "u_grid", fp.show_grid as i32);
            f.f(gl, "u_grid_k", fp.grid_strength.clamp(0.0, 2.0));
            // over a background picture: its average brightness picks light or dark lines
            f.f(gl, "u_bg_luma", fp.backdrop.as_ref().map(|b| b.image.luma).unwrap_or(0.0));
            f.i(gl, "u_catcher", fp.backdrop.as_ref().is_some_and(|b| !b.overlay) as i32);
            let floor_col = if sky.is_some() { sky_bot * 0.9 + Vec3::splat(0.03) } else { bg * 1.35 + Vec3::splat(0.02) };
            f.v3(gl, "u_color", floor_col);
            f.v3(gl, "u_eye", eye);
            f.tex(gl, "u_shadow", 3, self.shadow.as_ref().and_then(|t| t.depth));
            // the floor's shadow edge takes one ring more than the models' (as it always has)
            f.i(gl, "u_shadow_r", (self.shadow_q.taps + 1).min(4));
            f.f(gl, "u_shadow_spread", self.shadow_q.spread);
            f.f(gl, "u_shadow_px", self.shadow_px);
            f.f(gl, "u_sun_up", -ldir.y);
            f.v2(gl, "u_shadow_jit", shadow_jitter(self.sample_k));
            f.i(gl, "u_use_shadow", scene.stage.ground_shadow as i32);
            f.f(gl, "u_shadow_dark", self.floor_shadow.dark);
            f.v3(gl, "u_shadow_col", self.floor_shadow.colour);
            let floor_rough = match &mirror_floor {
                Some(mf) => (0.6 - mf.f("Reflection") * 0.6).max(0.04),
                None => 0.85,
            };
            f.f(gl, "u_floor_rough", floor_rough);
            f.i(gl, "u_nlights", self.n_lights);
            f.v4_array(gl, "u_lpos", &self.light_u[0]);
            f.v4_array(gl, "u_ldir", &self.light_u[1]);
            f.v4_array(gl, "u_lcol", &self.light_u[2]);
            f.v4_array(gl, "u_lcone", &self.light_u[3]);
            self.set_xshadow(gl, f);
            f.tex(gl, "u_reflect", 5, self.reflect.as_ref().map(|r| r.color));
            match &mirror_floor {
                Some(mf) => {
                    f.f(gl, "u_reflect_k", mf.f("Reflection"));
                    f.f(gl, "u_reflect_blur", mf.f("Blur"));
                    f.v3(gl, "u_reflect_tint", mf.c("Tint"));
                }
                None => f.f(gl, "u_reflect_k", 0.0),
            }
            unsafe {
                // the floor reaches past the fitted near/far planes: clamp instead of cutting it
                gl.enable(glow::DEPTH_CLAMP);
                gl.depth_mask(false);
                gl.bind_vertex_array(Some(self.plane_vao));
                gl.draw_arrays(glow::TRIANGLES, 0, 6);
                gl.depth_mask(true);
                gl.disable(glow::DEPTH_CLAMP);
            }
            self.stats.draw_calls += 1;
        }
        // models
        self.hairmask_live = hair;
        self.draw_models(gl, scene, &view, &proj, &light_vp, eye, vp_size, 0, None, &style, scene.stage.self_shadow);
        self.hairmask_live = false;
        if let (0, Some((id, mask))) = (fp.slot, fp.pick_tint) {
            if let Some(m) = scene.models.iter().find(|m| m.id == id && m.shown()) {
                let a = crate::ui::theme::ACCENT;
                let col = Vec4::new(a.r() as f32 / 255.0, a.g() as f32 / 255.0, a.b() as f32 / 255.0, 0.42);
                self.draw_pick_tint(gl, m, mask, &view, &proj, col);
            }
        }
        if fp.slot == 0 && !fp.mat_tint.is_empty() {
            let a = crate::ui::theme::ACCENT;
            let col = Vec4::new(a.r() as f32 / 255.0, a.g() as f32 / 255.0, a.b() as f32 / 255.0, 0.42);
            for m in scene.models.iter().filter(|m| m.shown()) {
                let mats: Vec<usize> = fp.mat_tint.iter().filter(|t| t.0 == m.id).map(|t| t.1).collect();
                if !mats.is_empty() {
                    self.draw_material_tint(gl, m, &mats, &view, &proj, col);
                }
            }
        }
        unsafe {
            gl.enable(glow::BLEND);
            gl.disable_draw_buffer(glow::BLEND, 1);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
        }
        if fp.slot == 0 && !fp.ghosts.is_empty() {
            self.draw_ghosts(gl, scene, fp.ghosts, &view, &proj, &light_vp, eye, vp_size, &style);
        }
        // water
        if let Some(wn) = &water {
            let p = &self.water;
            p.use_(gl);
            p.m4(gl, "u_view", &view);
            p.m4(gl, "u_proj", &proj);
            p.m4(gl, "u_light_vp", &light_vp);
            p.f(gl, "u_size", wn.f("Size"));
            p.f(gl, "u_height", wn.f("Level"));
            p.v3(gl, "u_eye", eye);
            p.v3(gl, "u_light_dir", ldir);
            p.v3(gl, "u_light_color", scene.light.color * 1.6 * sun_k);
            p.f(gl, "u_time", fp.time);
            p.v3(gl, "u_deep", wn.c("Deep colour"));
            p.v3(gl, "u_shallow", wn.c("Shallow colour"));
            p.f(gl, "u_wave", wn.f("Wave size"));
            p.f(gl, "u_speed", wn.f("Wave speed"));
            p.f(gl, "u_reflect_k", wn.f("Reflection"));
            p.f(gl, "u_clarity", wn.f("Clarity"));
            p.f(gl, "u_sparkle", wn.f("Sparkle"));
            p.v3(gl, "u_sky", sky_hor);
            p.tex(gl, "u_reflect", 5, self.reflect.as_ref().map(|r| r.color));
            unsafe {
                // like the floor: clamped to the fitted planes, never cut
                gl.enable(glow::DEPTH_CLAMP);
                gl.bind_vertex_array(Some(self.plane_vao));
                gl.draw_arrays(glow::TRIANGLES, 0, 6);
                gl.disable(glow::DEPTH_CLAMP);
            }
            self.stats.draw_calls += 1;
        }
        // beams and particles (no depth write)
        let right = view.row(0).truncate();
        let upv = view.row(1).truncate();
        unsafe {
            gl.depth_mask(false);
            aux_mask(gl, false);
            // beams and particles don't count for the fitted planes: clamp rather than cut
            gl.enable(glow::DEPTH_CLAMP);
        }
        for node in graph.active_fx() {
            self.timer.start(gl, timing::Part::Node(node.id));
            match node.kind {
                NodeKind::LightBeams => {
                    let inst = Self::beam_instances(node, fp.time);
                    let p = &self.beam;
                    p.use_(gl);
                    p.m4(gl, "u_view", &view);
                    p.m4(gl, "u_proj", &proj);
                    p.v3(gl, "u_eye", eye);
                    unsafe {
                        gl.blend_func(glow::ONE, glow::ONE);
                        gl.bind_vertex_array(Some(self.beam_vao));
                        gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.beam_inst));
                        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, as_bytes(&inst), glow::STREAM_DRAW);
                        gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, inst.len() as i32);
                    }
                    self.stats.draw_calls += 1;
                }
                NodeKind::Particles => {
                    let sim = self.particles.entry(node.id).or_insert_with(ParticleSim::new);
                    sim.update(node, fp.dt.clamp(0.0, 0.1), crate::effects::particle_origin(scene, node));
                    let kind = node.i("Kind");
                    // lower levels draw a share of them (the first ones: spread all over)
                    let nbud = crate::quality::node_budget(node, fp.quality);
                    let n = ((sim.instances.len() as f32 * nbud.particle_share).ceil() as usize).min(sim.instances.len()).min(nbud.particle_cap);
                    self.stats.particles += n;
                    let inst: &[ParticleInstance] = &sim.instances[..n];
                    let p = &self.particle;
                    p.use_(gl);
                    p.m4(gl, "u_view", &view);
                    p.m4(gl, "u_proj", &proj);
                    p.v3(gl, "u_right", right);
                    p.v3(gl, "u_up", upv);
                    p.i(gl, "u_shape", kind as i32);
                    unsafe {
                        if matches!(kind, 1 | 2 | 4 | 5) {
                            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
                        } else {
                            gl.blend_func(glow::SRC_ALPHA, glow::ONE);
                        }
                        gl.bind_vertex_array(Some(self.particle_vao));
                        gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.particle_inst));
                        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, as_bytes(inst), glow::STREAM_DRAW);
                        gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, n as i32);
                    }
                    self.stats.draw_calls += 1;
                }
                _ => {}
            }
            self.timer.stop(gl, timing::Part::Node(node.id));
        }
        unsafe {
            gl.disable(glow::DEPTH_CLAMP);
            gl.depth_mask(true);
            aux_mask(gl, true);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            gl.disable(glow::BLEND);
            gl.disable(glow::DEPTH_TEST);
        }
        if let Some(ms) = &self.ms {
            ms.resolve(gl, self.scene_t.as_ref().unwrap());
        }

        // ---- post chain
        let passes = graph.plan();
        // "Apply to": which model covers each pixel, when an effect is limited to some models
        let id_slot = fp.slot.min(1);
        let limited = passes.iter().any(|p| graph.nodes[p.node].kind.is_picture_effect() && !graph.nodes[p.node].apply.is_whole());
        if limited {
            self.draw_object_ids(gl, scene, &view, &proj, eye, vp_size, &style, w, h, id_slot);
        }
        let model_names: Vec<&str> = scene.models.iter().map(|m| m.name()).collect();
        let scene_color = self.scene_t.as_ref().unwrap().color;
        let depth = self.scene_t.as_ref().unwrap().depth;
        let mut results: Vec<glow::Texture> = Vec::new();
        let texel = Vec2::new(1.0 / w as f32, 1.0 / h as f32);
        let inv_proj = proj.inverse();
        let gbuf = self.scene_t.as_ref().and_then(|t| t.gbuf);
        let sky_share = self.scene_t.as_ref().and_then(|t| t.share);
        let cur_vp = proj * view;
        // motion blur: every sample of a picture uses the previous frame's camera (not the
        // previous sample's), moved by the same jitter
        let sl = fp.slot.min(1);
        if self.sample_k == 0 {
            let plain = proj_plain * view;
            let prev = match &fp.prev_camera {
                Some(c) => frame_m * c.proj_range(aspect, range) * c.view(),
                None => self.prev_vp[self.slot].unwrap_or(plain),
            };
            self.mb_prev[sl] = Some(prev);
            self.prev_vp[self.slot] = Some(plain);
        }
        let prev_vp = jitter_m * self.mb_prev[sl].unwrap_or(proj_plain * view);
        for (pi, pass) in passes.iter().enumerate() {
            let node = &graph.nodes[pass.node];
            self.timer.start(gl, timing::Part::Node(node.id));
            let input = |k: usize, results: &Vec<glow::Texture>| -> glow::Texture {
                match pass.inputs.get(k).copied().unwrap_or(SCENE) {
                    SCENE => scene_color,
                    i => results.get(i).copied().unwrap_or(scene_color),
                }
            };
            let src = input(0, &results);
            let ti = self.pool_target(gl, pi);
            // Auto exposure: measure the picture, then ease the adapted brightness over time.
            let mut adapted: Option<glow::Texture> = None;
            if node.kind == NodeKind::AutoExposure {
                if self.lum.is_none() {
                    self.lum = Some(Target::new(gl, 64, 36, glow::RGBA16F, false));
                }
                let slot = self.slot;
                if self.adapt[slot].is_none() {
                    self.adapt[slot] = Some((Target::new(gl, 1, 1, glow::RGBA16F, false), Target::new(gl, 1, 1, glow::RGBA16F, false)));
                    self.adapt_first[slot] = true;
                }
                if fp.adapt_now && self.sample_k == 0 {
                    self.adapt_first[slot] = true;
                }
                let lum = self.lum.as_ref().unwrap();
                lum.bind(gl);
                self.lum_prog.use_(gl);
                self.lum_prog.tex(gl, "u_tex", 0, Some(src));
                self.lum_prog.v2(gl, "u_area", fp.frame_area);
                self.draw_fullscreen(gl);
                let (a, b) = self.adapt[slot].as_ref().unwrap();
                b.bind(gl);
                self.adapt_prog.use_(gl);
                self.adapt_prog.tex(gl, "u_lum", 0, Some(lum.color));
                self.adapt_prog.tex(gl, "u_prev", 1, Some(a.color));
                let rate = 1.0 - (-fp.dt.max(0.0) * node.f("Speed")).exp();
                self.adapt_prog.f(gl, "u_rate", rate.clamp(0.0, 1.0));
                self.adapt_prog.i(gl, "u_first", self.adapt_first[slot] as i32);
                self.draw_fullscreen(gl);
                adapted = Some(b.color);
                self.adapt_first[slot] = false;
                if let Some((a, b)) = self.adapt[slot].take() {
                    self.adapt[slot] = Some((b, a));
                }
            }
            if node.kind == NodeKind::Bloom {
                // threshold -> downsample chain -> upsample -> combine
                let nb = self.bloom.len().min(crate::quality::node_budget(node, fp.quality).bloom_levels);
                if nb > 0 {
                    let b0 = &self.bloom[0];
                    b0.bind(gl);
                    self.bright.use_(gl);
                    self.bright.tex(gl, "u_tex", 0, Some(src));
                    self.bright.f(gl, "u_threshold", node.f("Threshold"));
                    self.draw_fullscreen(gl);
                    for i in 1..nb {
                        let (a, b) = (&self.bloom[i - 1], &self.bloom[i]);
                        b.bind(gl);
                        self.down.use_(gl);
                        self.down.tex(gl, "u_tex", 0, Some(a.color));
                        self.down.v2(gl, "u_texel", Vec2::new(1.0 / a.w as f32, 1.0 / a.h as f32));
                        self.draw_fullscreen(gl);
                    }
                    // upsample with additive accumulation into the larger levels (in place via blend)
                    unsafe {
                        gl.enable(glow::BLEND);
                        gl.blend_func(glow::ONE, glow::ONE);
                    }
                    for i in (1..nb).rev() {
                        let (a, b) = (&self.bloom[i - 1], &self.bloom[i]);
                        a.bind(gl);
                        self.copy.use_(gl);
                        // tent upsample via the up shader would need a separate target; use copy with
                        // linear filtering, which is cheap and smooth at these sizes.
                        self.up.use_(gl);
                        self.up.tex(gl, "u_tex", 0, Some(b.color));
                        self.up.tex(gl, "u_base", 1, Some(self.black));
                        self.up.v2(gl, "u_texel", Vec2::new(1.0 / b.w as f32, 1.0 / b.h as f32));
                        self.up.f(gl, "u_radius", node.f("Radius"));
                        self.draw_fullscreen(gl);
                    }
                    unsafe {
                        gl.disable(glow::BLEND);
                    }
                    let t = &self.pool[ti];
                    t.bind(gl);
                    self.bloom_mix.use_(gl);
                    self.bloom_mix.tex(gl, "u_tex", 0, Some(src));
                    self.bloom_mix.tex(gl, "u_bloom", 1, Some(self.bloom[0].color));
                    self.bloom_mix.f(gl, "u_intensity", node.f("Intensity") * 0.5);
                    self.draw_fullscreen(gl);
                } else {
                    let t = &self.pool[ti];
                    t.bind(gl);
                    self.copy.use_(gl);
                    self.copy.tex(gl, "u_tex", 0, Some(src));
                    self.draw_fullscreen(gl);
                }
            } else {
                let p = &self.fx;
                let t = &self.pool[ti];
                t.bind(gl);
                p.use_(gl);
                p.tex(gl, "u_tex", 0, Some(src));
                p.tex(gl, "u_tex2", 1, Some(input(1, &results)));
                p.tex(gl, "u_depth", 2, depth);
                p.v2(gl, "u_texel", texel);
                p.v2(gl, "u_area", fp.frame_area);
                p.f(gl, "u_time", fp.time);
                p.f(gl, "u_near", range.near);
                p.f(gl, "u_far", range.far);
                p.i(gl, "u_ortho", scene.camera.ortho as i32);
                p.m4(gl, "u_inv_proj", &inv_proj);
                p.m4(gl, "u_proj", &proj);
                p.m4(gl, "u_view", &view);
                p.m4(gl, "u_inv_vp", &cur_vp.inverse());
                p.m4(gl, "u_prev_vp", &prev_vp);
                p.tex(gl, "u_gbuf", 3, gbuf);
                p.i(gl, "u_has_gbuf", gbuf.is_some() as i32);
                p.tex(gl, "u_share", 4, Some(sky_share.unwrap_or(self.white)));
                if let Some(t) = adapted {
                    p.tex(gl, "u_tex2", 1, Some(t));
                }
                let (kind, p0, p1, p2) = match node.kind {
                    NodeKind::Tonemap => (1, Vec4::new(node.i("Curve") as f32, node.f("Exposure"), 0.0, 0.0), Vec4::ZERO, Vec4::ZERO),
                    NodeKind::Vignette => (2, Vec4::new(node.f("Amount"), node.f("Softness"), 0.0, 0.0), node.c("Colour").extend(1.0), Vec4::ZERO),
                    NodeKind::ChromaticAberration => (3, Vec4::new(node.f("Amount"), 0.0, 0.0, 0.0), Vec4::ZERO, Vec4::ZERO),
                    NodeKind::FilmGrain => (4, Vec4::new(node.f("Amount"), node.f("Size"), 0.0, 0.0), Vec4::ZERO, Vec4::ZERO),
                    NodeKind::Sharpen => (5, Vec4::new(node.f("Amount"), 0.0, 0.0, 0.0), Vec4::ZERO, Vec4::ZERO),
                    NodeKind::Fxaa => (6, Vec4::ZERO, Vec4::ZERO, Vec4::ZERO),
                    NodeKind::DepthOfField => {
                        let dof = crate::focus::Dof::of(node);
                        let focus = crate::focus::focus_distance(scene, &dof, &view);
                        // Thin lens in scene units (1 unit ≈ 8 cm): f = mm / 80, aperture = f / N,
                        // blur on a 24 mm-high sensor scaled to the picture height in pixels.
                        let f = dof.focal_mm(scene.camera.fov) / 80.0;
                        let aperture = f / dof.fstop.max(0.5);
                        let sensor = 24.0 / 80.0;
                        // the render area's height (Show render area): the same blur as its render
                        let ah = h as f32 * fp.frame_area.y;
                        let k = aperture * f / (focus - f).max(0.05) / sensor * ah * 0.5;
                        let blades = match node.i("Bokeh shape") {
                            1 => 6.0,
                            2 => 8.0,
                            _ => 0.0,
                        };
                        let maxpx = node.f("Max blur") * (ah / 1080.0).max(0.4);
                        // the focus check tint is for the viewport only, never in a render
                        let show = (fp.aids && node.b("Show focus")) as i32 as f32;
                        (7, Vec4::new(focus, k, maxpx, blades), Vec4::new(node.f("Bokeh brightness"), dof.sharp_zone * 0.5, show, 0.0), Vec4::ZERO)
                    }
                    // p0: radius, strength, max darkness, distance fade (0: off); p1.x: sky light only
                    NodeKind::Ssao => (8, Vec4::new(node.f("Radius"), node.f("Strength"), node.f("Max darkness"), node.f("Distance fade")), Vec4::new((node.i("AO affects") == 1 && sky_share.is_some()) as i32 as f32, 0.0, 0.0, 0.0), Vec4::ZERO),
                    NodeKind::LightShafts => (
                        9,
                        Vec4::new(node.f("Strength"), node.f("Length"), node.f("Threshold"), 0.0),
                        node.c("Colour").extend(1.0),
                        Vec4::new(node.f("Source X"), node.f("Source Y"), 0.0, 0.0),
                    ),
                    NodeKind::Fog => (10, Vec4::new(node.f("Start"), node.f("Density"), 0.0, 0.0), node.c("Colour").extend(1.0), Vec4::ZERO),
                    NodeKind::Outline => (11, Vec4::new(node.f("Thickness"), node.f("Strength"), 0.0, 0.0), node.c("Colour").extend(1.0), Vec4::ZERO),
                    NodeKind::Letterbox => (12, Vec4::new(node.f("Aspect"), 0.0, 0.0, 0.0), Vec4::ZERO, Vec4::ZERO),
                    NodeKind::Posterize => (13, Vec4::new(node.f("Levels"), node.f("Mix"), 0.0, 0.0), Vec4::ZERO, Vec4::ZERO),
                    NodeKind::Mix => (14, Vec4::new(node.i("Mode") as f32, node.f("Factor"), 0.0, 0.0), Vec4::ZERO, Vec4::ZERO),
                    NodeKind::AutoExposure => (15, Vec4::new(node.f("Target brightness"), node.f("Min exposure"), node.f("Max exposure"), 0.0), Vec4::ZERO, Vec4::ZERO),
                    NodeKind::MotionBlur => (16, Vec4::new(node.f("Shutter"), node.f("Samples").min(crate::quality::node_budget(node, fp.quality).blur_samples as f32), 0.0, 0.0), Vec4::ZERO, Vec4::ZERO),
                    NodeKind::ScreenReflections => (
                        17,
                        Vec4::new(node.f("Strength"), node.f("Max distance"), node.f("Thickness"), node.f("Roughness cut-off")),
                        Vec4::ZERO,
                        Vec4::ZERO,
                    ),
                    _ => (0, Vec4::ZERO, Vec4::ZERO, Vec4::ZERO),
                };
                let budget = crate::quality::node_budget(node, fp.quality);
                let q = match node.kind {
                    NodeKind::DepthOfField => Vec4::new(budget.dof_samples as f32, 0.0, 0.0, 0.0),
                    NodeKind::Ssao => Vec4::new(budget.ao_samples as f32, 0.0, 0.0, 0.0),
                    NodeKind::LightShafts => Vec4::new(budget.shaft_steps as f32, budget.shaft_jitter as i32 as f32, 0.0, 0.0),
                    NodeKind::ScreenReflections => Vec4::new(budget.ssr_steps as f32, 0.0, 0.0, 0.0),
                    _ => Vec4::ZERO,
                };
                p.v4(gl, "u_q", q);
                p.f(gl, "u_seed", sample_seed(self.sample_k));
                p.i(gl, "u_kind", kind);
                p.v4(gl, "u_p0", p0);
                p.v4(gl, "u_p1", p1);
                p.v4(gl, "u_p2", p2);
                self.draw_fullscreen(gl);
            }
            // keep the effect only where "Apply to" says (the input picture elsewhere)
            if node.kind.is_picture_effect() && !node.apply.is_whole() {
                if let Some(ids) = self.objid[id_slot].as_ref().map(|t| t.color) {
                    let (bits, bg) = node.apply.mask(&model_names);
                    let spare = self.pool_target(gl, passes.len() + 1);
                    let p = &self.apply_mix;
                    self.pool[spare].bind(gl);
                    p.use_(gl);
                    p.tex(gl, "u_orig", 0, Some(src));
                    p.tex(gl, "u_fx", 1, Some(self.pool[ti].color));
                    p.tex(gl, "u_ids", 2, Some(ids));
                    for (i, b) in bits.iter().enumerate() {
                        p.i(gl, &format!("u_sel[{i}]"), *b);
                    }
                    p.i(gl, "u_bg", bg as i32);
                    p.v2(gl, "u_texel", texel);
                    self.draw_fullscreen(gl);
                    self.pool.swap(ti, spare);
                }
            }
            self.timer.stop(gl, timing::Part::Node(node.id));
            results.push(self.pool[ti].color);
        }
        let mut final_hdr = results.last().copied().unwrap_or(scene_color);
        // ---- refinement: add this sample to the running average and show the average
        if let Some(k) = fp.sample {
            let fresh = self.accum[sl].as_ref().is_none_or(|t| t.w != w || t.h != h);
            if fresh {
                if let Some(t) = self.accum[sl].take() {
                    t.delete(gl);
                }
                self.accum[sl] = Some(Target::new(gl, w, h, glow::RGBA32F, false));
            }
            let acc = self.accum[sl].as_ref().unwrap();
            acc.bind(gl);
            self.copy.use_(gl);
            self.copy.tex(gl, "u_tex", 0, Some(final_hdr));
            let k = if fresh { 0 } else { k };
            unsafe {
                if k > 0 {
                    // average += (new - average) / (k + 1)
                    gl.enable(glow::BLEND);
                    gl.blend_color(0.0, 0.0, 0.0, 1.0 / (k as f32 + 1.0));
                    gl.blend_func(glow::CONSTANT_ALPHA, glow::ONE_MINUS_CONSTANT_ALPHA);
                }
            }
            self.draw_fullscreen(gl);
            unsafe {
                gl.disable(glow::BLEND);
                gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            }
            final_hdr = acc.color;
        }

        // ---- colour grade into the 8-bit output
        self.ensure_lut(gl, fp.grade.lut.as_deref());
        let lut = match (&fp.grade.lut, &self.lut_tex) {
            (Some(want), Some((have, tex, n, mn, mx))) if want == have && fp.grade.lut_strength > 0.0 => Some((*tex, *n, *mn, *mx)),
            _ => None,
        };
        let out = self.output.as_ref().unwrap();
        out.bind(gl);
        let g = fp.grade;
        let p = &self.grade;
        p.use_(gl);
        p.tex(gl, "u_tex", 0, Some(final_hdr));
        p.i(gl, "u_enabled", g.enabled as i32);
        p.f(gl, "u_exposure", g.exposure);
        p.f(gl, "u_contrast", g.contrast);
        p.f(gl, "u_saturation", g.saturation);
        p.f(gl, "u_vibrance", g.vibrance);
        p.f(gl, "u_temperature", g.temperature);
        p.f(gl, "u_tint", g.tint);
        p.v3(gl, "u_lift", Vec3::from(g.lift));
        p.v3(gl, "u_gamma", Vec3::from(g.gamma));
        p.v3(gl, "u_gain", Vec3::from(g.gain));
        p.f(gl, "u_shadows", g.shadows);
        p.f(gl, "u_highlights", g.highlights);
        p.i(gl, "u_look", g.look as i32);
        p.f(gl, "u_look_k", g.look_strength);
        p.i(gl, "u_split", split_shown(g, fp.aids) as i32);
        p.f(gl, "u_split_pos", g.split_pos);
        p.v2(gl, "u_texel", texel);
        // The LUT always sits on texture unit 1 (a 3D sampler may not share unit 0 with u_tex).
        p.i(gl, "u_lut", 1);
        match lut {
            Some((tex, n, mn, mx)) => {
                unsafe {
                    gl.active_texture(glow::TEXTURE1);
                    gl.bind_texture(glow::TEXTURE_3D, Some(tex));
                }
                p.i(gl, "u_lut_on", 1);
                p.f(gl, "u_lut_k", fp.grade.lut_strength.clamp(0.0, 1.0));
                p.f(gl, "u_lut_n", n as f32);
                p.v3(gl, "u_lut_min", mn);
                p.v3(gl, "u_lut_max", mx);
            }
            None => p.i(gl, "u_lut_on", 0),
        }
        self.draw_fullscreen(gl);
        unsafe {
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(glow::TEXTURE_3D, None);
            gl.active_texture(glow::TEXTURE0);
        }

        // a reference video over the finished picture
        if let Some(b) = fp.backdrop.as_ref().filter(|b| b.overlay) {
            self.output.as_ref().unwrap().bind(gl);
            self.draw_backdrop(gl, b, w, h, fp.frame_area);
        }

        // restore state for egui
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.bind_vertex_array(None);
            gl.use_program(None);
            gl.active_texture(glow::TEXTURE0);
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::CULL_FACE);
            gl.front_face(glow::CCW);
        }
        // Drop particle systems whose nodes were removed.
        let live: Vec<u32> = graph.nodes.iter().filter(|n| n.kind == NodeKind::Particles).map(|n| n.id).collect();
        self.particles.retain(|k, _| live.contains(k));
        self.stats.gpu_ms = t0.elapsed().as_secs_f32() * 1000.0;
        self.timer.end_frame(gl);
        if fp.slot == 1 {
            std::mem::swap(&mut self.timer, &mut self.render_timer);
        }
        self.output.as_ref().unwrap().color
    }

    /// Load the LUT the grade asks for (once per file; a broken file is remembered, not retried
    /// every frame).
    fn ensure_lut(&mut self, gl: &glow::Context, path: Option<&Path>) {
        let Some(path) = path else { return };
        if self.lut_tex.as_ref().map(|l| l.0 == path).unwrap_or(false) || self.lut_error.as_ref().map(|e| e.0 == path).unwrap_or(false) {
            return;
        }
        match crate::lut::load(path) {
            Ok(l) => unsafe {
                if let Some((_, old, ..)) = self.lut_tex.take() {
                    gl.delete_texture(old);
                }
                let Ok(t) = gl.create_texture() else { return };
                gl.bind_texture(glow::TEXTURE_3D, Some(t));
                for (k, v) in [
                    (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                    (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                    (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                    (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
                    (glow::TEXTURE_WRAP_R, glow::CLAMP_TO_EDGE),
                ] {
                    gl.tex_parameter_i32(glow::TEXTURE_3D, k, v as i32);
                }
                gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
                let n = l.size as i32;
                gl.tex_image_3d(glow::TEXTURE_3D, 0, glow::RGB16F as i32, n, n, n, 0, glow::RGB, glow::FLOAT, glow::PixelUnpackData::Slice(Some(as_bytes(&l.data))));
                gl.bind_texture(glow::TEXTURE_3D, None);
                self.lut_title = l.title.clone();
                self.lut_error = None;
                self.lut_tex = Some((path.to_path_buf(), t, l.size, Vec3::from(l.domain_min), Vec3::from(l.domain_max)));
            },
            Err(e) => self.lut_error = Some((path.to_path_buf(), e)),
        }
    }

    /// Read back the last output (top row first), RGBA8.
    /// View-space depth (scene units from the camera) at a point of the last viewport picture,
    /// given as 0..1 across and down. None over the sky.
    pub fn depth_at(&self, gl: &glow::Context, u: f32, v: f32) -> Option<f32> {
        // the planes this very picture was drawn with
        let (_, range, ortho) = self.shown[self.slot.min(1)]?;
        let t = self.scene_t.as_ref()?;
        let x = ((u * t.w as f32) as i32).clamp(0, t.w - 1);
        let y = (((1.0 - v) * t.h as f32) as i32).clamp(0, t.h - 1);
        let mut buf = [0u8; 4];
        unsafe {
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(t.fbo));
            gl.read_pixels(x, y, 1, 1, glow::DEPTH_COMPONENT, glow::FLOAT, glow::PixelPackData::Slice(Some(&mut buf)));
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, None);
        }
        let d = f32::from_le_bytes(buf);
        if !d.is_finite() || d >= 0.99999 {
            return None;
        }
        Some(range.lin_depth(d, ortho))
    }

    pub fn read_output(&self, gl: &glow::Context) -> (u32, u32, Vec<u8>) {
        match &self.output {
            Some(out) => read_target(gl, out),
            None => (0, 0, vec![]),
        }
    }

    /// The picture shrunk to at most `side` pixels across (the Color page's histogram: the
    /// whole picture may be 4K in Same as Render).
    pub fn read_output_small(&mut self, gl: &glow::Context, side: i32) -> (u32, u32, Vec<u8>) {
        let Some(out) = &self.output else { return (0, 0, vec![]) };
        let k = (side as f32 / out.w.max(out.h) as f32).min(1.0);
        let (w, h) = (((out.w as f32 * k).round() as i32).max(1), ((out.h as f32 * k).round() as i32).max(1));
        if self.small_out.as_ref().is_none_or(|t| t.w != w || t.h != h) {
            if let Some(t) = self.small_out.take() {
                t.delete(gl);
            }
            self.small_out = Some(Target::new(gl, w, h, glow::RGBA8, false));
        }
        let small = self.small_out.as_ref().unwrap();
        unsafe {
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(out.fbo));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(small.fbo));
            gl.blit_framebuffer(0, 0, out.w, out.h, 0, 0, w, h, glow::COLOR_BUFFER_BIT, glow::LINEAR);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        }
        read_target(gl, small)
    }

    /// Shown smaller than drawn: the output picture gets mipmaps so it's averaged down (a 4K
    /// picture in a small view would otherwise get jagged edges); else plain linear.
    pub fn set_output_minify(&self, gl: &glow::Context, mipmaps: bool) {
        let Some(out) = &self.output else { return };
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(out.color));
            if mipmaps {
                gl.generate_mipmap(glow::TEXTURE_2D);
            }
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, if mipmaps { glow::LINEAR_MIPMAP_LINEAR } else { glow::LINEAR } as i32);
            gl.bind_texture(glow::TEXTURE_2D, None);
        }
    }
}

/// A target's pixels as RGBA, top row first, opaque.
fn read_target(gl: &glow::Context, out: &Target) -> (u32, u32, Vec<u8>) {
    {
        let (w, h) = (out.w as usize, out.h as usize);
        let mut px = vec![0u8; w * h * 4];
        unsafe {
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(out.fbo));
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
            gl.read_pixels(0, 0, w as i32, h as i32, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut px)));
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, None);
        }
        let row = w * 4;
        let mut flipped = vec![0u8; px.len()];
        for y in 0..h {
            flipped[y * row..(y + 1) * row].copy_from_slice(&px[(h - 1 - y) * row..(h - y) * row]);
        }
        for a in flipped.iter_mut().skip(3).step_by(4) {
            *a = 255;
        }
        (w as u32, h as u32, flipped)
    }
}

impl Renderer {
    /// Texture `tex` of model `id` as uploaded (for small pictures in the interface).
    pub fn model_texture(&self, id: u64, tex: i32) -> Option<glow::Texture> {
        self.models.get(&id)?.textures.get(usize::try_from(tex).ok()?).copied().flatten()
    }

    /// The view's (slot 0's) last picture as RGBA pixels.
    pub fn read_view_output(&mut self, gl: &glow::Context) -> (u32, u32, Vec<u8>) {
        self.select_slot(0);
        self.read_output(gl)
    }

    pub fn output_texture(&self) -> Option<glow::Texture> {
        self.output.as_ref().map(|o| o.color)
    }

    pub fn loaded_texture_count(&self) -> usize {
        self.tex_cache.values().filter(|t| t.is_some()).count()
    }

    pub fn invalidate_model(&mut self, gl: &glow::Context, id: u64) {
        if let Some(g) = self.models.remove(&id) {
            unsafe {
                gl.delete_vertex_array(g.vao);
                gl.delete_buffer(g.vbo);
                gl.delete_buffer(g.dyn_vbo);
                gl.delete_buffer(g.ebo);
                gl.delete_texture(g.bone_tex);
            }
        }
    }

    pub fn quad_vbo(&self) -> glow::Buffer {
        self.quad_vbo
    }
}

/// Most extra lights with their own shadows (every light the shaders light: u_lpos[8]), the
/// size of each one's shadow map, and the texture unit the shaders read them from.
pub const XSHADOW_MAX: usize = 8;
const HAIRMASK_UNIT: u32 = 15;
const XSHADOW_TILE: i32 = 1024;
const XSHADOW_UNIT: u32 = 14;

pub static EMPTY_HIDDEN: std::sync::LazyLock<std::collections::HashSet<(u64, usize)>> = std::sync::LazyLock::new(Default::default);

impl Renderer {
    /// Material `mi` of model `id` is drawn this frame (not hidden in the view).
    pub(crate) fn mat_shown(&self, id: u64, mi: usize) -> bool {
        self.hidden.is_empty() || !self.hidden.contains(&(id, mi))
    }
}

/// Sample k's sub-pixel offset in pixels (-0.5..0.5): none for the plain frame (k = 0), then a
/// Halton (2, 3) sequence, which covers the pixel evenly for any number of samples.
pub fn sample_jitter(k: u32) -> Vec2 {
    if k == 0 {
        return Vec2::ZERO;
    }
    Vec2::new(halton(k, 2), halton(k, 3)) - Vec2::splat(0.5)
}

/// Sample k's offset of the shadow filter in taps (-0.5..0.5; none for the plain frame), from
/// other bases than the pixel offset so the two don't line up.
pub fn shadow_jitter(k: u32) -> Vec2 {
    if k == 0 {
        return Vec2::ZERO;
    }
    Vec2::new(halton(k, 5), halton(k, 7)) - Vec2::splat(0.5)
}

/// Sample k's seed for the effects' random patterns (0 for the plain frame, then the golden
/// ratio sequence, which spreads evenly over 0..1).
pub fn sample_seed(k: u32) -> f32 {
    (k as f32 * 0.618_034).fract()
}

/// The radical inverse of i in base b (Halton sequence).
fn halton(mut i: u32, b: u32) -> f32 {
    let (mut f, mut r) = (1.0f32, 0.0f32);
    while i > 0 {
        f /= b as f32;
        r += f * (i % b) as f32;
        i /= b;
    }
    r
}

/// The shadow atlas's columns and rows for `n` shadowed lights: 2×2 up to four (as before), 4×2
/// for up to eight.
/// Let draws write the scene's surface buffers (normal / roughness, and the sky share when it
/// is on) or not: the sky, background pictures, particles, beams and overlays leave them alone.
pub(super) fn aux_mask(gl: &glow::Context, on: bool) {
    unsafe {
        gl.color_mask_draw_buffer(1, on, on, on, on);
        gl.color_mask_draw_buffer(2, on, on, on, on);
    }
}

fn xshadow_grid(n: usize) -> (i32, i32) {
    if n <= 4 { (2, 2) } else { (4, 2) }
}

/// Graphics memory the extra lights' shadow atlas takes for `n` lights with shadows, `tile`
/// pixels each: the atlas always holds 4 or 8 tiles, one byte of map and four of depth per pixel.
pub fn xshadow_bytes(n: usize, tile: i32) -> u64 {
    if n == 0 {
        return 0;
    }
    let (c, r) = xshadow_grid(n.min(XSHADOW_MAX));
    (c * r) as u64 * (tile as u64).pow(2) * 5
}

/// The view and projection an extra light's shadow map is drawn with. A spot looks along its
/// beam (a little wider than its cone); a directional light covers the area round `target` like
/// the main light; a point light (which shines every way) looks at `target`, so the shadows
/// it throws on and around the performers are right.
pub fn light_shadow_view_proj(kind: LightKind, pos: Vec3, dir: Vec3, cone: f32, range: f32, target: Vec3, ext: f32, seen: Option<&[Vec3; 8]>, floor: &[Vec3], casters: &[Vec3], map: i32) -> (Mat4, Mat4) {
    let up_for = |d: Vec3| if d.y.abs() > 0.95 { Vec3::Z } else { Vec3::Y };
    match kind {
        LightKind::Directional => {
            let d = dir.normalize_or(Vec3::NEG_Y);
            let c = Vec3::new(target.x, 8.0, target.z);
            let v = Mat4::look_at_rh(c - d * 300.0, c, up_for(d));
            (v, fit_shadow_casters(v, seen, floor, casters, ext, map))
        }
        LightKind::Spot | LightKind::Point => {
            let (d, fov) = match kind {
                LightKind::Spot => {
                    let d = dir.normalize_or(Vec3::NEG_Y);
                    let full = (cone.clamp(1.0, 89.0) * 2.0 + 8.0).min(170.0);
                    // narrower when all the camera sees is inside the beam (more pixels on it)
                    let need = seen.map(|c| c.iter().map(|p| (*p - pos).normalize_or_zero().dot(d).clamp(-1.0, 1.0).acos().to_degrees()).fold(0.0f32, f32::max));
                    (d, need.map_or(full, |n| (n * 2.0 + 4.0).clamp(2.0, full)))
                }
                _ => ((target - pos).normalize_or(Vec3::NEG_Y), 120.0),
            };
            let far = (range * 1.5).clamp(10.0, 1000.0);
            (Mat4::look_at_rh(pos, pos + d, up_for(d)), Mat4::perspective_rh_gl(fov.to_radians(), 1.0, 0.5, far))
        }
    }
}

/// For an extra light's shadow offset (shaders' `u_xshadow_k`): one map pixel in world units
/// (per unit of distance if perspective), 1 if perspective, and the map's depth (0..1) per world
/// unit (times distance² if perspective), read off its projection; and a directional light's own
/// filter spacing (0: the shared one).
fn xshadow_k(proj: &Mat4, tile: i32, soft: f32, taps: i32) -> Vec4 {
    let persp = proj.w_axis.w == 0.0;
    let px = 2.0 / proj.x_axis.x / tile.max(1) as f32;
    // ortho: 1 / (far - near); perspective: near·far / (far - near)
    let depth = if persp { -proj.w_axis.z * 0.5 } else { -proj.z_axis.z * 0.5 };
    Vec4::new(px, persp as i32 as f32, depth, if persp { 0.0 } else { soft_spread(soft, px, taps) })
}

/// The world-space corners of what `vp` shows (its near and far planes).
pub fn view_corners(vp: Mat4) -> [Vec3; 8] {
    let inv = vp.inverse();
    let mut c = [Vec3::ZERO; 8];
    for (i, p) in c.iter_mut().enumerate() {
        let n = Vec3::new(if i & 1 == 0 { -1.0 } else { 1.0 }, if i & 2 == 0 { -1.0 } else { 1.0 }, if i & 4 == 0 { -1.0 } else { 1.0 });
        *p = inv.project_point3(n);
    }
    c
}

/// The corners of the part of the floor (y = 0) that `vp` shows.
pub fn floor_corners(vp: Mat4) -> Vec<Vec3> {
    let c = view_corners(vp);
    (0..8usize)
        .flat_map(|i| [1, 2, 4].map(|b| (i, i | b)))
        .filter(|(i, j)| i != j && (c[*i].y < 0.0) != (c[*j].y < 0.0))
        .map(|(i, j)| c[i].lerp(c[j], c[i].y / (c[i].y - c[j].y)))
        .collect()
}

/// The orthographic box a directional light's shadow map covers (in `light_view`'s space):
/// round what the camera sees (`seen`), never past ±`ext` (Shadow range, the old stage-wide
/// box), square, its size rounded up in steps of 2^¼ and its centre on the map's pixel grid so
/// the shadow's pixels don't crawl as the camera moves.
pub fn fit_shadow_ortho(light_view: Mat4, seen: Option<&[Vec3; 8]>, ext: f32, map: i32) -> Mat4 {
    let (mut lo, mut hi) = (Vec2::splat(-ext), Vec2::splat(ext));
    if let Some(c) = seen {
        let (a, b) = c.iter().map(|p| light_view.transform_point3(*p).truncate()).fold((Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)), |(a, b), q| (a.min(q), b.max(q)));
        let (l, h) = (lo.max(a), hi.min(b));
        if l.x < h.x && l.y < h.y {
            let half = ((h - l).max_element() * 0.5 * 1.05).max(0.5);
            let half = 2f32.powf((half.log2() * 4.0).ceil() / 4.0).min(ext);
            let texel = 2.0 * half / map.max(1) as f32;
            let mid = ((l + h) * 0.5 / texel).round() * texel;
            (lo, hi) = (mid - half, mid + half);
        }
    }
    Mat4::orthographic_rh_gl(lo.x, hi.x, lo.y, hi.y, 1.0, 700.0)
}

/// Half the blur of a shadow's edge at Edge softness 1, in world units (4 mm on an MMD model).
/// The offset grows with it: at 0.15 the skirt's shadow on the thigh breaks up again.
const SHADOW_SOFT: f32 = 0.05;

/// The filter's spacing (map pixels) that blurs a shadow's edge by `soft` world units either way;
/// on a coarse map at least a pixel (from Edge softness 0.5 up), or the pixels show as teeth.
fn soft_spread(soft: f32, px: f32, taps: i32) -> f32 {
    ((soft / px - 0.5) / (taps as f32 + 0.5)).max((soft / SHADOW_SOFT * 2.0).clamp(0.25, 1.0))
}

/// The corners (world space) of the boxes that hold every model in the shadow maps.
fn shadow_casters(scene: &Scene) -> Vec<Vec3> {
    let mut out = Vec::new();
    for m in scene.models.iter().filter(|m| m.in_shadow_maps()) {
        let b = &m.depth_bounds;
        for (bone, lo, hi) in b.bones.iter().copied().chain(b.leaves.iter().map(|l| (l.bone, l.min, l.max))) {
            let w = m.world * m.skin.get(bone).copied().unwrap_or(Mat4::IDENTITY);
            out.extend((0..8).map(|i| w.transform_point3(Vec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z }))));
        }
    }
    out
}

/// `fit_shadow_ortho` round the models that throw shadows, as far as the camera sees along the
/// light (`floor`: the floor's part of it, `floor_corners`): a shadow falls straight along the
/// light, so nothing outside that box can get one. The
/// offset that keeps surfaces from shadowing themselves grows with the map's pixels, so a wide
/// box loses the shadows close to the body. Models wider than ±`ext` (a stage) use the old box.
pub fn fit_shadow_casters(light_view: Mat4, seen: Option<&[Vec3; 8]>, floor: &[Vec3], casters: &[Vec3], ext: f32, map: i32) -> Mat4 {
    let bx = |c: &[Vec3]| c.iter().map(|p| light_view.transform_point3(*p).truncate()).fold((Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)), |(a, b), q| (a.min(q), b.max(q)));
    let (mut lo, mut hi) = bx(casters);
    if let Some(c) = seen {
        let ((a, b), (fa, fb)) = (bx(c), bx(floor));
        (lo, hi) = (lo.max(a.min(fa)), hi.min(b.max(fb)));
    }
    if casters.is_empty() || lo.x >= hi.x || lo.y >= hi.y || !(hi - lo).is_finite() || (hi - lo).max_element() * 0.5 > ext.max(30.0) {
        return fit_shadow_ortho(light_view, seen, ext, map);
    }
    let half = ((hi - lo).max_element() * 0.5 * 1.05).max(0.5);
    let half = 2f32.powf((half.log2() * 4.0).ceil() / 4.0);
    let texel = 2.0 * half / map.max(1) as f32;
    let mid = ((lo + hi) * 0.5 / texel).round() * texel;
    Mat4::orthographic_rh_gl(mid.x - half, mid.x + half, mid.y - half, mid.y + half, 1.0, 700.0)
}

/// The aspect the camera projects with in a `w` × `h` picture: the picture's own, or, when
/// `frame_scale` shows the render area squeezed inside a wider view (Guide mode), the render
/// area's (its share of the picture, `scale`, times the picture), so the framing inside it
/// matches a render.
pub fn camera_aspect(w: f32, h: f32, frame_scale: Option<Vec2>) -> f32 {
    let s = frame_scale.unwrap_or(Vec2::ONE);
    (w * s.x) / (h * s.y).max(1e-6)
}

/// How lit (0.2 shadow – 0.85 light, the toon ramp's positions) a point `p` of a face that
/// follows the head is, with `head` the head bone's world matrix and `l` the direction toward
/// the light. The face looks along the head's −Z; the light side of the face is lit, and the
/// line between moves across it as the light goes from in front (all lit) through the side
/// (half) to behind (all in shadow). The model shader's `face_lit` does the same.
pub fn face_lit(head: Mat4, p: Vec3, l: Vec3) -> f32 {
    let inv = head.inverse();
    let q = inv.transform_point3(p);
    let lh = inv.transform_vector3(l);
    let hz = Vec2::new(lh.x, -lh.z);
    if hz.length() < 1e-4 {
        return 0.85;
    }
    let hz = hz.normalize();
    let t = (q.x / 1.1).clamp(-1.0, 1.0);
    let k = t * hz.x.signum() + hz.y;
    let s = ((k + 0.04) / 0.08).clamp(0.0, 1.0);
    0.2 + (0.85 - 0.2) * s * s * (3.0 - 2.0 * s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_suns_shadow_map_fits_the_models_whatever_the_shadow_range() {
        // If this fails, shadows change shape with Max reach again: bright wedges on the legs
        // when it is large, no shadows at all when it is small and the camera aims past the model.
        let view = Mat4::look_at_rh(Vec3::new(-19.0, 308.0, 18.0), Vec3::new(-19.0, 8.0, 18.0), Vec3::Z);
        let body = [Vec3::new(-6.0, 0.0, -2.0), Vec3::new(6.0, 20.0, 8.0)];
        let p = |ext| fit_shadow_casters(view, None, &[], &body, ext, 4096);
        assert_eq!(p(10.0), p(300.0));
        for b in body {
            let q = (p(10.0) * view).project_point3(b);
            assert!(q.x.abs() < 1.0 && q.y.abs() < 1.0, "the model is inside the map");
        }
        assert!(1.0 / p(300.0).x_axis.x < 8.0, "and fills most of it");
        let stage = [Vec3::splat(-200.0), Vec3::splat(200.0)];
        assert_eq!(fit_shadow_casters(view, None, &[], &stage, 60.0, 4096), fit_shadow_ortho(view, None, 60.0, 4096));
    }

    #[test]
    fn an_extra_lights_shadow_offset_is_measured_in_world_units_for_every_kind() {
        // If this fails, an extra light's shadow offset no longer matches its map: things close
        // to a surface lose their shadow from that light again (spot and point lights the
        // more so the farther they are), or surfaces start to shadow themselves.
        let depth01 = |pr: &Mat4, d: f32| (pr.project_point3(Vec3::new(0.0, 0.0, -d)).z + 1.0) * 0.5;
        let ortho = Mat4::orthographic_rh_gl(-20.0, 20.0, -20.0, 20.0, 1.0, 700.0);
        let k = xshadow_k(&ortho, 1024, 0.05, 1);
        assert!((k.x - 40.0 / 1024.0).abs() < 1e-6 && k.y == 0.0);
        assert!(((depth01(&ortho, 101.0) - depth01(&ortho, 100.0)) - k.z).abs() < 1e-6, "ortho: depth of one unit");
        let persp = Mat4::perspective_rh_gl(90f32.to_radians(), 1.0, 0.5, 60.0);
        let k = xshadow_k(&persp, 1024, 0.05, 1);
        assert!(k.y == 1.0 && (k.x - 2.0 / 1024.0).abs() < 1e-5, "a 90° map: one pixel is 2/1024 of the distance");
        for d in [2.0f32, 10.0, 40.0] {
            let step = depth01(&persp, d + 0.01) - depth01(&persp, d);
            assert!((step / 0.01 - k.z / (d * d)).abs() / (k.z / (d * d)) < 0.01, "perspective at {d}: depth per unit");
        }
    }

    /// A Ray Lighting node as a project saved before lighting round A has it (its first 9 values).
    fn old_ray_node() -> Node {
        let mut n = Node::new(1, NodeKind::RayLighting, [0.0, 0.0]);
        n.values.truncate(9);
        n.upgrade();
        n
    }

    #[test]
    fn an_old_ray_lighting_node_lights_and_shades_exactly_as_before() {
        // If this fails, projects saved before the Sun / Sky / Shadows settings change their
        // picture: the shader's old numbers were sky light 0.55 in shade, no light in full shadow,
        // the sky's diffuse and reflection at full and the sun at Sun strength in every colour.
        let r = old_ray_node();
        let u = RayUniforms::of(&r, Vec3::new(-0.3, -0.8, 0.5), Vec3::ONE, Vec3::ONE, Vec3::ONE);
        assert_eq!(u.sky_shade, 0.55);
        assert_eq!(u.shadow_fill, Vec3::ZERO);
        assert_eq!((u.sky_diff, u.sky_refl), (1.0, 1.0));
        assert_eq!(u.sun, Vec3::splat(r.f("Sun strength")));
        // the floor keeps its 0.55 black shadow, with or without Ray Lighting
        assert_eq!(FloorShadow::of(r.f("Shadow strength"), r.c("Shadow colour"), 1.0, 1.0), FloorShadow { dark: 0.55, colour: Vec3::ZERO });
        // no shadow at strength 0: full light and all the sky light in shade
        let mut r0 = r.clone();
        r0.set("Shadow strength", crate::effects::PVal::F(0.0));
        let u0 = RayUniforms::of(&r0, Vec3::NEG_Y, Vec3::ONE, Vec3::ONE, Vec3::ONE);
        assert_eq!((u0.shadow_fill, u0.sky_shade), (Vec3::ONE, 1.0));
        assert_eq!(FloorShadow::of(0.0, Vec3::ZERO, 1.0, 1.0).dark, 0.0);
    }

    #[test]
    fn the_floors_shadow_goes_with_the_sun() {
        // If this fails, a scene without a sun still has a sun's shadow on the floor, or the shadow
        // pops in at sunrise instead of growing with the light.
        let dark = |sun: f32, sky: f32| FloorShadow::of(1.0, Vec3::ZERO, sun, sky).dark;
        assert_eq!((dark(0.0, 1.0), dark(0.0, 0.0)), (0.0, 0.0));
        assert!(dark(0.02, 1.0) < 0.06, "a weak sun: {}", dark(0.02, 1.0));
        let steps: Vec<f32> = (0..=100).map(|i| dark(i as f32 / 100.0, 1.0)).collect();
        assert!(steps.windows(2).all(|w| w[1] >= w[0] && w[1] - w[0] < 0.03), "{steps:?}");
        assert!(dark(1.0, 4.0) < dark(1.0, 1.0));
    }

    #[test]
    fn ambient_occlusion_on_sky_light_only_is_whole_picture_where_all_light_is_sky_light() {
        // If this fails, "AO affects: Sky light only" darkens a pixel lit only by the sky (a toon
        // model, water, the floor in full shadow) differently from Whole picture, or darkens
        // direct light. The shader's formula, in linear light: light × (1 − share × (1 − k)),
        // k = (1 − AO)^2.2; this mirror of it must keep matching the shader's text.
        let src = shaders::FX_FS;
        for line in ["float k = pow(1.0 - ao, 2.2);", "c = pow(pow(max(c, 0.0), vec3(2.2)) * (1.0 - sk * (1.0 - k)), vec3(1.0 / 2.2));", "c *= 1.0 - ao;"] {
            assert!(src.contains(line), "the AO pass has: {line}");
        }
        let sky_only = |c: f32, share: f32, ao: f32| {
            let k = (1.0 - ao).powf(2.2);
            (c.powf(2.2) * (1.0 - share * (1.0 - k))).powf(1.0 / 2.2)
        };
        for c in [0.02f32, 0.2, 0.5, 0.9, 1.0, 3.0] {
            for ao in [0.0f32, 0.1, 0.5, 0.85, 1.0] {
                let whole = c * (1.0 - ao);
                assert!((sky_only(c, 1.0, ao) - whole).abs() < 1e-4 * c.max(1.0), "share 1, c {c}, AO {ao}");
                assert!((sky_only(c, 0.0, ao) - c).abs() < 1e-5 * c.max(1.0), "share 0 (direct light only) never darkens");
                let half = sky_only(c, 0.5, ao);
                assert!(half <= c + 1e-6 && half >= whole - 1e-6, "a part sky-lit pixel lies between");
            }
        }
        // every scene shader that writes the surface buffer writes the sky share too, and the
        // buffer starts at 1 (all sky light, as Whole picture)
        for (name, fs) in [("model", shaders::MODEL_FS), ("floor", shaders::FLOOR_FS), ("water", shaders::WATER_FS)] {
            assert!(fs.contains("layout(location = 2) out vec4 o_share;"), "{name} declares the sky share");
            assert_eq!(fs.matches("o_gbuf = ").count(), fs.matches("o_share = ").count() - (name == "model") as usize, "{name}: a sky share for each surface write");
        }
        let me = include_str!("mod.rs");
        assert!(me.contains("gl.clear_buffer_f32_slice(glow::COLOR, 2, &[1.0, 1.0, 1.0, 1.0]);"));
        assert!(!me.contains(&["color_mask_draw_buffer(1", ", false"].concat()), "buffer 1 is masked with aux_mask (buffer 2 with it)");
    }

    #[test]
    fn by_sun_height_gives_a_white_noon_sun_and_a_warm_weak_evening_sun() {
        // If this fails, "By sun height" lights a scene wrongly: the noon sun must be exactly
        // Manual's (Sun strength is the noon sun), a low sun warmer (red > green > blue) and
        // weaker, the sun gone below the horizon, and more haze a weaker low sun.
        let at = |deg: f32| {
            let e = deg.to_radians();
            Vec3::new(e.cos(), -e.sin(), 0.0)
        };
        let noon = sun_through_air(Vec3::NEG_Y, 0.25);
        assert!((noon - Vec3::ONE).abs().max_element() < 1e-5, "noon {noon}");
        let morning = sun_through_air(at(20.0), 0.25);
        let evening = sun_through_air(at(5.0), 0.25);
        for s in [morning, evening] {
            assert!(s.x > s.y && s.y > s.z, "warm: {s}");
        }
        assert!(evening.x < morning.x && morning.x < 1.0, "lower is weaker: {evening} {morning}");
        assert_eq!(sun_through_air(at(-5.0), 0.25), Vec3::ZERO, "below the horizon");
        assert!(sun_through_air(at(10.0), 1.0).y < sun_through_air(at(10.0), 0.0).y, "haze dims a low sun");
    }

    #[test]
    fn a_video_or_still_starts_without_the_last_renders_camera_or_brightness() {
        // If this fails, a render started within a second of another one blurs its first frame
        // with the old render's camera (Motion Blur) or keeps its brightness (Auto Exposure).
        let src = include_str!("mod.rs");
        let body = &src[src.find("pub fn start_render(&mut self)").expect("start_render")..];
        let body = &body[..body.find("fn select_slot").unwrap()];
        for reset in ["self.prev_vp[1] = None;", "self.mb_prev[1] = None;", "self.adapt_first[1] = true;"] {
            assert!(body.contains(reset), "start_render does {reset}");
        }
        // called when a video starts and when a still starts (not per video frame)
        let app = include_str!("../app.rs");
        for (start, end) in [("pub fn start_render_job(&mut self)", "fn gpu_caught_up"), ("pub fn start_still_job(", "pub fn cancel_still_job")] {
            let f = &app[app.find(start).expect(start)..];
            assert!(f[..f.find(end).expect(end)].contains("r.start_render()"), "{start} resets the render slot");
        }
        let pump = &app[app.find("fn pump_render_job(").unwrap()..app.find("pub fn cancel_render_job").unwrap()];
        assert!(!pump.contains("start_render()"), "a video's own frames keep their history");
    }

    #[test]
    fn the_before_after_split_shows_in_the_view_but_never_in_a_render() {
        // If this fails, the Color page's "Before / after split" (remembered between launches)
        // is saved into videos, pictures and thumbnails: a white line and half the picture ungraded.
        let g = ColorGrade { split_compare: true, ..ColorGrade::default() };
        assert!(split_shown(&g, true), "the view shows the split");
        assert!(!split_shown(&g, false), "a render never does");
        // every render (video, picture, thumbnail) draws through render_frame_params, without aids
        let src = include_str!("../app.rs");
        let body = &src[src.find("fn render_frame_params").expect("render_frame_params")..];
        let aids = body.find("aids:").expect("its FrameParams");
        assert!(body[aids..].starts_with("aids: false,"), "a render's picture has no aids");
    }

    #[test]
    fn the_render_area_guide_frames_the_scene_like_a_render() {
        // If this fails, "Show render area" stretches the picture inside the frame (it uses the
        // wide viewport's shape instead of the render's), so it no longer matches a render.
        let cam = crate::scene::CameraState { rot: Vec3::new(0.2, 0.7, 0.0), ..Default::default() };
        let (vw, vh) = (2000.0f32, 900.0f32);
        let out_aspect = 16.0 / 9.0;
        // the frame rect: 1600 x 900 inside the 2000 x 900 viewport
        let scale = Vec2::new(1600.0 / vw, 1.0);
        assert!((camera_aspect(vw, vh, Some(scale)) - out_aspect).abs() < 1e-5);
        assert!((camera_aspect(vw, vh, None) - vw / vh).abs() < 1e-5);
        // also a tall viewport (frame rect narrower in height)
        let tall = Vec2::new(1.0, (800.0 / out_aspect) / 1200.0);
        assert!((camera_aspect(800.0, 1200.0, Some(tall)) - out_aspect).abs() < 1e-4);
        let r = crate::depthfit::DepthRange { near: 2.0, far: 200.0 };
        let guide = Mat4::from_scale(scale.extend(1.0)) * cam.proj_range(camera_aspect(vw, vh, Some(scale)), r) * cam.view();
        let render = cam.proj_range(out_aspect, r) * cam.view();
        for p in [Vec3::new(0.0, 10.0, 0.0), Vec3::new(5.0, 18.0, -3.0), Vec3::new(-7.0, 2.0, 4.0)] {
            let g = guide * p.extend(1.0);
            let o = render * p.extend(1.0);
            // where the point lands inside the frame rect (frame-relative) = where a render puts it
            let in_frame = Vec2::new(g.x / g.w / scale.x, g.y / g.w / scale.y);
            let in_render = Vec2::new(o.x / o.w, o.y / o.w);
            assert!((in_frame - in_render).length() < 1e-4, "{p}: {in_frame} vs {in_render}");
        }
    }

    /// Where a world point lands in a light's shadow map (x, y in 0–1 inside it), or None.
    fn in_map(vp: (Mat4, Mat4), p: Vec3) -> Option<Vec2> {
        let c = vp.1 * vp.0 * p.extend(1.0);
        if c.w <= 0.0 {
            return None;
        }
        let q = c.truncate() / c.w * 0.5 + Vec3::splat(0.5);
        (q.x > 0.0 && q.x < 1.0 && q.y > 0.0 && q.y < 1.0 && q.z < 1.0).then_some(q.truncate())
    }

    #[test]
    fn each_kind_of_extra_light_sees_what_it_lights_in_its_shadow_map() {
        // If this fails, an extra light with Shadows on throws no shadows (or shadows in the
        // wrong place): its shadow map doesn't look where the light shines.
        let target = Vec3::new(0.0, 10.0, 0.0);
        let pos = Vec3::new(0.0, 30.0, -20.0);
        let dir = (target - pos).normalize();
        // a spot sees the middle of its beam in the middle of its map, and nothing behind it
        let spot = light_shadow_view_proj(LightKind::Spot, pos, dir, 20.0, 60.0, target, 50.0, None, &[], &[], 1024);
        let c = in_map(spot, target).expect("the spot sees what it points at");
        assert!((c - Vec2::splat(0.5)).length() < 0.01, "{c}");
        assert!(in_map(spot, pos - dir * 10.0).is_none(), "nothing behind the spot");
        // a narrow spot doesn't see far outside its cone
        assert!(in_map(spot, target + Vec3::new(30.0, 0.0, 0.0)).is_none());
        // a point light looks at the performers whatever its own direction says
        let point = light_shadow_view_proj(LightKind::Point, pos, Vec3::X, 30.0, 60.0, target, 50.0, None, &[], &[], 1024);
        assert!(in_map(point, target).is_some_and(|c| (c - Vec2::splat(0.5)).length() < 0.01));
        assert!(in_map(point, target + Vec3::new(15.0, 0.0, 5.0)).is_some(), "a wide view round them");
        // a directional light covers the stage round the target, from far off
        let sun = light_shadow_view_proj(LightKind::Directional, pos, dir, 30.0, 60.0, target, 50.0, None, &[], &[], 1024);
        for p in [target, Vec3::new(30.0, 0.0, 20.0), Vec3::new(-30.0, 20.0, -20.0)] {
            assert!(in_map(sun, p).is_some(), "{p}");
        }
    }

    #[test]
    fn a_shadow_on_the_floor_behind_the_models_is_never_cut() {
        // If this fails, a close view from behind a model shows its shadow on the floor cut off
        // in a straight line: the shadow map stopped where the models end.
        let mut sc = Scene::new();
        sc.models.clear();
        sc.add_model(crate::demo::mannequin());
        sc.update(0.0);
        let cast = shadow_casters(&sc);
        let items: Vec<crate::depthfit::Item> = sc.models.iter().map(|m| crate::depthfit::Item { world: m.world, skin: &m.skin, bounds: &m.depth_bounds }).collect();
        let l = Vec3::new(0.25, -0.45, 0.85).normalize();
        let mid = Vec3::new(0.0, 8.0, 0.0);
        let lv = Mat4::look_at_rh(mid - l * 300.0, mid, Vec3::Y);
        let (lo, hi) = cast.iter().map(|p| lv.transform_point3(*p).truncate()).fold((Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)), |(a, b), q| (a.min(q), b.max(q)));
        let a = 16.0 / 9.0;
        for (ry, d) in [(0.0f32, -2.0f32), (0.0, -6.0), (45.0, -2.0), (315.0, -6.0), (180.0, -12.0)] {
            let c = crate::scene::CameraState { target: Vec3::new(0.0, 17.0, 4.0), rot: Vec3::new(-20f32.to_radians(), ry.to_radians(), 0.0), distance: d, fov: 60.0, ortho: false };
            let r = crate::depthfit::fit(&items, &[Mat4::IDENTITY], c.view(), c.proj(a));
            let cam = c.proj(a) * c.view();
            let m = fit_shadow_casters(lv, Some(&view_corners(c.proj_range(a, r) * c.view())), &floor_corners(cam), &cast, 60.0, 4096) * lv;
            for p in (-60..60).flat_map(|x| (-60..60).map(move |z| Vec3::new(x as f32, 0.0, z as f32))) {
                let (q, t) = (cam * p.extend(1.0), lv.transform_point3(p).truncate());
                let shown = q.w > 0.5 && (q.truncate() / q.w).truncate().abs().max_element() <= 1.0;
                if shown && t.cmpge(lo).all() && t.cmple(hi).all() {
                    let s = m.project_point3(p);
                    assert!(s.x.abs() <= 1.0 && s.y.abs() <= 1.0, "view {ry} {d}: the shadow at {p} is outside the map");
                }
            }
        }
        // a face close-up that shows no floor keeps its small sharp box
        let c = crate::scene::CameraState { target: Vec3::new(0.0, 17.0, 0.0), distance: -7.0, ..Default::default() };
        let full = c.proj(a) * c.view();
        let up = crate::scene::CameraState { rot: Vec3::new(20f32.to_radians(), 0.0, 0.0), ..c };
        assert!(!floor_corners(full).is_empty() && floor_corners(up.proj(a) * up.view()).is_empty());
    }

    #[test]
    fn a_close_up_gets_a_small_sharp_shadow_box_and_a_wide_shot_keeps_the_stage_wide_one() {
        // If this fails, a face close-up's shadow edges are stair-stepped again (the map spread
        // over the whole stage), a wide shot loses shadows past the box, or the box crawls.
        let ldir = Vec3::new(-0.5, -1.0, 0.5).normalize();
        let c = Vec3::new(0.0, 8.0, 0.0);
        let lv = Mat4::look_at_rh(c - ldir * 300.0, c, Vec3::Y);
        let width = |m: Mat4| 2.0 / m.x_axis.x;
        // no view known: the old ±60 box
        assert!((width(fit_shadow_ortho(lv, None, 60.0, 4096)) - 120.0).abs() < 1e-3);
        // a face close-up: the camera 7 units from the head, a 30° view, planes fitted 6..9
        let face = Vec3::new(0.0, 18.6, 0.0);
        let cam = Mat4::look_at_rh(face + Vec3::new(0.0, 0.0, 7.0), face, Vec3::Y);
        let close = Mat4::perspective_rh_gl(30f32.to_radians(), 16.0 / 9.0, 6.0, 9.0) * cam;
        let w = width(fit_shadow_ortho(lv, Some(&view_corners(close)), 60.0, 4096));
        assert!(w < 12.0, "a few units across, not the stage: {w}");
        // the face is inside the box
        let p = fit_shadow_ortho(lv, Some(&view_corners(close)), 60.0, 4096) * lv * face.extend(1.0);
        assert!(p.x.abs() < 1.0 && p.y.abs() < 1.0);
        // a wide shot reaching past the range keeps the ±60 box
        let wide = Mat4::perspective_rh_gl(45f32.to_radians(), 16.0 / 9.0, 1.0, 400.0) * Mat4::look_at_rh(Vec3::new(0.0, 15.0, 60.0), Vec3::new(0.0, 10.0, 0.0), Vec3::Y);
        assert!((width(fit_shadow_ortho(lv, Some(&view_corners(wide)), 60.0, 4096)) - 120.0).abs() < 1e-3);
        // a small camera move keeps the size and moves the box by whole map pixels
        let cam2 = Mat4::look_at_rh(face + Vec3::new(0.013, 0.0, 7.0), face + Vec3::X * 0.013, Vec3::Y);
        let a = fit_shadow_ortho(lv, Some(&view_corners(close)), 60.0, 4096);
        let b = fit_shadow_ortho(lv, Some(&view_corners(Mat4::perspective_rh_gl(30f32.to_radians(), 16.0 / 9.0, 6.0, 9.0) * cam2)), 60.0, 4096);
        assert_eq!(a.x_axis.x, b.x_axis.x, "same size");
        let texel = width(a) / 4096.0;
        let shift = (a.w_axis.x - b.w_axis.x) / a.x_axis.x;
        assert!((shift / texel - (shift / texel).round()).abs() < 1e-2, "whole pixels: {}", shift / texel);
    }

    #[test]
    fn refinement_samples_spread_evenly_over_the_pixel_and_the_first_is_the_plain_frame() {
        // If this fails, refined edges come out lopsided or blurred (offsets that bunch up or
        // leave the pixel), or the first sample isn't the picture the view showed before.
        assert_eq!(sample_jitter(0), Vec2::ZERO);
        let n = 64;
        let pts: Vec<Vec2> = (1..=n).map(sample_jitter).collect();
        assert!(pts.iter().all(|p| p.abs().max_element() < 0.5));
        let mean = pts.iter().fold(Vec2::ZERO, |a, p| a + *p) / n as f32;
        assert!(mean.length() < 0.03, "centred: {mean}");
        for q in 0..4 {
            let inq = pts.iter().filter(|p| (p.x >= 0.0) == (q & 1 == 1) && (p.y >= 0.0) == (q & 2 == 2)).count();
            assert!((12..=20).contains(&inq), "each quarter of the pixel gets its share: {inq}");
        }
    }

    #[test]
    fn every_light_the_shaders_light_can_throw_its_own_shadow() {
        // If this fails, some lights with Shadows on throw none (the shaders light 8 extra lights,
        // and each shadowed one needs a matrix and a tile of the shadow atlas).
        let src = [shaders::MODEL_FS, shaders::FLOOR_FS];
        for s in src {
            assert!(s.contains("uniform vec4 u_lpos[8];") && s.contains("uniform mat4 u_xshadow_vp[8];"));
        }
        assert_eq!(XSHADOW_MAX, 8);
        for n in 1..=XSHADOW_MAX {
            let (c, r) = xshadow_grid(n);
            assert!((c * r) as usize >= n, "{n} lights need {n} tiles");
        }
        assert_eq!(xshadow_grid(4), (2, 2), "up to four keep the old atlas");
    }

    #[test]
    fn a_face_that_follows_the_head_is_lit_on_the_lights_side_and_turns_with_the_head() {
        // If this fails, "Face shading: follows the head" lights the wrong side of the face,
        // doesn't light it all with the light in front / shade it all from behind, or ignores
        // the head turning.
        let head = Mat4::from_translation(Vec3::new(0.0, 16.0, 0.0));
        let (left, right) = (Vec3::new(-0.8, 17.0, -0.8), Vec3::new(0.8, 17.0, -0.8));
        let front = Vec3::new(0.0, 0.3, -1.0).normalize();
        assert!(face_lit(head, left, front) > 0.8 && face_lit(head, right, front) > 0.8, "light in front: all lit");
        let behind = Vec3::new(0.0, 0.3, 1.0).normalize();
        assert!(face_lit(head, left, behind) < 0.25 && face_lit(head, right, behind) < 0.25, "light behind: all shade");
        let from_right = Vec3::new(1.0, 0.2, -0.2).normalize();
        assert!(face_lit(head, right, from_right) > 0.8 && face_lit(head, left, from_right) < 0.25, "light from +X: that half");
        // the head turned 180°: the face's own +X side (which moved with it to world −X) is
        // now away from the light
        let turned = head * Mat4::from_rotation_y(std::f32::consts::PI);
        let its_right = turned.transform_point3(Vec3::new(0.8, 1.0, -0.8));
        assert!(its_right.x < 0.0);
        assert!(face_lit(turned, its_right, from_right) < 0.25, "turns with the head");
    }
}
