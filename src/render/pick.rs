//! On-mesh bone picking on the GPU. Only when asked (the mouse moved over the view, or a
//! click needs a fresh answer), the selected model is drawn into a tiny 5×5 integer target
//! that covers just the pixels round the cursor: each pixel holds the bone that most
//! strongly drives the surface there (+1; 0 = nothing), with the same skinning and morphs as
//! the picture, and depth-tested so the front surface wins. The pixels are copied into a
//! pixel buffer and read a frame later (a fence says when), so the UI never waits; a click
//! can wait for its answer. The same shader, with a bone mask, tints the hovered bone's
//! region in the main picture.
//!
//! On the Materials page the same pass draws every visible model and writes which material
//! each pixel shows (`mat_code`), and tints whole materials.

use super::gl::{compile, Program};
use super::{GpuModel, Renderer};
use crate::scene::ModelInstance;
use glam::{Mat4, Vec2, Vec3, Vec4};
use glow::HasContext;

/// Side of the pick window, in pixels.
pub const PICK_N: i32 = 5;
/// Bones the hover tint can mark (128 × 32).
const MASK_WORDS: usize = 128;

/// The pick id of material `mi` of the `slot`-th model in the scene (0 stays "nothing").
pub fn mat_code(slot: usize, mi: usize) -> u32 {
    ((slot as u32 + 1) << 16) | (mi as u32 + 1).min(0xFFFF)
}

/// The (model slot, material) a material pick id names.
pub fn mat_of_code(code: u32) -> Option<(usize, usize)> {
    let (s, m) = (code >> 16, code & 0xFFFF);
    (s > 0 && m > 0).then(|| (s as usize - 1, m as usize - 1))
}

const PICK_VS: &str = r#"
layout(location=0) in vec3 a_pos;
layout(location=2) in vec2 a_uv;
layout(location=3) in ivec4 a_bones;
layout(location=4) in vec4 a_weights;
layout(location=6) in vec3 a_morph;
layout(location=7) in vec2 a_uvmorph;
uniform sampler2D u_bones;
uniform mat4 u_model;
uniform mat4 u_vp;
// not 0: every pixel of this draw gets this id (a material's code) instead of its bone
uniform uint u_fixed;
flat out uint v_id;
out vec2 v_uv;
mat4 bm(int i) {
    return mat4(texelFetch(u_bones, ivec2(0, i), 0), texelFetch(u_bones, ivec2(1, i), 0),
                texelFetch(u_bones, ivec2(2, i), 0), texelFetch(u_bones, ivec2(3, i), 0));
}
void main() {
    mat4 skin = bm(a_bones.x) * a_weights.x + bm(a_bones.y) * a_weights.y
              + bm(a_bones.z) * a_weights.z + bm(a_bones.w) * a_weights.w;
    vec4 wp = u_model * skin * vec4(a_pos + a_morph, 1.0);
    int best = a_bones.x;
    float bw = a_weights.x;
    if (a_weights.y > bw) { best = a_bones.y; bw = a_weights.y; }
    if (a_weights.z > bw) { best = a_bones.z; bw = a_weights.z; }
    if (a_weights.w > bw) { best = a_bones.w; bw = a_weights.w; }
    v_id = u_fixed != 0u ? u_fixed : uint(max(best, 0) + 1);
    v_uv = a_uv + a_uvmorph;
    gl_Position = u_vp * wp;
}
"#;

const PICK_FS: &str = r#"
flat in uint v_id;
in vec2 v_uv;
uniform sampler2D u_tex;
uniform float u_alpha;
out uint o_id;
void main() {
    if (texture(u_tex, v_uv).a * u_alpha < 0.33) discard;
    o_id = v_id;
}
"#;

