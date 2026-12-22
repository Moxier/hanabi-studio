//! Rigid body + joint simulation for hair, skirts and accessories, built on the Rapier engine.

use crate::model::{ModelData, RigidMode, Shape};
use crate::skeleton::Skeleton;
use glam::{EulerRot, Mat4, Quat, Vec3};
use rapier3d::prelude::*;
use serde::{Deserialize, Serialize};

/// What to do when a character jumps far between two frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BigMove {
    /// Put hair and cloth straight back on their bones.
    Snap,
    /// Carry them along with the character, keeping some swing.
    Soften,
    /// Leave the simulation alone.
    Off,
}

/// Scene-wide physics settings (saved with the project).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PhysicsCfg {
    pub gravity: f32,
    pub gravity_dir: [f32; 3],
    pub wind_strength: f32,
    /// Wind direction in degrees around the vertical axis (0 = toward +Z).
    pub wind_dir: f32,
    pub wind_gusts: f32,
    pub air_drag: f32,
    pub max_speed: f32,
    pub big_move: BigMove,
    /// Distance (in model units per frame) that counts as a big move.
    pub big_move_dist: f32,
    pub settle_steps: u32,
    /// Multiplies every part's damping (live).
    pub damping_mul: f32,
    /// Multiplies every joint spring (live).
    pub spring_mul: f32,
    /// Fixed physics step in seconds; 0 = follow the frame rate (split into sub-steps).
    pub fixed_step: f32,
    /// Physics engine internals (for research over MCP; the defaults are what the app uses).
    pub engine: EngineCfg,
}

/// Rapier internals that can be changed live (MCP set_physics_engine). The defaults reproduce
/// the app's normal simulation exactly.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EngineCfg {
    pub num_solver_iterations: u32,
    pub num_internal_pgs_iterations: u32,
    pub num_internal_stabilization_iterations: u32,
    /// Contact softness: spring frequency (Hz) and damping ratio of contact constraints.
    pub contact_natural_frequency: f32,
    pub contact_damping_ratio: f32,
    /// Joint softness (the locked axes of every joint).
    pub joint_natural_frequency: f32,
    pub joint_damping_ratio: f32,
    /// Size of one engine "metre" in model units (scales the engine's tolerances).
    pub length_unit: f32,
    /// Gap kept around every collider.
    pub contact_skin: f32,
    /// Smallest half-size of a box, ball or capsule.
    pub min_box_thickness: f32,
    pub normalized_prediction_distance: f32,
    pub normalized_allowed_linear_error: f32,
    /// Fastest the solver may push overlapping parts apart (per length unit, per second).
    pub normalized_max_corrective_velocity: f32,
    /// How much of last step's impulses the solver starts from (0..1).
    pub warmstart_coefficient: f32,
    /// Continuous collision detection on simulated parts.
    pub ccd: bool,
    /// Which fully locked joints between simulated parts become one engine body (changing it
    /// rebuilds the model's simulation). Default none ("Flexible"); "Rigid" welds them all.
    pub weld_locked_joints: WeldLocked,
    /// Softness of fully locked joints that stay engine joints (spring frequency, damping
    /// ratio); 0 Hz = none, they use the joint softness above like every other joint.
    pub locked_joint_natural_frequency: f32,
    pub locked_joint_damping_ratio: f32,
    /// Which joints that locked softness reaches.
    pub locked_joint_softness_scope: SoftnessScope,
    /// Extra solver passes for the parts on fully locked joints (Rapier's additional solver
    /// iterations: their whole connected group then steps in smaller pieces).
    pub locked_extra_iterations: u32,
    /// How far (model units) a chain part may drift from its joint before the joint hold puts
    /// it back.
    pub hold_joint_distance: f32,
    /// Bullet-like experiments. They are app preferences, never saved in the project: the app
    /// copies them in from Preferences every frame.
    #[serde(skip)]
    pub bullet: BulletToggles,
}

/// Which fully locked joints between two simulated parts are welded (the two parts become one
/// engine body with several shapes) instead of being engine joints.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeldLocked {
    /// Every one ("Rigid (classic)", the default until 2026-12).
    All,
    /// None: every locked joint stays an engine joint ("Flexible (MMD-like)", the default).
    #[default]
    None,
    /// Only when neither part can touch a part that follows a bone (parts joined directly to
    /// it don't count: a joint turns their contacts off).
    NoBodyContact,
}

/// Which joints the locked-joint softness reaches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoftnessScope {
    /// Fully locked joints only.
    #[default]
    Locked,
    /// Every joint.
    All,
}

/// The joint hold puts a chain part back once it has drifted this far (model units).
pub const HOLD_JOINT_DISTANCE: f32 = 0.3;

/// Experiments that make the engine behave more like Bullet (MMD's engine). All off by default.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BulletToggles {
    /// Bullet's "additional damping" (btRigidBody::applyDamping): nearly-still parts are
    /// stopped, and slow parts lose a little speed every step.
    pub additional_damping: bool,
    /// Friction and bounce of two touching parts multiplied together, as Bullet does
    /// (Rapier's own rule averages them).
    pub friction_combine: bool,
    /// Joint springs as Bullet's 6DOF spring: a capped motor set from the offset every step.
    pub springs: bool,
    /// Damping of the engine motor that plays Bullet's spring (research; MCP only). High =
    /// a hard speed target like Bullet's motor; see `BULLET_SPRING_MOTOR_DAMPING`.
    pub spring_motor_damping: f32,
}

/// Rapier's motor softens its row by 1/(dt·damping). At 1e6 that is 6e-5 at 60 Hz, far below
/// any MMD part's 1/(effective mass), so the motor is as hard as Bullet's (whose CFM is 0).
pub const BULLET_SPRING_MOTOR_DAMPING: f32 = 1.0e6;
/// Bullet's spring divides its speed target by the solver's iteration count (10 by default;
/// MMD runtimes keep it).
const BULLET_SOLVER_ITERATIONS: f32 = 10.0;

impl Default for BulletToggles {
    fn default() -> Self {
        Self { additional_damping: false, friction_combine: false, springs: false, spring_motor_damping: BULLET_SPRING_MOTOR_DAMPING }
    }
}

/// The three turn angles Bullet's 6DOF joint measures between its two frames
/// (btGeneric6DofConstraint::calculateAngleInfo → matrixToEulerXYZ). Bullet reads the matrix
/// element (index % 3, index / 3), so it decomposes the transpose of `rel`; for small turns that
/// is minus the turn about each axis. Returned with the sign flipped back, so a positive value
/// is a positive turn about that axis of frame A (the way Rapier measures its limits); the
/// sizes are exactly Bullet's.
pub fn bullet_joint_angles(rel: Quat) -> Vec3 {
    let m = glam::Mat3::from_quat(rel);
    // Bullet's mat[i][j] = row i, column j; glam stores columns.
    let e = |i: usize, j: usize| m.col(j)[i];
    let (x, y, z);
    let fi = e(2, 0);
    if fi < 1.0 {
        if fi > -1.0 {
            x = (-e(2, 1)).atan2(e(2, 2));
            y = fi.asin();
            z = (-e(1, 0)).atan2(e(0, 0));
        } else {
            x = -e(0, 1).atan2(e(1, 1));
            y = -std::f32::consts::FRAC_PI_2;
            z = 0.0;
        }
    } else {
        x = e(0, 1).atan2(e(1, 1));
        y = std::f32::consts::FRAC_PI_2;
        z = 0.0;
    }
    -Vec3::new(x, y, z)
}

/// One axis of a Bullet 6DOF spring (btGeneric6DofSpringConstraint::internalUpdateSprings) as a
/// Rapier motor: the speed body B should have relative to A along the axis, and the largest
/// force. Bullet: force = k·δ, speed target = (1/dt)/iterations·force, max force = |force|,
/// whose impulse cap per step is |force|·dt in both engines. `delta` is B's offset from the
/// rest pose along the axis (sign as Rapier measures it); the result pulls it back.
pub fn bullet_spring_motor(k: f32, delta: f32, dt: f32) -> (f32, f32) {
    let force = k * delta;
    (-force / (dt.max(1e-6) * BULLET_SOLVER_ITERATIONS), force.abs())
}

/// Research runs of the selftest only: `HST_BULLET` lists experiments to turn on
/// (`damping`, `friction`, `springs`, `d=<spring motor damping>`) and `HST_STEP` sets a fixed
/// step rate in Hz (e.g. 120). Nothing is read when they are unset.
pub fn research_env(cfg: &mut PhysicsCfg) {
    if let Ok(list) = std::env::var("HST_BULLET") {
        for w in list.split(',').map(str::trim) {
            match w {
                "damping" => cfg.engine.bullet.additional_damping = true,
                "friction" => cfg.engine.bullet.friction_combine = true,
                "springs" => cfg.engine.bullet.springs = true,
                _ => {
                    if let Some(v) = w.strip_prefix("d=").and_then(|v| v.parse::<f32>().ok()) {
                        cfg.engine.bullet.spring_motor_damping = v.clamp(1e-3, 1e9);
                    }
                }
            }
        }
    }
    if let Some(hz) = std::env::var("HST_STEP").ok().and_then(|v| v.parse::<f32>().ok()) {
        cfg.fixed_step = 1.0 / hz.clamp(20.0, 960.0);
    }
    // HST_ENGINE: a JSON object of engine settings (field names as saved), laid over the
    // current ones, e.g. {"weld_locked_joints":"none","locked_joint_natural_frequency":120}
    if let Ok(text) = std::env::var("HST_ENGINE") {
        match serde_json::from_str::<serde_json::Value>(&text) {
            Ok(serde_json::Value::Object(over)) => {
                let mut cur = serde_json::to_value(&cfg.engine).unwrap_or_default();
                for (k, v) in over {
                    cur[k] = v;
                }
                match serde_json::from_value::<EngineCfg>(cur) {
                    Ok(mut e) => {
                        e.bullet = cfg.engine.bullet;
                        cfg.engine = e;
                    }
                    Err(err) => eprintln!("HST_ENGINE ignored: {err}"),
                }
            }
            _ => eprintln!("HST_ENGINE ignored: not a JSON object"),
        }
    }
}

/// The six joint axes in the order springs are stored (sliding x y z, turning x y z).
const SPRING_AXES: [JointAxis; 6] = [JointAxis::LinX, JointAxis::LinY, JointAxis::LinZ, JointAxis::AngX, JointAxis::AngY, JointAxis::AngZ];

/// A joint's sliding range narrower than this (model units) is treated as no sliding at all.
/// Tiny ranges (e.g. 0..0.005) became limit rows that Rapier 0.35+ only corrects gradually,
/// and chains of them tore apart on fast moves (Amiya's ribbon); a lock holds them firmly.
pub const LOCK_LINEAR_BELOW: f32 = 0.05;
/// A joint's turning range narrower than this (radians) is treated as no turning at all.
pub const LOCK_ANGLE_BELOW: f32 = 1e-5;

/// For each part, the first part of its welded group when every locked joint is welded (the
/// "Rigid" choice): parts that simulate and are joined with every axis locked (e.g. a hair
/// strand built as a rigid chain) become one engine body with several shapes, so the strand
/// can't stretch. Parts that follow bones are never merged.
fn welded_groups(m: &ModelData) -> Vec<usize> {
    welded_groups_for(m, WeldLocked::All)
}

/// Whether two parts' collision groups let them touch (each one's group is in the other's
/// mask: the And test).
fn may_touch(a: &crate::model::RigidBody, b: &crate::model::RigidBody) -> bool {
    let bit = |r: &crate::model::RigidBody| 1u32 << (r.group.min(15) as u32);
    bit(a) & (b.mask as u32) != 0 && bit(b) & (a.mask as u32) != 0
}

/// For each part: whether it can touch a part that follows a bone it isn't joined to directly.
fn touches_body(m: &ModelData) -> Vec<bool> {
    let n = m.rigid_bodies.len();
    let mut joined = std::collections::HashSet::new();
    for j in &m.joints {
        if j.a >= 0 && j.b >= 0 {
            joined.insert((j.a.min(j.b) as usize, j.a.max(j.b) as usize));
        }
    }
    (0..n)
        .map(|i| {
            let a = &m.rigid_bodies[i];
            (0..n).any(|k| k != i && m.rigid_bodies[k].mode == RigidMode::FollowBone && may_touch(a, &m.rigid_bodies[k]) && !joined.contains(&(i.min(k), i.max(k))))
        })
        .collect()
}

