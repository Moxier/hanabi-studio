//! Depth of field focus: what the lens keeps sharp each frame (a bone of a model, the camera's
//! target point or a fixed distance), as a view-space depth that matches the shader's
//! lin_depth(). Worked out from the scene and the frame number only, so the viewport and a
//! video render focus the same way.

use crate::effects::{Node, PVal};
use crate::scene::{CameraState, ModelInstance, Scene};
use glam::{Mat4, Vec3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FocusMode {
    Model,
    CameraTarget,
    Fixed,
}

/// A Depth of Field node's settings.
#[derive(Clone, Copy, Debug)]
pub struct Dof {
    pub mode: FocusMode,
    /// Index among the scene's models that aren't props (0 = the first).
    pub model: usize,
    /// 0 = automatic (頭, then 首, then センター); n = bone n − 1.
    pub bone: usize,
    pub offset: f32,
    pub distance: f32,
    pub fstop: f32,
    pub lens_mm: f32,
    /// The focal length follows the camera's field of view (else `lens_mm`).
    pub lens_from_camera: bool,
    /// Depth around the focus with no blur at all.
    pub sharp_zone: f32,
}

/// Focal length (mm) that gives a vertical field of view (degrees) on a 24 mm-high sensor.
pub fn focal_from_fov(fov_deg: f32) -> f32 {
    12.0 / (fov_deg.clamp(1.0, 170.0).to_radians() * 0.5).tan()
}

impl Dof {
    /// The focal length in use with a camera of this field of view.
    pub fn focal_mm(&self, fov_deg: f32) -> f32 {
        if self.lens_from_camera { focal_from_fov(fov_deg) } else { self.lens_mm }
    }
}

impl Dof {
    pub fn of(node: &Node) -> Self {
        // an old "Auto focus" switch that wasn't upgraded yet reads the same way
        let mode = match node.values.first() {
            Some(PVal::B(true)) => FocusMode::CameraTarget,
            Some(PVal::B(false)) => FocusMode::Fixed,
            _ => match node.i("Focus on") {
                1 => FocusMode::CameraTarget,
                2 => FocusMode::Fixed,
                _ => FocusMode::Model,
            },
        };
        Self {
            mode,
            model: node.i("Focus model"),
            bone: node.i("Focus bone"),
            offset: node.f("Focus offset"),
            distance: node.f("Focus distance"),
            fstop: node.f("F-stop"),
            lens_mm: node.f("Lens (mm)"),
            // an old node (no Lens setting yet) used the manual lens
            lens_from_camera: node.values.len() > 10 && node.i("Lens") == 0,
            sharp_zone: if node.values.len() > 11 { node.f("Sharp zone").max(0.0) } else { 0.0 },
        }
    }
}

/// The model focus follows: the n-th model that isn't a prop (or the first one).
pub fn focus_model(scene: &Scene, n: usize) -> Option<&ModelInstance> {
    let mut it = scene.models.iter().filter(|m| !m.is_accessory());
    let first = scene.models.iter().find(|m| !m.is_accessory());
    it.nth(n).or(first)
}

/// The bone focus follows on a model.
pub fn focus_bone(m: &ModelInstance, sel: usize) -> usize {
    if sel > 0 && sel - 1 < m.data.bones.len() {
        return sel - 1;
    }
    ["頭", "首", "センター", "head", "neck", "center"].iter().find_map(|n| m.data.bone_index(n)).unwrap_or(0)
}

/// View-space depth of a world point (positive in front of the camera).
pub fn depth_of(view: &Mat4, p: Vec3) -> f32 {
    -view.transform_point3(p).z
}

/// Where focus is now, from the live pose and camera.
pub fn target_now(scene: &Scene, d: &Dof, view: &Mat4) -> f32 {
    match d.mode {
        FocusMode::CameraTarget => scene.camera.distance.abs().max(1.0),
        FocusMode::Fixed => d.distance,
        FocusMode::Model => match focus_model(scene, d.model) {
            Some(m) => {
                let b = focus_bone(m, d.bone);
                depth_of(view, m.bone_world(b).w_axis.truncate())
            }
            None => scene.camera.distance.abs().max(1.0),
        },
    }
}

/// The camera at a frame (the keyed one when the camera follows its motion).
pub fn camera_at(scene: &Scene, frame: u32) -> CameraState {
    if scene.camera_follows_motion && !scene.camera_motion.camera.is_empty() {
        if let Some(mut k) = scene.camera_motion.eval_camera(frame as f32) {
            if let Some(dl) = scene.cam_mod_cache.delta(frame as f32) {
                crate::modifiers::apply_camera(&mut k, &dl);
            }
            return CameraState::from_key(&k);
        }
    }
    scene.camera.clone()
}

/// Where focus is at a frame, posing the model and camera at that frame (motion and modifiers,
/// no physics).
pub fn target_at(scene: &Scene, d: &Dof, frame: u32) -> f32 {
    let cam = camera_at(scene, frame);
    match d.mode {
        FocusMode::CameraTarget => cam.distance.abs().max(1.0),
        FocusMode::Fixed => d.distance,
        FocusMode::Model => match focus_model(scene, d.model) {
            Some(m) => {
                let b = focus_bone(m, d.bone);
                let mut skel = m.skel.clone();
                m.posed_at(frame as f32, &mut skel, true);
                depth_of(&cam.view(), (m.world * skel.states[b].global).w_axis.truncate())
            }
            None => cam.distance.abs().max(1.0),
        },
    }
}

/// The focus distance to use this frame.
pub fn focus_distance(scene: &Scene, d: &Dof, view: &Mat4) -> f32 {
    (target_now(scene, d, view) + d.offset).max(0.5)
}