const HL_FS: &str = r#"
flat in uint v_id;
in vec2 v_uv;
uniform sampler2D u_tex;
uniform float u_alpha;
uniform uint u_mask[128];
uniform vec4 u_color;
layout(location=0) out vec4 o_col;
void main() {
    uint b = v_id - 1u;
    if (b >= 4096u) discard;
    if (((u_mask[b >> 5] >> (b & 31u)) & 1u) == 0u) discard;
    if (texture(u_tex, v_uv).a * u_alpha < 0.33) discard;
    o_col = u_color;
}
"#;

pub struct Picker {
    pick: Program,
    hl: Program,
    fbo: glow::Framebuffer,
    pbo: glow::Buffer,
    /// A read on its way: its fence and the caller's tag.
    pending: Option<(glow::Fence, u64)>,
}

impl Picker {
    fn new(gl: &glow::Context) -> Result<Self, String> {
        let pick = compile(gl, "pick", PICK_VS, PICK_FS)?;
        let hl = compile(gl, "pick_tint", PICK_VS, HL_FS)?;
        unsafe {
            let fbo = gl.create_framebuffer()?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
            let color = gl.create_renderbuffer()?;
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(color));
            gl.renderbuffer_storage(glow::RENDERBUFFER, glow::R32UI, PICK_N, PICK_N);
            gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::RENDERBUFFER, Some(color));
            let depth = gl.create_renderbuffer()?;
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(depth));
            gl.renderbuffer_storage(glow::RENDERBUFFER, glow::DEPTH_COMPONENT24, PICK_N, PICK_N);
            gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::RENDERBUFFER, Some(depth));
            let ok = gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
            gl.bind_renderbuffer(glow::RENDERBUFFER, None);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            if !ok {
                return Err("pick target incomplete".into());
            }
            let pbo = gl.create_buffer()?;
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, Some(pbo));
            gl.buffer_data_size(glow::PIXEL_PACK_BUFFER, PICK_N * PICK_N * 4, glow::STREAM_READ);
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
            Ok(Self { pick, hl, fbo, pbo, pending: None })
        }
    }
}

impl Renderer {
    fn ensure_picker(&mut self, gl: &glow::Context) -> bool {
        if self.picker.is_none() {
            match Picker::new(gl) {
                Ok(p) => self.picker = Some(p),
                Err(e) => {
                    eprintln!("mesh picking unavailable: {e}");
                    self.picker_failed = true;
                }
            }
        }
        self.picker.is_some()
    }

    /// Draw a model's visible materials with a pick program (bones, textures for alpha).
    /// `id(mi)`: None skips material mi (hidden, or not the one to tint); Some(0) writes bones,
    /// Some(code) writes that code.
    fn draw_pick_model(&self, gl: &glow::Context, p: &Program, m: &ModelInstance, g: &GpuModel, id: &dyn Fn(usize) -> Option<u32>) {
        p.m4(gl, "u_model", &m.world);
        p.tex(gl, "u_bones", 4, Some(g.bone_tex));
        unsafe {
            gl.bind_vertex_array(Some(g.vao));
        }
        let mut offset = 0u32;
        for (mi, mat) in m.data.materials.iter().enumerate() {
            let count = mat.index_count;
            let alpha = m.materials.get(mi).map(|x| x.diffuse.w).unwrap_or(1.0);
            let code = id(mi).filter(|_| self.mat_shown(m.id, mi));
            if let (true, Some(code)) = (count > 0 && alpha > 0.001, code) {
                p.u(gl, "u_fixed", code);
                let tex = if mat.texture >= 0 { g.textures.get(mat.texture as usize).copied().flatten() } else { None };
                p.tex(gl, "u_tex", 0, Some(tex.unwrap_or(self.white)));
                p.f(gl, "u_alpha", alpha);
                unsafe {
                    gl.draw_elements(glow::TRIANGLES, count as i32, glow::UNSIGNED_INT, (offset * 4) as i32);
                }
            }
            offset += count;
        }
        unsafe {
            gl.bind_vertex_array(None);
        }
    }

