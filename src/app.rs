//! Application state, main loop and the shared chrome (top bar, menus, status bar).

use crate::audio::AudioPlayer;
use crate::effects::{presets, EffectGraph};
use crate::export::{RenderJob, RenderSettings};
use crate::grade::ColorGrade;
use crate::mcp::Mcp;
use crate::motion::{Curve, Motion, TrackId};
use crate::render::{FrameParams, Renderer};
use crate::scene::Scene;
use crate::tools::PoseClip;
use crate::ui::theme;
use egui::{Color32, RichText};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Workspace {
    Animation,
    Effects,
    Color,
    Render,
    Graph,
}

impl Workspace {
    pub const ALL: [Workspace; 5] = [Workspace::Animation, Workspace::Effects, Workspace::Color, Workspace::Render, Workspace::Graph];
    pub fn label(self) -> &'static str {
        match self {
            Workspace::Animation => "Animation",
            Workspace::Effects => "Effects",
            Workspace::Color => "Color",
            Workspace::Render => "Render",
            Workspace::Graph => "Graph",
        }
    }
    pub fn icon(self) -> egui::ImageSource<'static> {
        use crate::ui::icons as i;
        match self {
            Workspace::Animation => i::WS_ANIMATION,
            Workspace::Effects => i::WS_EFFECTS,
            Workspace::Color => i::WS_COLOR,
            Workspace::Render => i::WS_RENDER,
            Workspace::Graph => i::WS_GRAPH,
        }
    }
    /// The function key that opens it.
    pub fn key(self) -> &'static str {
        match self {
            Workspace::Animation => "F1",
            Workspace::Effects => "F2",
            Workspace::Color => "F3",
            Workspace::Render => "F4",
            Workspace::Graph => "F5",
        }
    }
}

/// How the viewport shows the final render's framing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FrameMode {
    /// Use the whole viewport freely.
    Full,
    /// Show the whole viewport but mark (and dim outside) the output frame.
    Guide,
    /// Show only the output frame.
    Only,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GizmoMode {
    Rotate,
    Move,
}

#[derive(Clone, Debug)]
pub struct GizmoDrag {
    pub axis: usize,
    pub last: egui::Pos2,
    /// What the drag has changed so far (degrees or units per axis), shown by the cursor.
    pub total: glam::Vec3,
    /// The bone being dragged (model id, bone); None for a light.
    pub bone: Option<(u64, usize)>,
}

/// A key being dragged in the timeline's Curves mode.
pub struct CurveDrag {
    pub bone: String,
    /// 0..2 rotation X/Y/Z (degrees), 3..5 position X/Y/Z.
    pub ch: usize,
    /// The key as it was when the drag started.
    pub orig: crate::motion::BoneKey,
    pub start: egui::Pos2,
    pub units_per_px: f32,
    pub df: i32,
    pub dv: f32,
    /// An undo step was made (only once something actually moved).
    pub checkpointed: bool,
}

/// An effect or light setting's key being dragged in Curves mode (value up/down, frame
/// sideways).
pub struct ParamDrag {
    pub track: TrackId,
    pub orig: crate::paramkeys::PKey,
    pub start: egui::Pos2,
    pub units_per_px: f32,
    pub df: i32,
    pub dv: f32,
    pub checkpointed: bool,
}

/// A camera key being dragged in Curves mode (value up/down, frame sideways).
pub struct CamDrag {
    /// 0..2 target X/Y/Z, 3..5 rotation X/Y/Z (degrees), 6 distance, 7 FOV.
    pub ch: usize,
    pub orig: crate::motion::CameraKey,
    pub start: egui::Pos2,
    pub units_per_px: f32,
    pub df: i32,
    pub dv: f32,
    pub checkpointed: bool,
}

/// A curve handle being dragged in Curves mode: the key it leads into, which of the six
/// curves, which handle (1 or 2), and the segment it shapes (frames and values).
pub struct HandleDrag {
    pub frame: u32,
    pub curve: usize,
    pub second: bool,
    pub f0: f32,
    pub f1: f32,
    pub v0: f32,
    pub v1: f32,
    /// Lane geometry when the drag started: bottom y, height (px), lo, hi.
    pub lane: (f32, f32, f32, f32),
    pub checkpointed: bool,
}

/// Timeline → Show → Mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShowMode {
    /// The selected model's tracks (or Camera & light when the camera is selected; with nothing
    /// selected, everything, folded).
    Follow,
    Everything,
}

/// Timeline → Show → Tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackFilter {
    All,
    Keyed,
    Selected,
    /// Keyed tracks, plus a selected bone even without keys (so it can be keyed).
    KeyedSelected,
}

pub struct TimelineState {
    /// Layers: other layers' keys shown in the timeline, the layer being renamed.
    pub show_other_layers: bool,
    pub layer_rename: Option<(usize, String)>,
    /// A bone picked in the view: (model id, bone, scroll to it once). Its row shows whatever
    /// Show → Tracks says, while it stays selected.
    pub reveal: Option<(u64, usize, bool)>,
    /// The Expressions tab opened, or an expression clicked in it: (model id, the expression)
    /// to scroll to once (no expression: the first expression group).
    pub reveal_morph: Option<(u64, Option<usize>)>,
    pub px_per_frame: f32,
    pub scroll: f32,
    pub collapsed: std::collections::HashSet<String>,
    pub drag_from: Option<(f32, u32)>,
    pub drag_delta: i32,
    /// A playhead drag that started on the ruler: it follows the pointer anywhere until release.
    pub ruler_scrub: bool,
    /// The frame box is being dragged.
    pub frame_drag: bool,
    /// A box drag over the keys: where it began (scrolling doesn't move it).
    pub box_start: Option<crate::ui::timeline::BoxAnchor>,
    /// Esc dropped the box: no new one starts until the mouse button is let go.
    pub box_cancelled: bool,
    /// The narrow timeline's ⋯ menu is open (kept here, not in egui's one open popup, so the
    /// speed dropdown inside it can open without closing it).
    pub more_open: bool,
    /// Keep the playhead in view (on by default).
    pub follow: bool,
    pub last_frame: f32,
    pub bar_drag: Option<(f32, f32)>,
    /// Row tracks and frame under the pointer when the right-click menu opened.
    pub ctx_target: Option<(Vec<TrackId>, u32)>,
    /// The "Scale keys" box (Alt+S) and its amount in percent.
    pub scale_open: bool,
    pub scale_pct: f32,
    /// Dragging an edge of the selection: (pivot frame, edge frame it started at, current factor).
    pub scale_drag: Option<(u32, f32, f32)>,
    /// Timeline filters: only the selected bones' (or camera's) tracks / only tracks with keys.
    /// Show menu: which models and the camera appear, what's always shown, which tracks, and
    /// groups shown or hidden by hand (by their stable key, e.g. "stage", "m:Miku/腕").
    pub show_mode: ShowMode,
    pub always_camera: bool,
    pub show_audio: bool,
    pub show_markers: bool,
    /// Show → Expressions: the selected model's expression tracks, grouped like the tab.
    pub show_morphs: bool,
    pub tracks: TrackFilter,
    pub always_groups: std::collections::BTreeSet<String>,
    pub hidden_groups: std::collections::BTreeSet<String>,
    /// The group a right-click on its header asked about.
    pub ctx_group: Option<(String, String)>,
    /// Marker being renamed: (index, text being typed).
    pub marker_edit: Option<(usize, String)>,
    /// The "Beat grid" box is open.
    pub beats_open: bool,
    /// Dragged keys snap to markers and beats (hold Shift to turn it off for one drag).
    pub snap: bool,
    /// The marker or beat the dragged keys are snapped to (drawn as a line).
    pub snap_line: Option<u32>,
    /// Curves mode instead of the dope sheet, and which channels it shows.
    pub curves: bool,
    pub curve_ch: [bool; 6],
    pub curve_drag: Option<CurveDrag>,
    pub param_drag: Option<ParamDrag>,
    /// Value ranges held still while a key is dragged.
    pub curve_frozen: Option<Vec<(f32, f32)>>,
    pub curve_scrub: bool,
    /// Curves mode for the camera: which of the 8 lines are shown, and drags.
    pub cam_ch: [bool; 8],
    pub cam_drag: Option<CamDrag>,
    pub cam_handle: Option<HandleDrag>,
    /// A bone key's curve handle being dragged in the Graph Editor (bone name, drag).
    pub bone_handle: Option<(String, HandleDrag)>,
    /// How long drawing the timeline took, smoothed (Preferences → Show timings).
    pub draw_ms: f32,
    /// The rows' key frames and the other layers' ones, kept between frames.
    pub key_cache: (crate::ui::timeline::KeyCache, crate::ui::timeline::KeyCache),
    /// The visible key frames of the row being drawn (reused, so drawing allocates nothing).
    pub frame_buf: Vec<u32>,
    /// Where the first row starts, the distance from one row to the next and where the keys
    /// start (for tests).
    pub rows_geom: [f32; 3],
}

impl Default for TimelineState {
    fn default() -> Self {
        Self {
            show_other_layers: false,
            layer_rename: None,
            reveal: None,
            reveal_morph: None,
            px_per_frame: 6.0,
            scroll: 0.0,
            collapsed: Default::default(),
            drag_from: None,
            drag_delta: 0,
            ruler_scrub: false,
            frame_drag: false,
            box_start: None,
            box_cancelled: false,
            more_open: false,
            follow: true,
            last_frame: -1.0,
            bar_drag: None,
            ctx_target: None,
            scale_open: false,
            scale_pct: 200.0,
            scale_drag: None,
            show_mode: ShowMode::Follow,
            always_camera: false,
            show_audio: true,
            show_markers: true,
            show_morphs: true,
            tracks: TrackFilter::KeyedSelected,
            always_groups: Default::default(),
            hidden_groups: Default::default(),
            ctx_group: None,
            marker_edit: None,
            beats_open: false,
            snap: true,
            snap_line: None,
            curves: false,
            curve_ch: [true; 6],
            curve_drag: None,
            param_drag: None,
            curve_frozen: None,
            curve_scrub: false,
            cam_ch: [true; 8],
            cam_drag: None,
            cam_handle: None,
            bone_handle: None,
            draw_ms: 0.0,
            key_cache: Default::default(),
            frame_buf: Vec::new(),
            rows_geom: [0.0; 3],
        }
    }
}

#[derive(Default)]
pub struct NodeUi {
    pub pan: egui::Vec2,
    pub zoom: f32,
    pub selected: Option<u32>,
    pub dragging_node: Option<u32>,
    pub link_from: Option<u32>,
    pub add_menu_at: Option<egui::Pos2>,
    pub fit_pending: bool,
    pub fit_size: egui::Vec2,
    pub touched: bool,
    /// All selected nodes (box select / shift-click); `selected` is the one shown in the inspector.
    pub multi: Vec<u32>,
    pub box_start: Option<egui::Pos2>,
    pub preset_menu_at: Option<egui::Pos2>,
}

/// A reset or pasted value: Undo / Redo call `swap`, which exchanges the value now in the app
/// with the one it holds (so the same closure works both ways).
/// Said when a motion is exported while objects have attach or prop keys.
pub const VMD_OBJECT_NOTE: &str = "attach and prop keys aren't part of VMD; they stay in the project";

pub struct ValueFix {
    pub status: String,
    pub swap: Box<dyn FnMut(&mut App)>,
}

pub struct Snapshot {
    pub motions: Vec<(u64, Motion)>,
    /// Each model's other motion layers and which one is active.
    pub layers: Vec<(u64, Vec<crate::layers::MotionLayer>, usize)>,
    pub camera: Motion,
    /// Each object's attach keys and prop keys.
    /// Per object: attachments, prop keys, Casts shadows, its parts' settings.
    pub objects: Vec<(u64, Vec<crate::attach::AttachTrack>, Vec<crate::attach::PropKey>, bool, Vec<crate::scene::PartFlags>)>,
    pub markers: Vec<crate::scene::Marker>,
    /// Beat grid (BPM, first-beat frame).
    pub beats: (f32, f32),
    /// The extra lights (their settings and keys).
    pub lights: Vec<crate::lightobj::LightObj>,
    /// The effects (with their keys), the Color page, the materials and the Shadow quality box
    /// (shared with the other steps until it changes).
    pub look: std::sync::Arc<crate::ui::fxundo::Look>,
    /// For the history list: what the edit next to this state was (in the undo list: the edit
    /// made after it; in the redo list: the edit that produced it), the frame and the time.
    pub label: String,
    pub frame: u32,
    pub at: std::time::Instant,
    /// A value reset by a value label (not part of the keys), undone by swapping it back.
    pub value: Option<Box<dyn FnMut(&mut App)>>,
    /// The edits not keyed yet (with their frame), so Ctrl+Z also takes back an unkeyed edit.
    pub unkeyed: crate::scene::Unkeyed,
    /// The model selected then, the selected keys and the active one.
    pub sel: (Option<u64>, Vec<(TrackId, u32)>, Option<(TrackId, u32)>),
}

pub enum KeyClip {
    Bone(crate::motion::BoneKey),
    Morph(crate::motion::MorphKey),
    Camera(crate::motion::CameraKey),
    Light(crate::motion::LightKey),
}

pub struct ScreenshotState {
    pub path: PathBuf,
    pub requested: bool,
    pub started: Instant,
    pub requested_at: Option<Instant>,
}

pub struct App {
    pub scene: Scene,
    pub graph: EffectGraph,
    pub grade: ColorGrade,
    /// Effects in the Animation page's view (E): off draws it with only the basic lighting and
    /// shadows (no screen or stage effects, no colour grade), for speed and a clear look at the
    /// pose. View only: renders, and the Effects / Color / Render pages, always use the effects.
    pub effects_preview: bool,
    /// What the view draws with while effects are off: the bare scene render, grade off.
    pub plain_graph: EffectGraph,
    pub plain_grade: ColorGrade,
    pub renderer: Option<Renderer>,
    pub render_error: Option<String>,
    pub viewport_tex: Option<(glow::Texture, egui::TextureId)>,
    pub ws: Workspace,
    /// Render shows its Free view instead of the output preview.
    pub render_free: bool,
    /// The left panel is shown (the rail's click on the lit mode hides it).
    pub left_open: bool,
    /// Each mode's timeline state when it isn't the mode's first one ("animate" → "short").
    pub tl_views: std::collections::BTreeMap<String, String>,
    /// The last mouse press was in the timeline: its editing keys work outside Animate.
    pub tl_focus: bool,
    /// The free view's camera (and whether it was turned by hand), kept aside while the output
    /// preview shows the camera keys.
    pub free_view: Option<(crate::scene::CameraState, bool)>,
    pub sel_bone: Option<usize>,
    /// Other selected bones (model id, bone indices); the active bone is `sel_bone`.
    pub sel_bones: (u64, std::collections::BTreeSet<usize>),
    /// The song is selected in the Scene panel (its settings show in the right panel).
    pub sel_audio: bool,
    /// Inspector tab in the Animation workspace: 0 pose, 1 expressions, 2 tools.
    /// The right panel's last tab per kind of selection (see ui/inspector.rs).
    pub insp_tabs: std::collections::BTreeMap<String, String>,
    /// The bone selected when the right panel was last drawn (picking another one while the
    /// Model tab is open goes to the Pose tab).
    pub insp_seen_bone: Option<usize>,
    /// Right-panel sections folded or opened by hand (by id; saved in ui-state.json), the tab
    /// being drawn, and the sections seen in each tab (for Alt+click).
    pub sections_open: std::collections::BTreeMap<String, bool>,
    pub fold_scope: String,
    pub fold_ids: std::collections::HashMap<String, Vec<String>>,
    pub bone_search: String,
    pub morph_search: String,
    pub tool: crate::ui::animtools::ToolParams,
    pub sel_morph: Option<usize>,
    /// Auto key: camera / light / prop edits waiting for their gesture to end, and when the
    /// mouse wheel last turned (see `auto_key_objects`).
    pub auto_key_pending: Vec<crate::ui::anim::PendingKey>,
    pub last_wheel: f64,
    /// Camera / light / prop edits not keyed, as last seen; a gesture changing them is under
    /// way; edit_rev then (see `auto_key_objects`).
    pub obj_seen: crate::scene::Unkeyed,
    pub obj_open: bool,
    pub obj_rev: u64,
    /// The extra lights as last seen (their edits get undo steps the same way).
    pub lights_seen: Vec<crate::lightobj::LightObj>,
    /// The look (effects, Color page, materials, Shadow quality) as last seen, edit_rev then,
    /// and the edit_rev of the undo step a look edit made last (see ui/fxundo.rs).
    pub look_seen: std::sync::Arc<crate::ui::fxundo::Look>,
    pub look_rev: u64,
    pub look_step: u64,
    /// Models already warned that some of their expressions share a name (by model id).
    pub morph_dupes_warned: std::collections::HashSet<u64>,
    /// The model and egui pass the Expressions tab was last drawn for (to tell when it opens).
    pub morph_tab_pass: (u64, u64),
    pub sel_camera: bool,
    pub sel_keys: Vec<(TrackId, u32)>,
    /// The model the selected bone, expression and keys belong to.
    pub sel_of: Option<u64>,
    /// The selected key clicked last (the one the Interpolation editor shows); None when it
    /// is no longer selected or no longer exists.
    pub active_key: Option<(TrackId, u32)>,
    pub key_clip: Vec<(TrackId, i64, KeyClip)>,
    pub pose_clip: Option<PoseClip>,
    pub tl: TimelineState,
    pub gizmo: GizmoMode,
    pub gizmo_local: bool,
    pub gizmo_drag: Option<GizmoDrag>,
    pub gizmo_hover: Option<usize>,
    /// Clicking one spot again steps through the bones under it (see `gizmo_and_bones`).
    pub pick_cycle: Option<crate::ui::viewport::PickCycle>,
    /// The hovered bone's label in the view ("左腕 · 1/3"), as last drawn.
    pub bone_hover_label: Option<String>,
    pub auto_key: bool,
    /// Onion skin: ghosts of the pose at the previous and next keys (O).
    pub onion: bool,
    /// Motion path of the active bone across the play range (P).
    pub motion_path: bool,
    /// (model id, bone, range, edit revision, key count) → (frame, world position) samples and
    /// the keyed frames among them.
    pub path_cache: Option<((u64, usize, u32, u32, u64, usize), Vec<(u32, glam::Vec3)>, Vec<u32>)>,
    /// (model id, frame, edit revision, key count) → ghosts and their frames.
    /// Modifiers panel: a slider drag in progress (one undo step), whether the panel was drawn
    /// this frame and the last one, the edit count the caches last saw, and the grey ghost of
    /// the motion without modifiers.
    pub mod_drag: bool,
    /// Depth of Field eyedropper: the effect node waiting for a click in the view.
    pub dof_pick: Option<u32>,
    /// Hands tab: the selected model's hand rigs (model id, left, right), both hands at once,
    /// and which hand when not.
    pub hand_rigs: Option<(u64, Option<crate::hands::HandRig>, Option<crate::hands::HandRig>)>,
    pub hands_both: bool,
    pub hands_left: bool,
    /// In-between amount (Tools tab), and the B-drag in the view (start x, amount at start).
    pub tween_amount: f32,
    /// Pose library: the poses found (None = read the folder again), the category shown,
    /// the blend amount, the save form, the pose being renamed, a picture to take.
    pub pose_lib: Option<Vec<crate::poselib::PoseEntry>>,
    pub pose_cat: usize,
    pub pose_blend: f32,
    pub pose_save: Option<crate::ui::poselib_ui::PoseSaveForm>,
    pub pose_rename: Option<(crate::poselib::PoseEntry, String)>,
    pub pending_pose_thumb: Option<std::path::PathBuf>,
    pub tween_drag: Option<(f32, f32)>,
    /// Layers: locked active layers' keys as they must stay (model id, layer id), the edit
    /// count last checked, and the panel's switches as of the last frame (for undo).
    pub lock_copies: Vec<((u64, u64), Motion, u64)>,
    pub lock_rev: u64,
    pub layers_seen: Option<(u64, Vec<crate::ui::layers_ui::LayerSettings>)>,
    /// The frame the panels show key state for: the playhead when it's still, frozen at the
    /// start frame while playing (so "keyed" labels and buttons don't flicker).
    pub key_ui_frame: u32,
    /// How clicks in the view select bones (dots, surface or both).
    pub select_method: crate::meshpick::SelectMethod,
    /// On-mesh picking: requests in flight and the last answer.
    pub mesh_pick: crate::meshpick::MeshPick,
    /// The hovered bone's surface tint for the next picture: (model id, bone, bone mask).
    pub mesh_tint: Option<(u64, usize, Vec<u32>)>,
    /// Reduce keys / Bake: the allowed difference, and the background key count.
    pub reduce_tol: crate::keyfit::Tolerance,
    pub reduce_preview: Option<crate::ui::modifiers_ui::ReducePreview>,
    /// A VMD export waiting for the "bake modifiers?" answer: (file, camera motion).
    pub vmd_ask: Option<(std::path::PathBuf, bool)>,
    /// VMD export without baking: the active layer's keys (true) or the Base's.
    pub export_active_only: bool,
    /// A dance being imported onto a model that already moves: replace the Base or add a layer?
    pub import_ask: Option<std::path::PathBuf>,
    pub mods_panel_seen: bool,
    pub mods_panel_seen_prev: bool,
    pub mods_seen_rev: u64,
    pub mod_ghost: Option<((u64, u32, u64), crate::render::Ghost)>,
    pub onion_cache: Option<((u64, u32, u64, usize, Vec<usize>), Vec<crate::render::Ghost>, Option<u32>, Option<u32>)>,
    pub default_curve: Curve,
    /// Curves for new camera keys [X, Y, Z, rotation, distance, FOV] (this session; they start
    /// from the "New key curve").
    pub default_camera_curves: [Curve; 6],
    /// Camera curve editor: edit all 6 channels together (like MMD's link button), and the
    /// channel edited when they aren't linked.
    pub camera_curves_linked: bool,
    pub camera_curve_ch: usize,
    /// Bone curve editor: the channel edited when move & rotate don't share a curve.
    pub bone_curve_ch: usize,
    /// App preferences (preferences.json); the last saved copy, the copy from the previous
    /// frame and when it last changed (saved about 1 s after the last change).
    pub prefs: crate::prefs::Preferences,
    pub prefs_saved: crate::prefs::Preferences,
    pub prefs_prev: crate::prefs::Preferences,
    pub prefs_changed_at: Option<Instant>,
    /// The UI scale last applied (to notice Ctrl +/- zooming).
    pub zoom_applied: f32,
    /// A UI scale picked in Preferences but not applied yet (it changes only with Apply).
    pub ui_scale_edit: Option<f32>,
    /// First start (no preferences file yet): frames spent waiting to learn the screen size
    /// for the automatic UI scale; None once it's done or not wanted.
    pub ui_scale_auto: Option<u32>,
    /// The AI connection as it was started (changing it needs a restart).
    pub mcp_started: (bool, u16),
    pub show_prefs: bool,
    /// ui-state.json: the copy last saved, when it was last compared, and the window as seen
    /// last frame (outer position, inner size, maximized).
    pub ui_state_saved: crate::uistate::UiState,
    pub ui_state_checked: Instant,
    pub window_now: Option<([f32; 2], [f32; 2], bool)>,
    pub window_checked: bool,
    /// Size of the monitor the window is on now.
    pub monitor_now: Option<[f32; 2]>,
    pub prefs_section: usize,
    pub prefs_search: String,
    pub undo: Vec<Snapshot>,
    /// A checkpoint was just made and still needs its name for the history list.
    pub label_pending: bool,
    /// The "Undo history" window (Ctrl+H).
    pub show_history: bool,
    /// Animation page, left panel: share of the height the scene list may use (drag the line).
    pub outliner_split: f32,
    /// The divider under the Scene list was dragged (see uistate.rs).
    pub outliner_split_set: bool,
    /// Height of the Scene list's rows last frame (its automatic height).
    pub scene_rows_h: f32,
    /// Animation page: the right panel uses the whole right side, beside the timeline.
    pub inspector_full: bool,
    pub redo: Vec<Snapshot>,
    pub nodes: NodeUi,
    pub render_settings: RenderSettings,
    pub job: Option<RenderJob>,
    /// The end of the last update's render work on the GPU (see gpu_caught_up).
    pub render_fence: Option<glow::Fence>,
    /// "Save current frame as image…" on its way: (file, width, height, samples drawn, samples
    /// wanted), a few samples per update of the interface.
    pub still_job: Option<(std::path::PathBuf, u32, u32, u32, u32)>,
    /// The view's camera while a picture job renders from the camera motion.
    pub still_view_backup: Option<(crate::scene::CameraState, bool)>,
    /// Research: while a render job runs, one JSON line per rendered frame and model with its
    /// worst physics stretch (render_video stretch_log).
    pub render_stretch_log: Option<std::io::BufWriter<std::fs::File>>,
    pub mcp: Option<Mcp>,
    pub status: String,
    pub status_err: bool,
    /// The status is a warning (shown in yellow).
    pub status_warn: bool,
    pub screenshot: Option<ScreenshotState>,
    pub last_tick: Instant,
    pub fps: f32,
    pub audio: AudioPlayer,
    pub project_path: Option<PathBuf>,
    /// The opened project and its effects version, when they were converted from an older
    /// version and the file wasn't saved over yet (see project::keep_pre_upgrade_copy).
    pub effects_upgraded_from: Option<(PathBuf, u32)>,
    pub frame_count: u64,
    pub wall_extra: f32,
    pub histogram: Vec<[f32; 3]>,
    pub hist_tick: u32,
    pub show_help: bool,
    pub show_mcp: bool,
    /// The resource bar's details window.
    pub show_resources: bool,
    /// This computer's resources (top bar), read once a second.
    pub sysmon: crate::sysmon::SysMon,
    /// Whether the computer is really struggling (a gentle note in the status bar).
    pub struggle: crate::sysmon::Struggle,
    pub show_video_help: bool,
    /// Playhead jumps the song has caught up with, and when the last one happened.
    audio_seek_rev: u64,
    audio_seek_at: Option<Instant>,
    audio_seen_offset: i32,
    pub last_autosave: std::time::Instant,
    pub autosave_busy: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub show_credits: bool,
    /// The "Draw order" window (Scene ⋯ menu).
    pub show_draw_order: bool,
    /// The "Save lights as my rig" window.
    pub show_save_rig: bool,
    /// The frame whose keyed effect and light values were last put on them (see
    /// `apply_param_keys`).
    pub param_keys_frame: f32,
    /// What was selected when a light was selected: picking another model clears the light.
    pub sel_light_from: Option<usize>,
    /// The bone pickers' eyedropper and recent bones.
    pub bone_pick: crate::ui::bonepick::BonePickState,
    /// Per model: which of its bones the Attach panel works on (None: the whole model).
    pub attach_which: std::collections::HashMap<u64, Option<usize>>,
    pub show_physics: bool,
    /// Part selected in the physics panel: (model id, is joint, index).
    pub phys_sel: Option<(u64, bool, usize)>,
    /// Physics parts picked in the view or list (several at once).
    pub phys_pick: crate::physparts::PhysPick,
    /// Tint physics shapes by collision group in the view.
    pub phys_tint_groups: bool,
    /// While the Physics tool is open on a model: show all its shapes / joints (the Shapes and
    /// Joints chips). Outside the tool, stage.show_rigid / show_joints decide. Hovered and
    /// picked parts always show.
    pub phys_tool_shapes: bool,
    pub phys_tool_joints: bool,
    /// The last section header drawn (for icons on it).
    pub last_fold_rect: egui::Rect,
    /// The message to show once a physics change has been applied (instead of the general one).
    pub phys_note: Option<String>,
    /// Track (the bar above the view, or C): while a model is selected, the view follows the camera keys (off:
    /// the view is free, like MMD). Kept in ui-state.json, never in the project.
    pub track: bool,
    /// The free view while a video renders from the camera motion (put back when it ends).
    pub render_view_backup: Option<(crate::scene::CameraState, bool)>,
    /// Edits that weren't keyed, taken out while a video renders (a video shows the keys only)
    /// and put back, with the playhead, when it ends; true when the keys override some of them.
    pub render_unkeyed: Option<(crate::scene::Unkeyed, bool)>,
    /// The Render page's picture at 100 % (one picture pixel per screen pixel) instead of Fit,
    /// and how far it has been dragged from the middle (points).
    pub render_100: bool,
    pub render_pan: egui::Vec2,
    /// Same as Render draws at this share of the output's size (1 unless it's above the limits).
    pub sar_shown: f32,
    /// Follow model / follow bone (the bar above the view): the view's target follows the selected model's master bone / the bone
    /// selected last (view settings, for this session only).
    pub follow_model: bool,
    pub follow_bone: bool,
    /// What the view followed and where it was last frame (follow keeps the person's offset).
    pub follow_anchor: crate::viewpreset::FollowAnchor,
    /// A press on the navigation gizmo: where it started and the furthest it moved.
    pub nav_press: Option<(egui::Pos2, f32)>,
    /// The mouse is over the navigation gizmo (the view doesn't pick under it).
    pub nav_hovered: bool,
    /// The Missing files window.
    pub missing: crate::ui::missing_ui::MissingUi,
    /// A shake test running: (model id, seconds so far, the bones' edits before it, physics on before).
    pub phys_shake: Option<(u64, f32, Vec<(usize, Option<(glam::Vec3, glam::Quat)>, (glam::Vec3, glam::Quat))>, bool)>,
    /// Loop 2 s here: the play range and loop setting to put back.
    pub phys_loop: Option<(u32, u32, bool)>,
    /// The physics chains of a model: (model id, chains key, chains).
    pub phys_chains: Option<(u64, u64, std::sync::Arc<crate::physparts::Chains>)>,
    pub phys_tab: u8,
    pub phys_search: String,
    pub phys_list_joints: bool,
    /// A model whose part changes still need a rebuild (done when the mouse is released).
    pub phys_pending: Option<u64>,
    pub quit_at: Option<Instant>,
    pub layout_width: Option<f32>,
    pub test_input: Vec<(u64, egui::Event)>,
    /// Mouse buttons and keys a test_input script pressed and hasn't released, as their press
    /// events (`clear` sends the matching releases).
    pub test_held: Vec<egui::Event>,
    /// Pictures of the scene drawn in this update, their running average per update, and the
    /// processor ms per update (get_status → performance, for the fps checks).
    pub perf_pics_now: u32,
    pub perf_pics: f32,
    pub perf_cpu_ms: f32,
    /// Frame of the last scripted input (the screenshot waits for it).
    pub test_input_end: u64,
    /// How the last video / image-sequence render ended (kept so it can't be missed).
    pub last_render: Option<Result<String, String>>,
    /// An undo step is being collected (mouse still down), so a drag counts once.
    pub phys_edit_open: bool,
    /// A physics change that failed the stability check: (model id, message).
    pub phys_warning: Option<(u64, String)>,
    pub phys_blowups_seen: u32,
    pub phys_flips_seen: u32,
    pub phys_win_rect: egui::Rect,
    pub confirm: Option<crate::ui::home::Confirm>,
    pub home: bool,
    pub recent: Vec<crate::ui::home::RecentProject>,
    pub home_ui: crate::ui::welcome::HomeUi,
    pub thumbs: std::collections::HashMap<PathBuf, Option<egui::TextureHandle>>,
    pub saved_state: String,
    pub dirty: bool,
    /// Counts keyframe edits (undo steps) for the unsaved-changes dot.
    pub edit_rev: u64,
    pub saved_rev: u64,
    pub allow_close: bool,
    pub ctx_close: bool,
    pub pending_thumb: Option<PathBuf>,
    pub renaming: Option<(u64, String)>,
    pub gen_kind: crate::tools::Generator,
    pub gen_length: u32,
    pub gen_bpm: f32,
    pub viewport_rect: egui::Rect,
    /// The floating bar over the view last frame (NOTHING when there is none).
    pub view_bar_rect: egui::Rect,
    pub last_render_dt: f32,
    pub new_model_reset: bool,
    pub frame_mode: FrameMode,
    pub view_scale: Option<glam::Vec2>,
    /// Half the render area's size in the viewport's clip space ((1, 1) unless the render area
    /// is shown inside a wider view).
    pub view_area: glam::Vec2,
    /// The background picture / video files, read and kept between frames.
    pub backdrop_rt: crate::backdrop::Runtime,
    /// Effects workspace: simple stack (true) or node graph (false).
    pub fx_simple: bool,
    pub fx_tab: FxTab,
    /// Progressive view: refining while still (see refine.rs), and whether the user did something
    /// this frame (a click, drag, scroll or key).
    pub refine: crate::refine::Refine,
    pub refine_poke: bool,
    /// Time the scene waited while a frame refined during Full-quality playback.
    pub held_dt: f32,
    /// The top bar's Quality box is open (kept here, not in egui's memory, which holds one open
    /// popup at a time: a dropdown inside would close the box). --show quality opens it.
    pub quality_open: bool,
    /// For pictures (--show fps-24): a fixed fps reading.
    pub fps_shown: Option<f32>,
    /// Effect rows to unfold the next time they are drawn (for pictures).
    pub fx_unfold: Vec<u32>,
    pub pg: crate::ui::projgraph::ProjGraphUi,
    /// Material being edited: (model index, material index).
    pub mat_sel: Option<(usize, usize)>,
    /// Materials page: parts tinted in the view this frame (the hovered row or surface, the
    /// chosen parts), (model id, material).
    pub mat_tint: Vec<(u64, usize)>,
    /// Materials page: the part under the cursor in the view (tinted in the next picture), the
    /// picking state, and a part the list should scroll to and unfold.
    pub mat_surface: Option<(u64, usize)>,
    /// A part kept lit as if hovered (MCP material_view, for checks).
    pub mat_pin: Option<(u64, usize)>,
    pub mat_pick: crate::meshpick::MeshPick,
    pub mat_reveal: Option<(usize, usize)>,
    /// More parts chosen with Ctrl/Shift besides `mat_sel` (model, material).
    pub mat_more: Vec<(usize, usize)>,
    /// The parts list's search text and grouping (by guessed kind or in file order), and the
    /// texture pictures registered for its rows ((model id, texture), None while not uploaded).
    pub mat_search: String,
    pub mat_by_kind: bool,
    pub mat_thumbs: std::collections::HashMap<(u64, i32), Option<egui::TextureId>>,
    /// Parts hidden in the view (eye / Solo): view only, never saved, cleared on opening.
    pub mat_hidden: std::collections::HashSet<(u64, usize)>,
    pub mat_nodes_open: bool,
    pub mnodes: MatNodeUi,
    pub user_presets: crate::material::UserPresets,
    /// The extra light selected (its id): the Scene list row and the inspector.
    pub sel_light: Option<u64>,
    pub preset_name_buf: String,
}