fn welded_groups_for(m: &ModelData, mode: WeldLocked) -> Vec<usize> {
    let n = m.rigid_bodies.len();
    let body_contact = if mode == WeldLocked::NoBodyContact { touches_body(m) } else { vec![false; n] };
    let mut up: Vec<usize> = (0..n).collect();
    fn find(up: &mut [usize], mut x: usize) -> usize {
        while up[x] != x {
            up[x] = up[up[x]];
            x = up[x];
        }
        x
    }
    for j in &m.joints {
        let (a, b) = (j.a, j.b);
        if a < 0 || b < 0 || a as usize >= n || b as usize >= n || a == b {
            continue;
        }
        let (a, b) = (a as usize, b as usize);
        if m.rigid_bodies[a].mode == RigidMode::FollowBone || m.rigid_bodies[b].mode == RigidMode::FollowBone {
            continue;
        }
        if mode == WeldLocked::None || body_contact[a] || body_contact[b] {
            continue;
        }
        if locked_axes(j).contains(JointAxesMask::LOCKED_FIXED_AXES) {
            let (ra, rb) = (find(&mut up, a), find(&mut up, b));
            if ra != rb {
                up[ra.max(rb)] = ra.min(rb);
            }
        }
    }
    (0..n).map(|i| find(&mut up, i)).collect()
}


/// Which of a joint's axes don't move at all (too narrow a range counts as none).
fn locked_axes(j: &crate::model::Joint) -> JointAxesMask {
    let lin_bits = [JointAxesMask::LIN_X, JointAxesMask::LIN_Y, JointAxesMask::LIN_Z];
    let ang_bits = [JointAxesMask::ANG_X, JointAxesMask::ANG_Y, JointAxesMask::ANG_Z];
    let mut locked = JointAxesMask::empty();
    for k in 0..3 {
        if (j.lin_max[k] - j.lin_min[k]).abs() < LOCK_LINEAR_BELOW {
            locked |= lin_bits[k];
        }
        if (j.ang_max[k] - j.ang_min[k]).abs() < LOCK_ANGLE_BELOW {
            locked |= ang_bits[k];
        }
    }
    locked
}

impl Default for EngineCfg {
    fn default() -> Self {
        let p = IntegrationParameters::default();
        let j = SpringCoefficients::<f32>::joint_defaults();
        Self {
            num_solver_iterations: p.num_solver_iterations as u32,
            num_internal_pgs_iterations: p.num_internal_pgs_iterations as u32,
            // Research round 4 (Rapier 0.36): 2 stabilization passes and half warm start
            // calmed the resting cape ~2x more than Rapier's own defaults, with less clipping.
            num_internal_stabilization_iterations: 2,
            contact_natural_frequency: p.contact_softness.natural_frequency,
            contact_damping_ratio: p.contact_softness.damping_ratio,
            joint_natural_frequency: j.natural_frequency,
            joint_damping_ratio: j.damping_ratio,
            length_unit: p.length_unit,
            contact_skin: 0.0,
            min_box_thickness: 0.01,
            normalized_prediction_distance: p.normalized_prediction_distance,
            normalized_allowed_linear_error: p.normalized_allowed_linear_error,
            normalized_max_corrective_velocity: p.normalized_max_corrective_velocity,
            warmstart_coefficient: 0.5,
            ccd: false,
            // "Flexible (MMD-like)": locked joints stay soft engine joints (see LockedJoints)
            weld_locked_joints: WeldLocked::None,
            locked_joint_natural_frequency: FLEXIBLE_LOCKED_SOFTNESS.0,
            locked_joint_damping_ratio: FLEXIBLE_LOCKED_SOFTNESS.1,
            locked_joint_softness_scope: SoftnessScope::Locked,
            locked_extra_iterations: FLEXIBLE_LOCKED_EXTRA_ITERATIONS,
            hold_joint_distance: HOLD_JOINT_DISTANCE,
            bullet: BulletToggles::default(),
        }
    }
}

impl EngineCfg {
    /// What a freshly built simulation already has in place: the default settings, but no
    /// locked-joint softness and no extra solver passes (the build leaves those to the first
    /// step, which applies whatever differs from this).
    fn as_built(weld: WeldLocked) -> EngineCfg {
        let mut e = EngineCfg::default();
        LockedJoints::Rigid.apply(&mut e);
        e.weld_locked_joints = weld;
        e
    }
}

/// Flexible locked joints: spring frequency (Hz) and damping ratio of fully locked joints.
pub const FLEXIBLE_LOCKED_SOFTNESS: (f32, f32) = (120.0, 5.0);
/// Flexible locked joints: extra solver passes for the parts on them.
pub const FLEXIBLE_LOCKED_EXTRA_ITERATIONS: u32 = 4;

/// The Physics window's "Locked joints" choice: how fully locked joints between simulated
/// parts (skirt and hair chains built as rigid links) are simulated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockedJoints {
    /// Soft engine joints with extra solver passes: chains bend like in MMD (the default).
    Flexible,
    /// Welded into one solid piece (the behaviour before 2026-12; faster).
    Rigid,
}

impl LockedJoints {
    /// Put this choice's values on the engine settings.
    pub fn apply(self, e: &mut EngineCfg) {
        let (weld, soft, extra) = match self {
            LockedJoints::Flexible => (WeldLocked::None, FLEXIBLE_LOCKED_SOFTNESS, FLEXIBLE_LOCKED_EXTRA_ITERATIONS),
            LockedJoints::Rigid => (WeldLocked::All, (0.0, 1.0), 0),
        };
        e.weld_locked_joints = weld;
        (e.locked_joint_natural_frequency, e.locked_joint_damping_ratio) = soft;
        e.locked_joint_softness_scope = SoftnessScope::Locked;
        e.locked_extra_iterations = extra;
        e.hold_joint_distance = HOLD_JOINT_DISTANCE;
    }

    /// Which choice the engine settings hold; None = other values ("Custom", set over MCP).
    pub fn of(e: &EngineCfg) -> Option<LockedJoints> {
        [LockedJoints::Flexible, LockedJoints::Rigid].into_iter().find(|c| {
            let mut x = e.clone();
            c.apply(&mut x);
            x.weld_locked_joints == e.weld_locked_joints
                && x.locked_joint_natural_frequency == e.locked_joint_natural_frequency
                && x.locked_joint_damping_ratio == e.locked_joint_damping_ratio
                && x.locked_joint_softness_scope == e.locked_joint_softness_scope
                && x.locked_extra_iterations == e.locked_extra_iterations
                && x.hold_joint_distance == e.hold_joint_distance
        })
    }
}

/// A simulated part's state right now (for research tools).
#[derive(Clone, Copy, Debug)]
pub struct BodyMotion {
    pub pos: Vec3,
    pub vel: Vec3,
    pub angvel: Vec3,
    /// Kinetic energy (moving and turning).
    pub energy: f32,
}

/// Two parts touching right now: body indices, deepest overlap (model units, 0 when only
/// within the prediction distance) and the normal impulse of the last step.
#[derive(Clone, Copy, Debug)]
pub struct BodyContact {
    pub a: usize,
    pub b: usize,
    pub depth: f32,
    pub impulse: f32,
}

/// A collider shape for a model part, every half-size at least `min`.
fn part_shape(shape: Shape, size: Vec3, min: f32) -> SharedShape {
    let s = size.max(Vec3::splat(min.max(1e-4)));
    match shape {
        Shape::Sphere => SharedShape::ball(s.x),
        Shape::Box => SharedShape::cuboid(s.x, s.y, s.z),
        Shape::Capsule => SharedShape::capsule_y(s.y * 0.5, s.x),
    }
}

impl Default for PhysicsCfg {
    fn default() -> Self {
        Self {
            gravity: 98.0,
            gravity_dir: [0.0, -1.0, 0.0],
            wind_strength: 0.0,
            wind_dir: 0.0,
            wind_gusts: 0.4,
            air_drag: 0.0,
            max_speed: 250.0,
            big_move: BigMove::Soften,
            big_move_dist: 20.0,
            settle_steps: 40,
            damping_mul: 1.0,
            spring_mul: 1.0,
            // Fixed 1/60 s steps: steadier and less likely to break than following the frame rate.
            fixed_step: 1.0 / 60.0,
            engine: EngineCfg::default(),
        }
    }
}

impl PhysicsCfg {
    pub fn gravity_vec(&self) -> Vec3 {
        Vec3::from(self.gravity_dir).normalize_or(Vec3::NEG_Y) * self.gravity
    }
    pub fn wind_vec(&self) -> Vec3 {
        let a = self.wind_dir.to_radians();
        Vec3::new(a.sin(), 0.0, a.cos()) * self.wind_strength
    }
}

pub struct Physics {
    pipeline: PhysicsPipeline,
    params: IntegrationParameters,
    islands: IslandManager,
    broad: BroadPhaseBvh,
    narrow: NarrowPhase,
    bodies: RigidBodySet,
    colliders: ColliderSet,
    joints: ImpulseJointSet,
    multibody: MultibodyJointSet,
    ccd: CCDSolver,
    soft: SoftBodySet,
    handles: Vec<Option<RigidBodyHandle>>,
    /// Parts welded together (every axis of the joint between them locked) share one engine
    /// body: the part that body was built from, each part's place on it, and its share of the
    /// shared body's mass (for per-part energy). Unwelded parts are their own root.
    weld_root: Vec<usize>,
    locals: Vec<Mat4>,
    inv_locals: Vec<Mat4>,
    mass_share: Vec<f32>,
    /// Joints inside a welded group (no engine joint; kept for the view): model joint index,
    /// the two parts, and the joint point in the shared body's space.
    weld_joints: Vec<(usize, usize, usize, Vec3)>,
    /// Rigid body transform relative to its bone.
    offsets: Vec<Mat4>,
    inv_offsets: Vec<Mat4>,
    modes: Vec<RigidMode>,
    bones: Vec<i32>,
    base_damping: Vec<f32>,
    base_ang_damping: Vec<f32>,
    /// Each part's damping as written in the model (linear, angular), for the Bullet-like extra damping.
    model_damping: Vec<(f32, f32)>,
    /// Each simulated joint: engine handle, model joint index, the two bodies, the joint point
    /// in body A's space, and its springs (lin xyz, ang xyz) as read from the model.
    joint_info: Vec<(ImpulseJointHandle, usize, usize, usize, Vec3, [f32; 6])>,
    applied_spring_mul: f32,
    /// Whether the joint springs are set up the Bullet way (the "Bullet joint springs" switch).
    applied_bullet_springs: bool,
    accum: f32,
    pub gravity: Vec3,
    pub substeps: u32,
    /// Times the simulation was snapped back after a big move (shown in the Physics window).
    pub snaps: u32,
    /// How far (in model units) a simulated part may drift from where its bone would hold it
    /// before it counts as flown off; about 1.5x the size of the model's physics.
    guard_dist: f32,
    /// How far parts drift compared with the blow-up limit (95th percentile; 1.0 = flown off).
    pub last_score: f32,
    /// Parts held by at least one joint (loose parts don't count towards the score).
    jointed: Vec<bool>,
    /// Times parts flew off and were put back on their bones.
    pub blowups: u32,
    /// For each model part: times the joint-hold pass moved it back onto its chain.
    pub hold_counts: Vec<u32>,
    /// The part that drifted furthest in the last step.
    pub worst_body: usize,
    /// For each body: its bone's rest offset from the parent bone, when both bone and parent
    /// are moved by jointed bodies (a link inside a hair / skirt chain); used to spot torn or
    /// flipped chains.
    chain_rest: Vec<Option<(usize, usize, Vec3)>>,
    /// Steps in a row with torn / flipped chain links (so brief swings don't count).
    /// For each simulated part: (its bone, the nearest bone above it that physics doesn't move
    /// — the hip for a skirt, the head for hair — and the rest offset between them). A whole
    /// skirt swinging up past the hip keeps every link straight, so flips are judged against
    /// this anchor.
    chain_anchor: Vec<(usize, usize, Vec3, bool)>,
    tear_run: u32,
    flip_run: u32,
    /// Largest turn (degrees) of a simulated part away from its rest direction, seen from its
    /// anchor, in the last step; and the parts turned past the flip limit.
    pub max_flip_deg: f32,
    pub flipped_bones: Vec<usize>,
    /// Times a skirt / hair chain stayed turned over for half a second (reported, not reset:
    /// a crouch or a raised arm can do this on purpose).
    pub flip_events: u32,
    /// How far the most-lifted skirt hem has risen: 0 = hanging as at rest, 1 = up at the hip
    /// bone (0.6 and above counts as flipped).
    pub hem_height: f32,
    /// The current flip has been reported (cleared when it has settled again).
    flip_reported: bool,
    /// Parts in the latest such flip.
    pub last_flip: Vec<usize>,
    /// Chain links torn apart / turned inside out in the last step.
    pub torn: usize,
    pub flipped: usize,
    /// Set when the physics engine failed on this model; physics then stays off for it
    /// instead of taking the whole app down.
    pub failed: bool,
    /// Joints that hold two pieces together, ordered outward from the parts that follow bones:
    /// (parent body, child body, anchor in parent space, anchor in child space).
    chain: Vec<(usize, usize, Vec3, Vec3)>,
    /// Parent bone of each body's bone, and the body indices in parent-first bone order.
    bone_parent: Vec<i32>,
    order: Vec<usize>,
    /// Each body's collider and its shape as read from the model (for live engine settings).
    collider_of: Vec<ColliderHandle>,
    shape_src: Vec<(Shape, Vec3)>,
    /// Engine settings the colliders, joints and bodies were last set up with.
    applied_engine: EngineCfg,
    /// Which locked joints were welded when this simulation was built.
    weld_mode: WeldLocked,
    /// For each entry of `joint_info`: every axis locked.
    joint_locked: Vec<bool>,
    /// Joints the locked-joint softness reaches now.
    softened_joints: usize,
}