    /// Start a pick of `m` round the point `ndc` (−1..1) of a `px`-sized view seen through
    /// `vp` (projection × view). The answer comes from `pick_poll` with the same `tag`.
    pub fn pick_start(&mut self, gl: &glow::Context, m: &ModelInstance, vp: Mat4, ndc: Vec2, px: Vec2, tag: u64) -> bool {
        if !self.models.contains_key(&m.id) || !self.pick_begin(gl, vp, ndc, px) {
            return false;
        }
        let pk = self.picker.as_ref().unwrap();
        self.draw_pick_model(gl, &pk.pick, m, &self.models[&m.id], &|_| Some(0));
        self.pick_end(gl, tag);
        true
    }

    /// Start a pick of which material is under the cursor, over every shown model and prop
    /// (`models`: the scene's models; the answer's codes name them by place, see `mat_of_code`).
    pub fn pick_start_materials(&mut self, gl: &glow::Context, models: &[ModelInstance], vp: Mat4, ndc: Vec2, px: Vec2, tag: u64) -> bool {
        if !self.pick_begin(gl, vp, ndc, px) {
            return false;
        }
        let pk = self.picker.as_ref().unwrap();
        for (slot, m) in models.iter().enumerate().filter(|(_, m)| m.shown()) {
            if let Some(g) = self.models.get(&m.id) {
                self.draw_pick_model(gl, &pk.pick, m, g, &|mi| Some(mat_code(slot, mi)));
            }
        }
        self.pick_end(gl, tag);
        true
    }