/// Sections of the Effects workspace.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FxTab {
    /// The lighting style on top, then what each part of a model is made of. (Extra lights
    /// are in the Scene list since 2026-12; the Lights tab is gone.)
    Materials,
    Stage,
    Screen,
}

/// View state of the material node editor.
#[derive(Default)]
pub struct MatNodeUi {
    pub pan: egui::Vec2,
    pub zoom: f32,
    pub selected: Option<u32>,
    pub link_from: Option<u32>,
    pub dragging: Option<u32>,
    pub add_menu_at: Option<egui::Pos2>,
}

pub struct Args {
    pub screenshot: Option<PathBuf>,
    pub mcp_stdio: bool,
    /// `--mcp-port N` (overrides the preference; 0 = off).
    pub mcp_port: Option<u16>,
    pub workspace: Option<String>,
    pub files: Vec<PathBuf>,
    pub preset: Option<String>,
    pub no_demo: bool,
    pub sample: bool,
    pub home: bool,
    /// `--frame N`: play the timeline (with physics) up to frame N before showing it.
    pub frame: Option<u32>,
    /// `--show credits|video-help|physics|mcp`: open a window at start (for pictures and docs).
    pub show: Option<String>,
    /// `--quit-after S`: close by itself after S seconds (for automated tests, e.g. of MCP).
    pub quit_after: Option<f32>,
    /// `--window WxH`: lay the interface out at this width in points (scaling it to fit when the
    /// window manager fixes the window's size), for layout checks.
    pub layout_width: Option<f32>,
    /// `--test-input "60 click 990 98; 62 click 990 98; 90 key ctrl+z"`: scripted mouse and key
    /// events at given UI frames, for automated checks of clicks and shortcuts.
    pub test_input: Option<String>,
}

/// The screen size in points at 100 % UI scale (None until the system has told it).
pub fn screen_points(ctx: &egui::Context) -> Option<[f32; 2]> {
    let size = ctx.input(|i| i.viewport().monitor_size)?;
    let z = ctx.zoom_factor();
    (size.x > 0.0 && size.y > 0.0).then(|| [size.x * z, size.y * z])
}

impl App {
    pub fn new(cc: &eframe::CreationContext, args: Args) -> Self {
        Self::build(&cc.egui_ctx, cc.gl.as_deref(), args)
    }

    /// An app with no window and no renderer (selftests drive its panels with a plain egui
    /// context, e.g. to time the timeline).
    pub fn headless(ctx: &egui::Context, args: Args) -> Self {
        Self::build(ctx, None, args)
    }