/// A simulated part counts as flipped when it has turned more than this far from its rest
/// direction, seen from the body part it hangs from.
const FLIP_DEG: f32 = 150.0;
/// A skirt counts as flipped up when its hem has lifted this share of the way to the hip bone.
const HEM_LIFT: f32 = 0.6;

/// Rapier 0.36 uses a newer glam than the app: convert at the edge.
type RVec3 = rapier3d::math::Vec3;
type RQuat = rapier3d::glamx::Quat;

fn rv(v: Vec3) -> RVec3 {
    RVec3::new(v.x, v.y, v.z)
}

fn gv(v: RVec3) -> Vec3 {
    Vec3::new(v.x, v.y, v.z)
}

fn rq(q: Quat) -> RQuat {
    RQuat::from_xyzw(q.x, q.y, q.z, q.w)
}

fn gq(q: RQuat) -> Quat {
    Quat::from_xyzw(q.x, q.y, q.z, q.w)
}

fn to_pose(m: &Mat4) -> Pose {
    let (_, r, t) = m.to_scale_rotation_translation();
    if !t.is_finite() || !r.is_finite() || r.length_squared() < 1e-12 {
        return Pose::from_parts(rv(if t.is_finite() { t } else { Vec3::ZERO }), RQuat::IDENTITY);
    }
    Pose::from_parts(rv(t), rq(r.normalize()))
}

fn from_pose(p: &Pose) -> Mat4 {
    Mat4::from_rotation_translation(gq(p.rotation), gv(p.translation))
}

fn damping(d: f32) -> f32 {
    -(1.0 - d.clamp(0.0, 0.999)).ln() * 1.0
}

/// Bullet's "additional damping", read from btRigidBody::applyDamping (Bullet 2.82 and 3.x run it
/// at the start of every step, before gravity is added). saba and babylon-mmd turn it on for MMD
/// parts. `lin_d` / `ang_d` are the part's damping as written in the model (0..1).
/// A part that is almost still (speed² and turn speed² both under 0.01) keeps only 0.5 % of its
/// motion; then a part slower than its own damping number loses 0.005 of speed (or stops if
/// slower than that), and the same for turning.
pub fn bullet_extra_damping(v: Vec3, w: Vec3, lin_d: f32, ang_d: f32) -> (Vec3, Vec3) {
    const STILL_SQ: f32 = 0.01;
    const STILL_KEEP: f32 = 0.005;
    const SHAVE: f32 = 0.005;
    let (mut v, mut w) = (v, w);
    if w.length_squared() < STILL_SQ && v.length_squared() < STILL_SQ {
        v *= STILL_KEEP;
        w *= STILL_KEEP;
    }
    let shave = |x: Vec3, d: f32| {
        let s = x.length();
        if s >= d { x } else if s > SHAVE { x - x / s * SHAVE } else { Vec3::ZERO }
    };
    (shave(v, lin_d.clamp(0.0, 1.0)), shave(w, ang_d.clamp(0.0, 1.0)))
}

impl Physics {
    pub fn new(m: &ModelData, skel: &Skeleton) -> Option<Self> {
        Self::new_cfg(m, skel, &EngineCfg::default())
    }

    /// Build with the engine settings that shape the build itself (which locked joints are
    /// welded); the rest is applied on the first step as usual.
    pub fn new_cfg(m: &ModelData, skel: &Skeleton, engine: &EngineCfg) -> Option<Self> {
        if m.rigid_bodies.is_empty() {
            return None;
        }
        let mut bodies = RigidBodySet::new();
        let mut colliders = ColliderSet::new();
        let mut handles: Vec<Option<RigidBodyHandle>> = Vec::new();
        let mut offsets = Vec::new();
        let mut inv_offsets = Vec::new();
        let mut modes = Vec::new();
        let mut bone_ids = Vec::new();
        let mut base_damping = Vec::new();
        let mut base_ang_damping = Vec::new();
        let mut model_damping = Vec::new();
        let mut collider_of = Vec::new();
        let mut shape_src = Vec::new();
        // Each body's rest-pose transform (from the model file). Joint anchors must be worked out
        // in the rest pose: the bodies themselves start at the current (possibly mid-dance) pose,
        // and mixing the two put every joint in the wrong place when physics was rebuilt at a
        // frame other than the rest pose.
        let mut rest_worlds: Vec<Mat4> = Vec::with_capacity(m.rigid_bodies.len());
        // Research round 6: a fully welded 9-part hair strand (RacingMiku) stretched x2.9 as
        // separate bodies held by stiff fixed joints; as one body it can't (x1.8). "Rigid" welds
        // like that; the default "Flexible" keeps them as soft joints with extra solver passes
        // (skirts bend like MMD's, at the price of some stretch on very fast moves).
        let weld_mode = engine.weld_locked_joints;
        let weld_root = welded_groups_for(m, weld_mode);
        let mut locals = Vec::new();
        let mut group_mass = vec![0.0f32; m.rigid_bodies.len()];
        for (i, rb) in m.rigid_bodies.iter().enumerate() {
            group_mass[weld_root[i]] += rb.mass.max(0.001);
        }
        for (i, rb) in m.rigid_bodies.iter().enumerate() {
            let rot = Quat::from_euler(EulerRot::YXZ, rb.rotation.y, rb.rotation.x, rb.rotation.z);
            let world = Mat4::from_rotation_translation(rot, rb.position);
            // Same rounding as the engine's own pose, so building at the rest pose gives exactly the
            // joint frames it always did.
            rest_worlds.push(from_pose(&to_pose(&world)));
            let root = weld_root[i];
            let local = if root == i { Mat4::IDENTITY } else { rest_worlds[root].inverse() * rest_worlds[i] };
            locals.push(local);
            let bone = if rb.bone >= 0 && (rb.bone as usize) < m.bones.len() { rb.bone } else { -1 };
            let bone_rest = if bone >= 0 { Mat4::from_translation(m.bones[bone as usize].position) } else { Mat4::IDENTITY };
            let offset = bone_rest.inverse() * world;
            let bone_global = if bone >= 0 { skel.states[bone as usize].global } else { Mat4::IDENTITY };
            let start = bone_global * offset;
            let builder = match rb.mode {
                RigidMode::FollowBone => RigidBodyBuilder::kinematic_position_based(),
                _ => RigidBodyBuilder::dynamic()
                    .linear_damping(damping(rb.linear_damping))
                    .angular_damping(damping(rb.angular_damping)),
            };
            // A welded part joins the engine body of its group's first part (built earlier).
            let h = if root == i { bodies.insert(builder.pose(to_pose(&start)).build()) } else { handles[root].unwrap() };
            let shape = ColliderBuilder::new(part_shape(rb.shape, rb.size, EngineCfg::default().min_box_thickness));
            let groups = InteractionGroups::new(
                Group::from_bits_truncate(1u32 << (rb.group.min(15) as u32)),
                Group::from_bits_truncate(rb.mask as u32),
                InteractionTestMode::And,
            );
            let col = shape
                .position(to_pose(&local))
                .mass(if rb.mode == RigidMode::FollowBone { 1.0 } else { rb.mass.max(0.001) })
                .friction(rb.friction)
                .restitution(rb.restitution)
                .collision_groups(groups)
                .build();
            collider_of.push(colliders.insert_with_parent(col, h, &mut bodies));
            shape_src.push((rb.shape, rb.size));
            handles.push(Some(h));
            offsets.push(offset);
            inv_offsets.push(offset.inverse());
            modes.push(rb.mode);
            bone_ids.push(bone);
            base_damping.push(damping(rb.linear_damping));
            base_ang_damping.push(damping(rb.angular_damping));
            model_damping.push((rb.linear_damping, rb.angular_damping));
        }
        let mut joint_info = Vec::new();
        let mut joints = ImpulseJointSet::new();
        let mut links: Vec<(usize, usize, Vec3, Vec3)> = Vec::new();
        let mut welded_pairs: Vec<(usize, usize)> = Vec::new();
        let mut weld_joints = Vec::new();
        let mut joint_locked: Vec<bool> = Vec::new();

        for (ji, j) in m.joints.iter().enumerate() {
            let (a, b) = (j.a, j.b);
            if a < 0 || b < 0 || a as usize >= handles.len() || b as usize >= handles.len() || a == b {
                continue;
            }
            let (ha, hb) = (handles[a as usize].unwrap(), handles[b as usize].unwrap());
            let rot = Quat::from_euler(EulerRot::YXZ, j.rotation.y, j.rotation.x, j.rotation.z);
            let jw = Mat4::from_rotation_translation(rot, j.position);
            if weld_root[a as usize] == weld_root[b as usize] {
                welded_pairs.push((a as usize, b as usize));
                let at = (rest_worlds[weld_root[a as usize]].inverse() * jw).w_axis.truncate();
                weld_joints.push((ji, a as usize, b as usize, at));
                continue;
            }
            // Joint frames are in the engine body's space (a welded group's first part).
            let pa = rest_worlds[weld_root[a as usize]];
            let pb = rest_worlds[weld_root[b as usize]];
            let f1 = to_pose(&(pa.inverse() * jw));
            let f2 = to_pose(&(pb.inverse() * jw));
            let lin_locked = (0..3).all(|k| (j.lin_max[k] - j.lin_min[k]).abs() < LOCK_LINEAR_BELOW.max(1e-3));
            // Only links that mirror the bone hierarchy (child bone hangs from the parent's
            // bone) are corrected; helper links between neighbours are left to the engine.
            let ba = m.rigid_bodies[a as usize].bone;
            let bb = m.rigid_bodies[b as usize].bone;
            let parent_of = |x: i32| if x >= 0 && (x as usize) < m.bones.len() { m.bones[x as usize].parent } else { -2 };
            let follows_bones = ba >= 0 && bb >= 0 && (parent_of(bb) == ba || parent_of(ba) == bb);
            if lin_locked && follows_bones {
                links.push((a as usize, b as usize, (pa.inverse() * jw).w_axis.truncate(), (pb.inverse() * jw).w_axis.truncate()));
            }
            let locked = locked_axes(j);
            let lin = [JointAxis::LinX, JointAxis::LinY, JointAxis::LinZ];
            let ang = [JointAxis::AngX, JointAxis::AngY, JointAxis::AngZ];
            let lin_bits = [JointAxesMask::LIN_X, JointAxesMask::LIN_Y, JointAxesMask::LIN_Z];
            let ang_bits = [JointAxesMask::ANG_X, JointAxesMask::ANG_Y, JointAxesMask::ANG_Z];
            let mut gj = GenericJointBuilder::new(locked).local_frame1(f1).local_frame2(f2).contacts_enabled(false).build();
            for k in 0..3 {
                if !locked.contains(lin_bits[k]) && j.lin_min[k] < j.lin_max[k] {
                    gj.set_limits(lin[k], [j.lin_min[k], j.lin_max[k]]);
                }
                if !locked.contains(ang_bits[k]) && j.ang_min[k] < j.ang_max[k] {
                    let lo = j.ang_min[k].max(-std::f32::consts::PI);
                    let hi = j.ang_max[k].min(std::f32::consts::PI);
                    gj.set_limits(ang[k], [lo, hi]);
                }
                if j.spring_lin[k] > 0.0 && !locked.contains(lin_bits[k]) {
                    gj.set_motor(lin[k], 0.0, 0.0, j.spring_lin[k], 0.1);
                }
                if j.spring_ang[k] > 0.0 && !locked.contains(ang_bits[k]) {
                    gj.set_motor(ang[k], 0.0, 0.0, j.spring_ang[k], 0.1);
                }
            }
            let jh = joints.insert(ha, hb, gj, true);
            let springs = [j.spring_lin.x, j.spring_lin.y, j.spring_lin.z, j.spring_ang.x, j.spring_ang.y, j.spring_ang.z];
            let free: Vec<bool> = (0..6).map(|k| !locked.contains(if k < 3 { lin_bits[k] } else { ang_bits[k - 3] })).collect();
            let springs: [f32; 6] = std::array::from_fn(|k| if free[k] { springs[k].max(0.0) } else { 0.0 });
            joint_info.push((jh, ji, a as usize, b as usize, (pa.inverse() * jw).w_axis.truncate(), springs));
            joint_locked.push(locked.contains(JointAxesMask::LOCKED_FIXED_AXES));
        }
        // Order the links outward from the bodies that follow bones (breadth first), so each
        // piece is corrected after the piece it hangs from.
        let n = handles.len();
        let mut adj: Vec<Vec<(usize, Vec3, Vec3)>> = vec![Vec::new(); n];
        for &(a, b, la, lb) in &links {
            let ba = m.rigid_bodies[a].bone;
            let bb = m.rigid_bodies[b].bone;
            if m.bones[bb as usize].parent == ba {
                adj[a].push((b, la, lb));
            } else {
                adj[b].push((a, lb, la));
            }
        }
        let mut seen: Vec<bool> = modes.iter().map(|m| *m == RigidMode::FollowBone).collect();
        let mut queue: std::collections::VecDeque<usize> = (0..n).filter(|&i| seen[i]).collect();
        let mut chain = Vec::new();
        while let Some(p) = queue.pop_front() {
            // Welded parts move with p as one piece: carry on from them too.
            for q in 0..n {
                if weld_root[q] == weld_root[p] && !seen[q] {
                    seen[q] = true;
                    queue.push_back(q);
                }
            }
            for &(c, lp, lc) in &adj[p] {
                if !seen[c] {
                    seen[c] = true;
                    chain.push((p, c, lp, lc));
                    queue.push_back(c);
                }
            }
        }
        let mut jointed = vec![false; bone_ids.len()];
        for (_, _, a, b, _, _) in &joint_info {
            jointed[*a] = true;
            jointed[*b] = true;
        }
        for &(a, b) in &welded_pairs {
            jointed[a] = true;
            jointed[b] = true;
        }
        let mut params = IntegrationParameters::default();
        params.dt = 1.0 / 60.0;
        Some(Self {
            pipeline: PhysicsPipeline::new(),
            params,
            islands: IslandManager::new(),
            broad: BroadPhaseBvh::new(),
            narrow: NarrowPhase::new(),
            bodies,
            colliders,
            joints,
            multibody: MultibodyJointSet::new(),
            ccd: CCDSolver::new(),
            soft: SoftBodySet::new(),
            handles,
            mass_share: (0..m.rigid_bodies.len()).map(|i| m.rigid_bodies[i].mass.max(0.001) / group_mass[weld_root[i]]).collect(),
            inv_locals: locals.iter().map(|l| l.inverse()).collect(),
            locals,
            weld_root,
            weld_joints,
            weld_mode,
            joint_locked,
            softened_joints: 0,
            offsets,
            inv_offsets,
            modes,
            bones: bone_ids.clone(),
            base_damping,
            base_ang_damping,
            model_damping,
            joint_info,
            applied_spring_mul: 1.0,
            applied_bullet_springs: false,
            accum: 0.0,
            gravity: Vec3::new(0.0, -98.0, 0.0),
            substeps: 2,
            snaps: 0,
            guard_dist: {
                let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
                for rb in &m.rigid_bodies {
                    lo = lo.min(rb.position);
                    hi = hi.max(rb.position);
                }
                ((hi - lo).max_element() * 1.5).max(10.0)
            },
            last_score: 0.0,
            jointed: jointed.clone(),
            blowups: 0,
            hold_counts: vec![0; m.rigid_bodies.len()],
            worst_body: 0,
            chain_rest: {
                // bone -> is it moved by a jointed, simulated body?
                let mut sim_bone = vec![false; m.bones.len()];
                for (i, rb) in m.rigid_bodies.iter().enumerate() {
                    if rb.mode != RigidMode::FollowBone && rb.bone >= 0 && (rb.bone as usize) < m.bones.len() && jointed[i] {
                        sim_bone[rb.bone as usize] = true;
                    }
                }
                m.rigid_bodies
                    .iter()
                    .enumerate()
                    .map(|(i, rb)| {
                        if rb.mode == RigidMode::FollowBone || !jointed[i] || rb.bone < 0 || rb.bone as usize >= m.bones.len() {
                            return None;
                        }
                        let b = rb.bone as usize;
                        let par = m.bones[b].parent;
                        if par < 0 || !sim_bone[par as usize] {
                            return None;
                        }
                        let off = m.bones[b].position - m.bones[par as usize].position;
                        (off.length() > 0.05).then_some((b, par as usize, off))
                    })
                    .collect()
            },
            chain_anchor: {
                let mut sim_bone = vec![false; m.bones.len()];
                for (i, rb) in m.rigid_bodies.iter().enumerate() {
                    if rb.mode != RigidMode::FollowBone && rb.bone >= 0 && (rb.bone as usize) < m.bones.len() && jointed[i] {
                        sim_bone[rb.bone as usize] = true;
                    }
                }
                // Hip anchors: the bones the feet hang from (found as the ancestors of the lowest
                // bones the physics doesn't move). Arms that hang down in a model's rest pose are
                // not hips. A skirt there must never end up above its anchor.
                let mut hip = vec![false; m.bones.len()];
                let min_y = m.bones.iter().enumerate().filter(|(i, _)| !sim_bone[*i]).map(|(_, b)| b.position.y).fold(f32::MAX, f32::min);
                for (d, bd) in m.bones.iter().enumerate() {
                    if sim_bone[d] || bd.position.y > min_y + 2.0 {
                        continue;
                    }
                    let mut a = bd.parent;
                    let mut guard = 0;
                    while a >= 0 && guard < 256 {
                        hip[a as usize] = true;
                        a = m.bones[a as usize].parent;
                        guard += 1;
                    }
                }
                let mut v = Vec::new();
                for (b, is_sim) in sim_bone.iter().enumerate() {
                    if !is_sim {
                        continue;
                    }
                    let mut a = m.bones[b].parent;
                    let mut guard = 0;
                    while a >= 0 && sim_bone[a as usize] && guard < 256 {
                        a = m.bones[a as usize].parent;
                        guard += 1;
                    }
                    if a < 0 {
                        continue;
                    }
                    let off = m.bones[b].position - m.bones[a as usize].position;
                    // Parts right next to their anchor turn a lot without meaning anything.
                    if off.length() > 0.5 {
                        v.push((b, a as usize, off, hip[a as usize]));
                    }
                }
                v
            },
            max_flip_deg: 0.0,
            flipped_bones: Vec::new(),
            flip_events: 0,
            hem_height: 0.0,
            flip_reported: false,
            last_flip: Vec::new(),
            tear_run: 0,
            flip_run: 0,
            torn: 0,
            flipped: 0,
            failed: false,
            chain,
            order: {
                let depth = |mut b: i32| {
                    let mut d = 0;
                    while b >= 0 && d < 512 {
                        b = m.bones[b as usize].parent;
                        d += 1;
                    }
                    d
                };
                let mut o: Vec<usize> = (0..bone_ids.len()).collect();
                o.sort_by_key(|&i| depth(bone_ids[i]));
                o
            },
            bone_parent: bone_ids.iter().map(|&b| if b >= 0 { m.bones[b as usize].parent } else { -1 }).collect(),
            collider_of,
            shape_src,
            applied_engine: EngineCfg::as_built(weld_mode),
        })
    }