    /// Bind and clear the pick target for the N×N pixels round `ndc`, with the pick program in use.
    fn pick_begin(&mut self, gl: &glow::Context, vp: Mat4, ndc: Vec2, px: Vec2) -> bool {
        if self.picker_failed || !self.ensure_picker(gl) {
            return false;
        }
        let pk = self.picker.as_ref().unwrap();
        // the N×N pixels round the cursor fill the whole target
        let n = PICK_N as f32;
        let window = Mat4::from_scale(Vec3::new(px.x / n, px.y / n, 1.0)) * Mat4::from_translation(Vec3::new(-ndc.x, -ndc.y, 0.0));
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(pk.fbo));
            gl.viewport(0, 0, PICK_N, PICK_N);
            gl.disable(glow::SCISSOR_TEST);
            gl.disable(glow::BLEND);
            gl.disable(glow::CULL_FACE);
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LESS);
            gl.depth_mask(true);
            gl.color_mask(true, true, true, true);
            gl.clear_buffer_u32_slice(glow::COLOR, 0, &[0, 0, 0, 0]);
            gl.clear_buffer_f32_slice(glow::DEPTH, 0, &[1.0]);
        }
        pk.pick.use_(gl);
        pk.pick.m4(gl, "u_vp", &(window * vp));
        true
    }

    /// Read the pick target back without waiting (see `pick_poll`).
    fn pick_end(&mut self, gl: &glow::Context, tag: u64) {
        let pk = self.picker.as_mut().unwrap();
        unsafe {
            if let Some((f, _)) = pk.pending.take() {
                gl.delete_sync(f);
            }
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, Some(pk.pbo));
            gl.read_buffer(glow::COLOR_ATTACHMENT0);
            gl.read_pixels(0, 0, PICK_N, PICK_N, glow::RED_INTEGER, glow::UNSIGNED_INT, glow::PixelPackData::BufferOffset(0));
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
            if let Ok(f) = gl.fence_sync(glow::SYNC_GPU_COMMANDS_COMPLETE, 0) {
                pk.pending = Some((f, tag));
            }
            gl.flush();
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.disable(glow::DEPTH_TEST);
        }
    }

    /// The answer of the last pick once the GPU has it (or, with `wait`, as soon as it has):
    /// (tag, bone + 1 under the cursor, 0 = nothing).
    pub fn pick_poll(&mut self, gl: &glow::Context, wait: bool) -> Option<(u64, u32)> {
        let pk = self.picker.as_mut()?;
        let (fence, tag) = pk.pending?;
        unsafe {
            let timeout = if wait { 200_000_000 } else { 0 };
            let r = gl.client_wait_sync(fence, glow::SYNC_FLUSH_COMMANDS_BIT, timeout);
            if r != glow::ALREADY_SIGNALED && r != glow::CONDITION_SATISFIED {
                return None;
            }
            gl.delete_sync(fence);
            pk.pending = None;
            let mut bytes = vec![0u8; (PICK_N * PICK_N * 4) as usize];
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, Some(pk.pbo));
            gl.get_buffer_sub_data(glow::PIXEL_PACK_BUFFER, 0, &mut bytes);
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
            let ids: Vec<u32> = bytes.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
            Some((tag, crate::meshpick::vote(&ids)))
        }
    }

    /// Tint the hovered bone's region (inside the main pass, after the models).
    pub(super) fn draw_pick_tint(&mut self, gl: &glow::Context, m: &ModelInstance, mask: &[u32], view: &Mat4, proj: &Mat4, color: Vec4) {
        self.draw_tint(gl, m, mask, &|_| Some(0), view, proj, color);
    }

    /// Tint whole materials `mats` of `m` (the Materials page's hovered or chosen parts).
    pub(super) fn draw_material_tint(&mut self, gl: &glow::Context, m: &ModelInstance, mats: &[usize], view: &Mat4, proj: &Mat4, color: Vec4) {
        // each tinted material draws as "bone 0", which the mask lets through
        self.draw_tint(gl, m, &[1], &|mi| mats.contains(&mi).then_some(1), view, proj, color);
    }

    fn draw_tint(&mut self, gl: &glow::Context, m: &ModelInstance, mask: &[u32], id: &dyn Fn(usize) -> Option<u32>, view: &Mat4, proj: &Mat4, color: Vec4) {
        if self.picker_failed || !self.ensure_picker(gl) {
            return;
        }
        let Some(g) = self.models.get(&m.id) else { return };
        let pk = self.picker.as_ref().unwrap();
        let mut words = [0u32; MASK_WORDS];
        for (w, v) in words.iter_mut().zip(mask) {
            *w = *v;
        }
        pk.hl.use_(gl);
        pk.hl.m4(gl, "u_vp", &(*proj * *view));
        pk.hl.v4(gl, "u_color", color);
        unsafe {
            if let Some(loc) = pk.hl.loc(gl, "u_mask[0]") {
                gl.uniform_1_u32_slice(Some(&loc), &words);
            }
            gl.disable(glow::CULL_FACE);
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            gl.depth_mask(false);
            gl.enable(glow::POLYGON_OFFSET_FILL);
            gl.polygon_offset(-1.0, -2.0);
            gl.enable(glow::BLEND);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            gl.color_mask_draw_buffer(1, false, false, false, false);
        }
        self.draw_pick_model(gl, &pk.hl, m, g, id);
        unsafe {
            gl.disable(glow::POLYGON_OFFSET_FILL);
            gl.depth_mask(true);
            gl.color_mask_draw_buffer(1, true, true, true, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_material_pick_id_names_its_model_and_material_and_zero_stays_nothing() {
        // If this fails, pointing at a part on the Materials page names the wrong model or
        // material, or empty space names one.
        for (slot, mi) in [(0, 0), (1, 7), (2, 0), (40, 3000)] {
            let c = mat_code(slot, mi);
            assert_ne!(c, 0);
            assert_eq!(mat_of_code(c), Some((slot, mi)));
        }
        assert_eq!(mat_of_code(0), None);
        // the vote over the window (the centre pixel counts most) works on these ids as on bones
        let ids = [mat_code(0, 2), mat_code(0, 2), mat_code(1, 4), 0, mat_code(1, 4)];
        assert_eq!(mat_of_code(crate::meshpick::vote(&ids)), Some((1, 4)));
    }
}