    fn build(egui_ctx: &egui::Context, gl: Option<&eframe::glow::Context>, args: Args) -> Self {
        theme::apply(egui_ctx);
        let first_start = !crate::prefs::path().exists();
        let (prefs, prefs_new, prefs_msg) = crate::prefs::load();
        crate::export::set_preferred_ffmpeg(prefs.ffmpeg_path.clone());
        let (renderer, render_error) = match gl {
            Some(gl) => match Renderer::new(gl) {
                Ok(r) => (Some(r), None),
                Err(e) => (None, Some(e)),
            },
            None => (None, Some("No OpenGL context".into())),
        };
        let mut scene = Scene::new();
        // The sample (demo mannequin + dance) opens directly for screenshots and `--sample`;
        // otherwise the app starts on the welcome screen unless files were given.
        // Without files to open, the start screen preference decides (welcome screen, the last
        // project, or an empty stage).
        let plain_start = args.screenshot.is_none() && !args.sample && args.files.is_empty() && !args.home;
        let last_project = (plain_start && prefs.start_screen == crate::prefs::StartScreen::LastProject)
            .then(|| crate::ui::home::load_recent().into_iter().max_by_key(|r| r.opened_secs).map(|r| r.path).filter(|p| p.is_file()))
            .flatten();
        let start_empty = plain_start && (prefs.start_screen == crate::prefs::StartScreen::Empty || last_project.is_some());
        let start_home = (plain_start && !start_empty) || args.home;
        if !args.no_demo && !start_home && !start_empty {
            let idx = scene.add_model(crate::demo::mannequin());
            scene.models[idx].motion = crate::demo::dance();
            scene.frame = 42.0;
            scene.play_end = 240;
        }
        // The node graph starts with only Scene Render → Output; presets are added from the drawer.
        let preset_arg = args.preset.clone().unwrap_or_else(|| "No Effects".into());
        let mut preset_list = preset_arg.split('+').map(|s| s.trim().to_string());
        let preset_name = preset_list.next().unwrap_or_default();
        let extra_presets: Vec<String> = preset_list.collect();
        let graph = presets()
            .into_iter()
            .find(|p| p.name.eq_ignore_ascii_case(&preset_name))
            .map(|p| (p.build)())
            .unwrap_or_else(EffectGraph::empty);
        let ws = match args.workspace.as_deref().map(|s| s.to_ascii_lowercase()) {
            Some(s) if s.starts_with("eff") || s.starts_with("look") => Workspace::Effects,
            Some(s) if s.starts_with("gra") => Workspace::Graph,
            Some(s) if s.starts_with("col") => Workspace::Color,
            Some(s) if s.starts_with("ren") => Workspace::Render,
            _ => Workspace::Animation,
        };
        // The AI connection: the command line wins over the preference.
        let mcp_port = match args.mcp_port {
            Some(p) => p,
            None if prefs.mcp_enabled => prefs.mcp_port,
            None => 0,
        };
        let mcp_started = (prefs.mcp_enabled, prefs.mcp_port);
        let mcp = Some(Mcp::start(mcp_port, args.mcp_stdio, egui_ctx.clone()));
        let mut app = Self {
            scene,
            graph,
            grade: ColorGrade::default(),
            effects_preview: true,
            plain_graph: EffectGraph::empty(),
            plain_grade: ColorGrade { enabled: false, ..ColorGrade::default() },
            renderer,
            render_error,
            viewport_tex: None,
            ws,
            render_free: false,
            left_open: true,
            tl_views: Default::default(),
            tl_focus: false,
            free_view: None,
            sel_bone: None,
            sel_bones: (0, Default::default()),
            sel_audio: false,
            insp_tabs: Default::default(),
            insp_seen_bone: None,
            sections_open: Default::default(),
            fold_scope: String::new(),
            fold_ids: Default::default(),
            bone_search: String::new(),
            morph_search: String::new(),
            tool: Default::default(),
            sel_morph: None,
            auto_key_pending: Vec::new(),
            last_wheel: f64::NEG_INFINITY,
            obj_seen: crate::scene::Unkeyed { frame: 0.0, models: Vec::new(), camera: None, light: None, props: Vec::new() },
            obj_open: false,
            obj_rev: 0,
            lights_seen: Vec::new(),
            look_seen: std::sync::Arc::new(crate::ui::fxundo::Look { graph: EffectGraph::empty(), grade: Default::default(), shadow_quality: Default::default(), shadow_distance: 0.0, graph_pos: Default::default() }),
            look_rev: 0,
            look_step: 0,
            morph_dupes_warned: Default::default(),
            morph_tab_pass: (0, 0),
            sel_camera: false,
            sel_keys: Vec::new(),
            sel_of: None,
            active_key: None,
            key_clip: Vec::new(),
            pose_clip: None,
            tl: TimelineState::default(),
            gizmo: GizmoMode::Rotate,
            gizmo_local: false,
            gizmo_drag: None,
            gizmo_hover: None,
            pick_cycle: None,
            bone_hover_label: None,
            auto_key: false,
            default_curve: prefs.curve(),
            default_camera_curves: [prefs.curve(); 6],
            camera_curves_linked: true,
            camera_curve_ch: 3,
            bone_curve_ch: 3,
            prefs: prefs.clone(),
            prefs_saved: if prefs_new { crate::prefs::Preferences { version: 0, ..prefs.clone() } } else { prefs.clone() },
            prefs_prev: prefs.clone(),
            prefs_changed_at: if prefs_new { Some(Instant::now() - std::time::Duration::from_secs(5)) } else { None },
            zoom_applied: 0.0,
            ui_scale_edit: None,
            ui_scale_auto: first_start.then_some(0),
            mcp_started,
            show_prefs: false,
            ui_state_saved: Default::default(),
            ui_state_checked: Instant::now(),
            window_now: None,
            window_checked: false,
            monitor_now: None,
            prefs_section: 0,
            prefs_search: String::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            nodes: NodeUi { zoom: 1.0, pan: egui::vec2(260.0, 40.0), fit_pending: true, ..Default::default() },
            render_settings: RenderSettings::default(),
            job: None,
            render_fence: None,
            still_job: None,
            still_view_backup: None,
            render_stretch_log: None,
            mcp,
            status: "Welcome! Drop a .pmx/.pmd model, .vmd motion or .wav song onto the window to begin.".into(),
            status_err: false,
            status_warn: false,
            screenshot: args.screenshot.map(|path| ScreenshotState { path, requested: false, started: Instant::now(), requested_at: None }),
            last_tick: Instant::now(),
            fps: 60.0,
            audio: AudioPlayer::new(),
            project_path: None,
            effects_upgraded_from: None,
            frame_count: 0,
            wall_extra: 0.0,
            histogram: Vec::new(),
            hist_tick: 0,
            show_help: false,
            label_pending: false,
            show_history: false,
            outliner_split: 0.55,
            outliner_split_set: false,
            scene_rows_h: 3.0 * crate::ui::outliner::ROW_H,
            inspector_full: false,
            show_mcp: false,
            show_resources: false,
            sysmon: crate::sysmon::SysMon::new(),
            struggle: Default::default(),
            show_video_help: false,
            audio_seek_rev: 0,
            audio_seek_at: None,
            audio_seen_offset: 0,
            last_autosave: Instant::now(),
            autosave_busy: Default::default(),
            show_credits: false,
            show_draw_order: false,
            show_save_rig: false,
            param_keys_frame: -1.0,
            sel_light_from: None,
            bone_pick: Default::default(),
            attach_which: Default::default(),
            show_physics: false,
            phys_sel: None,
            phys_pick: Default::default(),
            phys_tint_groups: false,
            phys_tool_shapes: true,
            phys_tool_joints: false,
            last_fold_rect: egui::Rect::NOTHING,
            phys_note: None,
            track: false,
            render_view_backup: None,
            render_unkeyed: None,
            sar_shown: 1.0,
            render_100: false,
            render_pan: egui::Vec2::ZERO,
            follow_model: false,
            follow_bone: false,
            follow_anchor: Default::default(),
            missing: Default::default(),
            nav_press: None,
            nav_hovered: false,
            phys_shake: None,
            phys_loop: None,
            phys_chains: None,
            phys_tab: 0,
            phys_search: String::new(),
            phys_list_joints: false,
            phys_pending: None,
            last_render: None,
            layout_width: args.layout_width,
            test_input: args.test_input.as_deref().map(|s| parse_test_input(s).unwrap_or_else(|e| {
                eprintln!("--test-input: {e}");
                Vec::new()
            })).unwrap_or_default(),
            test_held: Vec::new(),
            perf_pics_now: 0,
            perf_pics: 0.0,
            perf_cpu_ms: 0.0,
            test_input_end: args.test_input.as_deref().and_then(|s| parse_test_input(s).ok()).and_then(|v| v.iter().map(|e| e.0).max()).unwrap_or(0),
            quit_at: args.quit_after.map(|s| Instant::now() + std::time::Duration::from_secs_f32(s)),
            phys_edit_open: false,
            phys_warning: None,
            phys_blowups_seen: 0,
            phys_flips_seen: 0,
            phys_win_rect: egui::Rect::NOTHING,
            confirm: None,
            home: start_home,
            recent: crate::ui::home::load_recent(),
            home_ui: Default::default(),
            thumbs: Default::default(),
            saved_state: String::new(),
            dirty: false,
            edit_rev: 0,
            onion: false,
            motion_path: false,
            path_cache: None,
            mod_drag: false,
            dof_pick: None,
            hand_rigs: None,
            hands_both: false,
            hands_left: true,
            tween_amount: 0.5,
            pose_lib: None,
            pose_cat: 0,
            pose_blend: 1.0,
            pose_save: None,
            pose_rename: None,
            pending_pose_thumb: None,
            tween_drag: None,
            lock_copies: Vec::new(),
            lock_rev: 0,
            layers_seen: None,
            key_ui_frame: 0,
            select_method: Default::default(),
            mesh_pick: Default::default(),
            mesh_tint: None,
            reduce_tol: Default::default(),
            reduce_preview: None,
            vmd_ask: None,
            export_active_only: false,
            import_ask: None,
            mods_panel_seen: false,
            mods_panel_seen_prev: false,
            mods_seen_rev: u64::MAX,
            mod_ghost: None,
            onion_cache: None,
            saved_rev: 0,
            allow_close: false,
            ctx_close: false,
            pending_thumb: None,
            renaming: None,
            gen_kind: crate::tools::Generator::Idle,
            gen_length: 120,
            gen_bpm: 120.0,
            viewport_rect: egui::Rect::NOTHING,
            view_bar_rect: egui::Rect::NOTHING,
            last_render_dt: 0.0,
            new_model_reset: false,
            frame_mode: FrameMode::Guide,
            view_scale: None,
            view_area: glam::Vec2::ONE,
            backdrop_rt: Default::default(),
            fx_simple: true,
            pg: Default::default(),
            fx_tab: FxTab::Materials,
            fx_unfold: Vec::new(),
            refine: Default::default(),
            refine_poke: true,
            held_dt: 0.0,
            quality_open: false,
            fps_shown: None,
            mat_sel: None,
            mat_tint: Vec::new(),
            mat_surface: None,
            mat_pin: None,
            mat_pick: Default::default(),
            mat_reveal: None,
            mat_more: Vec::new(),
            mat_search: String::new(),
            mat_by_kind: false,
            mat_thumbs: Default::default(),
            mat_hidden: Default::default(),
            mat_nodes_open: false,
            mnodes: MatNodeUi { zoom: 1.0, pan: egui::vec2(40.0, 30.0), ..Default::default() },
            user_presets: crate::material::UserPresets::load(),
            sel_light: None,
            preset_name_buf: String::new(),
        };
        for p in extra_presets {
            app.apply_preset(&p, false);
        }
        // how the window was left (ui-state.json); a migration from layout.json is saved at once
        let (ui_state, ui_new) = crate::uistate::load();
        app.apply_ui_state(&ui_state);
        app.ui_state_saved = if ui_new { crate::uistate::UiState { version: 0, ..ui_state } } else { ui_state };
        // preferences that set up a new session
        app.tl.snap = app.prefs.snap_default;
        app.tl.follow = app.prefs.follow_default;
        app.render_settings.path = app.prefs.render_folder_or_home().join("hanabi_render.mp4");
        if start_empty || start_home {
            app.scene.fps = app.prefs.new_project_fps;
        }
        app.mark_saved();
        // "--workspace effects:materials" opens a section of the Effects workspace.
        if let Some(tab) = args.workspace.as_deref().and_then(|w| w.split_once(':')).map(|(_, t)| t.to_ascii_lowercase()) {
            app.fx_tab = match tab.as_str() {
                t if t.starts_with("mat") => FxTab::Materials,
                t if t.starts_with("sta") => FxTab::Stage,
                t if t.starts_with("cam") || t.starts_with("scr") => FxTab::Screen,
                _ => FxTab::Materials,
            };
            if app.fx_tab == FxTab::Materials && !app.scene.models.is_empty() {
                app.mat_sel = Some((0, 3));
            }
        }
        if let Some(s) = app.scene.models.first() {
            app.sel_bone = s.data.bone_index("arm_L");
        }
        for f in args.files {
            app.open_path(&f);
        }
        if let Some(p) = last_project {
            app.open_path(&p);
        }
        if let Some(m) = prefs_msg {
            app.set_error(m);
        }
        match args.show.as_deref() {
            Some("credits") => app.show_credits = true,
            Some("prefs") => app.show_prefs = true,
            Some("video-help") => app.show_video_help = true,
            Some("physics") => app.open_physics_tab(),
            Some("pose") | Some("tools") | Some("expressions") | Some("modifiers") | Some("hands") | Some("layers") | Some("poselib") => {
                // Animation inspector tabs with a few bones picked (for pictures).
                use crate::ui::inspector::{InspCtx, InspTab};
                let t = match args.show.as_deref() {
                    Some("tools") => InspTab::Tools,
                    Some("expressions") => InspTab::Expressions,
                    Some("modifiers") => InspTab::Modifiers,
                    Some("hands") => InspTab::Hands,
                    Some("layers") => InspTab::Layers,
                    Some("poselib") => InspTab::PoseLib,
                    _ => InspTab::Pose,
                };
                app.set_insp_tab(InspCtx::Bone, t);
                if let Some(mi) = app.anim_model() {
                    if let Some(b) = app.scene.models[mi].data.bone_index("左腕").or_else(|| app.scene.models[mi].data.bone_index("arm_L")) {
                        app.sel_bone = Some(b);
                        app.select_op(crate::ui::animtools::SelOp::Mirror);
                        app.sel_bone = Some(b);
                    }
                }
            }
            Some("camera") => app.sel_camera = true,
            // the viewport's frame modes (for comparing pictures): only the render area, the
            // render area marked inside the whole view, or the whole view without the guide
            Some("frame-only") => app.frame_mode = FrameMode::Only,
            Some("frame-guide") => app.frame_mode = FrameMode::Guide,
            Some("frame-full") => app.frame_mode = FrameMode::Full,
            // the resource bar's details window, after a few readings (they come once a second)
            // the Quality popover open, and the top bar with a two-digit fps (its place must not move)
            Some("quality") => app.quality_open = true,
            Some("render-100") => app.render_100 = true,
            Some("fps-24") => app.fps_shown = Some(24.0),
            Some("struggle") => {
                app.show_resources = true;
                app.struggle.example();
            }
            Some("resources") => {
                app.show_resources = true;
                app.test_input_end = 500;
            }
            // an effect's Quality box, open on Custom (Light Shafts), beside one on Overall
            // (Ambient Occlusion): with --workspace effects:screen
            Some("fx-quality") => {
                use crate::effects::{NodeKind, PVal};
                let ao = app.graph.append_before_output(NodeKind::Ssao);
                let id = app.graph.append_before_output(NodeKind::LightShafts);
                app.fx_unfold = vec![ao, id];
                if let Some(n) = app.graph.node_mut(id) {
                    n.set("Quality", PVal::I(5));
                    n.set("Steps", PVal::F(24.0));
                    n.set("Jitter", PVal::B(true));
                }
            }
            // Effects → Stage → Lighting with Realistic lighting, By sun height and Ambient
            // Occlusion on sky light only (for pictures): with --workspace effects:stage
            Some("lighting") => {
                use crate::effects::{NodeKind, PVal};
                let ray = app.graph.append_before_output(NodeKind::RayLighting);
                let ao = app.graph.append_before_output(NodeKind::Ssao);
                if let Some(n) = app.graph.node_mut(ray) {
                    n.set("Sun mode", PVal::I(1));
                }
                if let Some(n) = app.graph.node_mut(ao) {
                    n.set("AO affects", PVal::I(1));
                }
            }
            // the first built-in light rig, its first light selected (for pictures)
            Some("lights") => {
                if let Some((_, rig)) = crate::material::builtin_light_rigs().into_iter().next() {
                    app.set_lights(rig);
                    if let Some(id) = app.scene.lights.first().map(|l| l.id) {
                        app.select_light(id);
                    }
                }
            }
            // the Phase 1 gate scene: two concert spots blinking in turn on every beat (15
            // frames = 120 BPM at 30 fps, Step keys), shadows on, and a bloom burst at frame 60
            // (the "chorus"); the timeline shows the Effects and Lights lanes (with "-curves",
            // the bloom's curve)
            Some(s @ ("light-keys" | "light-keys-curves")) => {
                use crate::paramkeys::{set_key, Interp, KeyVal};
                if let Some((_, rig)) = crate::material::builtin_light_rigs().into_iter().nth(1) {
                    app.set_lights(rig);
                }
                for (li, l) in app.scene.lights.iter_mut().enumerate().take(2) {
                    l.shadows = true;
                    l.light.intensity = 20.0;
                    for i in 0..8u32 {
                        set_key(&mut l.keys, "light.enabled", i * 15, KeyVal::B((i as usize + li) % 2 == 0), Some(Interp::Step));
                    }
                }
                let bloom = match app.graph.nodes.iter().find(|n| n.kind == crate::effects::NodeKind::Bloom) {
                    Some(n) => n.id,
                    None => app.graph.add(crate::effects::NodeKind::Bloom, [0.0, 0.0]),
                };
                let t = app.graph.keys.entry(bloom).or_default();
                for (f, v, ip) in [(0, 0.6, Interp::Linear), (52, 0.6, Interp::Ease), (60, 3.0, Interp::Ease), (80, 0.6, Interp::Linear)] {
                    set_key(t, "fx.bloom.intensity", f, KeyVal::F(v), Some(ip));
                }
                app.tl.show_mode = crate::app::ShowMode::Everything;
                app.tl.curves = s == "light-keys-curves";
                if app.tl.curves {
                    let k = (crate::motion::TrackId::FxParam(bloom, "fx.bloom.intensity".into()), 60);
                    app.sel_keys = vec![k.clone()];
                    app.active_key = Some(k);
                }
                app.apply_param_keys(true);
            }
            // the concert spots throwing their own shadows; the main light's shadows off so
            // only theirs show ("light-shadows-off": the same lights without shadows)
            Some(s @ ("light-shadows" | "light-shadows-off")) => {
                if let Some((_, rig)) = crate::material::builtin_light_rigs().into_iter().nth(1) {
                    app.set_lights(rig);
                }
                for l in &mut app.scene.lights {
                    l.shadows = s == "light-shadows";
                }
                app.scene.stage.self_shadow = false;
                app.scene.stage.ground_shadow = false;
                if let Some(id) = app.scene.lights.first().map(|l| l.id) {
                    app.select_light(id);
                }
            }
            // sparkles coming from the first model's right wrist (for pictures)
            Some("particles-hand") => {
                use crate::effects::{NodeKind, PVal};
                let id = match app.graph.nodes.iter().find(|n| n.kind == NodeKind::Particles) {
                    Some(n) => n.id,
                    None => app.graph.add(NodeKind::Particles, [0.0, 0.0]),
                };
                let wrist = app.scene.models.first().and_then(|m| m.data.bone_index("wrist_R")).map_or(0, |b| b + 1);
                if let Some(n) = app.graph.nodes.iter_mut().find(|n| n.id == id) {
                    n.upgrade();
                    for (k, v) in [("Kind", PVal::I(0)), ("Amount", PVal::F(600.0)), ("Size", PVal::F(0.3)), ("Area", PVal::F(1.5)), ("Height", PVal::F(1.5)), ("Emit from", PVal::I(1)), ("Follow model", PVal::I(0)), ("Follow bone", PVal::I(wrist))] {
                        n.set(k, v);
                    }
                }
            }
            // the selected material (Effects → Materials) customised with its own toon ramp and
            // a thick red outline
            Some("mat-toon") => {
                let name = app.mat_sel.and_then(|(mi, k)| app.scene.models.get(mi).and_then(|m| m.data.materials.get(k)).map(|m| m.name.clone()));
                if let Some(name) = name {
                    let mut fx = crate::material::MaterialFx::from_preset(crate::effects::MatPreset::guess(&name), 0.55);
                    fx.ramp_mode = 1;
                    fx.ramp = crate::material::builtin_ramps().remove(4).1;
                    fx.edge_mode = 1;
                    fx.edge_width = 3.0;
                    fx.edge_own_colour = true;
                    fx.edge_colour = [0.9, 0.1, 0.2];
                    app.graph.mat_fx.insert(name, fx);
                }
            }
            // the Game toon setup on the first model (the Phase 2 gate: flat face with the
            // fringe's shadow, eyes through hair, outlines per part), its first face part picked
            // ("game-toon-nothrough": the same without eyes showing through hair, to compare)
            Some(s @ ("game-toon" | "game-toon-nothrough")) => {
                if let Some(mi) = app.scene.models.iter().position(|m| !m.is_accessory()) {
                    app.game_toon_model(mi);
                    if s == "game-toon-nothrough" {
                        app.graph.mat_fx.values_mut().for_each(|f| f.through_hair = 0.0);
                    }
                    let face = app.scene.models[mi].data.materials.iter().position(|m| crate::material::ToonPart::guess(&m.name) == crate::material::ToonPart::Face);
                    app.mat_sel = Some((mi, face.unwrap_or(0)));
                }
            }
            // "Apply to": a strong Posterize only on the first model ("apply-only") or on
            // everything but it ("apply-except"), shown in Camera & Screen (for pictures)
            Some(s @ ("apply-only" | "apply-except")) => {
                let id = app.graph.append_before_output(crate::effects::NodeKind::Posterize);
                let first = app.scene.models.iter().find(|m| !m.is_accessory()).map(|m| m.name().to_string());
                if let Some(n) = app.graph.nodes.iter_mut().find(|n| n.id == id) {
                    n.set("Levels", crate::effects::PVal::F(3.0));
                    n.set("Mix", crate::effects::PVal::F(1.0));
                    n.apply = crate::effects::ApplyTo { mode: if s == "apply-only" { 1 } else { 2 }, models: first.into_iter().collect() };
                }
                app.fx_tab = crate::app::FxTab::Screen;
            }
            // the "bake modifiers into the exported file?" question (for pictures)
            Some("vmd-bake") => app.vmd_ask = Some((std::env::temp_dir().join("hanabi-picture.vmd"), false)),
            Some("physics-parts") => {
                // Parts tab with the selected model's first simulated body picked and the
                // wireframes on (for pictures of the tuning panel).
                app.open_physics_tab();
                app.phys_tab = 1;
                app.scene.stage.show_rigid = true;
                app.scene.stage.show_joints = true;
                app.phys_tool_shapes = true;
                app.phys_tool_joints = true;
                if let Some(m) = app.scene.selected.and_then(|i| app.scene.models.get(i)) {
                    let i = m.data.rigid_bodies.iter().position(|b| b.mode != crate::model::RigidMode::FollowBone).unwrap_or(0);
                    app.phys_sel = Some((m.id, false, i));
                }
            }
            Some("mcp") => app.show_mcp = true,
            _ => {}
        }
        if let Some(n) = args.frame {
            app.scene.playing = true;
            app.scene.force_reset_physics();
            for f in 0..=n {
                app.scene.frame = f as f32;
                app.scene.evaluate();
            }
            app.scene.playing = false;
        }
        app.edits_restart();
        app
    }

    /// The frame for key-state display (see `key_ui_frame`).
    pub fn key_frame(&self) -> u32 {
        if self.scene.playing {
            self.key_ui_frame
        } else {
            self.scene.frame.round() as u32
        }
    }
    pub fn set_status(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_err = false;
        self.status_warn = false;
        if self.label_pending {
            self.label_pending = false;
            if let Some(last) = self.undo.last_mut() {
                last.label = self.status.clone();
            }
        }
    }
    /// A status message that warns (yellow), like a model whose broken links were repaired.
    pub fn set_warning(&mut self, s: impl Into<String>) {
        self.set_status(s);
        self.status_warn = true;
    }
    pub fn set_error(&mut self, s: impl Into<String>) {
        self.status = s.into();
        self.status_err = true;
        self.status_warn = false;
    }

    /// Change parts' saved settings (hidden everywhere, shadow) with `change`, all in one undo
    /// step: `parts` as (model id, material), across models. Says what changed in `what`.
    pub fn change_parts(&mut self, parts: &[(u64, usize)], what: &str, change: impl Fn(&mut crate::scene::PartFlags)) {
        let targets: Vec<(usize, usize)> = parts.iter().filter_map(|&(id, mi)| self.scene.model_by_id(id).filter(|&i| mi < self.scene.models[i].data.materials.len()).map(|i| (i, mi))).collect();
        if targets.is_empty() {
            return;
        }
        self.checkpoint();
        for (i, mi) in &targets {
            let m = &mut self.scene.models[*i];
            let mut f = m.part(*mi);
            change(&mut f);
            m.set_part(*mi, f);
        }
        let name = |&(i, mi): &(usize, usize)| self.scene.models[i].data.materials[mi].name.clone();
        let who = if targets.len() == 1 { name(&targets[0]) } else { format!("{} parts", targets.len()) };
        self.set_status(format!("{who}: {what}"));
    }

    /// Turn an object's Casts shadows switch on or off (one undo step), saying so.
    pub fn set_casts_shadow(&mut self, id: u64, on: bool) {
        let Some(i) = self.scene.model_by_id(id) else { return };
        if self.scene.models[i].casts_shadow == on {
            return;
        }
        self.checkpoint();
        let m = &mut self.scene.models[i];
        m.casts_shadow = on;
        let n = m.name().to_string();
        self.set_status(format!("{n}: shadows {}", if on { "on" } else { "off" }));
    }

    pub fn checkpoint(&mut self) {
        // a look edit made before this one gets its own step, so undoing this one keeps it
        self.record_look();
        self.push_step();
    }

    /// A new undo step holding the project as it is now (and the look as last seen).
    pub fn push_step(&mut self) {
        self.edit_rev += 1;
        let snap = self.current_snapshot();
        self.undo.push(snap);
        // the status message the edit shows next names it in the history
        self.label_pending = true;
        // Each step copies every key; with dense captured motions (thousands of keys per bone)
        // 80 steps would take gigabytes, so keep as many as fit in about two million keys.
        let keys = |s: &Snapshot| s.motions.iter().map(|(_, m)| m.key_count()).sum::<usize>() + s.layers.iter().flat_map(|l| l.1.iter()).map(|l| l.motion.key_count()).sum::<usize>() + s.camera.key_count();
        let max_steps = self.prefs.undo_steps.max(2);
        while self.undo.len() > 2 && (self.undo.len() > max_steps || self.undo.iter().map(keys).sum::<usize>() > 2_000_000) {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    fn restore(&mut self, s: Snapshot) {
        for (id, m) in s.motions {
            if let Some(i) = self.scene.model_by_id(id) {
                self.scene.models[i].motion = m;
            }
        }
        for (id, layers, active) in s.layers {
            if let Some(i) = self.scene.model_by_id(id) {
                let md = &mut self.scene.models[i];
                if md.layers.len() != layers.len() {
                    md.layer_caches = (0..layers.len()).map(|_| Default::default()).collect();
                }
                md.layers = layers;
                md.active_layer = active.min(md.layers.len().saturating_sub(1));
            }
        }
        for (id, tracks, props, casts, parts) in s.objects {
            if let Some(i) = self.scene.model_by_id(id) {
                self.scene.models[i].casts_shadow = casts;
                self.scene.models[i].parts = parts;
                self.scene.models[i].attach_tracks = tracks;
                self.scene.models[i].prop_keys = props;
                self.scene.models[i].prop_edited = false;
            }
        }
        self.scene.mods_check = true;
        self.scene.camera_motion = s.camera;
        self.scene.markers = s.markers;
        (self.scene.bpm, self.scene.beat_offset) = s.beats;
        self.scene.lights = s.lights;
        self.scene.sync_groups();
        s.look.put(self);
        self.look_seen = s.look;
        self.param_keys_frame = -1.0;
        self.scene.restore_unkeyed(&s.unkeyed);
        // the keys selected then, as they are back where they were (none if another model is selected now)
        let same = s.sel.0 == self.selected_id();
        (self.sel_keys, self.active_key) = if same { (s.sel.1, s.sel.2) } else { Default::default() };
    }

    fn selected_id(&self) -> Option<u64> {
        self.scene.selected.and_then(|i| self.scene.models.get(i)).map(|m| m.id)
    }

    /// After another model was selected (from anywhere): the same bone and expression by name,
    /// and none of the old model's keys. Runs at the start of every update and AI tool.
    pub fn selection_follows_model(&mut self) {
        let now = self.selected_id();
        let was = std::mem::replace(&mut self.sel_of, now);
        if was.is_none() || was == now {
            return;
        }
        let data = |id: Option<u64>| id.and_then(|id| self.scene.model_by_id(id)).map(|i| self.scene.models[i].data.clone());
        let (old, new) = (data(was), data(now));
        let bone = |b: usize| new.as_ref()?.bone_index(&old.as_ref()?.bones.get(b)?.name);
        let morph = |b: usize| new.as_ref()?.morph_index(&old.as_ref()?.morphs.get(b)?.name);
        (self.sel_bone, self.sel_morph) = (self.sel_bone.and_then(bone), self.sel_morph.and_then(morph));
        self.sel_keys.retain(|k| !matches!(k.0, TrackId::Bone(_) | TrackId::Morph(_)));
        self.check_active_key();
    }

    pub(crate) fn current_snapshot(&self) -> Snapshot {
        Snapshot {
            motions: self.scene.models.iter().map(|m| (m.id, m.motion.clone())).collect(),
            layers: self.scene.models.iter().map(|m| (m.id, m.layers.clone(), m.active_layer)).collect(),
            camera: self.scene.camera_motion.clone(),
            objects: self.scene.models.iter().map(|m| (m.id, m.attach_tracks.clone(), m.prop_keys.clone(), m.casts_shadow, m.parts.clone())).collect(),
            markers: self.scene.markers.clone(),
            beats: (self.scene.bpm, self.scene.beat_offset),
            lights: self.scene.lights.clone(),
            look: self.look_seen.clone(),
            label: String::new(),
            frame: self.scene.frame.round().max(0.0) as u32,
            at: std::time::Instant::now(),
            value: None,
            unkeyed: self.scene.unkeyed(),
            sel: (self.selected_id(), self.sel_keys.clone(), self.active_key.clone()),
        }
    }

    /// "Undo history": every kept step; clicking one undoes or redoes until that step.
    fn history_window(&mut self, ctx: &egui::Context) {
        if !self.show_history {
            return;
        }
        let mut open = true;
        let mut target: Option<usize> = None;
        let (nu, nr) = (self.undo.len(), self.redo.len());
        egui::Window::new("Undo history").open(&mut open).default_width(300.0).default_height(360.0).show(ctx, |ui| {
            theme::hint(ui, "Click a step to go back or forward to it. Animation edits only (keys, markers, beat grid); physics tweaks have their own undo in the Physics window.");
            ui.label(RichText::new(format!("{} step(s){}", nu + nr, if nr > 0 { format!(" · {nr} undone (grey)") } else { String::new() })).size(theme::TEXT_SM));
            ui.add_space(theme::SP_3);
            let ago = |t: std::time::Instant| {
                let s = t.elapsed().as_secs();
                if s < 60 { "just now".to_string() } else if s < 3600 { format!("{} min ago", s / 60) } else { format!("{} h ago", s / 3600) }
            };
            let name = |l: &str, f: u32| if l.is_empty() { format!("Edit at frame {f}") } else { l.to_string() };
            egui::ScrollArea::vertical().auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
                // state 0 = the oldest kept; state k = after k steps; the current state is nu
                let first = if nu > 0 || nr > 0 { "Start (oldest step kept)" } else { "Nothing to undo yet" };
                if ui.selectable_label(nu == 0, RichText::new(first).italics()).on_hover_text("Go back before every step in this list").clicked() {
                    target = Some(0);
                }
                for i in 0..nu {
                    let s = &self.undo[i];
                    let cur = i + 1 == nu;
                    let txt = format!("{}  ( {})", name(&s.label, s.frame), ago(s.at));
                    let mark = crate::ui::icons::img(crate::ui::icons::CHEVRON_RIGHT, 12.0, if cur { theme::ACCENT } else { Color32::TRANSPARENT });
                    let rt = if cur { RichText::new(txt).strong() } else { RichText::new(txt) };
                    if ui.add(egui::Button::selectable(cur, (mark, rt))).on_hover_text("Go to the state right after this step (Ctrl+Z / Ctrl+Y move one step)").clicked() {
                        target = Some(i + 1);
                    }
                }
                for j in (0..nr).rev() {
                    let s = &self.redo[j];
                    let txt = format!("{}  ( {})", name(&s.label, s.frame), ago(s.at));
                    if ui.selectable_label(false, RichText::new(txt).color(theme::TEXT_DIM)).on_hover_text("Undone: click to redo up to here (Ctrl+Y redoes one step)").clicked() {
                        target = Some(nu + (nr - j));
                    }
                }
            });
        });
        if let Some(t) = target {
            let mut moved = 0i64;
            while self.undo.len() > t {
                self.do_undo();
                moved -= 1;
            }
            while self.undo.len() < t && !self.redo.is_empty() {
                self.do_redo();
                moved += 1;
            }
            match moved {
                0 => {}
                m if m < 0 => self.set_status(format!("Went back {} step(s)", -m)),
                m => self.set_status(format!("Went forward {m} step(s)")),
            }
        }
        self.show_history = open && self.show_history;
    }