    /// How this simulation was built, for research reports: engine bodies, welded joints,
    /// fully locked engine joints, joints the locked softness reaches, the weld setting.
    pub fn build_info(&self) -> serde_json::Value {
        serde_json::json!({
            "engine_bodies": self.bodies.len(),
            "welded_joints": self.weld_joints.len(),
            "engine_joints": self.joint_info.len(),
            "locked_engine_joints": self.joint_locked.iter().filter(|&&l| l).count(),
            "locked_softness_reaches": self.softened_joints,
            "weld_locked_joints": self.weld_mode,
        })
    }

    /// Which locked joints were welded when this simulation was built.
    pub fn weld_mode(&self) -> WeldLocked {
        self.weld_mode
    }

    pub fn body_count(&self) -> usize {
        self.handles.len()
    }

    /// Simulated parts held by a joint with a spring: (part, engine mass, smallest turning
    /// inertia) of the engine body each moves with (research: does Bullet's capped spring push
    /// always reach its cap on these parts?).
    pub fn sprung_parts(&self) -> Vec<(usize, f32, f32)> {
        let mut out: Vec<(usize, f32, f32)> = Vec::new();
        for (_, _, a, b, _, springs) in &self.joint_info {
            if springs.iter().all(|&s| s <= 0.0) {
                continue;
            }
            for &i in [a, b] {
                if self.modes[i] == RigidMode::FollowBone || out.iter().any(|o| o.0 == i) {
                    continue;
                }
                let Some(h) = self.handles[i] else { continue };
                let mp = self.bodies[h].mass_properties().local_mprops;
                let inertia = mp.principal_inertia();
                out.push((i, mp.mass(), inertia.x.min(inertia.y).min(inertia.z)));
            }
        }
        out
    }

    /// Snap every body to its bone (after a jump in time).
    pub fn reset(&mut self, skel: &Skeleton) {
        self.accum = 0.0;
        for i in 0..self.handles.len() {
            let Some(h) = self.handles[i] else { continue };
            if self.weld_root[i] != i {
                continue;
            }
            let bg = if self.bones[i] >= 0 { skel.states[self.bones[i] as usize].global } else { Mat4::IDENTITY };
            let p = to_pose(&(bg * self.offsets[i]));
            let b = &mut self.bodies[h];
            b.set_position(p, true);
            b.set_linvel(RVec3::ZERO, true);
            b.set_angvel(RVec3::ZERO, true);
        }
    }

    /// Bones moved by the simulation (not just following their bone).
    pub fn simulated_bones(&self) -> Vec<usize> {
        self.bones.iter().zip(self.modes.iter()).filter(|(b, m)| **b >= 0 && **m != RigidMode::FollowBone).map(|(b, _)| *b as usize).collect()
    }