    /// Apply the UI scale and save the preferences about 1 s after the last change.
    fn prefs_tick(&mut self, ctx: &egui::Context) {
        if !self.show_prefs {
            // closing Preferences drops a UI scale that wasn't applied
            self.ui_scale_edit = None;
        }
        if let Some(n) = self.ui_scale_auto {
            // first start: size the UI to the screen once (the screen size can take a few frames)
            if let Some(screen) = screen_points(ctx) {
                self.ui_scale_auto = None;
                self.prefs.ui_scale = crate::prefs::auto_ui_scale(screen);
                self.set_status(format!(
                    "UI scale set to {:.0} % to suit this screen (change it in Preferences → Interface)",
                    self.prefs.ui_scale * 100.0
                ));
            } else {
                self.ui_scale_auto = (n < 60).then_some(n + 1);
            }
        }
        if self.layout_width.is_none() {
            let z = ctx.zoom_factor();
            if self.zoom_applied > 0.0 && (z - self.zoom_applied).abs() > 0.001 {
                // zoomed with Ctrl +/-: that is the UI scale now
                self.prefs.ui_scale = z.clamp(0.9, 1.5);
            }
            if (self.prefs.ui_scale - z).abs() > 0.001 {
                ctx.set_zoom_factor(self.prefs.ui_scale);
            }
            self.zoom_applied = self.prefs.ui_scale;
        }
        // the Bullet-like physics experiments live in Preferences; the engine reads them from
        // its settings
        self.scene.physics_cfg.engine.bullet = self.prefs.physics_bullet;
        if self.prefs != self.prefs_prev {
            self.prefs.sanitize();
            // the curve for new keys follows the preference only when that preference itself
            // changed (a Custom curve set in the inspector stays for this session)
            if self.prefs.new_key_curve != self.prefs_prev.new_key_curve {
                self.default_curve = self.prefs.curve();
                self.default_camera_curves = [self.default_curve; 6];
            }
            if self.prefs.ffmpeg_path != self.prefs_prev.ffmpeg_path {
                crate::export::set_preferred_ffmpeg(self.prefs.ffmpeg_path.clone());
            }
            self.prefs_prev = self.prefs.clone();
            self.prefs_changed_at = Some(Instant::now());
        }
        if let Some(t) = self.prefs_changed_at {
            if t.elapsed().as_secs_f32() >= 1.0 {
                self.save_prefs_now();
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(1100));
            }
        }
    }

    /// The remembered parts of the window as they are now.
    pub fn capture_ui_state(&self) -> crate::uistate::UiState {
        let st = &self.scene.stage;
        crate::uistate::UiState {
            version: 1,
            window_pos: self.window_now.map(|w| w.0).or(self.ui_state_saved.window_pos),
            window_size: self.window_now.map(|w| w.1).or(self.ui_state_saved.window_size),
            maximized: self.window_now.map(|w| w.2).unwrap_or(self.ui_state_saved.maximized),
            monitor_size: self.monitor_now.or(self.ui_state_saved.monitor_size),
            inspector_full: self.inspector_full,
            left_open: self.left_open,
            tl_views: self.tl_views.clone(),
            phys_tool_shapes: self.phys_tool_shapes,
            effects_preview: self.effects_preview,
            phys_tool_joints: self.phys_tool_joints,
            outliner_split: self.outliner_split,
            outliner_split_set: self.outliner_split_set,
            insp_tabs: self.insp_tabs.clone(),
            sections: self.sections_open.clone(),
            gizmo_move: self.gizmo == GizmoMode::Move,
            gizmo_local: self.gizmo_local,
            onion: self.onion,
            motion_path: self.motion_path,
            frame_mode: match self.frame_mode {
                FrameMode::Full => 0,
                FrameMode::Guide => 1,
                FrameMode::Only => 2,
            },
            select_method: Some(self.select_method.index() as u8),
            select_method_pref: Some(self.prefs.select_method_default.index() as u8),
            show_bones: st.show_bones,
            show_rigid: st.show_rigid,
            show_joints: st.show_joints,
            show_physics_bones: st.show_physics_bones,
            show_other_bones: st.show_other_bones,
            show_floor: st.show_floor,
            show_grid: st.show_grid,
            tl_zoom: self.tl.px_per_frame,
            tl_show_everything: self.tl.show_mode == ShowMode::Everything,
            tl_always_camera: self.tl.always_camera,
            tl_show_audio: self.tl.show_audio,
            tl_show_markers: self.tl.show_markers,
            tl_show_morphs: self.tl.show_morphs,
            tl_tracks: match self.tl.tracks {
                TrackFilter::All => 0,
                TrackFilter::Keyed => 1,
                TrackFilter::Selected => 2,
                TrackFilter::KeyedSelected => 3,
            },
            tl_always_groups: self.tl.always_groups.iter().cloned().collect(),
            tl_hidden_groups: self.tl.hidden_groups.iter().cloned().collect(),
            tl_curves: self.tl.curves,
            tl_curve_ch: self.tl.curve_ch,
            track: self.track,
            view_panel_open: true,
            fx_simple: self.fx_simple,
            fx_tab: match self.fx_tab {
                FxTab::Materials => 1,
                FxTab::Stage => 2,
                FxTab::Screen => 3,
            },
            home_list_view: self.home_ui.list_view,
            home_sort_by_name: self.home_ui.sort_by_name,
            audio_scrub: self.scene.audio_scrub,
            grade_split: self.grade.split_compare,
            grade_split_pos: self.grade.split_pos,
        }
    }

    /// Put the remembered window state back (at start).
    pub fn apply_ui_state(&mut self, u: &crate::uistate::UiState) {
        self.inspector_full = u.inspector_full;
        self.left_open = u.left_open;
        self.tl_views = u.tl_views.clone();
        self.phys_tool_shapes = u.phys_tool_shapes;
        self.effects_preview = u.effects_preview;
        self.phys_tool_joints = u.phys_tool_joints;
        self.outliner_split = u.outliner_split;
        self.outliner_split_set = u.outliner_split_set;
        self.insp_tabs = u.insp_tabs.clone();
        self.sections_open = u.sections.clone();
        self.gizmo = if u.gizmo_move { GizmoMode::Move } else { GizmoMode::Rotate };
        self.gizmo_local = u.gizmo_local;
        self.onion = u.onion;
        self.motion_path = u.motion_path;
        self.frame_mode = match u.frame_mode {
            0 => FrameMode::Full,
            2 => FrameMode::Only,
            _ => FrameMode::Guide,
        };
        // the toolbar's last choice, unless the Preferences default changed since
        let pref = self.prefs.select_method_default;
        self.select_method = match (u.select_method, u.select_method_pref) {
            (Some(m), Some(p)) if p as usize == pref.index() => crate::meshpick::SelectMethod::from_index(m as usize),
            _ => pref,
        };
        self.tl.px_per_frame = u.tl_zoom;
        self.tl.show_mode = if u.tl_show_everything { ShowMode::Everything } else { ShowMode::Follow };
        self.tl.always_camera = u.tl_always_camera;
        self.tl.show_audio = u.tl_show_audio;
        self.tl.show_markers = u.tl_show_markers;
        self.tl.show_morphs = u.tl_show_morphs;
        self.tl.tracks = match u.tl_tracks {
            0 => TrackFilter::All,
            1 => TrackFilter::Keyed,
            2 => TrackFilter::Selected,
            _ => TrackFilter::KeyedSelected,
        };
        self.tl.always_groups = u.tl_always_groups.iter().cloned().collect();
        self.tl.hidden_groups = u.tl_hidden_groups.iter().cloned().collect();
        self.tl.curves = u.tl_curves;
        self.tl.curve_ch = u.tl_curve_ch;
        self.track = u.track;
        self.fx_simple = u.fx_simple;
        self.fx_tab = match u.fx_tab {
            2 => FxTab::Stage,
            3 => FxTab::Screen,
            // 0 was the Lights tab: its lighting style is on top of Materials now
            _ => FxTab::Materials,
        };
        self.home_ui.list_view = u.home_list_view;
        self.home_ui.sort_by_name = u.home_sort_by_name;
        self.apply_scene_view(u);
    }

    /// The remembered view settings that live in the scene and colour grade; put back after a
    /// project opens or a new one starts, so opening a file never changes them.
    pub fn apply_scene_view(&mut self, u: &crate::uistate::UiState) {
        let st = &mut self.scene.stage;
        st.show_bones = u.show_bones;
        st.show_rigid = u.show_rigid;
        st.show_joints = u.show_joints;
        st.show_physics_bones = u.show_physics_bones;
        st.show_other_bones = u.show_other_bones;
        st.show_floor = u.show_floor;
        st.show_grid = u.show_grid;
        self.scene.audio_scrub = u.audio_scrub;
        self.grade.split_compare = u.grade_split;
        self.grade.split_pos = u.grade_split_pos;
    }

    /// Note the window's place and size, re-centre a window left off-screen, and save the state
    /// about a second after it changed.
    fn ui_state_tick(&mut self, ctx: &egui::Context) {
        let (outer, inner, maxed, monitor) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().inner_rect, i.viewport().maximized.unwrap_or(false), i.viewport().monitor_size));
        if self.layout_width.is_none() && self.screenshot.is_none() {
            if let (Some(o), Some(n)) = (outer, inner) {
                // keep the normal size while maximized, so un-maximizing comes back to it
                let keep = self.window_now.filter(|_| maxed).map(|w| (w.0, w.1));
                let (pos, size) = keep.unwrap_or(([o.min.x, o.min.y], [n.width(), n.height()]));
                self.window_now = Some((pos, size, maxed));
                if let Some(m) = monitor {
                    self.monitor_now = Some([m.x, m.y]);
                }
                if !self.window_checked && self.frame_count > 3 {
                    self.window_checked = true;
                    if let Some(m) = monitor {
                        // Only one monitor's size is known, so a window on a second monitor
                        // looks "outside" it. Move it back only when the screen setup changed
                        // since it was saved (a different monitor size) and it's outside the
                        // current monitor; otherwise trust the saved position.
                        let setup_changed = self.ui_state_saved.monitor_size.is_some_and(|s| (s[0] - m.x).abs() > 1.0 || (s[1] - m.y).abs() > 1.0);
                        let off = o.min.x > m.x - 60.0 || o.min.y > m.y - 60.0 || o.max.x < 60.0 || o.max.y < 40.0;
                        if setup_changed && off && !maxed {
                            let c = egui::pos2(((m.x - o.width()) * 0.5).max(0.0), ((m.y - o.height()) * 0.5).max(0.0));
                            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(c));
                        }
                    }
                }
            }
        }
        if self.ui_state_checked.elapsed().as_secs_f32() >= 1.0 {
            self.ui_state_checked = Instant::now();
            if self.capture_ui_state() != self.ui_state_saved {
                self.save_ui_state_now();
            }
        }
    }

    pub fn save_ui_state_now(&mut self) {
        let s = self.capture_ui_state();
        if s == self.ui_state_saved {
            return;
        }
        if crate::uistate::save(&s).is_ok() {
            self.ui_state_saved = s;
        }
    }

    /// Write the preferences if they changed since the last save.
    pub fn save_prefs_now(&mut self) {
        self.prefs_changed_at = None;
        if self.prefs == self.prefs_saved {
            return;
        }
        match crate::prefs::save(&self.prefs) {
            Ok(()) => self.prefs_saved = self.prefs.clone(),
            Err(e) => self.set_error(format!("Couldn't save the preferences: {e}")),
        }
    }

    /// Does this key exist?
    pub fn key_exists(&self, k: &(TrackId, u32)) -> bool {
        match &k.0 {
            TrackId::Camera => self.scene.camera_motion.camera.iter().any(|c| c.frame == k.1),
            TrackId::Light => self.scene.camera_motion.light.iter().any(|c| c.frame == k.1),
            TrackId::Shadow => self.scene.camera_motion.shadow.iter().any(|c| c.frame == k.1),
            TrackId::Bone(n) => self.scene.selected.and_then(|mi| self.scene.models.get(mi)).and_then(|m| m.motion.bones.get(n)).is_some_and(|v| v.binary_search_by_key(&k.1, |x| x.frame).is_ok()),
            TrackId::Morph(n) => self.scene.selected.and_then(|mi| self.scene.models.get(mi)).and_then(|m| m.motion.morphs.get(n)).is_some_and(|v| v.iter().any(|x| x.frame == k.1)),
            TrackId::Attach(..) | TrackId::Prop(_) => self.scene.obj_track_frames(&k.0).contains(&k.1),
            TrackId::FxParam(..) | TrackId::LightParam(..) => self.param_track_frames(&k.0).contains(&k.1),
        }
    }

    /// The active key is only kept while it is selected and still exists.
    fn check_active_key(&mut self) {
        if let Some(k) = &self.active_key {
            if !self.sel_keys.contains(k) || !self.key_exists(k) {
                self.active_key = None;
            }
        }
    }

    /// Record value resets / pastes from value labels: one undo step each, named by its status.
    pub fn apply_value_fixes(&mut self, fixes: Vec<ValueFix>) {
        // the reset or pasted value is already in place: its step's swap undoes it, so the look
        // as it is now is the one seen (not a second step)
        if !fixes.is_empty() {
            self.look_sync();
        }
        for f in fixes {
            self.checkpoint();
            self.label_pending = false;
            if let Some(s) = self.undo.last_mut() {
                s.value = Some(f.swap);
                s.label = f.status.clone();
            }
            self.set_status(f.status);
        }
    }

    pub fn do_undo(&mut self) {
        // an edit not recorded yet gets its step first (so Undo takes it back)
        self.record_look();
        self.edit_rev += 1;
        if let Some(mut s) = self.undo.pop() {
            let mut cur = self.current_snapshot();
            (cur.label, cur.frame, cur.at) = (s.label.clone(), s.frame, s.at);
            // the value swap after the restore: it may put back an edit the step's own copy
            // of the unkeyed edits doesn't have (Play's discard)
            let sw = s.value.take();
            self.restore(s);
            if let Some(mut sw) = sw {
                sw(self);
                cur.value = Some(sw);
            }
            self.redo.push(cur);
            self.set_status("Undo");
        }
        // what was put back is the look seen (not a new edit); keyed settings show their keys
        self.look_sync();
        self.apply_param_keys(true);
    }
    pub fn do_redo(&mut self) {
        // an edit not recorded yet gets its step first (so Undo takes it back)
        self.record_look();
        self.edit_rev += 1;
        if let Some(mut s) = self.redo.pop() {
            let mut cur = self.current_snapshot();
            (cur.label, cur.frame, cur.at) = (s.label.clone(), s.frame, s.at);
            let sw = s.value.take();
            self.restore(s);
            if let Some(mut sw) = sw {
                sw(self);
                cur.value = Some(sw);
            }
            self.undo.push(cur);
            self.set_status("Redo");
        }
        // what was put back is the look seen (not a new edit); keyed settings show their keys
        self.look_sync();
        self.apply_param_keys(true);
    }

    pub fn open_path(&mut self, p: &std::path::Path) {
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        if ext == "hproj" {
            self.guard_unsaved(crate::ui::home::ConfirmAction::OpenProject(p.to_path_buf()), "Open another project");
            return;
        }
        // what loads while Home is up goes into the open project, shown in Animate
        if self.home {
            self.go_mode(Workspace::Animation);
        }
        let is_motion = matches!(ext.as_str(), "vmd" | "hmo");
        // A dance or pose goes onto the selected model; if the selection isn't a model (a stage,
        // a prop, the camera, the song or nothing) and there is exactly one model, onto that one.
        if is_motion || ext == "vpd" {
            let is_model = |m: &crate::scene::ModelInstance| !m.is_accessory() && (!m.data.rigid_bodies.is_empty() || m.data.bone_index("上半身").is_some() || m.data.bone_index("頭").is_some());
            let sel_ok = self.scene.selected.and_then(|i| self.scene.models.get(i)).map(|m| is_model(m)).unwrap_or(false) && !self.sel_camera && !self.sel_audio;
            if !sel_ok {
                let models: Vec<usize> = (0..self.scene.models.len()).filter(|&i| is_model(&self.scene.models[i])).collect();
                if models.len() == 1 {
                    self.scene.selected = Some(models[0]);
                }
            }
        }
        // a dance onto a model that already moves: ask whether it replaces the Base or becomes a layer
        if is_motion {
            let target = self.scene.selected.and_then(|i| self.scene.models.get(i)).filter(|m| !m.is_accessory() && m.key_count_all() > 0);
            let camera_only = crate::layerops::read_motion_file(p).map(|m| m.is_camera_motion()).unwrap_or(true);
            if target.is_some() && !camera_only {
                self.import_ask = Some(p.to_path_buf());
                return;
            }
            self.checkpoint();
        }
        match self.scene.load_path(p) {
            Ok(msg) => {
                if matches!(ext.as_str(), "pmx" | "pmd" | "x") {
                    self.sel_bone = None;
                    self.sel_morph = None;
                    self.sel_camera = false;
                    self.sel_audio = false;
                }
                if ext == "wav" {
                    self.select_audio();
                }
                if msg.contains('⚠') {
                    self.set_warning(msg)
                } else {
                    self.set_status(msg)
                }
            }
            Err(e) => self.set_error(e),
        }
    }

    /// File picker for one kind of file: "model", "accessory", "motion", "pose", "audio" or "project".
    pub fn load_dialog(&mut self, kind: &str) {
        let (title, name, exts): (&str, &str, &[&str]) = match kind {
            "model" => ("Load model", "Models (PMX / PMD)", &["pmx", "pmd"]),
            "accessory" => ("Load accessory / stage", "Accessories (X)", &["x"]),
            "motion" => ("Load motion", "Motions (VMD / HMO)", &["vmd", "hmo"]),
            "pose" => ("Load pose", "Poses (VPD)", &["vpd"]),
            "animation" => ("Load animation", "Motions and poses (VMD / HMO / VPD)", &["vmd", "hmo", "vpd"]),
            "audio" => ("Load audio", "Audio (WAV)", &["wav"]),
            _ => ("Open project", "Hanabi project", &["hproj"]),
        };
        let dlg = rfd::FileDialog::new().set_title(title).add_filter(name, exts);
        let files = if kind == "project" { dlg.pick_file().map(|f| vec![f]) } else { dlg.pick_files() };
        if let Some(files) = files {
            for f in files {
                self.open_path(&f);
            }
        }
    }

    pub fn open_dialog(&mut self) {
        if let Some(files) = rfd::FileDialog::new()
            .add_filter("All supported", &["pmx", "pmd", "x", "vmd", "hmo", "vpd", "wav", "hproj"])
            .add_filter("Models", &["pmx", "pmd"])
            .add_filter("Accessories", &["x"])
            .add_filter("Motions", &["vmd", "hmo"])
            .add_filter("Poses", &["vpd"])
            .add_filter("Audio", &["wav"])
            .add_filter("Projects", &["hproj"])
            .pick_files()
        {
            let rank = |p: &std::path::PathBuf| match p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref() {
                Some("hproj") => 0,
                Some("pmx") | Some("pmd") => 1,
                Some("x") => 2,
                Some("wav") => 3,
                _ => 4,
            };
            let mut files = files;
            files.sort_by_key(rank);
            for f in files {
                self.open_path(&f);
            }
        }
    }

    /// Save a motion file; a VMD gets the modifiers baked in (see `save_motion_to_opts`).
    pub fn save_motion_to(&mut self, path: &std::path::Path, camera: bool) -> Result<String, String> {
        self.save_motion_to_opts(path, camera, true)
    }

    /// Does the motion that would be saved have modifiers on?
    pub fn motion_has_modifiers(&self, camera: bool) -> bool {
        if !camera && self.scene.selected.and_then(|i| self.scene.models.get(i)).map(|m| m.needs_layer_bake()).unwrap_or(false) {
            return true;
        }
        if camera {
            !crate::modifiers::active(&self.scene.camera_motion.modifiers, true).is_empty()
        } else {
            self.scene.selected.and_then(|i| self.scene.models.get(i)).map(|m| !crate::modifiers::active(&m.motion.modifiers, false).is_empty()).unwrap_or(false)
        }
    }

    /// Save a motion file. A VMD with `bake` gets the modifiers baked into keys (only the file
    /// changes, not the project). A Hanabi motion (.hmo) keeps every layer (keys and settings)
    /// and every modifier live, like the project does.
    pub fn save_motion_to_opts(&mut self, path: &std::path::Path, camera: bool, bake: bool) -> Result<String, String> {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        if ext == "hmo" {
            return self.save_hmo(path, camera);
        }
        let to = self.scene.end_frame();
        let fps = self.scene.fps.max(1.0);
        let tol = self.reduce_tol;
        let baking = bake && ext != "hmo" && self.motion_has_modifiers(camera);
        let motion = if camera {
            if baking { crate::modifiers::baked_copy(&self.scene.camera_motion, None, fps, to, tol) } else { self.scene.camera_motion.clone() }
        } else {
            let i = self.scene.selected.ok_or("Select a model first")?;
            let md = &self.scene.models[i];
            let mut m = if baking && md.layered() {
                // every layer and its modifiers, sampled and fitted
                md.baked_layers(to.max(md.max_frame()), tol)
            } else if baking {
                crate::modifiers::baked_copy(&md.motion, Some((&md.data, &md.physics_bones)), fps, to, tol)
            } else if md.layered() && !self.export_active_only {
                md.layer_motion(0).clone()
            } else {
                md.motion.clone()
            };
            m.model_name = md.data.name.clone();
            m
        };
        let count = motion.key_count();
        let mut motion = motion;
        if camera {
            motion.model_name = "カメラ・照明".into();
        }
        std::fs::write(path, crate::formats::vmd::write(&motion)).map_err(|e| e.to_string())?;
        // attach and prop keys have no place in a VMD
        let objects = self.scene.models.iter().any(|m| !m.attach_tracks.is_empty() || !m.prop_keys.is_empty());
        Ok(format!("Saved {} keys to {}{}{}", count, path.display(), if baking { " (modifiers baked in)" } else { "" }, if objects { " · " } else { "" }.to_string() + if objects { VMD_OBJECT_NOTE } else { "" }))
    }

    /// The selected model's every layer and modifier (or the camera's keys and modifiers) as
    /// .hmo. ("Selected layer only" is a VMD choice.)
    fn save_hmo(&mut self, path: &std::path::Path, camera: bool) -> Result<String, String> {
        let (s, layers, mods, keys) = if camera {
            let c = &self.scene.camera_motion;
            (crate::motion::save_own(c, self.scene.fps)?, 1, c.modifiers.len(), c.key_count())
        } else {
            let i = self.scene.selected.ok_or("Select a model first")?;
            let md = &self.scene.models[i];
            let mut base = md.layer_motion(0).clone();
            base.model_name = md.data.name.clone();
            let n = md.layers.len();
            let mods = (0..n).map(|l| md.layer_motion(l).modifiers.len()).sum();
            let keys = (0..n).map(|l| md.layer_motion(l).key_count()).sum();
            (crate::motion::save_own_layers(&base, crate::project::layers_of(md), md.active_layer, self.scene.fps)?, n, mods, keys)
        };
        std::fs::write(path, s).map_err(|e| e.to_string())?;
        let plural = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
        let mut parts = Vec::new();
        if layers > 1 {
            parts.push(plural(layers, "layer"));
        }
        if mods > 0 {
            parts.push(plural(mods, "modifier"));
        }
        parts.push(format!("{} key{}", crate::ui::modifiers_ui::thousands(keys), if keys == 1 { "" } else { "s" }));
        Ok(format!("Saved {} to {}", parts.join(", "), path.display()))
    }

    pub fn save_motion_dialog(&mut self, camera: bool) {
        let name = if camera { "camera".to_string() } else { self.scene.selected.map(|i| self.scene.models[i].data.name.clone()).unwrap_or_else(|| "motion".into()) };
        if let Some(p) = rfd::FileDialog::new()
            .set_file_name(format!("{name}.vmd"))
            .add_filter("MMD-compatible motion", &["vmd"])
            .add_filter("Hanabi motion (readable)", &["hmo"])
            .save_file()
        {
            let vmd = p.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("vmd")).unwrap_or(true);
            if vmd && self.motion_has_modifiers(camera) {
                self.vmd_ask = Some((p, camera));
                return;
            }
            match self.save_motion_to(&p, camera) {
                Ok(m) => self.set_status(m),
                Err(e) => self.set_error(e),
            }
        }
    }

    pub fn save_pose_dialog(&mut self) {
        let Some(i) = self.scene.selected else { return };
        let m = &self.scene.models[i];
        let mut pose = crate::formats::vpd::Pose { model_name: m.data.name.clone(), ..Default::default() };
        for (bi, b) in m.data.bones.iter().enumerate() {
            let (p, r) = m.bone_pose(bi);
            if p.length_squared() > 1e-8 || r.angle_between(glam::Quat::IDENTITY) > 1e-4 {
                pose.bones.push((b.name.clone(), p, r));
            }
        }
        if let Some(path) = rfd::FileDialog::new().set_file_name("pose.vpd").add_filter("Pose", &["vpd"]).save_file() {
            match std::fs::write(&path, crate::formats::vpd::write(&pose)) {
                Ok(_) => self.set_status(format!("Saved pose ({} bones)", pose.bones.len())),
                Err(e) => self.set_error(e.to_string()),
            }
        }
    }

    pub fn save_project_to(&mut self, path: &std::path::Path) -> Result<String, String> {
        let s = crate::project::save(&self.scene, &self.graph, &self.grade, &self.render_settings, Some(path))?;
        // a project opened from an older version: keep the file as it was before converting
        if let Some((opened, old)) = self.effects_upgraded_from.take() {
            if opened == path {
                crate::project::keep_pre_upgrade_copy(path, old);
            }
        }
        crate::project::write_safely(path, &s, true)?;
        // The project is saved, so its automatic backup is no longer needed.
        let _ = std::fs::remove_file(crate::project::autosave_path(Some(path)));
        self.project_path = Some(path.to_path_buf());
        self.mark_saved();
        self.pending_thumb = Some(path.to_path_buf());
        self.add_recent(path);
        Ok(format!("Project saved to {}", path.display()))
    }

    /// Every three minutes, back up a project with unsaved changes (written in the background).
    fn autosave_tick(&mut self) {
        if self.screenshot.is_some() || !self.dirty {
            return;
        }
        let every = self.prefs.autosave_minutes * 60.0;
        if every <= 0.0 || self.last_autosave.elapsed().as_secs_f32() < every || self.autosave_busy.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        self.last_autosave = std::time::Instant::now();
        let path = crate::project::autosave_path(self.project_path.as_deref());
        // An untitled project's backup lives in the config folder: keep its render path absolute
        // (relative to the config folder would be wrong once the project is saved elsewhere).
        let rel_to = self.project_path.as_ref().map(|_| path.as_path());
        let Ok(text) = crate::project::save(&self.scene, &self.graph, &self.grade, &self.render_settings, rel_to) else { return };
        let busy = self.autosave_busy.clone();
        busy.store(true, std::sync::atomic::Ordering::SeqCst);
        std::thread::spawn(move || {
            let _ = crate::project::write_safely(&path, &text, false);
            busy.store(false, std::sync::atomic::Ordering::SeqCst);
        });
    }

    pub(crate) fn open_autosave(&mut self, auto: std::path::PathBuf) {
        let keep = self.project_path.clone();
        match self.load_project(&auto) {
            Ok(_) => {
                // Keep working on the real project file; the next save replaces it.
                self.project_path = keep;
                self.edit_rev += 1;
                self.edits_restart();
                self.set_status("Opened the last autosave. Save to keep it.");
            }
            Err(e) => self.set_error(e),
        }
    }

    pub fn save_project_dialog(&mut self, save_as: bool) {
        let path = match (&self.project_path, save_as) {
            (Some(p), false) => Some(p.clone()),
            _ => rfd::FileDialog::new().set_file_name("project.hproj").add_filter("Hanabi project", &["hproj"]).save_file(),
        };
        if let Some(p) = path {
            match self.save_project_to(&p) {
                Ok(m) => self.set_status(m),
                Err(e) => self.set_error(e),
            }
        }
    }

    pub fn load_project(&mut self, path: &std::path::Path) -> Result<String, String> {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let (scene, p, problems) = crate::project::open_scene(&text, path)?;
        let p_switched = p.locked_joints_switched;
        self.effects_upgraded_from = p.effects_upgraded_from.map(|v| (path.to_path_buf(), v));
        let mut render_note = None;
        let render = match &p.render {
            Some(r) => {
                let (rp, note) = crate::project::render_path_on_load(&r.path, path);
                render_note = note;
                crate::export::RenderSettings { path: rp, ..r.clone() }
            }
            None => crate::export::RenderSettings { path: self.prefs.render_folder_or_home().join("hanabi_render.mp4"), ..Default::default() },
        };
        let view = self.capture_ui_state();
        self.scene = scene;
        self.free_view = None;
        // parts hidden to look at the old project don't carry over
        self.reset_material_view();
        self.graph = p.effects;
        self.grade = p.grade;
        self.apply_scene_view(&view);
        self.render_settings = render;
        self.project_path = Some(path.to_path_buf());
        self.undo.clear();
        self.pose_clip = None;
        self.redo.clear();
        self.sel_bone = None;
        self.sel_keys.clear();
        (self.active_key, self.sel_of) = (None, None);
        self.home = false;
        self.mark_saved();
        self.edits_restart();
        self.add_recent(path);
        // files that weren't found: the window to find them (nothing missing: no window)
        self.missing = Default::default();
        self.open_missing_window();
        let auto = crate::project::autosave_path(Some(path));
        let newer = |a: &std::path::Path, b: &std::path::Path| match (std::fs::metadata(a).and_then(|m| m.modified()), std::fs::metadata(b).and_then(|m| m.modified())) {
            (Ok(x), Ok(y)) => x > y,
            _ => false,
        };
        let mut note = render_note.map(|n| format!(" {n}")).unwrap_or_default();
        if p_switched {
            note = format!(" · {}{note}", crate::project::LOCKED_JOINTS_SWITCHED_NOTE);
        }
        if self.graph.version > crate::effects::GRAPH_VERSION {
            note = format!(" · Made with a newer Hanabi Studio: some effect settings may not show{note}");
        }
        if problems.is_empty() && auto != path && newer(&auto, path) {
            Ok(format!("Opened project {}. There's a newer autosave: File → Open last autosave.{note}", path.display()))
        } else if problems.is_empty() {
            Ok(format!("Opened project {}{note}", path.display()))
        } else {
            Err(format!("Opened with problems: {}{note}", problems.join("; ")))
        }
    }

    pub fn toggle_play(&mut self) {
        // an auto-key edit still waiting is keyed first, where it was made
        self.flush_auto_keys();
        if !self.scene.playing {
            // Unregistered edits would freeze what they touch for the whole playback: drop
            // them, with an undo step that brings them back (on their frame, stopped).
            if self.scene.has_unkeyed() {
                let mut held = self.scene.take_unkeyed();
                self.apply_value_fixes(vec![ValueFix {
                    status: "Unkeyed changes were discarded · press Enter before playing to keep them".into(),
                    swap: Box::new(move |a: &mut App| {
                        a.scene.playing = false;
                        a.audio.stop();
                        let now = a.scene.take_unkeyed();
                        a.scene.put_unkeyed(std::mem::replace(&mut held, now));
                    }),
                }]);
            }
            self.scene.start_playback();
            self.start_audio();
        } else {
            self.scene.playing = false;
            self.audio.stop();
        }
    }

    /// The view's camera follows the camera motion, or stays where you put it.
    /// A model is selected (in any mode but Render's output preview): track decides whether the
    /// view follows the camera keys (with the camera or the song selected it always does, and
    /// track is greyed).
    pub fn track_applies(&self) -> bool {
        !self.home && !self.output_preview() && self.anim_model().is_some() && !self.sel_camera && !self.sel_audio
    }

    /// The view is free (the camera keys don't move it): a model selected with track off, in
    /// every mode but the output preview, so changing mode never moves the view.
    pub fn view_is_free(&self) -> bool {
        !self.output_preview() && self.anim_model().is_some() && !self.sel_camera && !self.sel_audio && !self.track
    }

    /// While the output preview shows the camera keys, the free view's camera waits here and
    /// comes back untouched afterwards.
    pub fn keep_free_view(&mut self) {
        let preview = self.output_preview() && !self.scene.camera_motion.camera.is_empty();
        if preview && self.free_view.is_none() {
            self.free_view = Some((self.scene.camera.clone(), self.scene.camera_edited));
            self.scene.camera_edited = false;
            if let Some(c) = self.scene.keyed_camera_at(self.scene.frame) {
                self.scene.camera = c;
            }
            self.refine_poke = true;
        } else if !preview {
            if let Some((c, e)) = self.free_view.take() {
                self.scene.camera = c;
                self.scene.camera_edited = e;
                self.refine_poke = true;
            }
        }
    }


    /// Track (the bar above the view, and C): while a model is selected, the view follows the camera
    /// keys (on) or stays free (off, like MMD).
    pub fn toggle_track(&mut self) {
        if !self.track_applies() {
            self.set_status("Track works while a model is selected (with the camera selected, the view always follows its keys)");
            return;
        }
        self.track = !self.track;
        if self.track {
            // back onto the motion right away
            self.scene.camera_edited = false;
        }
        let has = !self.scene.camera_motion.camera.is_empty();
        self.set_status(match (self.track, has) {
            (true, true) => "Track on: the view follows the camera keys",
            (true, false) => "Track on: the view will follow the camera keys (none loaded yet)",
            (false, _) => "Track off: the view is free while a model is selected",
        });
    }

    /// Put the hair, skirts and other physics parts back on the animation pose.
    pub fn reset_physics_now(&mut self) {
        self.scene.force_reset_physics();
        self.set_status("Physics reset");
    }

    pub fn start_audio(&mut self) {
        self.audio_seek_rev = self.scene.seek_rev;
        self.audio_seek_at = None;
        // The song only plays at normal speed (slowed-down sound would drift and sound wrong).
        if (self.scene.speed - 1.0).abs() > 1e-3 {
            self.audio.stop();
            return;
        }
        if let Some(a) = &self.scene.audio {
            let t = (self.scene.frame - a.offset_frames as f32) / self.scene.fps;
            let p = a.path.clone();
            self.audio.play(&p, t);
        }
    }

    /// Preview playback speed: 0.25, 0.5 or 1. The song is muted when it isn't 1.
    pub fn set_speed(&mut self, s: f32) {
        let s = if s.is_finite() { s.clamp(0.1, 1.0) } else { 1.0 };
        if (s - self.scene.speed).abs() < 1e-4 {
            return;
        }
        self.scene.speed = s;
        if self.scene.playing {
            if (s - 1.0).abs() < 1e-3 {
                self.start_audio();
            } else {
                self.audio.stop();
            }
        }
        let song = if self.scene.audio.is_some() && (s - 1.0).abs() > 1e-3 { " — the song is muted until 1×" } else { "" };
        self.set_status(format!("Playback speed {}×{song}", fmt_speed(s)));
    }

    pub fn stop(&mut self) {
        self.scene.playing = false;
        self.audio.stop();
        self.scene.set_frame(self.scene.play_start as f32);
        self.scene.force_reset_physics();
    }

    pub fn scene_time(&self) -> f32 {
        self.scene.frame / self.scene.fps + self.wall_extra
    }

    /// Onion skin: pose the selected model at the previous and next keyed frames (of the
    /// selected bones, or of every bone when none is selected). Cached until something changes.
    fn update_onion(&mut self) {
        if !self.onion || self.ws != Workspace::Animation {
            return;
        }
        let Some(mi) = self.anim_model() else {
            self.onion_cache = None;
            return;
        };
        let m = &self.scene.models[mi];
        let cur = self.scene.frame.round().max(0.0) as u32;
        let sel = self.selected_bones();
        let key = (m.id, cur, self.edit_rev, m.motion.key_count(), sel.clone());
        if self.onion_cache.as_ref().map(|c| c.0 == key).unwrap_or(false) {
            return;
        }
        let names: Vec<String> = sel.iter().map(|&b| m.data.bones[b].name.clone()).collect();
        let (mut prev, mut next): (Option<u32>, Option<u32>) = (None, None);
        for (name, v) in &m.motion.bones {
            if !names.is_empty() && !names.contains(name) {
                continue;
            }
            let i = v.partition_point(|k| k.frame < cur);
            if i > 0 {
                prev = Some(prev.map_or(v[i - 1].frame, |p| p.max(v[i - 1].frame)));
            }
            let j = v.partition_point(|k| k.frame <= cur);
            if j < v.len() {
                next = Some(next.map_or(v[j].frame, |n| n.min(v[j].frame)));
            }
        }
        let mut ghosts = Vec::new();
        if let Some(f) = prev {
            ghosts.push(crate::render::Ghost { model_id: m.id, skin: m.skin_at(f as f32), color: glam::Vec4::new(0.35, 0.65, 1.0, 0.5) });
        }
        if let Some(f) = next {
            ghosts.push(crate::render::Ghost { model_id: m.id, skin: m.skin_at(f as f32), color: glam::Vec4::new(1.0, 0.62, 0.25, 0.5) });
        }
        self.onion_cache = Some((key, ghosts, prev, next));
    }

    /// While the Modifiers panel is shown, a grey ghost of the selected model's motion without
    /// its modifiers (the keyed pose).
    fn update_mod_ghost(&mut self) {
        let mi = self.anim_model().filter(|_| self.mods_panel_seen_prev && self.ws == Workspace::Animation && self.scene.mods_bypass.is_none());
        let Some(mi) = mi.filter(|&i| self.scene.models[i].mod_cache.is_active()) else {
            self.mod_ghost = None;
            return;
        };
        let m = &self.scene.models[mi];
        let key = (m.id, self.scene.frame.to_bits(), self.edit_rev);
        if self.mod_ghost.as_ref().map(|g| g.0 == key).unwrap_or(false) {
            return;
        }
        let g = crate::render::Ghost { model_id: m.id, skin: m.skin_at(self.scene.frame), color: glam::Vec4::new(0.72, 0.72, 0.72, 0.4) };
        self.mod_ghost = Some((key, g));
    }

    /// Is the view drawn without effects right now? Only on the Animation page, while the
    /// effects toggle (E) is off: the other pages are about the picture, so they keep them.
    pub fn effects_plain(&self) -> bool {
        !self.effects_preview && self.ws == Workspace::Animation
    }

    pub fn toggle_effects_preview(&mut self) {
        self.effects_preview = !self.effects_preview;
        self.set_status(if self.effects_preview { "Effects on in the view · E" } else { "Effects off in the view: basic lighting and shadows only (renders still use the effects) · E" });
    }

    /// Floor and grid together (the toolbar toggle and Shift+G): on while either shows.
    pub fn floor_grid_on(&self) -> bool {
        self.scene.stage.show_floor || self.scene.stage.show_grid
    }

    pub fn toggle_floor_grid(&mut self) {
        let on = !self.floor_grid_on();
        self.scene.stage.show_floor = on;
        self.scene.stage.show_grid = on;
    }

    /// Render the stage into the viewport texture at the given pixel size.
    pub fn render_viewport(&mut self, frame: &mut eframe::Frame, w: i32, h: i32) -> Option<egui::TextureId> {
        self.update_onion();
        self.update_mod_ghost();
        let mut ghosts: Vec<crate::render::Ghost> = Vec::new();
        let onion = self.onion_cache.as_ref().filter(|_| self.onion && self.ws == Workspace::Animation).map(|c| c.1.as_slice()).unwrap_or(&[]);
        if let Some((_, g)) = &self.mod_ghost {
            ghosts.extend(onion.iter().map(|g| crate::render::Ghost { model_id: g.model_id, skin: g.skin.clone(), color: g.color }));
            ghosts.push(crate::render::Ghost { model_id: g.model_id, skin: g.skin.clone(), color: g.color });
        }
        let gl = frame.gl()?.clone();
        // while a video or picture renders, the view goes back to one quick frame (it would
        // otherwise draw every sample twice and hold a second set of big buffers)
        let busy = self.job.is_some() || self.still_job.is_some();
        let sar = self.same_as_render() && !busy;
        let shown = (w, h);
        let (w, h) = if sar { self.sar_picture(w, h) } else { (w, h) };
        // Same as Render leaves a reference background out where a render would, but never
        // waits for a video's exact frame
        let render_rule = sar && self.ws != Workspace::Animation;
        let backdrop = crate::backdrop::frame_for(&self.scene.stage.backdrop, &mut self.backdrop_rt, render_rule, false, self.scene.frame, self.scene.fps);
        let plain = self.effects_plain();
        // the part under the cursor on the Materials page lights up too
        if let Some(t) = self.mat_surface.filter(|_| self.ws == Workspace::Effects && self.fx_tab == FxTab::Materials) {
            self.mat_tint.push(t);
        }
        self.mat_tint.extend(self.mat_pin);
        // progressive view: a quick frame while things change, then samples added while still
        let (level, target) = if busy { (self.view_level().0, 1) } else { self.view_level() };
        let sig = self.refine_sig(w, h, plain, backdrop.as_ref().map(|b| b.key.clone()));
        let step = self.refine.step(Instant::now(), sig, std::mem::take(&mut self.refine_poke), self.scene.playing, self.prefs.playback_full, target);
        let sample = match step {
            crate::refine::Step::Keep => match self.viewport_tex {
                Some((_, id)) => return Some(id),
                None => Some(0),
            },
            // Same as Render has no plain frame: moving or playing, it draws the render's samples
            crate::refine::Step::Plain if sar && target > 1 => Some(0),
            crate::refine::Step::Plain => None,
            crate::refine::Step::Sample(k) => Some(k),
        };
        // Same as Render, once the picture is still: as many samples each update as fit in
        // about 25 ms of graphics time (refine.more gives none while it changes)
        let mut samples = vec![sample];
        if sar && sample.is_some() {
            let ms = self.renderer.as_ref().and_then(|r| r.timer.ms(crate::render::timing::Part::Frame)).unwrap_or(8.0);
            while samples.len() < samples_for(ms) as usize {
                match self.refine.more() {
                    Some(k) => samples.push(Some(k)),
                    None => break,
                }
            }
        }
        self.perf_pics_now += samples.len() as u32;
        let ghosts = if ghosts.is_empty() { self.onion_cache.as_ref().filter(|_| self.onion && self.ws == Workspace::Animation).map(|c| c.1.as_slice()).unwrap_or(&[]) } else { &ghosts };
        let page_aids = !self.output_preview();
        let mut r = self.renderer.take()?;
        let dt = if sample.unwrap_or(0) > 0 { 0.0 } else { self.last_render_dt };
        let mut fp = if sar {
            // the render's own picture, with the view's slot and the aids this page shows
            let mut fp = self.render_frame_params(w, h, dt, self.render_settings.msaa, sample.unwrap_or(0), backdrop);
            fp.sample = sample;
            fp.slot = 0;
            fp.frame_scale = self.view_scale;
            fp.frame_area = self.view_area;
            if plain {
                (fp.graph, fp.grade) = (&self.plain_graph, &self.plain_grade);
            }
            if self.ws == Workspace::Animation {
                fp.show_grid = self.scene.stage.show_grid;
            }
            if page_aids {
                fp.pick_tint = self.mesh_tint.as_ref().map(|t| (t.0, t.2.as_slice()));
                fp.mat_tint = &self.mat_tint;
                fp.hidden = &self.mat_hidden;
                fp.ghosts = ghosts;
                fp.aids = true;
            }
            fp.prev_camera = Some(self.sar_prev_camera());
            // paused, Auto Exposure adapts at once like a still; playing, it eases as before
            fp.adapt_now = !self.scene.playing && sample.unwrap_or(0) == 0;
            fp
        } else {
            FrameParams {
                scene: &self.scene,
                graph: if plain { &self.plain_graph } else { &self.graph },
                grade: if plain { &self.plain_grade } else { &self.grade },
                width: w,
                height: h,
                // later samples of a still picture don't move particles on
                dt,
                time: self.scene.frame / self.scene.fps + self.wall_extra,
                msaa: self.scene.stage.msaa,
                show_floor: self.scene.stage.show_floor,
                show_grid: self.scene.stage.show_grid,
                grid_strength: self.prefs.grid_strength,
                slot: 0,
                frame_scale: self.view_scale,
                pick_tint: self.mesh_tint.as_ref().map(|t| (t.0, t.2.as_slice())),
                mat_tint: &self.mat_tint,
                hidden: &self.mat_hidden,
                ghosts,
                backdrop,
                frame_area: self.view_area,
                quality: level,
                sample,
                prev_camera: None,
                adapt_now: false,
                aids: page_aids,
            }
        };
        let mut tex = None;
        for k in samples {
            fp.sample = k;
            if k.unwrap_or(0) > 0 {
                fp.dt = 0.0;
                fp.adapt_now = false;
            }
            tex = Some(r.render(&gl, &fp));
        }
        drop(fp);
        let tex = tex?;
        // a picture bigger than the view is averaged down properly (mipmaps), not sampled
        r.set_output_minify(&gl, sar && (w > shown.0 || h > shown.1));
        self.renderer = Some(r);
        let r = self.renderer.as_mut()?;
        if self.sysmon.gl_due() {
            self.sysmon.gl_vram = r.gl_vram(&gl);
        }
        for m in &mut self.scene.models {
            m.morph_dirty = false;
        }
        self.hist_tick += 1;
        if self.ws == Workspace::Color && self.hist_tick % 12 == 0 {
            // a small copy: the picture may be 4K in Same as Render
            let (_, _, px) = r.read_output_small(&gl, 320);
            self.histogram = histogram(&px);
        }
        match self.viewport_tex {
            Some((t, id)) if t == tex => Some(id),
            _ => {
                let id = frame.register_native_glow_texture(tex);
                self.viewport_tex = Some((tex, id));
                Some(id)
            }
        }
    }

    /// Render shows the render's own picture on the camera keys (not its Free view); always while
    /// a render runs, which sees it like the video.
    pub fn output_preview(&self) -> bool {
        self.ws == Workspace::Render && !self.home && (!self.render_free || self.job.is_some() || self.still_job.is_some())
    }

    /// The view draws the render's own picture: the output preview always, elsewhere the view's
    /// quality "Same as Render".
    pub fn same_as_render(&self) -> bool {
        self.output_preview() || self.prefs.view_quality == crate::quality::ViewQuality::SameAsRender
    }

    /// The view's real level and refinement samples: in Same as Render the render's.
    pub fn view_level(&self) -> (crate::quality::Tier, u32) {
        match self.prefs.view_quality.tier().filter(|_| !self.same_as_render()) {
            Some(t) => (t, crate::quality::target_samples(t, self.prefs.view_samples, &self.scene.stage.shadow_quality)),
            None => (self.render_settings.render_quality, self.render_samples()),
        }
    }

    /// "1920×1080 · High · 16 samples": what the render (and Same as Render) draws.
    pub fn sar_summary(&self) -> String {
        let r = &self.render_settings;
        let n = self.render_samples();
        format!("{}×{} · {} · {n} sample{}", r.width, r.height, r.render_quality.label(), if n == 1 { "" } else { "s" })
    }

    /// Same as Render's picture size for a view of `w`×`h` pixels (see sar.rs); the render area
    /// moves onto whole pixels.
    fn sar_picture(&mut self, w: i32, h: i32) -> (i32, i32) {
        let only = self.view_scale.is_none() && (self.output_preview() || self.frame_mode == FrameMode::Only);
        let max_tex = self.renderer.as_ref().map_or(16384, |r| r.max_texture);
        let s = crate::sar::size((self.render_settings.width, self.render_settings.height), (w, h), self.view_scale, only, max_tex);
        if self.view_scale.is_some() {
            self.view_scale = Some(s.area);
            self.view_area = s.area;
        }
        self.sar_shown = s.shown;
        (s.w, s.h)
    }

    /// Motion Blur in Same as Render: the camera one video frame earlier, as a video has it (from
    /// the camera keys and modifiers). None on the range's first frame, or while the view isn't
    /// on the camera keys: the camera itself, so no blur.
    fn sar_prev_camera(&self) -> crate::scene::CameraState {
        let sc = &self.scene;
        let f = sc.frame - sc.fps / self.render_settings.fps.max(1.0);
        let on_keys = sc.camera_follows_motion && !sc.camera_edited && !sc.view_free;
        (on_keys && f >= self.render_settings.start as f32).then(|| sc.keyed_camera_at(f)).flatten().unwrap_or_else(|| sc.camera.clone())
    }

    /// What the view's picture depends on, for refining (refine.rs): the camera, frame, size,
    /// bones, and the settings and edits that change the picture.
    /// Everything the view's picture depends on, by value: the refinement starts over when any
    /// of it differs from the last update, however it changed (a click, a drag, a key, undo, the
    /// AI connection, a file that finished loading). When unsure a value counts, it's in: a
    /// wasted picture is better than an old one.
    pub(crate) fn refine_sig(&self, w: i32, h: i32, plain: bool, backdrop: Option<(std::path::PathBuf, i64)>) -> crate::refine::Sig {
        use std::hash::{Hash, Hasher};
        struct Into<'a>(&'a mut std::collections::hash_map::DefaultHasher);
        impl std::io::Write for Into<'_> {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                self.0.write(b);
                Ok(b.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        fn ser<T: serde::Serialize>(hs: &mut std::collections::hash_map::DefaultHasher, v: &T) {
            let _ = serde_json::to_writer(Into(hs), v);
        }
        let mut hs = std::collections::hash_map::DefaultHasher::new();
        (self.view_level(), self.same_as_render(), self.ws as u8, self.frame_mode as u8, plain, self.edit_rev).hash(&mut hs);
        (self.onion, backdrop).hash(&mut hs);
        // every saved setting (effects, grade, lights, stage picture, background, models'
        // place and parts, render settings…), the preferences and the before/after split
        crate::project::fingerprint(&self.scene, &self.graph, &self.grade, &self.render_settings).hash(&mut hs);
        ser(&mut hs, &self.prefs);
        (self.grade.split_compare, self.grade.split_pos.to_bits()).hash(&mut hs);
        let st = &self.scene.stage;
        (st.background.map(f32::to_bits), st.show_floor, st.show_grid, st.ground_shadow, st.self_shadow, st.shadow_distance.to_bits(), st.edges, st.msaa).hash(&mut hs);
        (st.show_bones, st.show_rigid, st.show_joints, st.show_physics_bones, st.show_other_bones, st.physics).hash(&mut hs);
        ser(&mut hs, &st.shadow_quality);
        let l = &self.scene.light;
        (l.color.to_array().map(f32::to_bits), l.direction.to_array().map(f32::to_bits)).hash(&mut hs);
        ser(&mut hs, &self.scene.camera);
        // view aids: the picked part, tinted materials, hidden parts, onion and modifier ghosts,
        // what is selected
        self.mesh_tint.hash(&mut hs);
        self.mat_tint.hash(&mut hs);
        let mut hidden: Vec<_> = self.mat_hidden.iter().collect();
        hidden.sort();
        hidden.hash(&mut hs);
        self.onion_cache.as_ref().map(|c| (&c.0, c.1.len(), c.2, c.3)).hash(&mut hs);
        self.mod_ghost.as_ref().map(|g| g.0).hash(&mut hs);
        (self.sel_bone, &self.sel_bones, self.scene.selected, self.sel_light, self.sel_camera).hash(&mut hs);
        for v in [self.view_scale.unwrap_or(glam::Vec2::ONE), self.view_area] {
            (v.x.to_bits(), v.y.to_bits()).hash(&mut hs);
        }
        // the models: which are shown, their parts, expression weights (by value: the dirty flag
        // stays set through a whole drag)
        self.scene.models.len().hash(&mut hs);
        for m in &self.scene.models {
            (m.id, m.shown(), m.casts_shadow, &m.parts).hash(&mut hs);
            m.morph_weights.iter().map(|w| w.to_bits()).for_each(|w| w.hash(&mut hs));
            // the pose from keys and hand edits, exactly (physics doesn't write it): only the
            // simulation's own movement is judged by distance on screen below
            for st in &m.skel.states {
                (st.anim_pos.to_array().map(f32::to_bits), st.anim_rot.to_array().map(f32::to_bits)).hash(&mut hs);
            }
        }
        // textures and the LUT the renderer has loaded so far
        self.renderer.as_ref().map(|r| r.loaded()).hash(&mut hs);
        let mut points = Vec::new();
        for m in self.scene.models.iter().filter(|m| m.shown()) {
            let bones = &m.data.bones;
            for (i, s) in m.skel.states.iter().enumerate() {
                let to = |b: &crate::model::Bone| match b.tail_bone {
                    t if t >= 0 && (t as usize) < bones.len() && t as usize != i => bones[t as usize].position - b.position,
                    _ if b.tail_offset.length() > 1e-4 => b.tail_offset,
                    _ => glam::Vec3::Y,
                };
                let g = m.world * s.global;
                points.push(g.w_axis.truncate());
                points.push(g.transform_point3(bones.get(i).map_or(glam::Vec3::Y, to)));
            }
        }
        let view = self.scene.camera.view();
        crate::refine::Sig {
            view,
            fov: self.scene.camera.fov,
            frame: self.scene.frame,
            size: (w, h),
            flags: hs.finish(),
            view_proj: self.scene.camera.proj(w as f32 / h.max(1) as f32) * view,
            points,
        }
    }

    /// Render the current frame offline (separate buffers) and return RGBA pixels.
    /// Refinement samples of a render (its level's, a chosen count, Custom shadows').
    pub fn render_samples(&self) -> u32 {
        crate::quality::target_samples(self.render_settings.render_quality, self.render_settings.render_samples, &self.scene.stage.shadow_quality)
    }

    /// A render's picture, `w`×`h`, sample `k`: everything a render takes from the project
    /// (level, the frame's own time, the grid and background rules, no view aids). The view's
    /// Same as Render starts from it too, so the two can't drift apart.
    pub(crate) fn render_frame_params(&self, w: i32, h: i32, dt: f32, msaa: bool, k: u32, backdrop: Option<crate::render::BackdropFrame>) -> FrameParams<'_> {
        FrameParams {
            scene: &self.scene,
            graph: &self.graph,
            grade: &self.grade,
            width: w,
            height: h,
            dt,
            time: self.scene.frame / self.scene.fps,
            msaa,
            show_floor: self.scene.stage.show_floor,
            // the grid is a guide in the view; renders show it only when asked
            show_grid: self.scene.stage.show_grid && self.prefs.grid_in_renders,
            grid_strength: self.prefs.grid_strength,
            slot: 1,
            frame_scale: None,
            ghosts: &[],
            pick_tint: None,
            mat_tint: &[],
            hidden: &crate::render::EMPTY_HIDDEN,
            backdrop,
            frame_area: glam::Vec2::ONE,
            quality: self.render_settings.render_quality,
            sample: Some(k),
            prev_camera: None,
            adapt_now: false,
            aids: false,
        }
    }

    /// Draw refinement sample k (0 starts the frame) of the current frame offline; with `read`,
    /// return the picture so far as RGBA pixels.
    pub fn render_offline_sample(&mut self, gl: &Arc<glow::Context>, w: u32, h: u32, dt: f32, msaa: bool, k: u32, read: bool) -> Option<(u32, u32, Vec<u8>)> {
        // the keyed effect and light values of this frame (a video frame, a still)
        if k == 0 {
            self.apply_param_keys(false);
        }
        let backdrop = crate::backdrop::frame_for(&self.scene.stage.backdrop, &mut self.backdrop_rt, true, true, self.scene.frame, self.scene.fps);
        let mut r = self.renderer.take()?;
        r.render(gl, &self.render_frame_params(w as i32, h as i32, dt, msaa, k, backdrop));
        let out = read.then(|| r.read_output(gl));
        self.renderer = Some(r);
        for m in &mut self.scene.models {
            m.morph_dirty = false;
        }
        out
    }

    /// The two Render buttons: go to Render on the output preview and start the render as it is
    /// set up, asking first when it would replace a file (Replace, Keep both, Cancel). While a
    /// render runs they only lead to Render.
    pub fn ask_render(&mut self) {
        self.go_mode(Workspace::Render);
        self.render_free = false;
        if self.job.is_some() || self.still_job.is_some() {
            return;
        }
        match crate::export::would_replace(&self.render_settings) {
            Some(p) => {
                let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let place = p.parent().map(|d| d.display().to_string()).unwrap_or_default();
                self.ask("Replace the last render?", &format!("“{name}” is already in {place}."), "Replace", crate::ui::home::ConfirmAction::RenderReplace);
                if let Some(c) = self.confirm.as_mut() {
                    c.other = Some(("Keep both".into(), crate::ui::home::ConfirmAction::RenderKeepBoth));
                }
            }
            // (no ffmpeg for a video: it opens "Set up video export" and nothing starts)
            None => self.start_render_job(),
        }
    }

    pub fn start_render_job(&mut self) {
        if self.still_job.is_some() {
            self.set_error("A picture is still rendering: wait for it or cancel it first");
            return;
        }
        self.render_settings.anim_fps = self.scene.fps;
        let s = self.render_settings.clone();
        let audio = self.scene.audio.as_ref().filter(|a| a.gain() > 0.0).map(|a| (a.path.clone(), -(a.offset_frames as f32) / self.scene.fps, a.gain()));
        match RenderJob::start(s, audio) {
            Ok(j) => {
                self.scene.playing = false;
                self.audio.stop();
                // what the keys override (a camera or light without keys stays where it was put)
                let sc = &self.scene;
                let (f, cm) = (sc.frame, &sc.camera_motion);
                let lost = sc.models.iter().any(|m| !m.pose_edit.is_empty() || !m.morph_edit.is_empty() || (m.prop_edited && !m.prop_keys.is_empty()))
                    || (sc.camera_edited && sc.camera_follows_motion && cm.eval_camera(f).is_some())
                    || (sc.light_edited && cm.eval_light(f).is_some());
                self.render_unkeyed = Some((self.scene.take_unkeyed(), lost));
                if let Some(r) = self.renderer.as_mut() {
                    r.start_render();
                }
                self.scene.frame = j.settings.start as f32;
                self.scene.force_reset_physics();
                self.set_status(format!("Rendering {} frames…", j.total()));
                self.job = Some(j);
            }
            Err(e) => {
                if e.contains("ffmpeg") {
                    self.show_video_help = true;
                }
                self.last_render = Some(Err(e.clone()));
                self.set_error(e)
            }
        }
    }

    /// The GPU has finished the render work sent in the last update of the interface.
    fn gpu_caught_up(&mut self, frame: &mut eframe::Frame) -> bool {
        use glow::HasContext;
        let (Some(f), Some(gl)) = (self.render_fence, frame.gl()) else { return true };
        // SAFETY: a fence this app made and hasn't deleted yet
        unsafe {
            let r = gl.client_wait_sync(f, 0, 0);
            if r != glow::ALREADY_SIGNALED && r != glow::CONDITION_SATISFIED {
                return false;
            }
            gl.delete_sync(f);
        }
        self.render_fence = None;
        true
    }

    /// Mark the end of this update's render work (see `gpu_caught_up`).
    fn gpu_mark(&mut self, frame: &mut eframe::Frame) {
        use glow::HasContext;
        let Some(gl) = frame.gl() else { return };
        // SAFETY: plain fence creation; the old one was deleted by gpu_caught_up
        unsafe {
            if let Ok(f) = gl.fence_sync(glow::SYNC_GPU_COMMANDS_COMPLETE, 0) {
                gl.flush();
                self.render_fence = Some(f);
            }
        }
    }

    /// Most render samples in one update of the interface: about 25 ms of GPU work, from the
    /// measured time of a rendered sample (the CPU only queues them, so its clock can't tell).
    fn samples_per_update(&self) -> u32 {
        let ms = self.renderer.as_ref().and_then(|r| r.render_timer.ms(crate::render::timing::Part::Frame)).unwrap_or(8.0);
        samples_for(ms)
    }

    fn pump_render_job(&mut self, frame: &mut eframe::Frame) {
        /// Whether the frame being rendered now is the job's last.
        fn job_done_after(j: Option<&RenderJob>) -> bool {
            j.is_some_and(|j| j.next + 1 >= j.total())
        }
        let Some(gl) = frame.gl().cloned() else { return };
        let t0 = Instant::now();
        if self.job.is_none() {
            return;
        }
        // a video always uses the camera motion: the free view is kept aside until it's done
        let free = self.scene.view_free;
        if free && self.render_view_backup.is_none() {
            self.render_view_backup = Some((self.scene.camera.clone(), self.scene.camera_edited));
        }
        self.scene.view_free = false;
        let budget = self.samples_per_update();
        let mut sent = 0u32;
        while let Some(job) = self.job.as_mut() {
            if job.done {
                break;
            }
            // Video frame k sits at its own moment of the animation; the animation's frame rate
            // stays as it is (changing it would speed the dance up or slow it down).
            let f = job.next;
            let tl = job.timeline_frame(f);
            let (w, h, msaa, fps) = (job.settings.width, job.settings.height, job.settings.msaa, job.settings.fps);
            // each video frame takes every refinement sample of the render's level, a few per
            // update of the interface so it never waits long
            let n = crate::quality::target_samples(job.settings.render_quality, job.settings.render_samples, &self.scene.stage.shadow_quality);
            job.samples = n;
            let k = job.sample;
            if k > 0 && k + 1 < n {
                self.render_offline_sample(&gl, w, h, 0.0, msaa, k, false);
                self.job.as_mut().unwrap().sample = k + 1;
                sent += 1;
                if sent >= budget || t0.elapsed().as_millis() > 45 {
                    break;
                }
                continue;
            }
            if k == 0 {
                self.show_job_frame(tl);
            }
            if k == 0 && n > 1 {
                let ft = Instant::now();
                self.render_offline_sample(&gl, w, h, 1.0 / fps, msaa, 0, false);
                sent += 1;
                let job = self.job.as_mut().unwrap();
                job.sample = 1;
                job.last_frame_ms = ft.elapsed().as_secs_f32() * 1000.0;
                if sent >= budget || t0.elapsed().as_millis() > 45 {
                    break;
                }
                continue;
            }
            if let Some(log) = self.render_stretch_log.as_mut() {
                use std::io::Write;
                for (mi, m) in self.scene.models.iter().enumerate().filter(|(_, m)| m.visible && m.physics.is_some()) {
                    let line = serde_json::json!({"frame": tl, "model": mi, "name": m.name(), "worst_stretch": crate::physlab::worst_stretch(m, &self.scene.camera)});
                    let _ = writeln!(log, "{line}");
                }
                if job_done_after(self.job.as_ref()) {
                    let _ = log.flush();
                }
            }
            let ft = Instant::now();
            // the last sample (or the only one) reads the finished picture
            self.job.as_mut().unwrap().sample = 0;
            let px = self.render_offline_sample(&gl, w, h, if n > 1 { 0.0 } else { 1.0 / fps }, msaa, n - 1, true);
            let job = self.job.as_mut().unwrap();
            job.last_frame_ms = ft.elapsed().as_secs_f32() * 1000.0;
            if let Some((w, h, px)) = px {
                job.push_frame(f, w, h, px);
            }
            job.next += 1;
            if job.error.is_some() {
                // ffmpeg stopped: collect its own message instead of a generic one.
                let early = job.error.clone().unwrap_or_default();
                let e = job.finish().err().unwrap_or(early);
                self.end_render_job(Err(e), false);
                break;
            }
            if job.next >= job.total() {
                let res = job.finish();
                let open = job.settings.open_when_done.then(|| {
                    let p = job.settings.path.clone();
                    if p.is_dir() { p } else { p.parent().map(|d| d.to_path_buf()).unwrap_or(p) }
                });
                if let (Ok(_), Some(d)) = (&res, open) {
                    crate::ui::links::open_external(d.as_os_str());
                }
                self.end_render_job(res, false);
                break;
            }
            if t0.elapsed().as_millis() > 45 {
                break;
            }
        }
        self.scene.view_free = free;
    }

    /// Put the scene on a video frame: the keys only, also over edits made while it renders (a
    /// wheel turn on the Render page).
    pub(crate) fn show_job_frame(&mut self, tl: f32) {
        self.scene.frame = tl;
        self.scene.discard_unkeyed();
        self.scene.evaluate();
    }

    /// A thumbnail (project, pose) may be drawn now: not while a video or picture renders (it
    /// would draw in the render's slot and start that frame's samples over), and only once the
    /// scene shows the playhead again (a video puts the playhead and edits back as it ends).
    pub(crate) fn thumbnail_now(&self) -> bool {
        self.job.is_none() && self.still_job.is_none() && self.scene.evaluated_now()
    }

    /// Stop the video job (the Cancel button, MCP `cancel_render`).
    pub fn cancel_render_job(&mut self) -> Option<String> {
        let msg = self.job.as_mut()?.cancel();
        self.end_render_job(Err(msg.clone()), true);
        Some(msg)
    }

    /// The video job is over (finished, failed or cancelled): the free view, the edits that
    /// weren't keyed and the playhead come back, and `res` is told.
    pub(crate) fn end_render_job(&mut self, res: Result<String, String>, cancelled: bool) {
        self.job = None;
        if let Some((c, e)) = self.render_view_backup.take() {
            self.scene.camera = c;
            self.scene.camera_edited = e;
        }
        let mut had = false;
        if let Some((u, lost)) = self.render_unkeyed.take() {
            had = lost;
            self.scene.put_unkeyed(u);
        }
        let note = if had { " · Edits you haven't keyed aren't in the video" } else { "" };
        self.last_render = Some(res.clone());
        match res {
            Ok(m) => self.set_status(format!("{m}{note}")),
            Err(m) if cancelled => self.set_status(m),
            Err(e) => self.set_error(format!("{e}{note}")),
        }
    }

    /// Save the current frame as a picture: its samples are drawn a few per update of the
    /// interface (like a video), so a high sample count never freezes it.
    pub fn render_still_dialog(&mut self, _frame: &mut eframe::Frame) {
        if let Some(p) = rfd::FileDialog::new().set_file_name("still.png").add_filter("PNG", &["png"]).save_file() {
            let (w, h) = (self.render_settings.width, self.render_settings.height);
            match self.start_still_job(p, w, h) {
                Ok(m) => self.set_status(m),
                Err(e) => self.set_error(e),
            }
        }
    }

    /// Start rendering the current frame to a picture (`w`×`h`) as a job: its samples are drawn
    /// a few per update of the interface, see `pump_still_job`. Not while another render runs.
    pub fn start_still_job(&mut self, p: std::path::PathBuf, w: u32, h: u32) -> Result<String, String> {
        if self.job.is_some() || self.still_job.is_some() {
            return Err("a render is already running".into());
        }
        // a picture from the free view uses the camera motion too; the view comes back after
        let free = self.scene.view_free && self.scene.camera_follows_motion && self.scene.view_from_camera_motion();
        self.still_view_backup = free.then(|| (self.scene.camera.clone(), self.scene.camera_edited));
        let n = self.render_samples();
        let msg = format!("Rendering a {w}x{h} picture ({n} samples) → {}", p.display());
        if let Some(r) = self.renderer.as_mut() {
            r.start_render();
        }
        self.still_job = Some((p, w, h, 0, n));
        Ok(msg)
    }

    /// Stop the picture job; the view's camera comes back.
    pub fn cancel_still_job(&mut self) -> Option<String> {
        self.still_job.take()?;
        self.restore_still_view();
        let msg = "Picture cancelled".to_string();
        self.last_render = Some(Err(msg.clone()));
        Some(msg)
    }

    fn restore_still_view(&mut self) {
        if let Some((c, e)) = self.still_view_backup.take() {
            self.scene.camera = c;
            self.scene.camera_edited = e;
        }
    }

    fn pump_still_job(&mut self, frame: &mut eframe::Frame) {
        let Some(gl) = frame.gl().cloned() else { return };
        let t0 = Instant::now();
        let budget = self.samples_per_update();
        let mut sent = 0u32;
        while let Some((p, w, h, k, n)) = self.still_job.clone() {
            let last = k + 1 >= n;
            let out = self.render_offline_sample(&gl, w, h, 0.0, self.render_settings.msaa, k, last);
            sent += 1;
            if !last {
                self.still_job = Some((p, w, h, k + 1, n));
                if sent >= budget || t0.elapsed().as_millis() > 30 {
                    self.set_status(format!("Rendering the picture: sample {} of {n}", k + 1));
                    break;
                }
                continue;
            }
            self.still_job = None;
            self.restore_still_view();
            let res = out.ok_or("renderer unavailable".to_string()).and_then(|(w, h, px)| {
                image::save_buffer(&p, &px, w, h, image::ColorType::Rgba8).map_err(|e| e.to_string())?;
                Ok(format!("Saved {w}x{h} image to {}", p.display()))
            });
            self.last_render = Some(res.clone());
            match res {
                Ok(m) => self.set_status(m),
                Err(e) => self.set_error(e),
            }
        }
    }

    /// The scene waits this update (no scene.update): paused while the view refines a still
    /// picture, but only once the playhead's own frame has been evaluated (after a slow update
    /// the refinement counts as still at once, and the view would keep the old frame); playing
    /// with Full-quality playback while a frame refines.
    pub(crate) fn hold_scene(&self) -> bool {
        if self.scene.playing {
            self.prefs.playback_full && self.refine.progress().is_some()
        } else {
            self.refine.still() && self.scene.evaluated_now()
        }
    }

    /// One update of the scene: playback, pose, physics. `keys_held`: arrow keys scrub.
    pub(crate) fn advance_scene(&mut self, dt: f32, keys_held: bool) {
        if self.hold_scene() && self.scene.playing {
            self.held_dt = (self.held_dt + dt).min(1.0);
        } else if self.hold_scene() {
            // paused and still: idle physics waits so the samples add up one picture, but the
            // pose is still worked out, so an edit (an expression slider held still and dragged
            // on, an AI pose) shows and starts the picture over
            self.scene.hold_physics = true;
            self.scene.update(0.0);
        } else {
            self.scene.set_scrubbing(self.timeline_scrubbing() || keys_held);
            self.scene.update(dt + std::mem::take(&mut self.held_dt));
        }
    }

    /// The playhead is being dragged (ruler, frame field, or empty space in a Curves view):
    /// physics skips settling on each jump until it lets go.
    pub(crate) fn timeline_scrubbing(&self) -> bool {
        self.tl.ruler_scrub || self.tl.frame_drag || self.tl.curve_scrub
    }

    pub(crate) fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        // a question open: its Enter and Esc are its own (egui knows from the last frame)
        if ctx.egui_wants_keyboard_input() || ctx.memory(|m| m.top_modal_layer()).is_some() {
            return;
        }
        use egui::{Key, Modifiers};
        let mut ev = Vec::new();
        ctx.input(|i| {
            for e in &i.events {
                if let egui::Event::Key { key, pressed: true, modifiers, .. } = e {
                    ev.push((*key, *modifiers));
                }
            }
        });
        // keys that edit the animation work on the Animation page only
        let anim = self.ws == Workspace::Animation && !self.home;
        // the timeline's editing keys: in Animate, and in Look, Color and Render after a click in
        // the timeline (until a click elsewhere)
        let tkeys = anim || (self.tl_focus && !self.home && matches!(self.ws, Workspace::Effects | Workspace::Color | Workspace::Render));
        // the view's camera keys: not on the output preview
        let view_keys = self.ws != Workspace::Render || self.render_free;
        for (key, m) in ev {
            let cmd = m.command;
            // Home shows no scene: only the keys that leave it alone (modes, save, preferences, open)
            if self.home && !matches!(key, Key::F1 | Key::F2 | Key::F3 | Key::F4 | Key::F5) && !(cmd && matches!(key, Key::S | Key::Comma | Key::O)) {
                continue;
            }
            // a render owns the scene: only the modes, save and preferences
            if (self.job.is_some() || self.still_job.is_some()) && !matches!(key, Key::F1 | Key::F2 | Key::F3 | Key::F4 | Key::F5) && !(cmd && matches!(key, Key::S | Key::Comma)) {
                continue;
            }
            match key {
                Key::Space => self.toggle_play(),
                Key::Tab if cmd && self.ws == Workspace::Animation && !self.home => self.cycle_insp_tab(m.shift),
                Key::ArrowRight if !cmd => {
                    let f = (self.scene.frame.floor() + 1.0).max(0.0);
                    self.scene.user_set_frame(f);
                }
                Key::ArrowLeft if !cmd => {
                    let f = (self.scene.frame.ceil() - 1.0).max(0.0);
                    self.scene.user_set_frame(f);
                }
                Key::ArrowUp => self.jump_key(true),
                Key::ArrowDown => self.jump_key(false),
                Key::Home => self.scene.user_set_frame(self.scene.play_start as f32),
                Key::End => self.scene.user_set_frame(self.scene.end_frame() as f32),
                Key::Enter if !anim => {}
                Key::Enter if self.tl.scale_open => {
                    if !self.sel_keys.is_empty() {
                        let cur = self.scene.frame.round() as u32;
                        self.scale_selected_keys(cur, self.tl.scale_pct / 100.0);
                    }
                    self.tl.scale_open = false;
                }
                // in the Hands tab Enter keys the finger bones (and any other unkeyed change)
                Key::Enter if self.ws == Workspace::Animation && self.insp_ctx() == crate::ui::inspector::InspCtx::Bone && self.insp_tab(crate::ui::inspector::InspCtx::Bone) == crate::ui::inspector::InspTab::Hands => self.key_hands(),
                Key::Enter => self.register_selected(),
                Key::Z if cmd && m.shift => self.do_redo(),
                Key::Z if cmd => self.do_undo(),
                Key::Y if cmd => self.do_redo(),
                Key::S if cmd => self.save_project_dialog(m.shift),
                Key::H if cmd => self.show_history = !self.show_history,
                Key::Comma if cmd => self.show_prefs = !self.show_prefs,
                Key::S if m.alt && tkeys => self.tl.scale_open = true,
                Key::O if cmd => self.guard_unsaved(crate::ui::home::ConfirmAction::OpenProjectDialog, "Open another project"),
                Key::C if cmd => self.copy_keys_or_pose(),
                Key::V if cmd && tkeys => self.paste_keys_or_pose(m.shift),
                Key::G if cmd && self.ws == Workspace::Effects => {
                    if m.shift {
                        if let Some(g) = self.nodes.selected.and_then(|s| self.graph.group_of(s).map(|g| g.id)) {
                            self.graph.ungroup(g);
                        }
                    } else {
                        self.group_selected();
                    }
                }
                Key::A if cmd && self.ws == Workspace::Effects => {
                    self.nodes.multi = self.graph.nodes.iter().map(|n| n.id).collect();
                }
                Key::Delete | Key::Backspace => {
                    if tkeys {
                        self.delete_selected_keys();
                    } else if self.ws == Workspace::Effects {
                        if self.nodes.multi.is_empty() {
                            if let Some(id) = self.nodes.selected {
                                self.nodes.multi.push(id);
                            }
                        }
                        self.delete_selected_nodes();
                    }
                }
                // Blender-style selection and resets (Animation workspace).
                Key::A if !cmd && m.alt && self.ws == Workspace::Animation => self.select_op(crate::ui::animtools::SelOp::None),
                Key::A if !cmd && !m.alt && self.ws == Workspace::Animation => self.select_op(crate::ui::animtools::SelOp::All),
                Key::I if cmd && self.ws == Workspace::Animation => self.select_op(crate::ui::animtools::SelOp::Invert),
                Key::G if !cmd && !m.alt && m.shift && self.ws == Workspace::Animation => self.toggle_floor_grid(),
                Key::R if m.alt && anim => self.reset_selected(false, true),
                Key::G if m.alt && anim => self.reset_selected(true, false),
                Key::R | Key::G if m.alt => {}
                Key::R => self.gizmo = GizmoMode::Rotate,
                Key::T | Key::G => self.gizmo = GizmoMode::Move,
                Key::K if !cmd && !m.alt && !m.shift && anim => self.toggle_auto_key(),
                // the move / rotate gizmo's size: S / M / L
                Key::Minus | Key::Equals | Key::Plus if !cmd && self.ws == Workspace::Animation => {
                    let up = key != Key::Minus;
                    let n = crate::prefs::GIZMO_SIZES.len() as u8 - 1;
                    self.prefs.gizmo_size = if up { (self.prefs.gizmo_size + 1).min(n) } else { self.prefs.gizmo_size.saturating_sub(1).min(n) };
                    self.set_status(format!("Gizmo size: {}", crate::prefs::GIZMO_SIZES[self.prefs.gizmo_size as usize].0));
                }
                // View presets on the number row (no numpad needed), like MMD's View panel
                Key::Num1 | Key::Num2 | Key::Num3 | Key::Num4 | Key::Num5 | Key::Num6 if !cmd && !m.alt && !m.shift && view_keys => {
                    use crate::viewpreset::ViewPreset as V;
                    let p = match key {
                        Key::Num1 => V::Front,
                        Key::Num2 => V::Back,
                        Key::Num3 => V::Top,
                        Key::Num4 => V::Left,
                        Key::Num5 => V::Right,
                        _ => V::Bottom,
                    };
                    self.apply_view_preset(p);
                }
                Key::Num0 if !cmd && !m.alt && !m.shift && view_keys => self.view_to_camera(),
                Key::Q if !cmd && !m.alt && self.ws == Workspace::Animation => {
                    self.select_method = self.select_method.next();
                    self.mesh_tint = None;
                    self.set_status(match self.select_method {
                        crate::meshpick::SelectMethod::Bones => "Select by bones: click the bone dots",
                        crate::meshpick::SelectMethod::Mesh => "Select by mesh: click the model's surface",
                        crate::meshpick::SelectMethod::Both => "Select by bones and mesh: a dot wins, anywhere else on the model picks its bone",
                    });
                }
                Key::P if !cmd && m.alt => self.reset_physics_now(),
                Key::C if !cmd && !m.alt && view_keys => self.toggle_track(),
                Key::P if !cmd && !m.alt && m.shift && self.ws == Workspace::Animation => self.toggle_phys_overlay(),
                Key::E if !cmd && !m.alt && !m.shift && self.ws == Workspace::Animation => self.toggle_effects_preview(),
                Key::H if !cmd && !m.alt && !m.shift && self.ws == Workspace::Animation => self.scene.stage.show_bones = !self.scene.stage.show_bones,
                Key::P if !cmd && !m.alt && self.ws == Workspace::Animation => {
                    self.motion_path = !self.motion_path;
                    self.set_status(if self.motion_path { "Motion path on: the selected bone's path over the play range" } else { "Motion path off" });
                }
                Key::O if !cmd && !m.alt && self.ws == Workspace::Animation => {
                    self.onion = !self.onion;
                    self.set_status(if self.onion { "Onion skin on: blue = previous key, orange = next key" } else { "Onion skin off" });
                }
                Key::M if !cmd && !m.alt && tkeys => self.add_marker(),
                // FULL_HEIGHT_KEY
                Key::F if !cmd && !m.alt && !m.shift && matches!(self.ws, Workspace::Animation | Workspace::Effects) && !self.home => self.set_inspector_full(!self.inspector_full),
                // F1–F4 only switch (the rail's click on the lit mode hides the panel)
                Key::F1 => self.go_mode(Workspace::Animation),
                Key::F2 => self.go_mode(Workspace::Effects),
                Key::F3 => self.go_mode(Workspace::Color),
                Key::F4 => self.go_mode(Workspace::Render),
                Key::F5 => self.go_mode(Workspace::Graph),
                _ => {}
            }
            let _ = Modifiers::NONE;
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        use crate::ui::icons;
        egui::Panel::top("top").exact_size(35.0).show_separator_line(false).frame(egui::Frame::new().fill(theme::BG1)).show(ui, |ui| {
            let r = ui.max_rect();
            ui.painter().line_segment([egui::pos2(r.left(), r.bottom() - 0.5), egui::pos2(r.right(), r.bottom() - 0.5)], egui::Stroke::new(1.0, theme::LINE));
            let inner = egui::Rect::from_min_max(r.min + egui::vec2(8.0, 0.0), r.max - egui::vec2(8.0, 1.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                ui.scope(|ui| {
                    // the four menus: 24 high, 7 px each side, no fill until hovered or open
                    ui.spacing_mut().button_padding = egui::vec2(7.0, 4.0);
                    ui.spacing_mut().interact_size.y = 24.0;
                    let w = &mut ui.visuals_mut().widgets;
                    w.inactive.weak_bg_fill = Color32::TRANSPARENT;
                    w.hovered.weak_bg_fill = theme::BG3;
                    w.open.weak_bg_fill = theme::BG3;
                    for x in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
                        x.corner_radius = egui::CornerRadius::same(5);
                    }
                    self.menus(ui, frame);
                });
                if !self.home {
                    ui.add_space(8.0);
                    let (l, _) = ui.allocate_exact_size(egui::vec2(1.0, 16.0), egui::Sense::hover());
                    ui.painter().rect_filled(l, 0.0, theme::LINE);
                    ui.add_space(8.0 + 6.0);
                    let pname = self.project_path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Untitled".into());
                    // the unsaved dot keeps its room, so the name never moves
                    let (d, _) = ui.allocate_exact_size(egui::vec2(6.0, 6.0), egui::Sense::hover());
                    if self.dirty {
                        ui.painter().circle_filled(d.center(), 3.0, theme::KEY);
                    }
                    ui.add_space(5.0);
                    ui.label(RichText::new(pname)).on_hover_text(if self.dirty { "Unsaved changes (Ctrl+S to save)" } else { "All changes saved" });
                    ui.add_space(14.0);
                    if ui.add_enabled_ui(!self.undo.is_empty(), |ui| icons::icon_button(ui, icons::UNDO, "Undo · Ctrl+Z", false)).inner.clicked() {
                        self.do_undo();
                    }
                    if ui.add_enabled_ui(!self.redo.is_empty(), |ui| icons::icon_button(ui, icons::REDO, "Redo · Ctrl+Y", false)).inner.clicked() {
                        self.do_redo();
                    }
                    if icons::icon_button(ui, icons::HISTORY, "Undo history · Ctrl+H", self.show_history).clicked() {
                        self.show_history = !self.show_history;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let mcp_on = self.mcp.as_ref().and_then(|m| m.port).is_some();
                    let (b, resp) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(b, theme::RADIUS, theme::BG3);
                    }
                    icons::paint(ui, icons::MCP, b, 15.0, if mcp_on { theme::OK } else { theme::TEXT_DIM });
                    if resp.on_hover_text(if mcp_on { "AI connection (MCP): listening. Click for details" } else { "AI connection (MCP): off. Click for details" }).clicked() {
                        self.show_mcp = true;
                    }
                    if !self.home {
                        ui.allocate_ui_with_layout(egui::vec2(46.0, 26.0), egui::Layout::right_to_left(egui::Align::Center), |ui| self.fps_label(ui));
                        self.quality_popover(ui);
                        self.top_render_button(ui);
                        // the GPU line only when it fits
                        if let Some(r) = self.renderer.as_ref().filter(|_| self.prefs.show_timings && ui.available_width() > 250.0) {
                            ui.label(RichText::new(format!("{:.1} ms GPU · {} draws · {}k tris", r.stats.gpu_ms, r.stats.draw_calls, r.stats.triangles / 1000)).size(theme::TEXT_SM).color(theme::TEXT_DIM));
                        }
                    }
                });
            });
        });
    }

    /// Render, from any mode: goes to Render's output preview. While a render runs it shows
    /// the share done and only leads there.
    fn top_render_button(&mut self, ui: &mut egui::Ui) {
        use crate::ui::icons;
        let pct = self.job.as_ref().map(|j| j.progress());
        let label = match pct {
            Some(p) => format!("{:.0} %", p * 100.0),
            None => "Render".to_string(),
        };
        let g = ui.painter().layout_no_wrap(label, theme::semi(theme::TEXT_MD), theme::ON_ACCENT);
        let (r, resp) = ui.allocate_exact_size(egui::vec2(81.0, 26.0), egui::Sense::click());
        let p = ui.painter();
        match pct {
            Some(f) => {
                p.rect_filled(r, theme::RADIUS, theme::ACCENT.linear_multiply(0.45));
                p.with_clip_rect(egui::Rect::from_min_max(r.min, egui::pos2(r.left() + r.width() * f, r.bottom()))).rect_filled(r, theme::RADIUS, theme::ACCENT);
            }
            None => {
                p.rect_filled(r, theme::RADIUS, if resp.hovered() { theme::ACCENT } else { theme::ACCENT.linear_multiply(0.94) });
            }
        }
        icons::paint(ui, icons::WS_RENDER, egui::Rect::from_min_size(r.min + egui::vec2(9.0, 0.0), egui::vec2(15.0, 26.0)), 15.0, theme::ON_ACCENT);
        ui.painter().galley(egui::pos2(r.left() + 30.0, r.center().y - g.size().y * 0.5), g, theme::ON_ACCENT);
        theme::focus_ring(ui, &resp);
        let tip = if pct.is_some() { "Rendering · click to see it in Render" } else { "Render the animation as it is set up in Render (asks before it replaces a file)" };
        if resp.on_hover_text(tip).clicked() {
            self.ask_render();
        }
    }

    fn menus(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        ui.menu_button("File", |ui| {
            if ui.button("Open project…  (Ctrl+O)").clicked() {
                ui.close();
                self.load_dialog("project");
            }
            ui.separator();
            for (k, l) in [
                ("model", "Load model (.pmx / .pmd)…"),
                ("accessory", "Load accessory / stage (.x)…"),
                ("motion", "Load motion (.vmd / .hmo)…"),
                ("pose", "Load pose (.vpd)…"),
                ("audio", "Load audio (.wav)…"),
            ] {
                if ui.button(l).clicked() {
                    ui.close();
                    self.load_dialog(k);
                }
            }
            if ui.button("Open any supported file…").clicked() {
                ui.close();
                self.open_dialog();
            }
            ui.separator();
            if ui.button("Save project  (Ctrl+S)").clicked() {
                ui.close();
                self.save_project_dialog(false);
            }
            if ui.button("Save project as…").clicked() {
                ui.close();
                self.save_project_dialog(true);
            }
            let auto = crate::project::autosave_path(self.project_path.as_deref());
            if ui.add_enabled(auto.exists(), egui::Button::new("Open last autosave…")).on_hover_text("Automatic backup every few minutes while there are unsaved changes").clicked() {
                ui.close();
                self.open_autosave(auto);
            }
            let missing = self.has_missing();
            let hint = if missing { "Find the files this project uses that weren't found" } else { "Every file this project uses was found" };
            if ui.add_enabled(missing, egui::Button::new("Relink missing files…")).on_hover_text(hint).on_disabled_hover_text(hint).clicked() {
                ui.close();
                self.open_missing_window();
            }
            ui.separator();
            if ui.button("Export model motion (.vmd / .hmo)…").clicked() {
                ui.close();
                self.save_motion_dialog(false);
            }
            if ui.button("Export camera & light motion…").clicked() {
                ui.close();
                self.save_motion_dialog(true);
            }
            if ui.button("Export current pose (.vpd)…").clicked() {
                ui.close();
                self.save_pose_dialog();
            }
            ui.separator();
            if ui.button("Render still image…").clicked() {
                ui.close();
                self.render_still_dialog(frame);
            }
            if ui.button("New project").clicked() {
                ui.close();
                self.guard_unsaved(crate::ui::home::ConfirmAction::NewProject, "Start a new project");
            }
            if ui.button("Home").on_hover_text("Projects and help · the project stays open").clicked() {
                ui.close();
                self.run_confirmed(crate::ui::home::ConfirmAction::GoHome);
            }
            if ui.button("Open sample project").clicked() {
                ui.close();
                self.guard_unsaved(crate::ui::home::ConfirmAction::OpenSample, "Open the sample");
            }
            if ui.button("Add demo mannequin").clicked() {
                ui.close();
                self.scene.add_model(crate::demo::mannequin());
                if self.home {
                    self.go_mode(Workspace::Animation);
                }
            }
        });
        ui.menu_button("Edit", |ui| {
            // Home shows no scene: only Preferences works there
            let scene = !self.home;
            if ui.add_enabled(scene && !self.undo.is_empty(), egui::Button::new("Undo  (Ctrl+Z)")).clicked() {
                ui.close();
                self.do_undo();
            }
            if ui.add_enabled(scene && !self.redo.is_empty(), egui::Button::new("Redo  (Ctrl+Y)")).clicked() {
                ui.close();
                self.do_redo();
            }
            if ui.add_enabled(scene, egui::Button::new("Undo history…  (Ctrl+H)")).on_hover_text("Every animation edit you can go back to · Ctrl+H").clicked() {
                ui.close();
                self.show_history = !self.show_history;
            }
            ui.separator();
            if ui.button("Preferences…  (Ctrl+,)").on_hover_text("App settings that follow you, not the project · Ctrl+,").clicked() {
                ui.close();
                self.show_prefs = true;
            }
            ui.separator();
            ui.add_enabled_ui(scene, |ui| {
                if ui.button("Copy keys / pose  (Ctrl+C)").clicked() {
                    ui.close();
                    self.copy_keys_or_pose();
                }
                if ui.button("Paste  (Ctrl+V)").clicked() {
                    ui.close();
                    self.paste_keys_or_pose(false);
                }
                if ui.button("Paste mirrored  (Ctrl+Shift+V)").clicked() {
                    ui.close();
                    self.paste_keys_or_pose(true);
                }
                if ui.button("Delete selected keys  (Del)").clicked() {
                    ui.close();
                    self.delete_selected_keys();
                }
            });
        });
        ui.menu_button("View", |ui| {
            let mut fx = self.effects_preview;
            if ui.checkbox(&mut fx, "Effects in viewport  (E)").on_hover_text("Off: Animate's view shows only the basic lighting and shadows (faster); Look, Color, Render and renders always use the effects").changed() {
                self.toggle_effects_preview();
            }
            ui.separator();
            // everything the view shows (the old Display… menu lives here); the three with a
            // toolbar toggle show their shortcut
            let mut fg = self.floor_grid_on();
            if ui.checkbox(&mut fg, "Floor & grid  (Shift+G)").changed() {
                self.toggle_floor_grid();
            }
            let mut po = self.phys_overlay_on();
            if ui.checkbox(&mut po, "Physics overlay: shapes + joints  (Shift+P)").changed() {
                self.toggle_phys_overlay();
            }
            let st = &mut self.scene.stage;
            ui.checkbox(&mut st.show_bones, "Bones  (H)");
            ui.checkbox(&mut st.show_physics_bones, "Physics bones (hair, skirt…)");
            ui.checkbox(&mut st.show_other_bones, "Bones not in the timeline").on_hover_text("Bones in none of the model's display groups (the timeline's \"Other bones\"), drawn smaller · off: only when selected or keyed");
            ui.checkbox(&mut st.show_rigid, "Physics shapes");
            ui.checkbox(&mut st.show_floor, "Floor");
            ui.checkbox(&mut st.show_grid, "Grid");
            ui.checkbox(&mut st.edges, "Outlines (edges)");
            ui.checkbox(&mut st.self_shadow, "Self shadow");
            ui.checkbox(&mut st.ground_shadow, "Ground shadow");
            ui.checkbox(&mut st.msaa, "Anti-aliasing (4×)");
            self.physics_choice(ui);
            ui.separator();
            ui.menu_button("Render area", |ui| {
                for (m, l) in [(FrameMode::Full, "Hidden"), (FrameMode::Guide, "Line"), (FrameMode::Only, "Only the render area")] {
                    if ui.radio_value(&mut self.frame_mode, m, l).clicked() {
                        ui.close();
                    }
                }
            });
            if ui.add(egui::Button::new("Node graph").shortcut_text("F5")).on_hover_text("See and edit the whole project as nodes").clicked() {
                self.go_mode(Workspace::Graph);
                ui.close();
            }
            if ui.button("Reset view").on_hover_text("Target 0, 10, 0 · angle 0, 0, 0 · the camera keys stay").clicked() {
                self.reset_view();
                ui.close();
            }
            ui.separator();
            let mut full = self.inspector_full;
            if ui.checkbox(&mut full, "Right panel full height").on_hover_text(format!("Animate and Look: the right panel uses the whole right side, next to the timeline · {} · or double-click the line between them", crate::ui::anim::FULL_HEIGHT_KEY)).changed() {
                self.set_inspector_full(full);
            }
            if let Some(r) = self.renderer.as_mut() {
                ui.checkbox(&mut r.front_ccw, "Front faces counter-clockwise");
            }
        });
        ui.menu_button("Help", |ui| {
            if ui.button("Shortcuts & tips").clicked() {
                ui.close();
                self.show_help = true;
            }
            if ui.button("AI connection (MCP)").clicked() {
                ui.close();
                self.show_mcp = true;
            }
            if ui.button("Set up video export (ffmpeg)…").clicked() {
                ui.close();
                self.show_video_help = true;
            }
            if ui.button("Credits of loaded files…").clicked() {
                ui.close();
                self.show_credits = true;
            }
        });
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("status")
            .exact_size(23.0)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(theme::BG1).inner_margin(egui::Margin { left: 10, right: 10, top: 1, bottom: 0 }))
            .show(ui, |ui| {
                let r = ui.max_rect().expand2(egui::vec2(10.0, 0.0));
                ui.painter().line_segment([egui::pos2(r.left(), r.top() - 0.5), egui::pos2(r.right(), r.top() - 0.5)], egui::Stroke::new(1.0, theme::LINE));
                ui.horizontal_centered(|ui| {
                    let c = if self.status_err { theme::ERROR } else if self.status_warn { theme::KEY } else { theme::TEXT_DIM };
                    // status and error messages can be selected and copied
                    ui.add(egui::Label::new(RichText::new(&self.status).size(11.0).color(c)).selectable(true));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.scene.mods_bypass.is_some() {
                            ui.label(RichText::new("Modifiers off (compare)").size(theme::TEXT_SM).color(theme::ACCENT_TEXT)).on_hover_text("Compare is on in the Modifiers tab: the original motion shows · click Compare again, or leave the tab, to turn it off");
                            ui.label(RichText::new("·").size(theme::TEXT_SM).color(theme::TEXT_DIM));
                        }
                        // why the picture looks flat
                        if !self.effects_preview {
                            ui.label(RichText::new("effects off").size(theme::TEXT_SM).color(theme::ACCENT_TEXT)).on_hover_text("Effects are off in Animate's view (E, or Display on the bar over the view) · renders still use them");
                            ui.label(RichText::new("·").size(theme::TEXT_SM).color(theme::TEXT_DIM));
                        }
                        let n: usize = self.scene.models.iter().map(|m| m.physics.as_ref().map(|p| p.body_count()).unwrap_or(0)).sum();
                        let parts = self.renderer.as_ref().map(|r| r.stats.particles).unwrap_or(0);
                        ui.label(RichText::new(format!(
                            "Frame {:.0} / {} · {} model{} · {} rigid bodies · {} particles · effect: {}",
                            self.scene.frame,
                            self.scene.end_frame(),
                            self.scene.models.len(),
                            if self.scene.models.len() == 1 { "" } else { "s" },
                            n,
                            parts,
                            self.graph.preset_name
                        )).font(egui::FontId::monospace(theme::TEXT_XS)).color(theme::TEXT_DIM));
                        self.resource_strip(ui);
                    });
                });
            });
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        self.physics_window(ctx);
        self.video_help_window(ctx);
        self.missing_window(ctx);
        self.credits_window(ctx);
        self.draw_order_window(ctx);
        self.save_rig_window(ctx);
        self.history_window(ctx);
        self.preferences_window(ctx);
        if self.show_help {
            let mut open = true;
            egui::Window::new("Shortcuts & tips").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
                egui::Grid::new("keys").striped(true).show(ui, |ui| {
                    for &(k, d) in SHORTCUTS {
                        ui.label(RichText::new(k).monospace().color(theme::KEY));
                        ui.label(d);
                        ui.end_row();
                    }
                });
                ui.separator();
                ui.label("Drop .pmx, .pmd, .x, .vmd, .vpd, .wav or .hproj files onto the window to open them.");
                ui.label("Pose edits that are not registered as keys are discarded when you change frame (turn on auto-key to key every edit).");
            });
            self.show_help = open;
        }
        self.resource_window(ctx);
        if self.show_mcp {
            let mut open = true;
            let port = self.mcp.as_ref().and_then(|m| m.port);
            let calls = self.mcp.as_ref().map(|m| m.calls).unwrap_or(0);
            egui::Window::new("AI connection (MCP)").open(&mut open).collapsible(false).default_width(460.0).show(ctx, |ui| {
                // addresses, commands and tool names can be selected and copied
                ui.style_mut().interaction.selectable_labels = true;
                match port {
                    Some(p) => {
                        ui.label(RichText::new(format!("● Listening on http://127.0.0.1:{p}/mcp")).color(theme::OK));
                    }
                    None => {
                        ui.label(RichText::new("HTTP server is off (port busy or disabled).").color(theme::ERROR));
                    }
                }
                ui.label(format!("Tool calls handled this session: {calls}"));
                ui.separator();
                ui.label("Add this to your AI client's MCP settings to let it start and drive the studio:");
                let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "hanabi-studio".into());
                let cfg = format!("{{\n  \"mcpServers\": {{\n    \"hanabi-studio\": {{\n      \"command\": \"{}\",\n      \"args\": [\"--mcp-stdio\"]\n    }}\n  }}\n}}", exe.replace('\\', "\\\\"));
                let mut c = cfg.clone();
                ui.add(egui::TextEdit::multiline(&mut c).code_editor().desired_rows(8).desired_width(f32::INFINITY));
                if theme::button(ui, "Copy settings").clicked() {
                    ui.ctx().copy_text(cfg);
                }
                ui.label(RichText::new("Or connect to the running app over HTTP at the address above.").color(theme::TEXT_DIM));
                ui.separator();
                ui.label(RichText::new("Claude Code").strong());
                ui.label(RichText::new("Run one of these once in a terminal, then ask Claude things like “load my model and dance, then render a 1080p video”.").size(theme::TEXT_SM).color(theme::TEXT_DIM));
                let quoted = if exe.contains(' ') { format!("\"{exe}\"") } else { exe.clone() };
                let stdio_cmd = format!("claude mcp add hanabi-studio -- {quoted} --mcp-stdio");
                let http_cmd = format!("claude mcp add --transport http hanabi-studio http://127.0.0.1:{}/mcp", port.unwrap_or(7860));
                for (label, cmd) in [("Claude starts the studio:", stdio_cmd), ("Use the studio that's already open:", http_cmd)] {
                    ui.label(RichText::new(label).size(theme::TEXT_SM));
                    ui.horizontal(|ui| {
                        ui.add(egui::Label::new(RichText::new(&cmd).monospace().size(theme::TEXT_SM).color(theme::KEY)).wrap());
                        if ui.small_button("Copy").clicked() {
                            ui.ctx().copy_text(cmd.clone());
                        }
                    });
                }
                ui.collapsing("Available tools", |ui| {
                    if let Some(arr) = crate::mcp::tools().as_array() {
                        for t in arr {
                            ui.label(RichText::new(t["name"].as_str().unwrap_or("")).monospace().color(theme::KEY));
                            ui.label(RichText::new(t["description"].as_str().unwrap_or("")).size(theme::TEXT_SM).color(theme::TEXT_DIM));
                        }
                    }
                });
            });
            self.show_mcp = open;
        }
        if let Some(e) = self.render_error.clone() {
            egui::Window::new("Graphics problem").collapsible(false).show(ctx, |ui| {
                ui.label("The 3D view could not start. Your graphics driver needs OpenGL 3.3.");
                ui.label(RichText::new(e).monospace().size(theme::TEXT_SM));
            });
        }
    }
}

pub fn histogram(px: &[u8]) -> Vec<[f32; 3]> {
    let mut h = vec![[0u32; 3]; 64];
    for p in px.chunks_exact(4).step_by(7) {
        for c in 0..3 {
            h[(p[c] as usize) >> 2][c] += 1;
        }
    }
    let max = h.iter().flat_map(|b| b.iter()).copied().max().unwrap_or(1).max(1) as f32;
    h.iter().map(|b| [b[0] as f32 / max, b[1] as f32 / max, b[2] as f32 / max]).collect()
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = Instant::now();
        let dt = (now - self.last_tick).as_secs_f32().min(0.25);
        self.last_tick = now;
        // the Materials page sets this frame's tinted parts while it draws
        self.mat_tint.clear();
        self.last_render_dt = dt;
        self.fps = self.fps * 0.92 + (1.0 / dt.max(1e-4)) * 0.08;
        self.perf_pics = self.perf_pics * 0.92 + std::mem::take(&mut self.perf_pics_now) as f32 * 0.08;
        if let Some(c) = frame.info().cpu_usage {
            self.perf_cpu_ms = self.perf_cpu_ms * 0.92 + c * 1000.0 * 0.08;
        }
        self.frame_count += 1;
        if !self.scene.playing {
            self.key_ui_frame = self.scene.frame.round() as u32;
        }

        // AI tool calls
        self.process_mcp(frame);

        // Dropped files
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        for p in dropped {
            self.open_path(&p);
        }
        self.label_pending = false;
        self.prefs_tick(&ctx);
        // effect settings saved by older versions are brought up to date (lights a preset or
        // an AI command brought in the old way become scene lights)
        self.graph.upgrade();
        if crate::lightobj::take_old_lights(&mut self.scene, &mut self.graph) > 0 {
            self.scene.sync_groups();
        }
        // a light stays selected until something else is (the camera, the song, a model)
        if self.sel_light.is_some() && (self.sel_camera || self.sel_audio || self.scene.selected != self.sel_light_from || self.sel_light.and_then(|id| self.scene.light_by_id(id)).is_none()) {
            self.sel_light = None;
        }
        // one switch for every beginner hint in the panels (theme::hint)
        crate::ui::theme::HINTS.store(self.prefs.show_hints, std::sync::atomic::Ordering::Relaxed);
        self.selection_follows_model();
        self.check_active_key();
        self.ui_state_tick(&ctx);
        // before a shortcut or a click can move the playhead and drop the edit
        self.auto_key_objects(&ctx);
        self.handle_shortcuts(&ctx);

        if self.job.is_some() || self.still_job.is_some() {
            // a render's samples go out only once the GPU has done the last update's, so its
            // work never piles up behind the interface
            if self.gpu_caught_up(frame) {
                if self.job.is_some() {
                    self.pump_render_job(frame);
                } else {
                    self.pump_still_job(frame);
                }
                self.gpu_mark(frame);
            }
        } else {
            if let (Some(r), Some(gl)) = (self.renderer.as_mut(), frame.gl().cloned()) {
                r.release_idle_export_targets(&gl);
            }
            // idle animation (water, particles) waits while the view refines a still picture
            if !self.scene.playing && !self.refine.still() {
                self.wall_extra += dt;
            }
            // Modifiers: the Compare button only holds while its panel is shown, and the caches
            // look at the keys again after an edit or while something is being dragged.
            // leaving the Modifiers tab turns Compare off, so nobody forgets it's on
            if !self.mods_panel_seen {
                self.scene.mods_bypass = None;
            }
            self.mods_panel_seen_prev = self.mods_panel_seen;
            self.mods_panel_seen = false;
            let busy = ctx.input(|i| i.pointer.any_down() || i.events.iter().any(|e| matches!(e, egui::Event::Key { .. } | egui::Event::Text(_))));
            if busy || self.edit_rev != self.mods_seen_rev {
                self.mods_seen_rev = self.edit_rev;
                self.scene.mods_check = true;
            }
            self.phys_test_tick(dt);
            // the view is free while a model is selected with track off (like MMD)
            self.keep_free_view();
            self.scene.view_free = self.view_is_free();
            let was_playing = self.scene.playing;
            // Full-quality playback holds the playhead while a frame refines, then catches up
            // (skipping frames) so it keeps time with the song
            let keys_held = ctx.input(|i| i.key_down(egui::Key::ArrowLeft) || i.key_down(egui::Key::ArrowRight));
            self.advance_scene(dt, keys_held);
            self.apply_param_keys(false);
            self.apply_view_follow();
            if was_playing && !self.scene.playing {
                self.audio.stop();
            }
            // Volume follows the slider live; a new start frame restarts the song in place.
            crate::audio::set_volume(self.scene.audio.as_ref().map(|a| a.gain()).unwrap_or(1.0));
            let off = self.scene.audio.as_ref().map(|a| a.offset_frames).unwrap_or(0);
            if off != self.audio_seen_offset {
                self.audio_seen_offset = off;
                self.scene.seek_rev += 1;
            }
            // The playhead jumped while playing (timeline click, frame keys, loop restart):
            // move the song there too. While scrubbing, wait until the playhead settles.
            if self.scene.seek_rev != self.audio_seek_rev {
                self.audio_seek_rev = self.scene.seek_rev;
                if self.scene.playing {
                    self.audio.stop();
                    self.audio_seek_at = Some(Instant::now());
                }
            }
            // Play WAV with frame: hear the slice of song under the frame the user moved to
            // (only a move the user made: opening a project, undo or a new song start stay silent)
            let user_moved = std::mem::take(&mut self.scene.scrub_pending);
            if crate::scene::scrub_snippet_due(user_moved, self.scene.playing, self.scene.audio_scrub) && self.screenshot.is_none() {
                if let Some(a) = self.scene.audio.as_ref().filter(|a| a.gain() > 0.0) {
                    let fps = self.scene.fps.max(1.0);
                    let t = (self.scene.frame.round() - a.offset_frames as f32) / fps;
                    let p = a.path.clone();
                    self.audio.play_snippet(&p, t, (1.0 / fps).max(0.09));
                }
            }
            if let Some(t) = self.audio_seek_at {
                if !self.scene.playing {
                    self.audio_seek_at = None;
                } else if t.elapsed().as_secs_f32() >= 0.12 {
                    self.start_audio();
                }
            }
        }

        // Closing the window with unsaved changes asks first.
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close && self.screenshot.is_none() {
            self.refresh_dirty(true);
            if self.dirty {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.ask("Quit Hanabi Studio?", "Your project has changes that aren't saved. Quit anyway?", "Quit without saving", crate::ui::home::ConfirmAction::Quit);
            }
        }
        if self.ctx_close {
            self.ctx_close = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.refresh_dirty(false);
        self.autosave_tick();
        self.take_pending_thumbnail(frame);
        self.take_pending_pose_thumb(frame);
        if self.home {
            self.top_bar(ui, frame);
            self.status_bar(ui);
            self.mode_rail(ui);
            self.welcome_ui(ui);
            self.dialogs(&ctx);
            self.confirm_window(&ctx);
            self.vmd_bake_window(&ctx);
        self.import_layer_window(&ctx);
        self.lock_guard_tick(&ctx);
            self.screenshot_tick(&ctx);
            ctx.request_repaint();
            return;
        }
        self.top_bar(ui, frame);
        self.status_bar(ui);
        self.mode_rail(ui);
        match self.ws {
            Workspace::Graph => self.graph_ws(ui, frame),
            _ => self.studio(ui, frame),
        }
        self.dialogs(&ctx);
        self.confirm_window(&ctx);
        self.vmd_bake_window(&ctx);
        self.import_layer_window(&ctx);
        self.lock_guard_tick(&ctx);
        self.screenshot_tick(&ctx);
        ctx.request_repaint();
    }

    /// Runs even when the window is hidden: keep screenshot mode moving so it always finishes.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if self.test_input.is_empty() {
            return;
        }
        let f = self.frame_count;
        let (now, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.test_input).into_iter().partition(|(at, _)| *at <= f);
        self.test_input = later;
        for (_, e) in &now {
            if let Some(pressed) = held_press(e) {
                self.test_held.retain(|h| !same_button(h, e));
                if pressed {
                    self.test_held.push(e.clone());
                }
            }
        }
        raw_input.events.extend(now.into_iter().map(|(_, e)| e));
    }

    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if let Some(w) = self.layout_width.filter(|w| *w > 100.0) {
            // content width in points × zoom = width at zoom 1; pick the zoom that gives `w`
            let base = ctx.content_rect().width() * ctx.zoom_factor();
            let z = (base / w).clamp(0.3, 3.0);
            if (ctx.zoom_factor() - z).abs() > 0.005 {
                ctx.set_zoom_factor(z);
            }
        }
        self.logic_impl(ctx, frame);
    }

    fn on_exit(&mut self, gl: Option<&glow::Context>) {
        self.on_exit_impl(gl);
    }
}