    pub fn step(&mut self, skel: &mut Skeleton, dt: f32, cfg: &PhysicsCfg, time: f32) {
        if self.failed {
            return;
        }
        self.gravity = cfg.gravity_vec();
        self.apply_engine(&cfg.engine);
        // Drive bone-following bodies, and notice when the character jumped far this frame.
        let mut max_jump = 0.0f32;
        let mut sum = Vec3::ZERO;
        let mut count = 0.0;
        let mut targets = Vec::new();
        for i in 0..self.handles.len() {
            let Some(h) = self.handles[i] else { continue };
            if self.modes[i] == RigidMode::FollowBone && self.bones[i] >= 0 {
                let bg = skel.states[self.bones[i] as usize].global;
                let target = to_pose(&(bg * self.offsets[i]));
                let d = target.translation - self.bodies[h].translation();
                max_jump = max_jump.max(d.length());
                sum += gv(d);
                count += 1.0;
                targets.push((h, target));
            }
        }
        let frame_scale = (dt * 30.0).max(0.25);
        if max_jump > cfg.big_move_dist * frame_scale && count > 0.0 {
            match cfg.big_move {
                BigMove::Snap => {
                    self.reset(skel);
                    self.snaps += 1;
                }
                BigMove::Soften => {
                    // carry simulated parts along with the average jump and calm them down
                    let avg = sum / count;
                    for i in 0..self.handles.len() {
                        let Some(h) = self.handles[i] else { continue };
                        if self.modes[i] != RigidMode::FollowBone && self.weld_root[i] == i {
                            let b = &mut self.bodies[h];
                            let mut pose = *b.position();
                            pose.translation += rv(avg);
                            b.set_position(pose, true);
                            let v = b.linvel();
                            b.set_linvel(v * 0.3, true);
                        }
                    }
                    self.snaps += 1;
                }
                BigMove::Off => {}
            }
        }
        // Joint springs follow the stiffness multiplier live (Bullet-like springs are set every
        // engine step below); turning the Bullet switch off puts the usual springs back.
        let bullet_springs = cfg.engine.bullet.springs;
        if !bullet_springs && ((cfg.spring_mul - self.applied_spring_mul).abs() > 1e-5 || self.applied_bullet_springs) {
            let was_bullet = self.applied_bullet_springs;
            for (jh, _, _, _, _, springs) in &self.joint_info {
                if let Some(j) = self.joints.get_mut(*jh, true) {
                    for k in 0..6 {
                        if springs[k] > 0.0 {
                            if was_bullet {
                                j.data.set_motor_model(SPRING_AXES[k], MotorModel::AccelerationBased);
                                j.data.set_motor_max_force(SPRING_AXES[k], Real::MAX);
                            }
                            j.data.set_motor(SPRING_AXES[k], 0.0, 0.0, springs[k] * cfg.spring_mul.max(0.0), 0.1);
                        }
                    }
                }
            }
            self.applied_spring_mul = cfg.spring_mul;
        }
        self.applied_bullet_springs = bullet_springs;
        let fixed = cfg.fixed_step > 0.0;
        let starts: Vec<Pose> = if fixed { targets.iter().map(|(h, _)| *self.bodies[*h].position()).collect() } else { Vec::new() };
        if !fixed {
            for (h, target) in &targets {
                self.bodies[*h].set_next_kinematic_position(*target);
            }
        }
        // Wind (with gusts) and air drag on simulated parts.
        let wind = cfg.wind_vec();
        for i in 0..self.handles.len() {
            let Some(h) = self.handles[i] else { continue };
            if self.modes[i] == RigidMode::FollowBone || self.weld_root[i] != i {
                continue;
            }
            let b = &mut self.bodies[h];
            b.reset_forces(false);
            if wind.length_squared() > 0.0 {
                let fi = i as f32;
                let gust = 1.0 + cfg.wind_gusts * (0.6 * (time * 1.7 + fi * 0.37).sin() + 0.4 * (time * 0.53 + fi * 1.3).sin());
                let m = b.mass();
                b.add_force(rv(wind * gust.max(0.0) * m), true);
            }
            b.set_linear_damping(self.base_damping[i] * cfg.damping_mul + cfg.air_drag * 5.0);
            b.set_angular_damping(self.base_ang_damping[i] * cfg.damping_mul);
        }
        // Either split this frame's time into sub-steps, or advance in equal fixed steps
        // (carrying left-over time to the next frame) and move bone-following parts evenly.
        // `substeps` only applies to the first: a fixed step already is the step size (the
        // Physics window hides Sub-steps then). Splitting fixed steps further was tried on a
        // cape that never settles while paused (TakaneLui): 1/120 and 1/240 s didn't help.
        let n = if fixed {
            let h = cfg.fixed_step.clamp(1.0 / 960.0, 1.0 / 20.0);
            self.params.dt = h;
            self.accum += dt.clamp(0.0, 0.25);
            let mut n = (self.accum / h + 1e-4).floor() as u32;
            if n > 32 {
                n = 32;
                self.accum = n as f32 * h;
            }
            self.accum = (self.accum - n as f32 * h).max(0.0);
            n
        } else {
            let n = self.substeps.max(1);
            self.params.dt = (dt / n as f32).clamp(1.0 / 960.0, 1.0 / 30.0);
            n
        };
        let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            for k in 0..n {
                if cfg.engine.bullet.additional_damping {
                    self.bullet_damp_step(cfg.damping_mul);
                }
                if bullet_springs {
                    self.bullet_spring_step(cfg.spring_mul, cfg.engine.bullet.spring_motor_damping);
                }
                if fixed {
                    let t = (k + 1) as f32 / n as f32;
                    for ((hd, target), start) in targets.iter().zip(&starts) {
                        let pose = Pose::from_parts(start.translation.lerp(target.translation, t), start.rotation.slerp(target.rotation, t));
                        self.bodies[*hd].set_next_kinematic_position(pose);
                    }
                }
                self.pipeline.step(
                    rv(self.gravity),
                    &self.params,
                    &mut self.islands,
                    &mut self.broad,
                    &mut self.narrow,
                    &mut self.bodies,
                    &mut self.colliders,
                    &mut self.joints,
                    &mut self.multibody,
                    &mut self.soft,
                    &mut self.ccd,
                    &(),
                    &(),
                );
            }
        }));
        if ok.is_err() {
            self.failed = true;
            return;
        }
        self.hold_joints();
        // Blow-up guard. Each simulated part is compared with where its bone would hold it.
        // A part that wandered past the limit on its own (a loose earring, an odd ribbon) is
        // quietly put back; when many parts fly off at once, or numbers break, the whole model
        // is put back on its bones and the blow-up is counted (the Physics window offers Undo).
        let mut ratios: Vec<f32> = Vec::new();
        let mut far = 0usize;
        let mut broken = false;
        let mut worst_i = 0;
        let mut worst = 0.0f32;
        for i in 0..self.handles.len() {
            let Some(h) = self.handles[i] else { continue };
            if self.modes[i] == RigidMode::FollowBone || self.bones[i] < 0 {
                continue;
            }
            let target = (skel.states[self.bones[i] as usize].global * self.offsets[i]).w_axis.truncate();
            let d = ((from_pose(self.bodies[h].position()) * self.locals[i]).w_axis.truncate() - target).length();
            if !d.is_finite() {
                broken = true;
                continue;
            }
            if d > worst {
                worst = d;
                worst_i = i;
            }
            if d > self.guard_dist {
                far += 1;
                // Put this one part back.
                let bg = skel.states[self.bones[i] as usize].global;
                let body = &mut self.bodies[h];
                body.set_position(to_pose(&(bg * self.offsets[i] * self.inv_locals[i])), true);
                body.set_linvel(RVec3::ZERO, true);
                body.set_angvel(RVec3::ZERO, true);
            }
            if self.jointed[i] {
                ratios.push(d / self.guard_dist);
            }
        }
        self.worst_body = worst_i;
        // Score: the 95th percentile, so one or two odd parts don't decide it.
        ratios.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        self.last_score = ratios.get(((ratios.len() as f32 * 0.95) as usize).min(ratios.len().saturating_sub(1))).copied().unwrap_or(0.0);
        let many = (ratios.len() / 10).max(3);
        if broken || far >= many {
            self.reset(skel);
            self.blowups += 1;
            return;
        }
        // Keep things from flying off: cap how fast simulated parts may move.
        for i in 0..self.handles.len() {
            let Some(h) = self.handles[i] else { continue };
            if self.modes[i] == RigidMode::FollowBone || self.weld_root[i] != i {
                continue;
            }
            let b = &mut self.bodies[h];
            let v = b.linvel();
            if v.length() > cfg.max_speed {
                b.set_linvel(v.normalize() * cfg.max_speed, false);
            }
            let w = b.angvel();
            if w.length() > 60.0 {
                b.set_angvel(w.normalize() * 60.0, false);
            }
            if !b.translation().is_finite() {
                b.set_linvel(RVec3::ZERO, false);
            }
        }
        // Write simulated transforms back to bones, parents first. "Physics + bone position"
        // parts take their rotation from the simulation but keep their place relative to their
        // parent bone (which may itself have just been moved by physics).
        let before: Vec<Mat4> = skel.states.iter().map(|s| s.global).collect();
        for k in 0..self.order.len() {
            let i = self.order[k];
            let Some(h) = self.handles[i] else { continue };
            if self.modes[i] == RigidMode::FollowBone || self.bones[i] < 0 {
                continue;
            }
            let bi = self.bones[i] as usize;
            let body = from_pose(self.bodies[h].position()) * self.locals[i];
            let mut g = body * self.inv_offsets[i];
            if self.modes[i] == RigidMode::PhysicsWithBonePosition {
                let par = self.bone_parent[i];
                g.w_axis = if par >= 0 && (par as usize) < before.len() {
                    let par = par as usize;
                    let local = before[par].inverse().transform_point3(before[bi].w_axis.truncate());
                    skel.states[par].global.transform_point3(local).extend(1.0)
                } else {
                    before[bi].w_axis
                };
            }
            if !g.is_finite() {
                continue;
            }
            skel.states[bi].global = g;
            skel.states[bi].physics_driven = true;
        }
        self.check_chains(skel);
    }

    /// Put the engine settings in place: solver numbers every step (cheap), colliders, joints
    /// and bodies only when they changed.
    fn apply_engine(&mut self, e: &EngineCfg) {
        let p = &mut self.params;
        p.num_solver_iterations = e.num_solver_iterations.clamp(1, 64) as usize;
        p.num_internal_pgs_iterations = e.num_internal_pgs_iterations.clamp(1, 64) as usize;
        p.num_internal_stabilization_iterations = e.num_internal_stabilization_iterations.clamp(0, 64) as usize;
        p.contact_softness = SpringCoefficients { natural_frequency: e.contact_natural_frequency.max(0.01), damping_ratio: e.contact_damping_ratio.max(0.0) };
        p.length_unit = e.length_unit.max(1e-3);
        p.normalized_prediction_distance = e.normalized_prediction_distance.max(0.0);
        p.normalized_allowed_linear_error = e.normalized_allowed_linear_error.max(0.0);
        p.normalized_max_corrective_velocity = e.normalized_max_corrective_velocity.max(0.0);
        p.warmstart_coefficient = e.warmstart_coefficient.clamp(0.0, 1.0);
        if self.applied_engine == *e {
            return;
        }
        let was = std::mem::replace(&mut self.applied_engine, e.clone());
        let locked_soft_changed = was.locked_joint_natural_frequency != e.locked_joint_natural_frequency
            || was.locked_joint_damping_ratio != e.locked_joint_damping_ratio
            || was.locked_joint_softness_scope != e.locked_joint_softness_scope;
        if was.joint_natural_frequency != e.joint_natural_frequency || was.joint_damping_ratio != e.joint_damping_ratio || locked_soft_changed {
            let soft = SpringCoefficients { natural_frequency: e.joint_natural_frequency.max(0.01), damping_ratio: e.joint_damping_ratio.max(0.0) };
            let locked_soft = (e.locked_joint_natural_frequency > 0.0).then(|| SpringCoefficients { natural_frequency: e.locked_joint_natural_frequency, damping_ratio: e.locked_joint_damping_ratio.max(0.0) });
            self.softened_joints = 0;
            for (k, (jh, ..)) in self.joint_info.iter().enumerate() {
                let reached = locked_soft.is_some() && (e.locked_joint_softness_scope == SoftnessScope::All || self.joint_locked[k]);
                if let Some(j) = self.joints.get_mut(*jh, true) {
                    let _ = j.data.set_softness(if reached { locked_soft.unwrap() } else { soft });
                }
                self.softened_joints += reached as usize;
            }
        }
        if was.locked_extra_iterations != e.locked_extra_iterations {
            let extra = e.locked_extra_iterations.min(32) as usize;
            for (k, &(_, _, a, b, ..)) in self.joint_info.iter().enumerate() {
                if !self.joint_locked[k] {
                    continue;
                }
                for i in [a, b] {
                    if let (Some(h), false) = (self.handles[i], self.modes[i] == RigidMode::FollowBone) {
                        self.bodies[h].set_additional_solver_iterations(extra);
                    }
                }
            }
        }
        if was.contact_skin != e.contact_skin || was.min_box_thickness != e.min_box_thickness {
            for (i, &ch) in self.collider_of.iter().enumerate() {
                if let Some(c) = self.colliders.get_mut(ch) {
                    c.set_contact_skin(e.contact_skin.max(0.0));
                    if was.min_box_thickness != e.min_box_thickness {
                        let (shape, size) = self.shape_src[i];
                        c.set_shape(part_shape(shape, size, e.min_box_thickness));
                    }
                }
            }
        }
        if was.bullet.friction_combine != e.bullet.friction_combine {
            // Bullet (btManifoldResult) multiplies the two parts' friction and bounce; Rapier
            // averages them unless a collider asks for another rule.
            let rule = if e.bullet.friction_combine { CoefficientCombineRule::Multiply } else { CoefficientCombineRule::Average };
            for &ch in &self.collider_of {
                if let Some(c) = self.colliders.get_mut(ch) {
                    c.set_friction_combine_rule(rule);
                    c.set_restitution_combine_rule(rule);
                }
            }
        }
        if was.ccd != e.ccd {
            for i in 0..self.handles.len() {
                if let (Some(h), false) = (self.handles[i], self.modes[i] == RigidMode::FollowBone) {
                    self.bodies[h].enable_ccd(e.ccd);
                }
            }
        }
    }

    /// Bullet's additional damping on every simulated engine body, before one engine step.
    /// The model's damping numbers follow the Damping × multiplier, like the regular damping.
    fn bullet_damp_step(&mut self, damping_mul: f32) {
        for i in 0..self.handles.len() {
            let Some(h) = self.handles[i] else { continue };
            if self.modes[i] == RigidMode::FollowBone || self.weld_root[i] != i {
                continue;
            }
            let (ld, ad) = self.model_damping[i];
            let b = &mut self.bodies[h];
            let (v, w) = bullet_extra_damping(gv(b.linvel()), gv(b.angvel()), ld * damping_mul.max(0.0), ad * damping_mul.max(0.0));
            if v != gv(b.linvel()) {
                b.set_linvel(rv(v), false);
            }
            if w != gv(b.angvel()) {
                b.set_angvel(rv(w), false);
            }
        }
    }

    /// Bullet-like joint springs before one engine step: each spring axis gets a motor whose
    /// speed target and largest force come from how far the joint is from its rest pose now.
    /// Like Bullet, an axis that is past its limit gets no spring push this step.
    fn bullet_spring_step(&mut self, spring_mul: f32, motor_damping: f32) {
        let dt = self.params.dt;
        let mul = spring_mul.max(0.0);
        let damping = if motor_damping.is_finite() && motor_damping > 0.0 { motor_damping } else { BULLET_SPRING_MOTOR_DAMPING };
        for (jh, _, _, _, _, springs) in &self.joint_info {
            if springs.iter().all(|&s| s <= 0.0) {
                continue;
            }
            let Some(j) = self.joints.get(*jh) else { continue };
            let (Some(b1), Some(b2)) = (self.bodies.get(j.body1()), self.bodies.get(j.body2())) else { continue };
            let f1 = *b1.position() * j.data.local_frame1;
            let f2 = *b2.position() * j.data.local_frame2;
            let inv1 = f1.rotation.inverse();
            let lin = gv(inv1 * (f2.translation - f1.translation));
            let ang = bullet_joint_angles(gq(inv1 * f2.rotation));
            let Some(j) = self.joints.get_mut(*jh, true) else { continue };
            for k in 0..6 {
                if springs[k] <= 0.0 {
                    continue;
                }
                let axis = SPRING_AXES[k];
                let delta = if k < 3 { lin[k] } else { ang[k - 3] };
                let past_limit = j.data.limits(axis).is_some_and(|l| delta < l.min || delta > l.max);
                let (target_vel, max_force) = bullet_spring_motor(springs[k] * mul, delta, dt);
                j.data.set_motor_model(axis, MotorModel::ForceBased);
                j.data.set_motor(axis, 0.0, target_vel, 0.0, damping);
                j.data.set_motor_max_force(axis, if past_limit { 0.0 } else { max_force });
            }
        }
    }

    /// A simulated part's position, speed and energy (None for parts that follow bones).
    pub fn body_motion(&self, i: usize) -> Option<BodyMotion> {
        if self.modes.get(i) == Some(&RigidMode::FollowBone) {
            return None;
        }
        let b = &self.bodies[(*self.handles.get(i)?)?];
        let pos = (from_pose(b.position()) * self.locals[i]).w_axis.truncate();
        Some(BodyMotion { pos, vel: gv(b.linvel()), angvel: gv(b.angvel()), energy: b.kinetic_energy() * self.mass_share[i] })
    }

    /// Pairs of parts touching right now (with an active contact).
    pub fn contacts(&self) -> Vec<BodyContact> {
        let body_of: std::collections::HashMap<ColliderHandle, usize> = self.collider_of.iter().enumerate().map(|(i, &c)| (c, i)).collect();
        let mut v = Vec::new();
        for pair in self.narrow.contact_pairs() {
            if !pair.has_any_active_contact() {
                continue;
            }
            let (Some(&a), Some(&b)) = (body_of.get(&pair.collider1), body_of.get(&pair.collider2)) else { continue };
            let depth = pair.find_deepest_contact().map(|(_, c)| (-c.dist).max(0.0)).unwrap_or(0.0);
            v.push(BodyContact { a, b, depth, impulse: pair.total_impulse_magnitude() });
        }
        v
    }

    /// Second blow-up check, on the chains themselves: links pulled far from their parent
    /// (torn) or turned more than 150° from their rest direction (a skirt or hair chain flipped
    /// inside out and stuck). If it lasts (10 steps torn / 30 steps flipped), everything is put
    /// back on its bones and counted as a blow-up. Parts the physics drift check misses, such
    /// as a whole skirt flipping, are caught here.
    /// Parts hanging from the hips (skirts, coat tails).
    pub fn hip_parts(&self) -> usize {
        self.chain_anchor.iter().filter(|c| c.3).count()
    }

    fn check_chains(&mut self, skel: &mut Skeleton) {
        let (mut torn, mut flipped, mut links) = (0usize, 0usize, 0usize);
        for c in self.chain_rest.iter().flatten() {
            let (b, par, rest) = *c;
            let local = skel.states[par].global.inverse().transform_point3(skel.states[b].global.w_axis.truncate());
            if !local.is_finite() {
                torn += 1;
                continue;
            }
            links += 1;
            let rl = rest.length();
            if local.length() - rl > (rl * 2.0).max(2.0) {
                torn += 1;
            } else if local.normalize_or_zero().dot(rest / rl) < -0.866 {
                flipped += 1;
            }
        }
        // Flips. (1) A skirt over the hip: for each group of parts hanging from the hips, the
        // lower half (the hem) is averaged; a hem higher than the hip bone means the skirt has
        // flipped up. Averaging the hem means one loose piece can't trigger it. (2) Parts on
        // any anchor turned right round (more than 150 degrees).
        let mut max_deg = 0.0f32;
        let mut turned = Vec::new();
        let mut groups: std::collections::BTreeMap<usize, Vec<(usize, f32, f32)>> = Default::default();
        for &(b, anc, rest, hip) in &self.chain_anchor {
            let local = skel.states[anc].global.inverse().transform_point3(skel.states[b].global.w_axis.truncate());
            if !local.is_finite() || local.length_squared() < 1e-8 {
                continue;
            }
            let deg = local.normalize().dot(rest.normalize()).clamp(-1.0, 1.0).acos().to_degrees();
            max_deg = max_deg.max(deg);
            if deg > FLIP_DEG {
                turned.push(b);
            }
            if hip && rest.y < -0.5 {
                let dy = skel.states[b].global.w_axis.y - skel.states[anc].global.w_axis.y;
                groups.entry(anc).or_default().push((b, rest.y, dy));
            }
        }
        // How far each hem has lifted: 0 = hanging as at rest, 1 = up at the hip bone.
        let mut hem_flipped: Vec<usize> = Vec::new();
        let mut lift_max = 0.0f32;
        for g in groups.values_mut() {
            if g.len() < 6 {
                continue;
            }
            g.sort_by(|x, y| x.1.partial_cmp(&y.1).unwrap_or(std::cmp::Ordering::Equal));
            let hem = &g[..(g.len() / 2).max(3)];
            let rest_avg = hem.iter().map(|h| h.1).sum::<f32>() / hem.len() as f32;
            let now_avg = hem.iter().map(|h| h.2).sum::<f32>() / hem.len() as f32;
            if rest_avg > -0.5 {
                continue;
            }
            let lift = 1.0 - now_avg / rest_avg;
            lift_max = lift_max.max(lift);
            if lift > HEM_LIFT {
                hem_flipped.extend(hem.iter().filter(|h| h.2 > h.1 * (1.0 - HEM_LIFT)).map(|h| h.0));
            }
        }
        self.hem_height = lift_max;
        self.max_flip_deg = max_deg;
        let need_turned = (self.chain_anchor.len() / 10).max(3);
        let flipping = !hem_flipped.is_empty() || turned.len() >= need_turned;
        self.flipped_bones = if !hem_flipped.is_empty() { hem_flipped } else if flipping { turned } else { Vec::new() };
        self.torn = torn;
        // Links flipped against their neighbour count too when several are (a chain folded).
        self.flipped = self.flipped_bones.len().max(if flipped >= (links / 20).max(2) { flipped } else { 0 });
        let need = (links / 20).max(2);
        self.tear_run = if torn >= need { self.tear_run + 1 } else { 0 };
        // The timer fades rather than restarting, so a skirt that stays up but wobbles adds up.
        self.flip_run = if flipping { self.flip_run + 1 } else { self.flip_run.saturating_sub(2) };
        // Torn chains are a blow-up: put everything back on its bones.
        if self.tear_run >= 10 {
            self.tear_run = 0;
            self.flip_run = 0;
            self.reset(skel);
            self.blowups += 1;
        }
        // A flip held for half a second is reported once (the Physics window shows it).
        if self.flip_run >= 30 && !self.flip_reported {
            self.flip_events += 1;
            self.last_flip = self.flipped_bones.clone();
            self.flip_reported = true;
        }
        if self.flip_run == 0 {
            self.flip_reported = false;
        }
    }

    /// The engine solves joints approximately, so in long chains (twin tails, ribbons) small
    /// errors add up and the tip drifts away from its root during fast moves. Pull every
    /// linked piece back so its joint point meets its parent's again, root first.
    fn hold_joints(&mut self) {
        for k in 0..self.chain.len() {
            let (p, c, lp, lc) = self.chain[k];
            let (Some(hp), Some(hc)) = (self.handles[p], self.handles[c]) else { continue };
            let wp = from_pose(self.bodies[hp].position());
            let target = wp.transform_point3(lp);
            let body = &mut self.bodies[hc];
            let mut pose = *body.position();
            let cur = from_pose(&pose).transform_point3(lc);
            let d = target - cur;
            // Small errors are the engine's normal give; only step in when a piece has really
            // drifted (tested on 20+ community models: 0.3 units keeps every chain together
            // without fighting skirts and helper-link rigs).
            if !d.is_finite() || d.length() < self.applied_engine.hold_joint_distance.max(0.0) {
                continue;
            }
            pose.translation += rv(d);
            body.set_position(pose, false);
            if let Some(n) = self.hold_counts.get_mut(c) {
                *n += 1;
            }
        }
    }

    /// Debug shapes for the viewport: (world transform, shape, size, dynamic).
    pub fn debug_shapes(&self, m: &ModelData) -> Vec<(usize, Mat4, Shape, Vec3, RigidMode)> {
        let mut v = Vec::new();
        for (i, rb) in m.rigid_bodies.iter().enumerate() {
            if let Some(Some(h)) = self.handles.get(i) {
                v.push((i, from_pose(self.bodies[*h].position()) * self.locals[i], rb.shape, rb.size, rb.mode));
            }
        }
        v
    }

    /// Joints for the view: (model joint index, joint point, centre of body A, centre of body B).
    pub fn debug_joints(&self) -> Vec<(usize, Vec3, Vec3, Vec3)> {
        let centre = |i: usize| Some((from_pose(self.bodies[self.handles[i]?].position()) * self.locals[i]).w_axis.truncate());
        let mut v: Vec<_> = self
            .joint_info
            .iter()
            .filter_map(|(_, ji, a, b, la, _)| {
                let pa = from_pose(self.bodies[self.handles[*a]?].position());
                Some((*ji, pa.transform_point3(*la), centre(*a)?, centre(*b)?))
            })
            .collect();
        for &(ji, a, b, at) in &self.weld_joints {
            let Some(h) = self.handles[a] else { continue };
            let Some((ca, cb)) = centre(a).zip(centre(b)) else { continue };
            v.push((ji, from_pose(self.bodies[h].position()).transform_point3(at), ca, cb));
        }
        v
    }
}