impl App {
    /// `--screenshot`: after about 120 frames (and the scripted input), save the window and quit.
    pub fn screenshot_tick(&mut self, ctx: &egui::Context) {
        if let Some(s) = self.screenshot.as_mut() {
            // (after the last scripted input of --test-input, too)
            if !s.requested && self.frame_count >= 120.max(self.test_input_end + 10) {
                s.requested = true;
                s.requested_at = Some(Instant::now());
                let path = s.path.clone();
                ctx.request_screenshot(move |img| {
                    let [w, h] = img.size;
                    let mut px = Vec::with_capacity(w * h * 4);
                    for c in &img.pixels {
                        px.extend_from_slice(&[c.r(), c.g(), c.b(), 255]);
                    }
                    if let Some(dir) = path.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    match image::save_buffer(&path, &px, w as u32, h as u32, image::ColorType::Rgba8) {
                        Ok(_) => eprintln!("saved screenshot to {}", path.display()),
                        Err(e) => eprintln!("screenshot failed: {e}"),
                    }
                    std::process::exit(0);
                });
            }
        }
        ctx.request_repaint();
    }

    /// Runs even when the window is hidden: keep screenshot mode moving so it always finishes.
    pub fn logic_impl(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if let Some(t) = self.quit_at {
            ctx.request_repaint();
            if Instant::now() >= t {
                self.save_prefs_now();
                self.save_ui_state_now();
                std::process::exit(0);
            }
        }
        let Some(s) = self.screenshot.as_ref() else { return };
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
        ctx.request_repaint();
        let stuck = s.started.elapsed().as_secs_f32() > 25.0 || s.requested_at.map(|t| t.elapsed().as_secs_f32() > 8.0).unwrap_or(false);
        if !stuck {
            return;
        }
        // The window never drew (hidden or no compositor): save an offscreen render instead.
        let path = s.path.clone();
        if let Some(gl) = frame.gl().cloned() {
            self.scene.evaluate();
            if let Some((w, h, px)) = self.render_offline_sample(&gl, 1280, 720, 1.0 / 30.0, true, 0, true) {
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                match image::save_buffer(&path, &px, w, h, image::ColorType::Rgba8) {
                    Ok(_) => eprintln!("saved offscreen screenshot to {}", path.display()),
                    Err(e) => eprintln!("screenshot failed: {e}"),
                }
            }
        }
        std::process::exit(0);
    }

    pub fn on_exit_impl(&mut self, _gl: Option<&glow::Context>) {
        self.save_prefs_now();
        self.save_ui_state_now();
        self.audio.stop();
        if let Some(j) = self.job.as_mut() {
            j.cancel();
        }
    }
}

/// Every shortcut, for "Shortcuts & tips" and Preferences → Shortcuts.
pub const SHORTCUTS: &[(&str, &str)] = &[
    ("Space", "Play / pause"),
    ("← / →", "Previous / next frame"),
    ("↑ / ↓", "Next / previous key of the selected bone"),
    ("Enter", "Register a key for the selected bone or morph"),
    ("R / T", "Rotate / move gizmo"),
    ("1 / 2 / 3", "View from the front / back / top"),
    ("4 / 5 / 6", "View from the model's left / right side / from below"),
    ("0", "View from the animation camera at this frame"),
    ("Gizmo (bottom left of the view)", "Click a side to look from it, drag to orbit · style and size in Preferences → Viewport"),
    ("C", "Track: while a model is selected, the view follows the camera keys (on / off)"),
    ("Alt+P", "Reset physics to the animation pose"),
    ("Q", "Selection method: bones / mesh / both (click the model's surface to pick its bone)"),
    ("Alt + click (view)", "Select the parent bone (again: one more step up)"),
    ("Ctrl/Shift + click", "Select several bones (view or list)"),
    ("A / Alt+A / Ctrl+I", "Select all / none / invert bones"),
    ("Alt+R / Alt+G", "Reset rotation / position of the selected bones"),
    ("Double-click a value's name", "Reset it to its default (Ctrl+Z undoes it; right-click: copy / paste)"),
    ("K", "Toggle auto-key"),
    ("− / =", "Smaller / bigger move and rotate gizmo (S / M / L)"),
    ("P", "Motion path of the selected bone (dots = keys)"),
    ("Shift+P", "Physics overlay: rigid-body shapes and joints in the view"),
    ("E", "Effects in the view on / off (off: basic lighting and shadows only; renders keep the effects)"),
    ("H", "Show / hide the bone dots in the view"),
    ("Shift+G", "Floor and grid on / off"),
    ("O", "Onion skin: see-through poses at the previous (blue) and next (orange) keys"),
    ("Ctrl+C / Ctrl+V", "Copy / paste keys or pose"),
    ("Ctrl+Shift+V", "Paste mirrored (left ↔ right)"),
    ("Delete", "Delete selected keys (or the chosen nodes in Look)"),
    ("Timeline keys outside Animate", "Delete, Ctrl+V, Ctrl+Shift+V, Alt+S and M work in Look, Color and Render after a click in the timeline, until a click elsewhere"),
    ("M", "Add a marker at the playhead (double-click it on the ruler to rename)"),
    ("Shift while dragging keys", "Don't snap to markers and beats"),
    ("Alt+S", "Scale the selected keys' timing around the playhead"),
    ("Drag selection edge", "The bar over the selected keys (ruler): drag an end to scale them"),
    ("Curves (timeline)", "Drag a key: sideways = frame, up / down = value"),
    ("Alt+drag keys","Duplicate the selected keys instead of moving them"),
    ("Right-click timeline","Key menu: copy, paste, delete, curve, select row / frame"),
    ("Ctrl+Z / Ctrl+Y", "Undo / redo"),
    ("Ctrl+H", "Undo history: click a step to go back or forward to it"),
    ("Ctrl+Tab / Ctrl+Shift+Tab", "Next / previous tab of the right panel"),
    (crate::ui::anim::FULL_HEIGHT_KEY, "Right panel full height (on / off) in Animate and Look: beside the timeline · also View, or double-click the line between the timeline and the right panel"),
    ("Hold B + drag in the view", "In-between: the selected bones between their previous and next keys (left / right)"),
    ("Ctrl+,", "Preferences"),
    ("F1–F4", "Animate / Look / Color / Render"),
    ("F5", "Node graph"),
    ("Right drag", "Orbit camera"),
    ("Middle drag / Shift+right", "Pan camera"),
    ("Wheel", "Zoom"),
];