/// Quick stability test of a model's physics: hold the current pose, simulate two seconds,
/// and report the worst drift as a share of the blow-up limit (1.0 = it would fly off), plus
/// whether it blew up or failed.
pub fn stability_test(m: &ModelData, skel: &Skeleton, cfg: &PhysicsCfg, substeps: u32) -> (f32, bool) {
    let Some(mut ph) = Physics::new(m, skel) else { return (0.0, false) };
    ph.substeps = substeps;
    let mut sk = skel.clone();
    ph.reset(&sk);
    let mut worst = 0.0f32;
    for k in 0..120 {
        let base = skel.clone();
        sk.states.clone_from(&base.states);
        ph.step(&mut sk, 1.0 / 60.0, cfg, k as f32 / 60.0);
        if ph.failed {
            return (f32::INFINITY, true);
        }
        worst = worst.max(ph.last_score);
        if std::env::var_os("HST_STAB").is_some() && (k % 30 == 0 || ph.blowups > 0) {
            eprintln!("step {k}: score {:.2}, furthest part #{}", ph.last_score, ph.worst_body);
        }
        if ph.blowups > 0 {
            return (worst.max(1.0), true);
        }
    }
    (worst, false)
}

#[cfg(test)]
mod lock_tests {
    use super::*;

    fn joint(lin_y: f32, ang_x_deg: f32) -> crate::model::Joint {
        crate::model::Joint {
            name: "j".into(),
            a: 0,
            b: 1,
            position: Vec3::ZERO,
            rotation: Vec3::ZERO,
            lin_min: Vec3::ZERO,
            lin_max: Vec3::new(0.0, lin_y, 0.0),
            ang_min: Vec3::ZERO,
            ang_max: Vec3::new(ang_x_deg.to_radians(), 0.0, 0.0),
            spring_lin: Vec3::ZERO,
            spring_ang: Vec3::ZERO,
        }
    }

    #[test]
    fn a_joint_that_may_slide_only_a_hair_is_held_firmly_instead() {
        // If this fails, tiny sliding ranges (like Amiya's ribbon, 0..0.005) are back to being
        // soft limits, which Rapier 0.36 lets fall behind on fast moves so the ribbon tears.
        let m = locked_axes(&joint(0.005, 45.0));
        assert!(m.contains(JointAxesMask::LIN_X | JointAxesMask::LIN_Y | JointAxesMask::LIN_Z));
        // a real sliding range stays free to slide, and a real turning range to turn
        let m = locked_axes(&joint(0.2, 45.0));
        assert!(!m.contains(JointAxesMask::LIN_Y) && !m.contains(JointAxesMask::ANG_X));
    }

    /// A part that follows its bone, with a two-part arm hanging off it sideways: the first
    /// joint turns freely, the second is welded (every axis locked).
    fn welded_arm() -> ModelData {
        use crate::model::{Bone, RigidBody};
        let mut d = ModelData { name: "Arm".into(), ..Default::default() };
        d.bones.push(Bone::new("base", Vec3::new(0.0, 10.0, 0.0), -1));
        d.bones.push(Bone::new("upper", Vec3::new(2.0, 10.0, 0.0), 0));
        d.bones.push(Bone::new("lower", Vec3::new(4.0, 10.0, 0.0), 1));
        let body = |name: &str, bone: i32, x: f32, mode| RigidBody {
            name: name.into(),
            bone,
            group: 0,
            mask: 0,
            shape: Shape::Sphere,
            size: Vec3::new(0.5, 0.0, 0.0),
            position: Vec3::new(x, 10.0, 0.0),
            rotation: Vec3::ZERO,
            mass: 1.0,
            linear_damping: 0.1,
            angular_damping: 0.1,
            restitution: 0.0,
            friction: 0.5,
            mode,
        };
        d.rigid_bodies.push(body("base", 0, 0.0, RigidMode::FollowBone));
        d.rigid_bodies.push(body("upper", 1, 2.0, RigidMode::Physics));
        d.rigid_bodies.push(body("lower", 2, 4.0, RigidMode::Physics));
        let mut hinge = joint(0.0, 0.0);
        hinge.lin_max = Vec3::ZERO;
        hinge.position = Vec3::new(1.0, 10.0, 0.0);
        hinge.ang_min = Vec3::splat(-3.0);
        hinge.ang_max = Vec3::splat(3.0);
        let mut weld = joint(0.0, 0.0);
        weld.lin_max = Vec3::ZERO;
        weld.position = Vec3::new(3.0, 10.0, 0.0);
        (weld.a, weld.b) = (1, 2);
        d.joints = vec![hinge, weld];
        d
    }