/// 0.25 → "0.25", 0.5 → "0.5", 1 → "1".
pub fn fmt_speed(s: f32) -> String {
    let t = format!("{s:.2}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Parse `--test-input`: "FRAME move X Y; FRAME click X Y; FRAME rclick X Y; FRAME key ctrl+z".
pub fn parse_test_input(s: &str) -> Result<Vec<(u64, egui::Event)>, String> {
    let mut out = Vec::new();
    for part in s.split(';') {
        let w: Vec<&str> = part.split_whitespace().collect();
        let Some(at) = w.first().and_then(|x| x.parse::<u64>().ok()) else { continue };
        let pos = |i: usize| -> Option<egui::Pos2> { Some(egui::pos2(w.get(i)?.parse().ok()?, w.get(i + 1)?.parse().ok()?)) };
        match w.get(1).copied() {
            Some("move") => {
                if let Some(p) = pos(2) {
                    out.push((at, egui::Event::PointerMoved(p)));
                }
            }
            Some(b @ ("click" | "rclick" | "altclick" | "shiftclick")) => {
                if let Some(p) = pos(2) {
                    let button = if b == "rclick" { egui::PointerButton::Secondary } else { egui::PointerButton::Primary };
                    let modifiers = match b {
                        "altclick" => egui::Modifiers::ALT,
                        "shiftclick" => egui::Modifiers::SHIFT,
                        _ => egui::Modifiers::NONE,
                    };
                    // an Alt / Shift+click holds the key for its frame
                    if modifiers != egui::Modifiers::NONE {
                        out.push((at, egui::Event::ModifiersChanged(modifiers)));
                        out.push((at + 1, egui::Event::ModifiersChanged(egui::Modifiers::NONE)));
                    }
                    out.push((at, egui::Event::PointerMoved(p)));
                    for pressed in [true, false] {
                        out.push((at, egui::Event::PointerButton { pos: p, button, pressed, modifiers }));
                    }
                }
            }
            // a drag: "N down X Y; N+5 move X2 Y2; N+10 up X2 Y2"
            // "rdown" / "rup": the right button (orbits the view)
            Some(b @ ("down" | "up" | "rdown" | "rup")) => {
                if let Some(p) = pos(2) {
                    let button = if b.starts_with('r') { egui::PointerButton::Secondary } else { egui::PointerButton::Primary };
                    out.push((at, egui::Event::PointerMoved(p)));
                    out.push((at, egui::Event::PointerButton { pos: p, button, pressed: b.ends_with("down"), modifiers: egui::Modifiers::NONE }));
                }
            }
            // the mouse wheel over a point: "N scroll X Y DY" (negative DY scrolls down)
            Some("scroll") => {
                if let (Some(p), Some(dy)) = (pos(2), w.get(4).and_then(|v| v.parse::<f32>().ok())) {
                    out.push((at, egui::Event::PointerMoved(p)));
                    out.push((at, egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, dy), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: egui::Modifiers::NONE }));
                }
            }
            // type text: "N text Hello world" (the rest of the line)
            Some("text") => {
                let t = w[2..].join(" ");
                out.push((at, egui::Event::Text(t)));
            }
            // hold a key: "N keydown B; M keyup B"
            Some(b @ ("keydown" | "keyup")) => {
                let key = key_named(w.get(2).copied().unwrap_or(""))?;
                out.push((at, egui::Event::Key { key, physical_key: None, pressed: b == "keydown", repeat: false, modifiers: egui::Modifiers::NONE }));
            }
            Some("key") => {
                let spec = w.get(2).copied().unwrap_or("");
                let mut modifiers = egui::Modifiers::NONE;
                let mut name = spec;
                for m in spec.split('+') {
                    match m {
                        "ctrl" => {
                            modifiers.ctrl = true;
                            modifiers.command = true;
                        }
                        "shift" => modifiers.shift = true,
                        "alt" => modifiers.alt = true,
                        k => name = k,
                    }
                }
                let key = key_named(name)?;
                for pressed in [true, false] {
                    out.push((at, egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }));
                }
            }
            other => return Err(format!("unknown input “{}” in “{}”", other.unwrap_or(""), part.trim())),
        }
    }
    Ok(out)
}

fn key_named(name: &str) -> Result<egui::Key, String> {
    egui::Key::from_name(&name.to_uppercase()).or_else(|| egui::Key::from_name(name)).ok_or_else(|| format!("unknown key “{name}” (egui's key names: Escape, Enter, Tab, Space, ArrowLeft, F1, A…)"))
}

/// Some(pressed) for a mouse button or key event a test script can leave held.
fn held_press(e: &egui::Event) -> Option<bool> {
    match e {
        egui::Event::PointerButton { pressed, .. } | egui::Event::Key { pressed, .. } => Some(*pressed),
        _ => None,
    }
}

fn same_button(a: &egui::Event, b: &egui::Event) -> bool {
    match (a, b) {
        (egui::Event::PointerButton { button: x, .. }, egui::Event::PointerButton { button: y, .. }) => x == y,
        (egui::Event::Key { key: x, .. }, egui::Event::Key { key: y, .. }) => x == y,
        _ => false,
    }
}

/// The releases for what a test script still holds down.
pub fn test_releases(held: Vec<egui::Event>) -> Vec<egui::Event> {
    held.into_iter()
        .map(|mut e| {
            if let egui::Event::PointerButton { pressed, .. } | egui::Event::Key { pressed, .. } = &mut e {
                *pressed = false;
            }
            e
        })
        .collect()
}

/// Render samples that fit in about 25 ms of GPU work, `ms` being one sample's time.
fn samples_for(ms: f32) -> u32 {
    ((25.0 / ms.max(0.05)) as u32).clamp(1, 64)
}

#[cfg(test)]
mod test_input_tests {
    use super::*;

    #[test]
    fn an_unknown_key_name_is_an_error_and_clear_releases_what_is_still_held() {
        // If this fails, a mistyped key in a test script silently queues nothing and the check
        // measures the wrong thing.
        assert!(parse_test_input("0 key escape").is_err());
        assert!(parse_test_input("0 keydown nokey").is_err());
        assert!(parse_test_input("0 jump 1 2").is_err());
        assert!(parse_test_input("0 key Escape; 1 key ctrl+z").is_ok());
        // If this fails, `clear` leaves a mouse button or key down and the app keeps dragging.
        let held: Vec<_> = parse_test_input("0 rdown 5 6; 0 keydown Space").unwrap().into_iter().map(|e| e.1).filter(|e| held_press(e) == Some(true)).collect();
        let up = test_releases(held);
        assert_eq!(up.len(), 2);
        assert!(up.iter().all(|e| held_press(e) == Some(false)));
        assert!(matches!(up[0], egui::Event::PointerButton { button: egui::PointerButton::Secondary, pos, .. } if pos == egui::pos2(5.0, 6.0)));
    }
}

#[cfg(test)]
mod render_pace_tests {
    #[test]
    fn a_render_sends_about_25_ms_of_gpu_work_per_update_of_the_interface() {
        // If this fails, a render either queues so much GPU work that the interface stutters
        // (buttons answer late) or so little that it runs slower than it needs to.
        assert_eq!(super::samples_for(6.25), 4, "a 4K sample of about 6 ms: 4 at a time");
        assert_eq!(super::samples_for(100.0), 1, "a very heavy sample still goes, one at a time");
        assert_eq!(super::samples_for(0.2), 64, "tiny samples: capped");
    }
}

#[cfg(test)]
mod part_undo_tests {
    // If this fails, changing parts' settings (several chosen parts across models) can't be
    // undone in one step, or redo doesn't bring it back.
    #[test]
    fn changing_several_parts_is_one_undo_step_and_redo_brings_it_back() {
        let ctx = egui::Context::default();
        let mut app = crate::selftest_tlperf::headless_app(&ctx);
        let a = app.scene.add_model(crate::demo::mannequin());
        let b = app.scene.add_model(crate::demo::mannequin());
        let (ia, ib) = (app.scene.models[a].id, app.scene.models[b].id);
        app.change_parts(&[(ia, 0), (ib, 3)], "hidden everywhere", |f| f.hidden = true);
        assert!(app.scene.models[a].part(0).hidden && app.scene.models[b].part(3).hidden);
        app.do_undo();
        assert!(app.scene.models[a].parts.is_empty() && app.scene.models[b].parts.is_empty(), "one step undoes both");
        app.do_redo();
        assert!(app.scene.models[a].part(0).hidden && app.scene.models[b].part(3).hidden);
    }
}