    /// The "Rigid (classic)" engine settings with only the weld rule changed (no locked
    /// softness, no extra passes), so each test changes one thing at a time.
    fn weld(w: WeldLocked) -> EngineCfg {
        let mut e = EngineCfg::default();
        LockedJoints::Rigid.apply(&mut e);
        e.weld_locked_joints = w;
        e
    }

    #[test]
    fn with_welding_off_every_model_joint_is_an_engine_joint() {
        // If this fails, weld_locked_joints "none" still merges parts (so it can't be compared
        // with welding), drops a joint, or the simulation breaks without any welded group.
        let d = welded_arm();
        let mut skel = Skeleton::new(&d);
        let mut ph = Physics::new_cfg(&d, &skel, &weld(WeldLocked::None)).unwrap();
        assert_eq!(ph.bodies.len(), 3, "every part is its own engine body");
        assert_eq!(ph.joint_info.len(), 2, "one engine joint per model joint");
        assert!(ph.weld_joints.is_empty() && ph.weld_root == vec![0, 1, 2], "no welded groups");
        assert_eq!(ph.joint_locked, vec![false, true], "the weld joint stays locked on every axis");
        let cfg = PhysicsCfg { engine: weld(WeldLocked::None), ..Default::default() };
        for k in 0..120 {
            ph.step(&mut skel, 1.0 / 60.0, &cfg, k as f32 / 60.0);
        }
        let (u, l) = (ph.body_motion(1).unwrap().pos, ph.body_motion(2).unwrap().pos);
        assert!(u.is_finite() && l.is_finite());
        assert!(((l - u).length() - 2.0).abs() < 0.05, "the locked joint still holds the arm together: {}", (l - u).length());
        assert_eq!(ph.weld_mode(), WeldLocked::None);
    }

    #[test]
    fn no_body_contact_welds_only_parts_that_cannot_touch_the_body() {
        // If this fails, "no_body_contact" either counts the part a chain hangs from (joints turn
        // that contact off, so every chain would stay unwelded, the same as "none") or ignores a
        // body part the chain really can touch.
        let mut d = welded_arm();
        for rb in &mut d.rigid_bodies {
            (rb.group, rb.mask) = (0, 1);
        }
        // the lower part may touch the base, which it isn't joined to: no weld
        assert_eq!(welded_groups_for(&d, WeldLocked::NoBodyContact), vec![0, 1, 2]);
        d.rigid_bodies[2].mask = 0;
        // now only the upper part touches the base, and it is joined to it directly
        assert_eq!(welded_groups_for(&d, WeldLocked::NoBodyContact), vec![0, 1, 1]);
        // a chest that follows a bone, not joined, and in reach of the collision groups
        let mut chest = d.rigid_bodies[0].clone();
        chest.name = "chest".into();
        d.rigid_bodies.push(chest);
        assert_eq!(welded_groups_for(&d, WeldLocked::NoBodyContact), vec![0, 1, 2, 3]);
        // …unless its group is not in their mask
        d.rigid_bodies[3].group = 5;
        assert_eq!(welded_groups_for(&d, WeldLocked::NoBodyContact), vec![0, 1, 1, 3]);
        assert_eq!(welded_groups_for(&d, WeldLocked::All), welded_groups(&d));
    }

    #[test]
    fn locked_softness_reaches_only_fully_locked_joints_and_survives_a_joint_softness_change() {
        // If this fails, locked_joint_softness also softens joints that may move, misses a
        // locked joint, or is overwritten when the engine-wide joint softness changes.
        let d = welded_arm();
        let mut skel = Skeleton::new(&d);
        let mut e = weld(WeldLocked::None);
        let mut ph = Physics::new_cfg(&d, &skel, &e).unwrap();
        let soft = |ph: &Physics, k: usize| {
            let s = ph.joints.get(ph.joint_info[k].0).unwrap().data.softness;
            (s.natural_frequency, s.damping_ratio)
        };
        let usual = (EngineCfg::default().joint_natural_frequency, EngineCfg::default().joint_damping_ratio);
        let mut step = |ph: &mut Physics, e: &EngineCfg| ph.step(&mut skel, 1.0 / 60.0, &PhysicsCfg { engine: e.clone(), ..Default::default() }, 0.0);
        e.locked_joint_natural_frequency = 120.0;
        e.locked_joint_damping_ratio = 5.0;
        step(&mut ph, &e);
        assert_eq!(soft(&ph, 1), (120.0, 5.0), "the locked joint is softened");
        assert_eq!(soft(&ph, 0), usual, "the turning joint is not");
        assert_eq!(ph.build_info()["locked_softness_reaches"], serde_json::json!(1));
        e.joint_natural_frequency = 500.0;
        step(&mut ph, &e);
        assert_eq!(soft(&ph, 1), (120.0, 5.0), "a new engine-wide joint softness leaves it alone");
        assert_eq!(soft(&ph, 0).0, 500.0, "and reaches the other joint");
        e.locked_joint_softness_scope = SoftnessScope::All;
        step(&mut ph, &e);
        assert_eq!((soft(&ph, 0), soft(&ph, 1)), ((120.0, 5.0), (120.0, 5.0)), "scope all: every joint");
        e.locked_joint_natural_frequency = 0.0;
        step(&mut ph, &e);
        assert_eq!((soft(&ph, 0).0, soft(&ph, 1).0), (500.0, 500.0), "none: back to the engine-wide softness");
        assert_eq!(ph.build_info()["locked_softness_reaches"], serde_json::json!(0));
    }

    #[test]
    fn a_simulation_built_with_the_defaults_really_uses_flexible_locked_joints() {
        // If this fails, a model loaded with the default settings (Flexible) keeps its locked
        // joints stiff and without extra passes: the build counted the default as already in
        // place, so the first step never applied the locked softness. Every new scene would
        // then behave like neither Flexible nor Rigid.
        let d = welded_arm();
        let mut skel = Skeleton::new(&d);
        let mut ph = Physics::new(&d, &skel).unwrap();
        assert_eq!(ph.weld_mode(), WeldLocked::None, "nothing welded");
        ph.step(&mut skel, 1.0 / 60.0, &PhysicsCfg::default(), 0.0);
        let s = ph.joints.get(ph.joint_info[1].0).unwrap().data.softness;
        assert_eq!((s.natural_frequency, s.damping_ratio), FLEXIBLE_LOCKED_SOFTNESS, "the locked joint is softened");
        let extra = |i: usize| ph.bodies[ph.handles[i].unwrap()].additional_solver_iterations();
        assert_eq!((extra(1), extra(2)), (4, 4), "its parts get the extra passes");
        assert_eq!(ph.build_info()["locked_softness_reaches"], serde_json::json!(1));
    }

    #[test]
    fn extra_iterations_reach_the_parts_on_locked_joints_only() {
        // If this fails, locked_extra_iterations doesn't reach the parts joined by fully locked
        // joints (or also slows down parts that follow bones).
        let d = welded_arm();
        let mut skel = Skeleton::new(&d);
        let mut e = weld(WeldLocked::None);
        e.locked_extra_iterations = 4;
        let mut ph = Physics::new_cfg(&d, &skel, &e).unwrap();
        ph.step(&mut skel, 1.0 / 60.0, &PhysicsCfg { engine: e.clone(), ..Default::default() }, 0.0);
        let extra = |ph: &Physics, i: usize| ph.bodies[ph.handles[i].unwrap()].additional_solver_iterations();
        assert_eq!((extra(&ph, 0), extra(&ph, 1), extra(&ph, 2)), (0, 4, 4));
        e.locked_extra_iterations = 0;
        ph.step(&mut skel, 1.0 / 60.0, &PhysicsCfg { engine: e, ..Default::default() }, 0.0);
        assert_eq!((extra(&ph, 1), extra(&ph, 2)), (0, 0), "and go away again");
    }

    #[test]
    fn welded_parts_become_one_body_but_parts_that_follow_bones_or_turn_stay_apart() {
        // If this fails, a fully locked joint no longer merges its two simulated parts into
        // one engine body (RacingMiku's welded hair strand stretches again), or parts that
        // follow a bone or may turn got merged by mistake.
        let d = welded_arm();
        assert_eq!(welded_groups(&d), vec![0, 1, 1]);
        let ph = Physics::new_cfg(&d, &Skeleton::new(&d), &weld(WeldLocked::All)).unwrap();
        assert_eq!(ph.body_count(), 3, "every model part is still reported");
        assert_eq!(ph.bodies.len(), 2, "upper and lower share one engine body");
        assert_eq!(ph.debug_joints().len(), 2, "the welded joint still shows in the view");
    }

    #[test]
    fn a_welded_arm_swings_down_without_stretching() {
        // If this fails, bones on a welded group aren't placed from the shared body (the
        // lower bone drifts from the upper one), or the group doesn't simulate at all.
        let d = welded_arm();
        let mut skel = Skeleton::new(&d);
        let mut ph = Physics::new_cfg(&d, &skel, &weld(WeldLocked::All)).unwrap();
        let cfg = PhysicsCfg { engine: weld(WeldLocked::All), ..Default::default() };
        for k in 0..120 {
            ph.step(&mut skel, 1.0 / 60.0, &cfg, k as f32 / 60.0);
            let gap = (skel.global_pos(2) - skel.global_pos(1)).length();
            assert!((gap - 2.0).abs() < 1e-3, "step {k}: upper-lower gap {gap}");
        }
        assert!(skel.global_pos(2).y < 8.0, "the arm swung down: {:?}", skel.global_pos(2));
        let e: Vec<f32> = (1..3).map(|i| ph.body_motion(i).unwrap().energy).collect();
        assert!((e[0] - e[1]).abs() < 1e-3 * e[0].max(1.0), "energy split by mass: {e:?}");
    }
}

#[cfg(test)]
mod bullet_tests {
    use super::*;

    /// One free ball (no joints) that simulates, floating with gravity off.
    fn lone_ball() -> ModelData {
        use crate::model::{Bone, RigidBody};
        let mut d = ModelData { name: "Ball".into(), ..Default::default() };
        d.bones.push(Bone::new("ball", Vec3::new(0.0, 10.0, 0.0), -1));
        d.rigid_bodies.push(RigidBody {
            name: "ball".into(),
            bone: 0,
            group: 0,
            mask: 0,
            shape: Shape::Sphere,
            size: Vec3::new(0.5, 0.0, 0.0),
            position: Vec3::new(0.0, 10.0, 0.0),
            rotation: Vec3::ZERO,
            mass: 1.0,
            linear_damping: 0.5,
            angular_damping: 0.5,
            restitution: 0.0,
            friction: 0.5,
            mode: RigidMode::Physics,
        });
        d
    }

    #[test]
    fn bullet_extra_damping_stops_still_parts_and_shaves_slow_ones_like_bullet() {
        // If this fails, the Bullet-like extra damping no longer matches btRigidBody::applyDamping
        // (threshold 0.01 on squared speeds, keep 0.005, shave 0.005 below the part's damping).
        let (v, w) = bullet_extra_damping(Vec3::new(0.05, 0.0, 0.0), Vec3::new(0.0, 0.05, 0.0), 0.5, 0.5);
        assert!(v.length() < 1e-6 && w.length() < 1e-6, "an almost still part stops: {v:?} {w:?}");
        let (v, w) = bullet_extra_damping(Vec3::new(0.3, 0.0, 0.0), Vec3::new(0.0, 0.0, 0.2), 0.5, 0.1);
        assert!((v.x - 0.295).abs() < 1e-6, "slower than its damping (0.5): loses 0.005, got {v:?}");
        assert!((w.z - 0.2).abs() < 1e-6, "turning faster than its damping (0.1): untouched, got {w:?}");
        let (v, _) = bullet_extra_damping(Vec3::new(3.0, 0.0, 0.0), Vec3::ZERO, 0.99, 0.99);
        assert_eq!(v, Vec3::new(3.0, 0.0, 0.0), "fast parts are left alone");
        let (v, _) = bullet_extra_damping(Vec3::new(0.004, 0.0, 0.0), Vec3::new(0.0, 0.5, 0.0), 0.5, 0.0);
        assert_eq!(v, Vec3::ZERO, "slower than one shave: stops");
    }

    #[test]
    fn the_bullet_extra_damping_switch_only_acts_when_on() {
        // If this fails, the "Bullet extra damping" experiment changes physics while switched off
        // (it must be off by default), or does nothing when switched on.
        let d = lone_ball();
        let drift = |on: bool| {
            let mut skel = Skeleton::new(&d);
            let mut ph = Physics::new(&d, &skel).unwrap();
            let mut cfg = PhysicsCfg { gravity: 0.0, ..Default::default() };
            cfg.engine.bullet.additional_damping = on;
            let h = ph.handles[0].unwrap();
            ph.bodies[h].set_linvel(rv(Vec3::new(0.08, 0.0, 0.0)), true);
            ph.step(&mut skel, 1.0 / 60.0, &cfg, 0.0);
            ph.body_motion(0).unwrap().vel.length()
        };
        assert!(!PhysicsCfg::default().engine.bullet.additional_damping, "off by default");
        assert!(drift(false) > 0.05, "off: the slow drift goes on ({})", drift(false));
        assert!(drift(true) < 1e-3, "on: the almost still ball stops ({})", drift(true));
    }
}

#[cfg(test)]
mod bullet_friction_tests {
    use super::*;

    #[test]
    fn bullet_friction_mixing_multiplies_friction_and_bounce_only_when_on() {
        // If this fails, the "Bullet friction mixing" experiment doesn't switch every part's
        // combine rule to multiply (Bullet's btManifoldResult rule), or doesn't switch back to
        // Rapier's average when turned off again.
        let d = crate::physics::bullet_tests_support::two_balls();
        let mut skel = Skeleton::new(&d);
        let mut ph = Physics::new(&d, &skel).unwrap();
        let rules = |ph: &Physics| ph.collider_of.iter().map(|&c| (ph.colliders[c].friction_combine_rule(), ph.colliders[c].restitution_combine_rule())).collect::<Vec<_>>();
        let mut cfg = PhysicsCfg::default();
        ph.step(&mut skel, 1.0 / 60.0, &cfg, 0.0);
        assert!(rules(&ph).iter().all(|r| *r == (CoefficientCombineRule::Average, CoefficientCombineRule::Average)), "off: Rapier's average");
        cfg.engine.bullet.friction_combine = true;
        ph.step(&mut skel, 1.0 / 60.0, &cfg, 1.0 / 60.0);
        assert!(rules(&ph).iter().all(|r| *r == (CoefficientCombineRule::Multiply, CoefficientCombineRule::Multiply)), "on: multiplied, live");
        let f = CoefficientCombineRule::combine(0.5, 0.4, CoefficientCombineRule::Multiply, CoefficientCombineRule::Multiply);
        assert!((f - 0.2).abs() < 1e-6, "0.5 × 0.4 = 0.2, got {f}");
        cfg.engine.bullet.friction_combine = false;
        ph.step(&mut skel, 1.0 / 60.0, &cfg, 2.0 / 60.0);
        assert!(rules(&ph).iter().all(|r| *r == (CoefficientCombineRule::Average, CoefficientCombineRule::Average)), "off again: back to average");
    }
}

#[cfg(test)]
pub(crate) mod bullet_tests_support {
    use super::*;

    /// A ball that follows its bone and a simulated ball hanging from it on a free joint.
    pub fn two_balls() -> ModelData {
        use crate::model::{Bone, Joint, RigidBody};
        let mut d = ModelData { name: "Balls".into(), ..Default::default() };
        d.bones.push(Bone::new("top", Vec3::new(0.0, 10.0, 0.0), -1));
        d.bones.push(Bone::new("hang", Vec3::new(0.0, 8.0, 0.0), 0));
        let body = |name: &str, bone: i32, y: f32, mode| RigidBody {
            name: name.into(),
            bone,
            group: 0,
            mask: 0,
            shape: Shape::Sphere,
            size: Vec3::new(0.5, 0.0, 0.0),
            position: Vec3::new(0.0, y, 0.0),
            rotation: Vec3::ZERO,
            mass: 1.0,
            linear_damping: 0.5,
            angular_damping: 0.5,
            restitution: 0.0,
            friction: 0.5,
            mode,
        };
        d.rigid_bodies.push(body("top", 0, 10.0, RigidMode::FollowBone));
        d.rigid_bodies.push(body("hang", 1, 8.0, RigidMode::Physics));
        d.joints.push(Joint {
            name: "j".into(),
            a: 0,
            b: 1,
            position: Vec3::new(0.0, 9.0, 0.0),
            rotation: Vec3::ZERO,
            lin_min: Vec3::ZERO,
            lin_max: Vec3::ZERO,
            ang_min: Vec3::splat(-1.0),
            ang_max: Vec3::splat(1.0),
            spring_lin: Vec3::ZERO,
            spring_ang: Vec3::ZERO,
        });
        d
    }
}

#[cfg(test)]
mod bullet_spring_tests {
    use super::*;

    /// `two_balls` with a turning spring on X (and a sliding one on Y), limits ±1 rad / ±1 unit.
    fn sprung(k: f32) -> ModelData {
        let mut d = crate::physics::bullet_tests_support::two_balls();
        d.joints[0].spring_ang = Vec3::new(k, 0.0, 0.0);
        d.joints[0].lin_min = Vec3::new(0.0, -1.0, 0.0);
        d.joints[0].lin_max = Vec3::new(0.0, 1.0, 0.0);
        d.joints[0].spring_lin = Vec3::new(0.0, k, 0.0);
        d
    }

    /// Motor settings of every spring axis, without the impulse the solver carried over.
    fn motors(ph: &Physics) -> Vec<(f32, f32, f32, f32, f32, MotorModel)> {
        let (jh, ..) = ph.joint_info[0];
        let j = ph.joints.get(jh).unwrap();
        SPRING_AXES.iter().filter_map(|&a| j.data.motor(a)).map(|m| (m.target_pos, m.target_vel, m.stiffness, m.damping, m.max_force, m.model)).collect()
    }

    #[test]
    fn bullet_joint_angles_match_bullets_euler_reading() {
        // If this fails, the angles the Bullet-like springs measure no longer match Bullet's
        // matrixToEulerXYZ (it reads the transposed matrix), so springs pull the wrong way or
        // with the wrong strength.
        for (axis, k) in [(Vec3::X, 0), (Vec3::Y, 1), (Vec3::Z, 2)] {
            let a = bullet_joint_angles(Quat::from_axis_angle(axis, 0.3));
            assert!((a[k] - 0.3).abs() < 1e-5, "a 0.3 rad turn about axis {k} reads {a:?}");
        }
        // two turns at once: Bullet decomposes Rᵀ = Rx·Ry·Rz, i.e. R = Rz(−z)·Ry(−y)·Rx(−x)
        let q = Quat::from_rotation_z(0.2) * Quat::from_rotation_y(0.1) * Quat::from_rotation_x(0.4);
        let a = bullet_joint_angles(q);
        assert!((a - Vec3::new(0.4, 0.1, 0.2)).length() < 1e-5, "{a:?}");
    }

    #[test]
    fn bullet_spring_motor_caps_the_push_at_k_delta_and_aims_back_to_rest() {
        // If this fails, the Bullet-like spring no longer follows internalUpdateSprings: speed
        // target (1/dt)/10·k·δ toward rest, largest force k·|δ| (impulse k·|δ|·dt per step).
        let (v, f) = bullet_spring_motor(100.0, 0.1, 1.0 / 60.0);
        assert!((v + 60.0).abs() < 1e-3, "60/10 × 100 × 0.1 = 60 back toward rest, got {v}");
        assert!((f - 10.0).abs() < 1e-5 && (f / 60.0 - 0.1667).abs() < 1e-3, "force 10, impulse 0.1667 per step, got {f}");
        let (v, _) = bullet_spring_motor(100.0, -0.1, 1.0 / 60.0);
        assert!(v > 0.0, "the other side pulls the other way");
    }

    #[test]
    fn with_bullet_springs_off_the_joint_motors_are_exactly_as_before() {
        // If this fails, the usual joint springs changed while the Bullet switch is off: every
        // spring axis must stay an acceleration motor (target 0, stiffness k × Springs ×,
        // damping 0.1, no force limit), also after the switch was on and turned off again.
        let d = sprung(40.0);
        let mut skel = Skeleton::new(&d);
        let mut ph = Physics::new(&d, &skel).unwrap();
        let usual = |k: f32| (0.0, 0.0, k, 0.1, Real::MAX, MotorModel::AccelerationBased);
        assert_eq!(motors(&ph), vec![usual(40.0), usual(40.0)], "as built");
        let mut cfg = PhysicsCfg::default();
        for t in 0..5 {
            ph.step(&mut skel, 1.0 / 60.0, &cfg, t as f32 / 60.0);
        }
        assert_eq!(motors(&ph), vec![usual(40.0), usual(40.0)], "off: untouched by stepping");
        cfg.engine.bullet.springs = true;
        ph.step(&mut skel, 1.0 / 60.0, &cfg, 0.1);
        assert!(motors(&ph).iter().all(|m| m.5 == MotorModel::ForceBased && m.2 == 0.0), "on: Bullet-like motors {:?}", motors(&ph));
        cfg.engine.bullet.springs = false;
        cfg.spring_mul = 1.0;
        ph.step(&mut skel, 1.0 / 60.0, &cfg, 0.2);
        assert_eq!(motors(&ph), vec![usual(40.0), usual(40.0)], "off again: exactly the usual springs");
        cfg.spring_mul = 2.0;
        ph.step(&mut skel, 1.0 / 60.0, &cfg, 0.3);
        assert_eq!(motors(&ph), vec![usual(80.0), usual(80.0)], "Springs × still works");
    }

    #[test]
    fn bullet_springs_pull_a_turned_part_back_and_follow_springs_x() {
        // If this fails, the Bullet-like springs push the wrong way, ignore Springs ×, or set a
        // force limit that isn't k·|δ| (so the push per step differs from Bullet's).
        let d = sprung(40.0);
        let turned = |mul: f32| {
            let mut skel = Skeleton::new(&d);
            let mut ph = Physics::new(&d, &skel).unwrap();
            let mut cfg = PhysicsCfg { gravity: 0.0, spring_mul: mul, ..Default::default() };
            cfg.engine.bullet.springs = true;
            // turn the hanging ball 0.5 rad about X around the joint point (y = 9)
            let h = ph.handles[1].unwrap();
            let pivot = rv(Vec3::new(0.0, 9.0, 0.0));
            let r = rq(Quat::from_rotation_x(0.5));
            let p = *ph.bodies[h].position();
            ph.bodies[h].set_position(Pose::from_parts(pivot + r * (p.translation - pivot), r * p.rotation), true);
            ph.step(&mut skel, 1.0 / 60.0, &cfg, 0.0);
            let m = motors(&ph);
            let w = ph.body_motion(1).unwrap().angvel.x;
            (m[1], w)
        };
        let ((_, v, _, _, f, _), w) = turned(1.0);
        assert!(v < 0.0, "aims back toward rest: {v}");
        assert!(f > 0.0 && (f - 40.0 * 0.5).abs() < 0.05 * 20.0, "largest force ≈ k·δ = 20: {f}");
        assert!(w < 0.0, "and the ball starts turning back: {w}");
        let ((_, _, _, _, f2, _), w2) = turned(2.0);
        assert!((f2 / f - 2.0).abs() < 0.05, "Springs × doubles the push: {f} → {f2}");
        assert!(w2 < w, "a stronger push turns back faster: {w} vs {w2}");
    }

    #[test]
    fn the_joint_hold_counts_each_part_it_pulls_back() {
        // If this fails, the joint-hold pass moves parts without counting them (or counts parts
        // it left alone), so physics_dance_test can't show how often it had to step in.
        let d = crate::demo::mannequin();
        let mut skel = Skeleton::new(&d);
        let mut ph = Physics::new(&d, &skel).unwrap();
        let cfg = PhysicsCfg::default();
        ph.step(&mut skel, 1.0 / 60.0, &cfg, 0.0);
        assert!(ph.hold_counts.iter().all(|&n| n == 0), "a calm step needs no holds: {:?}", ph.hold_counts);
        assert_eq!(ph.hold_counts.len(), d.rigid_bodies.len(), "one count per model part");
        let (_, c, _, _) = ph.chain[0];
        let h = ph.handles[c].unwrap();
        let mut p = *ph.bodies[h].position();
        p.translation += rv(Vec3::new(2.0, 0.0, 0.0));
        ph.bodies[h].set_position(p, true);
        // the hold pass on its own (inside a step the engine's joints may already have closed it)
        ph.hold_joints();
        assert_eq!(ph.hold_counts[c], 1, "the torn-off part was pulled back once: {:?}", ph.hold_counts);
        ph.hold_joints();
        assert_eq!(ph.hold_counts[c], 1, "and once it's back nothing more is counted");
    }
}
