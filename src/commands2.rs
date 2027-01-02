//! MCP tools for everything added after the first set: workspaces, project status and credits,
//! scene objects and groups, audio, timeline, bone selection and animation tools, separate
//! camera / light keys, physics (global settings, per-part editing, undo) and render settings.
//! Each tool does what the matching button or slider in the app does.

use crate::app::{App, Workspace};
use crate::motion::MAX_FRAME;
use crate::model::{RigidMode, Shape};
use crate::ui::animtools::{Scope, SelOp};
use serde_json::{json, Value};

fn v3(v: &Value) -> Option<glam::Vec3> {
    let a = v.as_array()?;
    Some(glam::Vec3::new(a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32))
}

fn mode_name(m: RigidMode) -> &'static str {
    match m {
        RigidMode::FollowBone => "follow_bone",
        RigidMode::Physics => "physics",
        RigidMode::PhysicsWithBonePosition => "physics_bone_position",
    }
}

/// Schemas of the tools in this file (added to the list in mcp.rs).
/// The app was started with --test-tools (or --test-input): test_input is listed and accepted.
pub static TEST_TOOLS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn test_tools() -> bool {
    TEST_TOOLS.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn tools_more() -> Vec<Value> {
    let s = |d: &str| json!({"type": "string", "description": d});
    let n = |d: &str| json!({"type": "number", "description": d});
    let b = |d: &str| json!({"type": "boolean", "description": d});
    let arr = |d: &str| json!({"type": "array", "items": {"type": "number"}, "description": d});
    let sarr = |d: &str| json!({"type": "array", "items": {"type": "string"}, "description": d});
    let tool = |name: &str, desc: &str, props: Value, req: &[&str]| json!({"name": name, "description": desc, "inputSchema": {"type": "object", "properties": props, "required": req}});
    let mut v = vec![
        // ── App and project
        tool("get_status", "What the app is doing: workspace, status message, unsaved changes, project file, undo steps (animation and physics), ffmpeg (video export), sound output, and performance (view fps, GPU ms per frame, quality levels: view_quality as chosen, view_level / view_samples as drawn, same_as_render, CPU / GPU % and memory, the struggling note if any).", json!({}), &[]),
        tool("set_workspace", "Switch mode: animation (animate) | effects (look) | color | render | graph (node graph) | home (projects and help).", json!({"name": s("workspace")}), &["name"]),
        tool("new_project", "Start an empty project. Refuses when there are unsaved changes unless discard_unsaved=true.", json!({"discard_unsaved": b("throw away unsaved changes")}), &[]),
        tool("get_credits", "Credits list of every loaded model, stage, motion and song (text for a video description), plus the readme / terms files found next to each.", json!({}), &[]),
        // ── Scene objects and groups
        tool("list_objects", "Every object (model, stage, prop) with index, kind, group, visibility and physics; and the object groups.", json!({}), &[]),
        tool("set_object", "Change an object (by index or name): visible, casts_shadow (throws shadows; on by default), name (rename), physics (on/off), outline_width, group (group name; '' = no group); for props also position [x,y,z], rotation [x,y,z] degrees, scale, opacity, attach_to_model + attach_to_bone (or attach_to_model='' for the ground).",
            json!({"index": n("object index"), "name": s("object name"), "visible": b("shown"), "casts_shadow": b("throws shadows"), "rename": s("new name"), "physics": b("physics on"), "outline_width": n("0..3"), "group": s("group name or ''"), "position": arr("prop position"), "rotation": arr("prop rotation, degrees"), "scale": n("prop scale"), "opacity": n("0..1"), "attach_to_model": s("model name"), "attach_to_bone": s("bone name")}), &[]),
        tool("duplicate_object", "Duplicate an object (by index or name) with its motion.", json!({"index": n("object index"), "name": s("object name")}), &[]),
        tool("delete_object", "Remove an object (by index or name) from the project, with its keyframes. Needs confirm=true.", json!({"index": n("object index"), "name": s("object name"), "confirm": b("really delete")}), &["confirm"]),
        tool("object_group", "Object groups (like collections). action: create (name, parent) | rename (name, new_name) | show | hide | move (name, parent; '' = top level) | ungroup (keeps objects) | delete (with its objects, needs confirm=true).",
            json!({"action": s("create | rename | show | hide | move | ungroup | delete"), "name": s("group name"), "new_name": s("for rename"), "parent": s("parent group name, '' for top level"), "confirm": b("for delete")}), &["action", "name"]),
        // ── Audio and timeline
        tool("set_audio", "Song settings: volume (0..2, 1 = as recorded), muted, offset_frames (the song starts at this frame), play_with_frame (hear the song's slice when moving frames while stopped), remove=true to take the song out.",
            json!({"volume": n("0..2"), "muted": b("mute"), "offset_frames": n("start frame of the song"), "play_with_frame": b("Play WAV with frame"), "remove": b("remove the song")}), &[]),
        tool("set_timeline", "Timeline: play range start/end (frames), animation frame rate fps (24/30/60; VMD motions are 30), loop playback, follow (keep playhead in view), beat grid bpm (0 = off) and beat_offset (frame of a beat), snap (dragged keys snap to markers and beats).",
            json!({"start": n("first frame"), "end": n("last frame"), "fps": n("animation frames per second"), "loop": b("loop playback"), "follow": b("keep playhead in view"), "bpm": n("beats per minute, 0 = off"), "beat_offset": n("frame where a beat falls"), "snap": b("snap dragged keys")}), &[]),
        tool("view_aids", "Animation helpers in the 3D view: onion (see-through poses at the previous and next keys), motion_path (the selected bone's path over the play range, dots on keys), curves (timeline shows the selected bones' value curves instead of the dope sheet). Returns the current settings.",
            json!({"onion": b("onion skin on/off"), "motion_path": b("motion path on/off"), "curves": b("timeline Curves mode on/off")}), &[]),
        tool("markers", "Timeline markers (named frames, saved in the project). action: list | add (frame, name; frame defaults to the playhead) | rename (frame, name) | delete (frame) | clear (needs confirm=true).",
            json!({"action": s("list | add | rename | delete | clear"), "frame": n("marker frame"), "name": s("marker name"), "confirm": b("for clear")}), &["action"]),
        // ── Animation tools
        tool("select_bones", "Select bones on the selected model: names (list) and/or op all | none | invert | mirror | children | parent | group | keyed. add=true keeps the current selection. Returns the selection.",
            json!({"names": sarr("bone names"), "op": s("selection operation"), "add": b("add to the selection")}), &[]),
        tool("key_bones", "Register keys at the current frame for the selected bones and edited bones/morphs (like Enter). all_bones=true keys every posable bone.", json!({"all_bones": b("key every bone")}), &[]),
        tool("reset_bones", "Reset the selected bones' rotation and/or position (rotation/position true), or the whole pose (whole_pose=true). Unregistered until keyed, unless auto-key is on.",
            json!({"rotation": b("reset rotation"), "position": b("reset position"), "whole_pose": b("every bone")}), &[]),
        tool("transform_bones", "Multiply and offset the selected bones: scope pose (the current pose) | range (keys in the play range) | all (every key). position_multiply [x,y,z], rotation_multiply (scales the turn), position_add [x,y,z], rotation_add [x,y,z] degrees.",
            json!({"scope": s("pose | range | all"), "position_multiply": arr("[x,y,z]"), "rotation_multiply": n("factor"), "position_add": arr("[x,y,z]"), "rotation_add": arr("[x,y,z] degrees")}), &[]),
        tool("retime", "Timing: action insert (frames at the playhead) | delete (frames at the playhead) | stretch (play range by factor) | reverse (play range). selected_only = only the selected bones; include_camera also moves camera and light keys.",
            json!({"action": s("insert | delete | stretch | reverse"), "frames": n("for insert/delete"), "factor": n("for stretch"), "selected_only": b("selected bones only"), "include_camera": b("camera and light too")}), &["action"]),
        tool("pose_tools", "Pose helpers: action mirror (swap left/right) | copy (copy the pose) | paste | paste_mirrored | smooth (smooth the selected bones' keys) | delete_keys_here (selected bones' keys at the playhead) | auto_key_on | auto_key_off.",
            json!({"action": s("mirror | copy | paste | paste_mirrored | smooth | delete_keys_here | auto_key_on | auto_key_off")}), &["action"]),
        tool("key_camera_light", "Register a camera key and/or a light key at the current frame (camera/light true).", json!({"camera": b("key the camera"), "light": b("key the light")}), &[]),
        tool("redo", "Redo the last undone edit.", json!({}), &[]),
        tool("undo_history", "The undo history: every kept step with its name and frame, and which step is current. go_to=N undoes or redoes until N steps are applied (0 = before all of them).",
            json!({"go_to": n("number of steps to have applied")}), &[]),
        // ── Physics
        tool("get_physics", "Physics settings (gravity, time step, sub-steps, damping and spring multipliers, wind, stability; engine internals under settings.engine), per-model state (on, tweaked parts, blow-ups) and physics undo steps.", json!({}), &[]),
        tool("set_physics", "Change scene physics (live; undoable with physics_undo). Fields: enabled, mode (always: also while paused | while_playing: only while playing or moving the playhead, paused the parts keep their shape and follow the body | off; enabled=false is off, enabled=true keeps while_playing or else always), gravity, gravity_dir [x,y,z], time_step ('frame' or 60/120/240 for fixed 1/N s), substeps (only used with time_step 'frame'; a fixed step sets the step size itself), damping_multiplier, spring_multiplier, wind_strength, wind_dir (degrees), wind_gusts, air_drag, max_speed, big_move (snap|carry|off), big_move_distance, settle_steps, show_rigid_bodies, show_joints, show_physics_bones, defaults=true resets all.",
            json!({"settings": json!({"type": "object"})}), &["settings"]),
        tool("list_rigid_bodies", "Rigid bodies of the selected model (index, name, bone, mode, shape, size, mass, damping, bounce, friction, group, collides_with, changed).", json!({"filter": s("name contains")}), &[]),
        tool("list_joints", "Joints of the selected model (index, name, the two bodies, move/turn limits, springs, changed).", json!({"filter": s("name contains")}), &[]),
        tool("edit_rigid_body", "Edit a rigid body of the selected model (by index or name); saved with the project (Save as preset… in the Physics window puts tweaks in the library), never in the model file. Fields: mode (physics | physics_bone_position | follow_bone), mass, linear_damping, angular_damping, restitution, friction, group (1..16), collides_with [groups], no_collision_with [groups], size [x,y,z], shape (sphere|box|capsule). The simulation is rebuilt and stability-checked; a warning is returned if it looks unstable (undo with physics_undo).",
            json!({"index": n("body index"), "name": s("body name"), "mode": s("mode"), "mass": n("> 0"), "linear_damping": n("0..1"), "angular_damping": n("0..1"), "restitution": n("0..1"), "friction": n("0..2"), "group": n("1..16"), "collides_with": arr("group numbers 1..16"), "no_collision_with": arr("group numbers 1..16"), "size": arr("[x,y,z]"), "shape": s("sphere | box | capsule")}), &[]),
        tool("edit_joint", "Edit a joint of the selected model (by index or name): move_min/move_max [x,y,z], turn_min/turn_max [x,y,z] degrees, move_spring/turn_spring [x,y,z]. Equal min and max lock an axis; min > max frees it. Rebuilt and stability-checked like edit_rigid_body.",
            json!({"index": n("joint index"), "name": s("joint name"), "move_min": arr("[x,y,z]"), "move_max": arr("[x,y,z]"), "turn_min": arr("degrees"), "turn_max": arr("degrees"), "move_spring": arr("[x,y,z]"), "turn_spring": arr("[x,y,z]")}), &[]),
        tool("revert_physics", "Put the selected model's physics back to its own values: one part (body or joint name) or all=true.", json!({"body": s("rigid body name"), "joint": s("joint name"), "all": b("every part")}), &[]),
        tool("physics_undo", "Undo the last physics change (settings or parts).", json!({}), &[]),
        tool("physics_redo", "Redo a physics change.", json!({}), &[]),
        tool("reset_physics", "Put every hair, skirt and prop part back on its bone at the current frame (reset to the animation pose).", json!({}), &[]),
        // ── Physics research (deterministic tests, engine internals, contacts, traces)
        tool("physics_settle_test", "Does cloth come to rest? Runs a model's physics privately (the live simulation is untouched): posed at `frame`, put back on its bones and settled as after reset_physics, then `seconds` of fixed steps at step_hz (default: the scene's fixed step, else 60) with the frame held, as while paused. No real-time clock: the same input always gives the same numbers. Returns the total kinetic energy of the simulated parts (at the end, and averaged over the last 2 s), contact penetration over the last 2 s (deepest overlap of any touching pair at any step, and the sum over all pairs averaged per step: \"calm\" and \"not clipping\" in one test) and, per part (rigid body name), its RMS movement and max speed over the last 2 s, worst first.",
            json!({"model": s("model name (or index as a number); default the selected model"), "frame": n("frame to hold"), "seconds": n("simulated seconds (default 10)"), "step_hz": n("steps per second (20..960)"), "limit": n("parts listed (default 30)")}), &["frame"]),
        tool("set_physics_engine", "Change physics engine (Rapier) internals live; undoable with physics_undo, shown by get_physics under settings.engine, saved with the project. settings fields: num_solver_iterations, num_internal_pgs_iterations, num_internal_stabilization_iterations, contact_softness {natural_frequency, damping_ratio}, joint_softness {natural_frequency, damping_ratio}, length_unit, contact_skin, min_box_thickness, normalized_prediction_distance, normalized_allowed_linear_error, normalized_max_corrective_velocity, warmstart_coefficient (0..1), ccd (true/false); locked-joint research: weld_locked_joints ('all' = default, parts on fully locked joints become one engine body | 'none' = every locked joint stays an engine joint | 'no_body_contact' = weld only where neither part can touch a part that follows a bone, not counting parts it is joined to directly; changing it rebuilds the simulation), locked_joint_softness ('none' = default | {natural_frequency, damping_ratio}: softness of the fully locked engine joints only, the joint_softness above still applies to the others), locked_joint_softness_scope ('locked' = default | 'all' joints), locked_extra_iterations (0..32, default 0: extra solver passes for parts on fully locked joints), hold_joint_distance (default 0.3: how far a chain part may drift from its joint before it is put back; get_physics models[].engine_build tells how many joints the locked softness reaches); Bullet-like experiments (app preferences, not saved in the project, off by default): bullet_additional_damping, bullet_friction_combine, bullet_springs (true/false), bullet_spring_motor_damping (research: the motor damping used for Bullet-like springs, default 1e6 = hard); defaults=true puts them all back.",
            json!({"settings": json!({"type": "object"})}), &["settings"]),
        tool("physics_contacts", "Pairs of a model's physics parts touching right now in the live simulation: body A, body B, deepest penetration (model units) and the normal impulse of the last step, strongest first. Shows which pair keeps pushing.",
            json!({"model": s("model name (or index as a number); default the selected model"), "filter": s("only pairs where a body name contains this"), "limit": n("pairs listed (default 50)")}), &[]),
        tool("physics_dance_test", "How does physics behave while the dance plays? Plays a model's motion privately (the live simulation, pose, playhead and undo history are untouched): physics is reset at `from - preroll`, then fixed steps at step_hz (default: the scene's fixed step, else 60) advance the animation frame with time, as in live playback (same motion, IK, morphs and modifiers), up to the end of frame `to` (at most 1800 frames per call). Only `from`..`to` is measured; the preroll lets hair and cloth get moving first. No real-time clock: the same input gives the same numbers (apart from step_ms_* and run_seconds). Returns: summary (deepest penetration and its frame, all overlaps summed per step on average, kinetic energy average and peak with its frame, widest turn of a part and flips, and over the measured range only: blowups (whole-model resets), snaps (resets after a big move), flip_events, hold_corrections (times a chain part had drifted ≥ 0.3 from its joint and was put back); step time); parts_worst_jitter — per simulated part, jitter = RMS of its place (relative to its nearest bone moved by the motion, e.g. the skirt to the lower body, hair to the head, so the dance itself doesn't count) minus its ~0.1 s centred moving average, i.e. fast shaking on top of the smooth swing; jitter_hz = how often that shake turns per second; swing = RMS distance of that same relative place from its average over the range (how widely it moves, smooth or not); max_speed; peak_frame; hold_corrections; parts_held — parts the joint hold had to put back, most first; pairs_worst — touching pairs by strongest push (normal impulse) with its frame, deepest penetration with its frame and how many frames they touched (who keeps pushing whom); per_frame (unless per_frame=false) — a columns header and one row per animation frame.",
            json!({"model": s("model name (or index as a number); default the selected model"), "from": n("first animation frame measured"), "to": n("last animation frame measured (inclusive; to - from at most 1800)"), "preroll": n("animation frames played before `from`, not measured (default 60; never before frame 0)"), "step_hz": n("physics steps per second (20..960)"), "bodies": s("only list parts whose name contains this text"), "limit": n("rows in each worst list (default 30)"), "per_frame": b("include one row per animation frame (default true)")}), &["from", "to"]),
        tool("physics_trace", "Position and velocity of chosen physics parts at every step, with each part's RMS movement, drift (slow creep) and main swing frequency (Hz). Without `frame` the live simulation continues at the current frame for `steps` fixed steps; with `frame` a private, repeatable run starts from a physics reset there (after `warmup` seconds).",
            json!({"model": s("model name (or index as a number); default the selected model"), "bodies": json!({"type": "array", "items": {}, "description": "rigid body names or indices"}), "steps": n("steps to record (default 120, up to 2400)"), "step_hz": n("steps per second (20..960)"), "frame": n("start a private run at this frame"), "warmup": n("seconds simulated before recording (private run)")}), &["bodies"]),
        // ── View
        tool("set_view", "Turn the view like MMD's View panel. view: front | back | top | bottom (or btm) | left | right (the model's own left/right) | camera (the animation camera at the playhead). It turns the one camera the animation uses, keeps its target, distance and perspective, and never changes camera keys. track (while a model is selected the view follows the camera keys), follow_model (the view's centre follows the selected model's master bone), follow_bone (follows the bone selected last): view settings, not saved in the project.",
            json!({"view": s("front | back | top | bottom | btm | left | right | camera"), "track": b("follow the camera keys while a model is selected"), "follow_model": b("centre on the model's master bone"), "follow_bone": b("centre on the selected bone")}), &[]),
        // ── Render
        tool("get_render_settings", "Current render settings (size, video frame rate vs animation frame rate, range, format, quality, song, path) and whether ffmpeg is available.", json!({}), &[]),
        tool("set_render_settings", "Change render settings without starting: width, height, fps (video frame rate; the animation keeps its own rate), start, end, format (mp4|webm|mov|png), quality (12..32, lower = better; Best 14, High 18, Balanced 23, Small 28), include_audio, msaa, open_when_done, path, picture_quality (low|medium|high|ultra: the render's picture level), view_quality (low|medium|high|same as render: the view's, kept in the preferences; same as render draws the render's own picture, size, level and samples; ultra gives same as render), render_samples / view_samples (refinement samples, 0 = the level's).",
            json!({"width": n("px"), "height": n("px"), "fps": n("video fps"), "start": n("frame"), "end": n("frame"), "format": s("mp4 | webm | mov | png"), "quality": n("12..32"), "include_audio": b("song"), "msaa": b("smooth edges"), "open_when_done": b("open folder"), "path": s("output file or folder"), "picture_quality": s("low | medium | high | ultra"), "view_quality": s("low | medium | high | same as render"), "render_samples": n("0..4096"), "view_samples": n("0..4096")}), &[]),
        tool("cancel_render", "Stop the running render.", json!({}), &[]),
    ];
    if test_tools() {
        v.push(tool("test_input", "For automated checks: queue mouse and key input as if the user did it, counted in app updates from the next one. Script: \"0 down X Y; 5 move X Y; 300 up X Y (rdown / rup: right button; \"clear\" empties the queue and lets go of held buttons and keys); 0 click X Y; 0 key ctrl+z; 0 scroll X Y DY\" (points from the window's top left).", json!({"script": s("the input script")}), &["script"]));
    }
    v
}

impl App {
    fn obj_index(&self, a: &Value) -> Result<usize, String> {
        if let Some(i) = a.get("index").and_then(|v| v.as_u64()) {
            let i = i as usize;
            return if i < self.scene.models.len() { Ok(i) } else { Err("index out of range".into()) };
        }
        if let Some(nm) = a.get("name").and_then(|v| v.as_str()) {
            return self.scene.models.iter().position(|m| m.name() == nm).or_else(|| self.scene.models.iter().position(|m| m.name().contains(nm))).ok_or(format!("no object named {nm}"));
        }
        self.scene.selected.filter(|&i| i < self.scene.models.len()).ok_or("give index or name (no object selected)".into())
    }

    fn group_by_name(&self, name: &str) -> Option<u64> {
        self.scene.groups.iter().find(|g| g.name == name).or_else(|| self.scene.groups.iter().find(|g| g.name.eq_ignore_ascii_case(name))).map(|g| g.id)
    }

    /// The model a physics research tool works on: `model` (name, or index as a number), or the
    /// selected model.
    fn lab_model(&self, a: &Value) -> Result<usize, String> {
        match a.get("model") {
            Some(Value::Number(n)) => {
                let i = n.as_u64().unwrap_or(u64::MAX) as usize;
                if i < self.scene.models.len() { Ok(i) } else { Err("model index out of range".into()) }
            }
            Some(Value::String(nm)) => self.scene.models.iter().position(|m| m.name() == nm).or_else(|| self.scene.models.iter().position(|m| m.name().contains(nm.as_str()))).ok_or(format!("no model named {nm}")),
            _ => self.sel_model(),
        }
    }

    /// Steps per second for a research run: `step_hz`, else the scene's fixed step, else 60.
    fn phys_hz(&self, a: &Value) -> f32 {
        let f = self.scene.physics_cfg.fixed_step;
        a.get("step_hz").and_then(|v| v.as_f64()).map(|v| v as f32).unwrap_or(if f > 0.0 { 1.0 / f } else { 60.0 }).clamp(20.0, 960.0)
    }

    fn sel_model(&self) -> Result<usize, String> {
        self.anim_model().ok_or_else(|| "Select a model first (select_model)".to_string())
    }

    /// The status line as an AI tool's answer.
    fn said(&self) -> Result<Value, String> {
        if self.status_err { Err(self.status.clone()) } else { Ok(json!(self.status)) }
    }

    pub fn tool_more(&mut self, name: &str, a: &Value) -> Option<Result<Value, String>> {
        let s = |k: &str| a.get(k).and_then(|v| v.as_str()).map(str::to_string);
        let n = |k: &str| a.get(k).and_then(|v| v.as_f64()).map(|v| v as f32);
        let ob = |k: &str| a.get(k).and_then(|v| v.as_bool());
        let b = |k: &str| ob(k).unwrap_or(false);
        Some(match name {
            "test_input" if !test_tools() => Err("test_input is for automated checks: start the app with --test-tools".into()),
            "test_input" => match s("script") {
                None => Err("script is required".into()),
                Some(script) if script.trim() == "clear" => {
                    // a button still held from the script is let go too
                    let at = self.frame_count + 1;
                    self.test_input.clear();
                    let up = crate::app::test_releases(std::mem::take(&mut self.test_held));
                    let n = up.len();
                    self.test_input.extend(up.into_iter().map(|e| (at, e)));
                    Ok(json!(format!("input queue cleared, {n} held button(s) or key(s) released")))
                }
                Some(script) => crate::app::parse_test_input(&script).map(|ev| {
                    let at = self.frame_count + 1;
                    let n = ev.len();
                    self.test_input.extend(ev.into_iter().map(|(f, e)| (f + at, e)));
                    json!(format!("{n} input events queued from update {at}"))
                }),
            },
            "get_status" => Ok(json!({
                "workspace": if self.home { "home".to_string() } else { format!("{:?}", self.ws).to_lowercase() },
                "status": self.status, "status_is_error": self.status_err,
                "unsaved_changes": self.dirty,
                "project": self.project_path.as_ref().map(|p| p.display().to_string()),
                "animation_undo_steps": self.undo.len(), "animation_redo_steps": self.redo.len(),
                "physics_undo_steps": self.undo.len(), "physics_redo_steps": self.redo.len(),
                "physics_warning": self.phys_warning.as_ref().map(|w| w.1.clone()),
                "ffmpeg": crate::export::ffmpeg_path().map(|p| p.display().to_string()),
                "sound_output": self.audio.backend,
                "auto_key": self.auto_key,
                "selected_bones": self.anim_model().map(|mi| self.selected_bones().iter().map(|&b| self.scene.models[mi].data.bones[b].name.clone()).collect::<Vec<_>>()).unwrap_or_default(),
                "camera_selected": self.sel_camera,
                "performance": {
                    "view_fps": self.fps,
                    "pictures_per_update": self.perf_pics,
                    "cpu_ms_per_update": self.perf_cpu_ms,
                    // how far the bones moved on screen at the last update (still below 0.25 px)
                    "bones_moved_px": self.refine.moved.0.min(1e6),
                    "bones_moved_units": self.refine.moved.1.min(1e6),
                    "refining": self.refine.progress().map(|(d, n)| format!("{d}/{n}")),
                    "gpu_ms_per_frame": self.renderer.as_ref().and_then(|r| r.timer.ms(crate::render::timing::Part::Frame)),
                    "render_gpu_ms_per_frame": self.renderer.as_ref().and_then(|r| r.render_timer.ms(crate::render::timing::Part::Frame)),
                    "view_quality": self.prefs.view_quality.label(),
                    // what the view really draws (Same as Render, and always on the Render page: the render's)
                    "view_level": self.view_level().0.label(),
                    "view_samples": self.view_level().1,
                    "same_as_render": self.same_as_render(),
                    "same_as_render_shown_percent": (self.same_as_render() && self.sar_shown < 1.0).then(|| (self.sar_shown * 100.0).round()),
                    "render_quality": self.render_settings.render_quality.label(),
                    "cpu_percent": self.sysmon.now.cpu,
                    "gpu_busy_percent": self.sysmon.now.gpu_busy,
                    "ram_app_bytes": self.sysmon.now.ram_app,
                    "vram_app_bytes": self.sysmon.now.vram_app,
                    "note": self.struggle.note(),
                    "gpu_ms_parts": self.renderer.as_ref().map(|r| {
                        use crate::render::timing::Part;
                        let mut m = serde_json::Map::new();
                        for (k, p) in [("shadows", Part::Shadows), ("reflection", Part::Reflection)] {
                            if let Some(t) = r.timer.ms(p) {
                                m.insert(k.into(), json!(t));
                            }
                        }
                        for n in &self.graph.nodes {
                            if let Some(t) = r.timer.ms(Part::Node(n.id)) {
                                m.insert(format!("{} #{}", n.kind.info().title, n.id), json!(t));
                            }
                        }
                        m
                    }),
                    "view_size": self.renderer.as_ref().and_then(|r| r.shown_size(0)),
                    "refine_done": self.refine.done,
                    "refine_target": self.refine.target,
                },
            })),
            "set_workspace" => {
                let w = s("name").unwrap_or_default().to_lowercase();
                if w == "home" {
                    self.home = true;
                    return Some(Ok(json!("home")));
                }
                let ws = match w.as_str() {
                    x if x.starts_with("ani") => Workspace::Animation,
                    x if x.starts_with("eff") || x.starts_with("look") => Workspace::Effects,
                    x if x.starts_with("col") => Workspace::Color,
                    x if x.starts_with("ren") => Workspace::Render,
                    x if x.starts_with("gra") => Workspace::Graph,
                    _ => return Some(Err("workspace must be animation (animate), effects (look), color, render, graph or home".into())),
                };
                self.go_mode(ws);
                Ok(json!(format!("workspace: {w}")))
            }
            "new_project" => {
                if self.rendering() {
                    return Some(Err(crate::ui::home::WAIT_FOR_RENDER.into()));
                }
                self.refresh_dirty(true);
                if self.dirty && !b("discard_unsaved") {
                    return Some(Err("there are unsaved changes: save_project first, or pass discard_unsaved=true".into()));
                }
                self.new_project();
                Ok(json!("new empty project"))
            }
            "get_credits" => {
                let mut files = Vec::new();
                for m in &self.scene.models {
                    if let Some(p) = &m.data.path {
                        files.push(json!({"file": p.display().to_string(), "readmes": crate::ui::credits::credit_files(p).iter().map(|f| f.display().to_string()).collect::<Vec<_>>()}));
                    }
                }
                for p in &self.scene.sources {
                    files.push(json!({"file": p.display().to_string(), "readmes": crate::ui::credits::credit_files(p).iter().map(|f| f.display().to_string()).collect::<Vec<_>>()}));
                }
                Ok(json!({"credits_text": self.credits_text(), "files": files}))
            }
            "list_objects" => {
                let objs: Vec<Value> = self
                    .scene
                    .models
                    .iter()
                    .enumerate()
                    .map(|(i, m)| {
                        let character = !m.data.rigid_bodies.is_empty() || m.data.bone_index("上半身").is_some() || m.data.bone_index("頭").is_some();
                        let (lo, hi) = m.data.bounds();
                        let small = (hi - lo).max_element() < 25.0;
                        json!({
                            "index": i, "name": m.name(), "file_name": m.orig_name,
                            "kind": if m.is_accessory() || (!character && small) { "prop" } else if character { "model" } else { "stage" },
                            "outline_width": m.edge_width,
                            "placement": {"position": m.acc_pos.to_array(), "rotation_deg": m.acc_rot.to_array(), "scale": m.acc_scale, "opacity": m.acc_opacity,
                                "attached_to": m.attach.and_then(|(pid, bi)| self.scene.model_by_id(pid).map(|pi| json!({"model": self.scene.models[pi].name(), "bone": self.scene.models[pi].data.bones.get(bi).map(|b| b.name.clone())})))},
                            "group": m.group.and_then(|g| self.scene.group_index(g)).map(|g| self.scene.groups[g].name.clone()),
                            "visible": m.visible, "shown": m.shown(), "physics": m.physics_enabled,
                            "file": m.data.path.as_ref().map(|p| p.display().to_string()),
                            "keys": m.motion.key_count(), "selected": self.scene.selected == Some(i),
                        })
                    })
                    .collect();
                let groups: Vec<Value> = self
                    .scene
                    .groups
                    .iter()
                    .map(|g| json!({"name": g.name, "parent": g.parent.and_then(|p| self.scene.group_index(p)).map(|p| self.scene.groups[p].name.clone()), "visible": g.visible, "objects": self.scene.group_object_count(g.id)}))
                    .collect();
                Ok(json!({"objects": objs, "groups": groups}))
            }
            "set_object" => (|| {
                let i = self.obj_index(a)?;
                let group = match s("group") {
                    Some(g) if g.is_empty() => Some(None),
                    Some(g) => Some(Some(self.group_by_name(&g).ok_or(format!("no group named {g}"))?)),
                    None => None,
                };
                let attach = match s("attach_to_model") {
                    Some(mn) if mn.is_empty() => Some(None),
                    Some(mn) => {
                        let pi = self.scene.models.iter().position(|m| m.name() == mn || m.name().contains(&mn)).ok_or(format!("no model named {mn}"))?;
                        let bn = s("attach_to_bone").ok_or("attach_to_bone is needed with attach_to_model")?;
                        let bi = self.scene.models[pi].data.bone_index(&bn).ok_or(format!("no bone {bn}"))?;
                        Some(Some((self.scene.models[pi].id, bi)))
                    }
                    None => None,
                };
                // before anything in the call is changed: a refused call changes nothing
                if let Some(at) = attach {
                    self.scene.attach_check(i, at)?;
                }
                if let Some(v) = ob("casts_shadow") {
                    let id = self.scene.models[i].id;
                    self.set_casts_shadow(id, v);
                }
                let m = &mut self.scene.models[i];
                if let Some(v) = ob("visible") {
                    m.visible = v;
                }
                if let Some(v) = ob("physics") {
                    m.physics_enabled = v;
                }
                if let Some(v) = n("outline_width") {
                    m.edge_width = v.clamp(0.0, 3.0);
                }
                if let Some(r) = s("rename").filter(|r| !r.trim().is_empty()) {
                    std::sync::Arc::make_mut(&mut m.data).name = r;
                }
                if let Some(p) = a.get("position").and_then(v3) {
                    m.acc_pos = p;
                }
                if let Some(r) = a.get("rotation").and_then(v3) {
                    m.acc_rot = r;
                }
                if let Some(v) = n("scale") {
                    m.acc_scale = v.max(0.001);
                }
                if let Some(v) = n("opacity") {
                    m.acc_opacity = v.clamp(0.0, 1.0);
                }
                if let Some(at) = attach {
                    m.set_attach(at);
                }
                if let Some(g) = group {
                    m.group = g;
                }
                let name = m.name().to_string();
                self.scene.sync_groups();
                Ok(json!(format!("updated {name}")))
            })(),
            "duplicate_object" => (|| {
                let i = self.obj_index(a)?;
                let (data, motion, attach, pos, rot, scale, group, shadows) = {
                    let m = &self.scene.models[i];
                    ((*m.data).clone(), m.motion.clone(), (m.attach, m.attach_tracks.clone(), m.prop_keys.clone()), m.acc_pos, m.acc_rot, m.acc_scale, m.group, (m.casts_shadow, m.parts.clone()))
                };
                let mut data = data;
                data.name = format!("{} copy", data.name);
                let name = data.name.clone();
                let ni = self.scene.add_model(data);
                let m = &mut self.scene.models[ni];
                m.motion = motion;
                (m.casts_shadow, m.parts) = shadows;
                (m.attach, m.attach_tracks, m.prop_keys) = attach;
                m.acc_pos = pos + glam::Vec3::new(5.0, 0.0, 0.0);
                m.acc_rot = rot;
                m.acc_scale = scale;
                m.group = group;
                self.scene.sync_groups();
                Ok(json!({"created": name, "index": ni}))
            })(),
            "delete_object" => (|| {
                if !b("confirm") {
                    return Err("pass confirm=true to delete".into());
                }
                let i = self.obj_index(a)?;
                let name = self.scene.models[i].name().to_string();
                self.scene.remove_model(i);
                self.sel_bone = None;
                self.reset_material_view();
                Ok(json!(format!("removed {name}")))
            })(),
            "object_group" => (|| {
                let act = s("action").unwrap_or_default();
                let gname = s("name").unwrap_or_default();
                let parent = match s("parent") {
                    Some(p) if p.is_empty() => None,
                    Some(p) => Some(self.group_by_name(&p).ok_or(format!("no group named {p}"))?),
                    None => None,
                };
                if act == "create" {
                    let id = self.scene.new_group(&gname, parent);
                    return Ok(json!(format!("created group {gname} ({id})")));
                }
                let g = self.group_by_name(&gname).ok_or(format!("no group named {gname}"))?;
                let gi = self.scene.group_index(g).unwrap();
                match act.as_str() {
                    "rename" => self.scene.groups[gi].name = s("new_name").ok_or("new_name is required")?,
                    "show" => self.scene.groups[gi].visible = true,
                    "hide" => self.scene.groups[gi].visible = false,
                    "move" => {
                        if !self.scene.move_group(g, parent) {
                            return Err("a group can't go inside itself".into());
                        }
                    }
                    "ungroup" => self.scene.delete_group(g, true),
                    "delete" => {
                        if !b("confirm") {
                            return Err("pass confirm=true to delete the group and its objects".into());
                        }
                        self.scene.delete_group(g, false);
                    }
                    _ => return Err("action must be create, rename, show, hide, move, ungroup or delete".into()),
                }
                self.scene.sync_groups();
                Ok(json!(format!("{act}: {gname}")))
            })(),
            "set_audio" => (|| {
                if b("remove") {
                    self.audio.stop();
                    self.scene.audio = None;
                    return Ok(json!("song removed"));
                }
                if let Some(v) = ob("play_with_frame") {
                    self.scene.audio_scrub = v;
                }
                let t = self.scene.audio.as_mut().ok_or("no song loaded (load a .wav with load_file)")?;
                if let Some(v) = n("volume") {
                    t.volume = v.clamp(0.0, 2.0);
                }
                if let Some(v) = ob("muted") {
                    t.muted = v;
                }
                if let Some(v) = n("offset_frames") {
                    t.offset_frames = v.round() as i32;
                }
                Ok(json!({"volume": t.volume, "muted": t.muted, "offset_frames": t.offset_frames, "play_with_frame": self.scene.audio_scrub}))
            })(),
            "set_timeline" => {
                if let Some(v) = n("start") {
                    self.scene.play_start = (v.max(0.0) as u32).min(MAX_FRAME);
                }
                if let Some(v) = n("end") {
                    self.scene.play_end = (v.max(0.0) as u32).min(MAX_FRAME).max(self.scene.play_start);
                }
                if let Some(v) = n("fps") {
                    self.scene.fps = v.clamp(1.0, 240.0);
                }
                if let Some(v) = ob("loop") {
                    self.scene.loop_play = v;
                }
                if let Some(v) = ob("follow") {
                    self.tl.follow = v;
                }
                if n("bpm").is_some() || n("beat_offset").is_some() {
                    self.checkpoint();
                }
                if let Some(v) = n("bpm").filter(|v| v.is_finite()) {
                    self.scene.bpm = v.clamp(0.0, 400.0);
                }
                if let Some(v) = n("beat_offset").filter(|v| v.is_finite()) {
                    self.scene.beat_offset = v.clamp(-100_000.0, 100_000.0);
                }
                if let Some(v) = ob("snap") {
                    self.tl.snap = v;
                }
                Ok(json!({"start": self.scene.play_start, "end": self.scene.play_end, "fps": self.scene.fps, "loop": self.scene.loop_play, "bpm": self.scene.bpm, "beat_offset": self.scene.beat_offset, "snap": self.tl.snap}))
            }
            "view_aids" => {
                if let Some(v) = ob("onion") {
                    self.onion = v;
                    self.onion_cache = None;
                }
                if let Some(v) = ob("motion_path") {
                    self.motion_path = v;
                    self.path_cache = None;
                }
                if let Some(v) = ob("curves") {
                    self.tl.curves = v;
                    self.tl.curve_drag = None;
                    self.tl.curve_frozen = None;
                }
                Ok(json!({"onion": self.onion, "motion_path": self.motion_path, "curves": self.tl.curves}))
            }
            "markers" => (|| {
                let act = s("action").unwrap_or_default();
                let at = crate::commands::whole(a, "frame", 0..=MAX_FRAME)?;
                let find = |me: &Self, f: Option<u32>| -> Result<usize, String> {
                    let f = f.ok_or("give the marker's frame")?;
                    me.scene.markers.iter().position(|m| m.frame == f).ok_or_else(|| format!("no marker at frame {f}"))
                };
                match act.as_str() {
                    "list" => {}
                    "add" => {
                        let f = at.unwrap_or(self.scene.frame.round().max(0.0) as u32);
                        if self.scene.markers.iter().any(|m| m.frame == f) {
                            return Err(format!("there is already a marker at frame {f} (use rename)"));
                        }
                        self.checkpoint();
                        let name = s("name").filter(|x| !x.trim().is_empty()).unwrap_or_else(|| format!("Marker {}", self.scene.markers.len() + 1));
                        let i = self.scene.markers.partition_point(|m| m.frame < f);
                        self.scene.markers.insert(i, crate::scene::Marker { frame: f, name });
                    }
                    "rename" => {
                        let i = find(self, at)?;
                        let name = s("name").filter(|x| !x.trim().is_empty()).ok_or("give the new name")?;
                        self.checkpoint();
                        self.scene.markers[i].name = name.trim().to_string();
                    }
                    "delete" => {
                        let i = find(self, at)?;
                        self.checkpoint();
                        self.scene.markers.remove(i);
                    }
                    "clear" => {
                        if !b("confirm") {
                            return Err("pass confirm=true to delete every marker".into());
                        }
                        self.checkpoint();
                        self.scene.markers.clear();
                    }
                    _ => return Err("action must be list, add, rename, delete or clear".into()),
                }
                Ok(json!(self.scene.markers.iter().map(|m| json!({"frame": m.frame, "name": m.name})).collect::<Vec<_>>()))
            })(),
            "select_bones" => (|| {
                let mi = self.sel_model()?;
                let has_names = a.get("names").and_then(|v| v.as_array()).map(|l| !l.is_empty()).unwrap_or(false);
                // With names: those bones (plus the current selection when add=true).
                // Without names: the operation works on the current selection.
                let mut set: std::collections::BTreeSet<usize> = if b("add") || !has_names { self.selected_bones().into_iter().collect() } else { Default::default() };
                let mut missing = Vec::new();
                if let Some(list) = a.get("names").and_then(|v| v.as_array()) {
                    for nm in list.iter().filter_map(|v| v.as_str()) {
                        match self.scene.models[mi].data.bone_index(nm) {
                            Some(i) => {
                                set.insert(i);
                            }
                            None => missing.push(nm.to_string()),
                        }
                    }
                }
                let id = self.scene.models[mi].id;
                let active = set.iter().next().copied();
                self.sel_bones = (id, set);
                self.sel_bone = active;
                self.sel_camera = false;
                if let Some(op) = s("op") {
                    let op = match op.as_str() {
                        "all" => SelOp::All,
                        "none" => SelOp::None,
                        "invert" => SelOp::Invert,
                        "mirror" => SelOp::Mirror,
                        "children" => SelOp::Children,
                        "parent" => SelOp::Parent,
                        "group" => SelOp::Group,
                        "keyed" => SelOp::Keyed,
                        _ => return Err("op must be all, none, invert, mirror, children, parent, group or keyed".into()),
                    };
                    self.select_op(op);
                }
                let names: Vec<String> = self.selected_bones().iter().map(|&b| self.scene.models[mi].data.bones[b].name.clone()).collect();
                Ok(json!({"selected": names, "not_found": missing}))
            })(),
            "key_bones" => (|| {
                if b("all_bones") {
                    self.sel_model()?;
                    self.key_all_bones();
                } else {
                    // the camera and a prop are keyed here too
                    if !self.sel_camera && self.scene.selected.is_none() {
                        self.sel_model()?;
                    }
                    self.register_selected();
                }
                self.said()
            })(),
            "reset_bones" => {
                if let Err(e) = self.sel_model() {
                    return Some(Err(e));
                }
                if b("whole_pose") {
                    self.reset_pose(false);
                    Ok(json!("whole pose reset (press key_bones to key it)"))
                } else {
                    let (p, r) = (b("position"), b("rotation"));
                    if !p && !r {
                        return Some(Err("say rotation=true and/or position=true (or whole_pose=true)".into()));
                    }
                    self.reset_selected(p, r);
                    Ok(json!(self.status.clone()))
                }
            }
            "transform_bones" => {
                if let Err(e) = self.sel_model() {
                    return Some(Err(e));
                }
                let mut t = crate::ui::animtools::ToolParams::default();
                t.scope = match s("scope").as_deref() {
                    Some("range") => Scope::Range,
                    Some("all") => Scope::All,
                    _ => Scope::Pose,
                };
                if let Some(v) = a.get("position_multiply").and_then(v3) {
                    t.pos_mul = v;
                }
                if let Some(v) = n("rotation_multiply") {
                    t.rot_mul = v;
                }
                if let Some(v) = a.get("position_add").and_then(v3) {
                    t.pos_add = v;
                }
                if let Some(v) = a.get("rotation_add").and_then(v3) {
                    t.rot_add = v;
                }
                let keep = std::mem::replace(&mut self.tool, t);
                self.transform_selected();
                let msg = (self.status.clone(), self.status_err);
                self.tool = keep;
                if msg.1 {
                    Err(msg.0)
                } else {
                    Ok(json!(msg.0))
                }
            }
            "retime" => (|| {
                self.sel_model()?;
                // 1 to 10 000 frames, like the box in Tools: f + nfr can't run over
                let nfr = crate::commands::whole(a, "frames", 1..=10_000)?.unwrap_or(10);
                let ph = self.scene.frame.round() as u32;
                let (a0, b0) = (self.scene.play_start, self.scene.play_end);
                let keep = (self.tool.only_selected, self.tool.with_camera);
                self.tool.only_selected = b("selected_only");
                self.tool.with_camera = b("include_camera");
                let r = match s("action").as_deref() {
                    Some("insert") => {
                        self.retime(&format!("Inserted {nfr} frames at {ph}"), move |f| Some(if f >= ph { f + nfr } else { f }));
                        Ok(())
                    }
                    Some("delete") => {
                        self.retime(&format!("Deleted {nfr} frames at {ph}"), move |f| if f < ph { Some(f) } else if f < ph + nfr { None } else { Some(f - nfr) });
                        Ok(())
                    }
                    Some("stretch") => {
                        let k = n("factor").unwrap_or(1.0).clamp(0.05, 20.0);
                        let shift = ((b0.saturating_sub(a0)) as f32 * (k - 1.0)).round() as i64;
                        self.retime(&format!("Stretched {a0}–{b0} ×{k}"), move |f| {
                            let nf = if f < a0 { f as i64 } else if f <= b0 { a0 as i64 + ((f - a0) as f32 * k).round() as i64 } else { f as i64 + shift };
                            Some(nf.max(0) as u32)
                        });
                        Ok(())
                    }
                    Some("reverse") => {
                        self.reverse_frames(a0, b0, &format!("Reversed {a0}–{b0}"));
                        Ok(())
                    }
                    _ => Err("action must be insert, delete, stretch or reverse".to_string()),
                };
                self.tool.only_selected = keep.0;
                self.tool.with_camera = keep.1;
                r.and_then(|_| self.said())
            })(),
            // pasting copied camera keys and switching Auto key need no model
            "pose_tools" if self.sel_model().is_err() && !(s("action").as_deref() == Some("paste") && !self.key_clip.is_empty()) && !s("action").is_some_and(|x| x.starts_with("auto_key")) => self.sel_model().map(Value::from),
            "pose_tools" => match s("action").as_deref() {
                Some("mirror") => {
                    self.mirror_current_pose();
                    Ok(json!(self.status.clone()))
                }
                Some("copy") => {
                    self.sel_keys.clear();
                    self.copy_keys_or_pose();
                    Ok(json!(self.status.clone()))
                }
                Some("paste") => {
                    self.paste_keys_or_pose(false);
                    Ok(json!(self.status.clone()))
                }
                Some("paste_mirrored") => {
                    self.paste_keys_or_pose(true);
                    Ok(json!(self.status.clone()))
                }
                Some("smooth") => (|| {
                    let mi = self.sel_model()?;
                    self.checkpoint();
                    let names: Vec<String> = self.selected_bones().iter().map(|&b| self.scene.models[mi].data.bones[b].name.clone()).collect();
                    for nm in &names {
                        if let Some(v) = self.scene.models[mi].motion.bones.get_mut(nm) {
                            crate::tools::smooth_track(v, 0.8);
                        }
                    }
                    Ok(json!(format!("smoothed {} bone(s)", names.len())))
                })(),
                Some("delete_keys_here") => {
                    self.delete_selected_bone_keys();
                    Ok(json!(self.status.clone()))
                }
                Some("auto_key_on") => {
                    self.auto_key = true;
                    Ok(json!("auto key on"))
                }
                Some("auto_key_off") => {
                    self.auto_key = false;
                    Ok(json!("auto key off"))
                }
                _ => Err("unknown action".into()),
            },
            "key_camera_light" => {
                let (c, l) = (b("camera"), b("light"));
                if !c && !l {
                    return Some(Err("say camera=true and/or light=true".into()));
                }
                if c {
                    self.key_camera();
                }
                if l {
                    self.key_light();
                }
                Ok(json!(format!("keyed {}{}{} at frame {}", if c { "camera" } else { "" }, if c && l { " and " } else { "" }, if l { "light" } else { "" }, self.scene.frame.round())))
            }
            "undo_history" => {
                if let Some(t) = n("go_to") {
                    let t = t.max(0.0).round() as usize;
                    while self.undo.len() > t {
                        self.do_undo();
                    }
                    while self.undo.len() < t && !self.redo.is_empty() {
                        self.do_redo();
                    }
                }
                let name = |l: &str, f: u32| if l.is_empty() { format!("Edit at frame {f}") } else { l.to_string() };
                let mut steps: Vec<Value> = self.undo.iter().enumerate().map(|(i, s)| json!({"step": i + 1, "name": name(&s.label, s.frame), "undone": false})).collect();
                let nu = self.undo.len();
                steps.extend(self.redo.iter().rev().enumerate().map(|(j, s)| json!({"step": nu + j + 1, "name": name(&s.label, s.frame), "undone": true})));
                Ok(json!({"current": nu, "steps": steps}))
            }
            "redo" => {
                self.do_redo();
                Ok(json!("redone"))
            }
            "get_physics" => Ok(json!({
                "enabled": self.scene.stage.physics,
                "mode": self.scene.stage.physics_mode().key(),
                "settings": self.scene.physics_cfg,
                "bullet_experiments": self.prefs.physics_bullet,
                "substeps": self.scene.stage.physics_substeps,
                "models": self.scene.models.iter().filter(|m| m.physics.is_some()).map(|m| {
                    // Widest gap between a physics bone and its parent compared with the rest
                    // pose: a quick way to tell a torn or exploded chain from normal swinging.
                    let d = &m.data;
                    let (mut gap, mut gap_bone) = (0.0f32, String::new());
                    for (bi, bn) in d.bones.iter().enumerate() {
                        if !m.physics_bones.get(bi).copied().unwrap_or(false) || bn.parent < 0 {
                            continue;
                        }
                        let rest = (bn.position - d.bones[bn.parent as usize].position).length();
                        let now = (m.skel.global_pos(bi) - m.skel.global_pos(bn.parent as usize)).length();
                        if now - rest > gap {
                            gap = now - rest;
                            gap_bone = bn.name.clone();
                        }
                    }
                    let stretch = crate::physlab::worst_stretch(m, &self.scene.camera);
                    json!({
                    "name": m.name(), "physics": m.physics_enabled,
                    "widest_gap": gap, "widest_gap_bone": gap_bone,
                    "worst_stretch": stretch,
                    "drift_score": m.physics.as_ref().map(|p| p.last_score).unwrap_or(0.0),
                    "engine_build": m.physics.as_ref().map(|p| p.build_info()),
                    "torn_links": m.physics.as_ref().map(|p| p.torn).unwrap_or(0),
                    "flipped_links": m.physics.as_ref().map(|p| p.flipped).unwrap_or(0),
                    "max_flip_degrees": m.physics.as_ref().map(|p| p.max_flip_deg).unwrap_or(0.0),
                    "flip_events": m.physics.as_ref().map(|p| p.flip_events).unwrap_or(0),
                    "hip_parts": m.physics.as_ref().map(|p| p.hip_parts()).unwrap_or(0),
                    "skirt_hem_lift": m.physics.as_ref().map(|p| p.hem_height).unwrap_or(0.0),
                    "last_flip_parts": m.physics.as_ref().map(|p| p.last_flip.iter().take(12).filter_map(|&b| d.bones.get(b).map(|x| x.name.clone())).collect::<Vec<_>>()).unwrap_or_default(),
                    "flipped_parts": m.physics.as_ref().map(|p| p.flipped_bones.iter().take(12).filter_map(|&b| d.bones.get(b).map(|x| x.name.clone())).collect::<Vec<_>>()).unwrap_or_default(),
                    "changed_bodies": m.phys_tweaks.bodies.len(), "changed_joints": m.phys_tweaks.joints.len(),
                    "blowups": m.physics.as_ref().map(|p| p.blowups).unwrap_or(0),
                    "failed": m.physics.as_ref().map(|p| p.failed).unwrap_or(false),
                })}).collect::<Vec<_>>(),
                "undo_steps": self.undo.len(),
                "warning": self.phys_warning.as_ref().map(|w| w.1.clone()),
            })),
            "set_physics" => (|| {
                let st = a.get("settings").ok_or("settings is required")?;
                self.phys_push_undo("global physics setting (AI)");
                if st.get("defaults").and_then(|v| v.as_bool()).unwrap_or(false) {
                    self.scene.physics_cfg = Default::default();
                    self.scene.stage.physics_substeps = 2;
                }
                let f = |k: &str| st.get(k).and_then(|v| v.as_f64()).map(|v| v as f32);
                let bo = |k: &str| st.get(k).and_then(|v| v.as_bool());
                let c = &mut self.scene.physics_cfg;
                if let Some(v) = f("gravity") { c.gravity = v.max(0.0); }
                if let Some(v) = st.get("gravity_dir").and_then(v3) { c.gravity_dir = v.to_array(); }
                if let Some(v) = f("damping_multiplier") { c.damping_mul = v.clamp(0.0, 10.0); }
                if let Some(v) = f("spring_multiplier") { c.spring_mul = v.clamp(0.0, 10.0); }
                if let Some(v) = f("wind_strength") { c.wind_strength = v.max(0.0); }
                if let Some(v) = f("wind_dir") { c.wind_dir = v; }
                if let Some(v) = f("wind_gusts") { c.wind_gusts = v.clamp(0.0, 1.0); }
                if let Some(v) = f("air_drag") { c.air_drag = v.clamp(0.0, 1.0); }
                if let Some(v) = f("max_speed") { c.max_speed = v.max(1.0); }
                if let Some(v) = f("big_move_distance") { c.big_move_dist = v.max(0.1); }
                if let Some(v) = f("settle_steps") { c.settle_steps = v.max(0.0) as u32; }
                if let Some(v) = st.get("big_move").and_then(|v| v.as_str()) {
                    c.big_move = match v {
                        "snap" => crate::physics::BigMove::Snap,
                        "carry" | "soften" => crate::physics::BigMove::Soften,
                        "off" => crate::physics::BigMove::Off,
                        _ => return Err("big_move must be snap, carry or off".into()),
                    };
                }
                match st.get("time_step") {
                    Some(Value::String(t)) if t == "frame" => c.fixed_step = 0.0,
                    Some(v) if v.as_f64().is_some() => {
                        let x = v.as_f64().unwrap() as f32;
                        c.fixed_step = if x >= 1.0 { 1.0 / x } else { x.max(0.0) };
                    }
                    _ => {}
                }
                if let Some(v) = f("substeps") { self.scene.stage.physics_substeps = (v as u32).clamp(1, 8); }
                if let Some(v) = bo("enabled") { self.scene.stage.physics = v; }
                if let Some(v) = st.get("mode") {
                    let m = v.as_str().and_then(crate::scene::PhysicsMode::from_key).ok_or("mode: always | while_playing | off")?;
                    self.scene.stage.set_physics_mode(m);
                }
                if let Some(v) = bo("show_rigid_bodies") { self.scene.stage.show_rigid = v; }
                if let Some(v) = bo("show_joints") { self.scene.stage.show_joints = v; }
                if let Some(v) = bo("show_physics_bones") { self.scene.stage.show_physics_bones = v; }
                Ok(json!({"settings": self.scene.physics_cfg, "substeps": self.scene.stage.physics_substeps, "enabled": self.scene.stage.physics, "mode": self.scene.stage.physics_mode().key()}))
            })(),
            "list_rigid_bodies" => (|| {
                let mi = self.sel_model()?;
                let m = &self.scene.models[mi];
                let f = s("filter").unwrap_or_default();
                Ok(json!(m
                    .data
                    .rigid_bodies
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| f.is_empty() || r.name.contains(&f))
                    .map(|(i, r)| json!({
                        "index": i, "name": r.name,
                        "bone": m.data.bones.get(r.bone.max(0) as usize).filter(|_| r.bone >= 0).map(|b| b.name.clone()),
                        "mode": mode_name(r.mode), "shape": format!("{:?}", r.shape).to_lowercase(), "size": r.size.to_array(),
                        "mass": r.mass, "linear_damping": r.linear_damping, "angular_damping": r.angular_damping,
                        "restitution": r.restitution, "friction": r.friction, "group": r.group + 1,
                        "collides_with": (0..16).filter(|g| r.mask & (1 << g) != 0).map(|g| g + 1).collect::<Vec<_>>(),
                        "changed": m.phys_tweaks.bodies.contains_key(&i),
                    }))
                    .collect::<Vec<_>>()))
            })(),
            "list_joints" => (|| {
                let mi = self.sel_model()?;
                let m = &self.scene.models[mi];
                let f = s("filter").unwrap_or_default();
                let bn = |k: i32| m.data.rigid_bodies.get(k.max(0) as usize).filter(|_| k >= 0).map(|r| r.name.clone());
                Ok(json!(m
                    .data
                    .joints
                    .iter()
                    .enumerate()
                    .filter(|(_, j)| f.is_empty() || j.name.contains(&f))
                    .map(|(i, j)| json!({
                        "index": i, "name": j.name, "body_a": bn(j.a), "body_b": bn(j.b),
                        "move_min": j.lin_min.to_array(), "move_max": j.lin_max.to_array(),
                        "turn_min_deg": (j.ang_min * 57.29578).to_array(), "turn_max_deg": (j.ang_max * 57.29578).to_array(),
                        "move_spring": j.spring_lin.to_array(), "turn_spring": j.spring_ang.to_array(),
                        "changed": m.phys_tweaks.joints.contains_key(&i),
                    }))
                    .collect::<Vec<_>>()))
            })(),
            "edit_rigid_body" => (|| {
                let mi = self.sel_model()?;
                let d = &self.scene.models[mi].data;
                let i = match (a.get("index").and_then(|v| v.as_u64()), s("name")) {
                    (Some(i), _) if (i as usize) < d.rigid_bodies.len() => i as usize,
                    (_, Some(nm)) => d.rigid_bodies.iter().position(|r| r.name == nm).ok_or(format!("no rigid body named {nm}"))?,
                    _ => return Err("give index or name".into()),
                };
                let mut rb = d.rigid_bodies[i].clone();
                if let Some(m) = s("mode") {
                    rb.mode = match m.as_str() {
                        "physics" => RigidMode::Physics,
                        "physics_bone_position" => RigidMode::PhysicsWithBonePosition,
                        "follow_bone" => RigidMode::FollowBone,
                        _ => return Err("mode must be physics, physics_bone_position or follow_bone".into()),
                    };
                }
                if let Some(v) = n("mass") { rb.mass = v.max(0.001); }
                if let Some(v) = n("linear_damping") { rb.linear_damping = v.clamp(0.0, 0.999); }
                if let Some(v) = n("angular_damping") { rb.angular_damping = v.clamp(0.0, 0.999); }
                if let Some(v) = n("restitution") { rb.restitution = v.clamp(0.0, 1.0); }
                if let Some(v) = n("friction") { rb.friction = v.clamp(0.0, 2.0); }
                if let Some(v) = n("group") { rb.group = (v as u8).clamp(1, 16) - 1; }
                if let Some(list) = a.get("collides_with").and_then(|v| v.as_array()) {
                    rb.mask = list.iter().filter_map(|g| g.as_u64()).filter(|g| (1..=16).contains(g)).fold(0u16, |m, g| m | (1 << (g - 1)));
                }
                if let Some(list) = a.get("no_collision_with").and_then(|v| v.as_array()) {
                    for g in list.iter().filter_map(|g| g.as_u64()).filter(|g| (1..=16).contains(g)) {
                        rb.mask &= !(1 << (g - 1));
                    }
                }
                if let Some(v) = a.get("size").and_then(v3) { rb.size = v.max(glam::Vec3::splat(0.01)); }
                if let Some(sh) = s("shape") {
                    rb.shape = match sh.as_str() {
                        "sphere" => Shape::Sphere,
                        "box" => Shape::Box,
                        "capsule" => Shape::Capsule,
                        _ => return Err("shape must be sphere, box or capsule".into()),
                    };
                }
                let name = rb.name.clone();
                self.phys_push_undo(&format!("rigid body {name} (AI)"));
                self.commit_part(mi, Some((i, rb)), None);
                let warn = self.physics_finish();
                Ok(json!({"edited": name, "warning": warn}))
            })(),
            "edit_joint" => (|| {
                let mi = self.sel_model()?;
                let d = &self.scene.models[mi].data;
                let i = match (a.get("index").and_then(|v| v.as_u64()), s("name")) {
                    (Some(i), _) if (i as usize) < d.joints.len() => i as usize,
                    (_, Some(nm)) => d.joints.iter().position(|j| j.name == nm).ok_or(format!("no joint named {nm}"))?,
                    _ => return Err("give index or name".into()),
                };
                let mut j = d.joints[i].clone();
                let deg = |v: glam::Vec3| v * (std::f32::consts::PI / 180.0);
                if let Some(v) = a.get("move_min").and_then(v3) { j.lin_min = v; }
                if let Some(v) = a.get("move_max").and_then(v3) { j.lin_max = v; }
                if let Some(v) = a.get("turn_min").and_then(v3) { j.ang_min = deg(v); }
                if let Some(v) = a.get("turn_max").and_then(v3) { j.ang_max = deg(v); }
                if let Some(v) = a.get("move_spring").and_then(v3) { j.spring_lin = v.max(glam::Vec3::ZERO); }
                if let Some(v) = a.get("turn_spring").and_then(v3) { j.spring_ang = v.max(glam::Vec3::ZERO); }
                let name = j.name.clone();
                self.phys_push_undo(&format!("joint {name} (AI)"));
                self.commit_part(mi, None, Some((i, j)));
                let warn = self.physics_finish();
                Ok(json!({"edited": name, "warning": warn}))
            })(),
            "revert_physics" => (|| {
                let mi = self.sel_model()?;
                self.phys_push_undo("revert physics (AI)");
                let m = &mut self.scene.models[mi];
                if b("all") {
                    m.phys_tweaks = Default::default();
                } else if let Some(nm) = s("body") {
                    let i = m.phys_base.0.iter().position(|r| r.name == nm).ok_or(format!("no rigid body named {nm}"))?;
                    m.phys_tweaks.bodies.remove(&i);
                } else if let Some(nm) = s("joint") {
                    let i = m.phys_base.1.iter().position(|j| j.name == nm).ok_or(format!("no joint named {nm}"))?;
                    m.phys_tweaks.joints.remove(&i);
                } else {
                    return Err("give body, joint or all=true".into());
                }
                m.rebuild_physics();
                self.scene.force_reset_physics();
                Ok(json!("reverted"))
            })(),
            "physics_undo" => {
                self.do_undo();
                Ok(json!(self.status.clone()))
            }
            "physics_redo" => {
                self.do_redo();
                Ok(json!(self.status.clone()))
            }
            "reset_physics" => {
                self.scene.force_reset_physics();
                Ok(json!("physics reset to the animation pose"))
            }
            "physics_dance_test" => (|| {
                let mi = self.lab_model(a)?;
                let from = n("from").ok_or("from is required")?;
                let to = n("to").ok_or("to is required")?;
                let args = crate::physlab::DanceArgs {
                    from,
                    to,
                    preroll: n("preroll").unwrap_or(60.0).max(0.0),
                    hz: self.phys_hz(a),
                    fps: self.scene.fps,
                    filter: s("bodies").filter(|t| !t.is_empty()),
                    limit: n("limit").map(|v| v.max(1.0) as usize).unwrap_or(30),
                    per_frame: a.get("per_frame").and_then(|v| v.as_bool()).unwrap_or(true),
                };
                // the modifier results the motion uses, as playback has them
                self.scene.refresh_modifiers();
                let cfg = self.scene.physics_cfg.clone();
                crate::physlab::dance_test(&mut self.scene.models[mi], &cfg, &args)
            })(),
            "physics_settle_test" => (|| {
                let mi = self.lab_model(a)?;
                let frame = n("frame").ok_or("frame is required")?.max(0.0);
                let seconds = n("seconds").unwrap_or(10.0);
                let hz = self.phys_hz(a);
                let limit = n("limit").map(|v| v.max(1.0) as usize).unwrap_or(30);
                let cfg = self.scene.physics_cfg.clone();
                let m = &mut self.scene.models[mi];
                let r = crate::physlab::settle_test(m, &cfg, frame, seconds, hz)?;
                let names = &m.data.rigid_bodies;
                Ok(json!({
                    "model": m.name(), "frame": frame, "seconds": seconds, "step_hz": hz,
                    "kinetic_energy_end": r.energy_end, "kinetic_energy_last_2s_avg": r.energy_last,
                    "penetration_max_last_2s": r.penetration_max, "penetration_total_last_2s_avg": r.penetration_total,
                    "window_steps": r.window_steps, "simulated_parts": r.bodies.len(),
                    "step_ms_avg": r.step_ms_avg, "step_ms_max": r.step_ms_max, "max_flip_degrees": r.max_flip_deg, "flip_events": r.flip_events,
                    "parts": r.bodies.iter().take(limit).map(|&(i, rms, sp)| json!({"name": names[i].name, "index": i, "rms_movement": rms, "max_speed": sp})).collect::<Vec<_>>(),
                }))
            })(),
            "set_physics_engine" => (|| {
                let st = a.get("settings").ok_or("settings is required")?;
                use crate::physics::{SoftnessScope, WeldLocked};
                let weld = match st.get("weld_locked_joints").map(|v| v.as_str()) {
                    None => None,
                    Some(Some("all")) => Some(WeldLocked::All),
                    Some(Some("none")) => Some(WeldLocked::None),
                    Some(Some("no_body_contact")) => Some(WeldLocked::NoBodyContact),
                    Some(_) => return Err("weld_locked_joints must be \"all\", \"none\" or \"no_body_contact\"".to_string()),
                };
                let scope = match st.get("locked_joint_softness_scope").map(|v| v.as_str()) {
                    None => None,
                    Some(Some("locked")) => Some(SoftnessScope::Locked),
                    Some(Some("all")) => Some(SoftnessScope::All),
                    Some(_) => return Err("locked_joint_softness_scope must be \"locked\" or \"all\"".to_string()),
                };
                let locked_soft = match st.get("locked_joint_softness") {
                    None => None,
                    Some(Value::Null) => Some(None),
                    Some(Value::String(x)) if x == "none" => Some(None),
                    Some(o @ Value::Object(_)) => {
                        let nf = o.get("natural_frequency").and_then(|x| x.as_f64()).ok_or("locked_joint_softness needs natural_frequency (Hz, > 0)")? as f32;
                        if !(nf > 0.0 && nf.is_finite()) {
                            return Err("locked_joint_softness natural_frequency must be above 0 (use \"none\" to switch it off)".to_string());
                        }
                        let dr = o.get("damping_ratio").and_then(|x| x.as_f64()).unwrap_or(1.0) as f32;
                        Some(Some((nf, dr.max(0.0))))
                    }
                    Some(_) => return Err("locked_joint_softness must be \"none\" or {natural_frequency, damping_ratio}".to_string()),
                };
                self.phys_push_undo("physics engine setting (AI)");
                let e = &mut self.scene.physics_cfg.engine;
                if st.get("defaults").and_then(|v| v.as_bool()).unwrap_or(false) {
                    *e = Default::default();
                }
                let f = |v: &Value, k: &str| v.get(k).and_then(|x| x.as_f64()).map(|x| x as f32);
                let count = |k: &str, lo: u32| f(st, k).map(|v| (v.round().max(lo as f32) as u32).min(64));
                if let Some(v) = count("num_solver_iterations", 1) { e.num_solver_iterations = v; }
                if let Some(v) = count("num_internal_pgs_iterations", 1) { e.num_internal_pgs_iterations = v; }
                if let Some(v) = count("num_internal_stabilization_iterations", 0) { e.num_internal_stabilization_iterations = v; }
                if let Some(c) = st.get("contact_softness") {
                    if let Some(v) = f(c, "natural_frequency") { e.contact_natural_frequency = v.max(0.01); }
                    if let Some(v) = f(c, "damping_ratio") { e.contact_damping_ratio = v.max(0.0); }
                }
                if let Some(c) = st.get("joint_softness") {
                    if let Some(v) = f(c, "natural_frequency") { e.joint_natural_frequency = v.max(0.01); }
                    if let Some(v) = f(c, "damping_ratio") { e.joint_damping_ratio = v.max(0.0); }
                }
                if let Some(v) = f(st, "length_unit") { e.length_unit = v.clamp(0.001, 1000.0); }
                if let Some(v) = f(st, "contact_skin") { e.contact_skin = v.clamp(0.0, 10.0); }
                if let Some(v) = f(st, "min_box_thickness") { e.min_box_thickness = v.clamp(0.0001, 10.0); }
                if let Some(v) = f(st, "normalized_prediction_distance") { e.normalized_prediction_distance = v.clamp(0.0, 1.0); }
                if let Some(v) = f(st, "normalized_allowed_linear_error") { e.normalized_allowed_linear_error = v.clamp(0.0, 1.0); }
                if let Some(v) = f(st, "normalized_max_corrective_velocity") { e.normalized_max_corrective_velocity = v.clamp(0.0, 1.0e6); }
                if let Some(v) = f(st, "warmstart_coefficient") { e.warmstart_coefficient = v.clamp(0.0, 1.0); }
                if let Some(v) = st.get("ccd").and_then(|v| v.as_bool()) { e.ccd = v; }
                if let Some(w) = weld { e.weld_locked_joints = w; }
                if let Some(sc) = scope { e.locked_joint_softness_scope = sc; }
                match locked_soft {
                    Some(None) => (e.locked_joint_natural_frequency, e.locked_joint_damping_ratio) = (0.0, 1.0),
                    Some(Some((nf, dr))) => (e.locked_joint_natural_frequency, e.locked_joint_damping_ratio) = (nf, dr),
                    None => {}
                }
                if let Some(v) = f(st, "locked_extra_iterations") { e.locked_extra_iterations = (v.round().max(0.0) as u32).min(32); }
                if let Some(v) = f(st, "hold_joint_distance") { e.hold_joint_distance = v.clamp(0.0, 1000.0); }
                // Bullet-like experiments: app preferences (not the project), switched live
                let b = st.get("defaults").and_then(|v| v.as_bool()).unwrap_or(false);
                let mut t = if b { Default::default() } else { self.prefs.physics_bullet };
                let flag = |k: &str| st.get(k).and_then(|v| v.as_bool());
                if let Some(v) = flag("bullet_additional_damping") { t.additional_damping = v; }
                if let Some(v) = flag("bullet_friction_combine") { t.friction_combine = v; }
                if let Some(v) = flag("bullet_springs") { t.springs = v; }
                if let Some(v) = f(st, "bullet_spring_motor_damping") { t.spring_motor_damping = v.clamp(1e-3, 1e9); }
                self.prefs.physics_bullet = t;
                self.scene.physics_cfg.engine.bullet = t;
                Ok(json!({"engine": self.scene.physics_cfg.engine, "bullet_experiments": t, "default": self.scene.physics_cfg.engine == crate::physics::EngineCfg::default()}))
            })(),
            "physics_contacts" => (|| {
                let mi = self.lab_model(a)?;
                let m = &self.scene.models[mi];
                let p = m.physics.as_ref().ok_or(format!("“{}” has no physics", m.name()))?;
                let names = &m.data.rigid_bodies;
                let filter = s("filter").unwrap_or_default();
                let mut v: Vec<_> = p.contacts().into_iter().filter(|c| filter.is_empty() || names[c.a].name.contains(&filter) || names[c.b].name.contains(&filter)).collect();
                v.sort_by(|x, y| y.impulse.partial_cmp(&x.impulse).unwrap_or(std::cmp::Ordering::Equal).then(y.depth.partial_cmp(&x.depth).unwrap_or(std::cmp::Ordering::Equal)));
                let limit = n("limit").map(|v| v.max(1.0) as usize).unwrap_or(50);
                Ok(json!({
                    "model": m.name(), "count": v.len(),
                    "pairs": v.iter().take(limit).map(|c| json!({"a": names[c.a].name, "b": names[c.b].name, "a_index": c.a, "b_index": c.b, "penetration": c.depth, "normal_impulse": c.impulse})).collect::<Vec<_>>(),
                }))
            })(),
            "physics_trace" => (|| {
                let mi = self.lab_model(a)?;
                let hz = self.phys_hz(a);
                let steps = n("steps").map(|v| v.round().max(1.0) as usize).unwrap_or(120).min(2400);
                let names: Vec<String> = self.scene.models[mi].data.rigid_bodies.iter().map(|b| b.name.clone()).collect();
                let want = a.get("bodies").and_then(|v| v.as_array()).ok_or("bodies is required (names or indices)")?;
                let mut picked: Vec<usize> = Vec::new();
                for w in want.iter().take(16) {
                    let i = match w {
                        Value::Number(x) => x.as_u64().map(|x| x as usize).filter(|&x| x < names.len()).ok_or(format!("no body {x}"))?,
                        Value::String(nm) => names.iter().position(|x| x == nm).or_else(|| names.iter().position(|x| x.contains(nm.as_str()))).ok_or(format!("no body named {nm}"))?,
                        _ => return Err("bodies holds names or indices".into()),
                    };
                    picked.push(i);
                }
                let mut tracks: Vec<crate::physlab::Track> = vec![Default::default(); picked.len()];
                let mut record = |st: &[Option<crate::physics::BodyMotion>]| {
                    for (t, &i) in tracks.iter_mut().zip(&picked) {
                        if let Some(s) = &st[i] {
                            t.push(s);
                        }
                    }
                };
                let live = n("frame").is_none();
                let mut cfg = self.scene.physics_cfg.clone();
                if let Some(frame) = n("frame") {
                    let warm = (n("warmup").unwrap_or(0.0).clamp(0.0, 120.0) * hz).round() as usize;
                    crate::physlab::run_private(&mut self.scene.models[mi], &cfg, |_| frame.max(0.0), hz, warm + steps, |k, st, _, _| {
                        if k >= warm {
                            record(st);
                        }
                    })?;
                } else {
                    // the live simulation carries on at the current frame, in fixed steps
                    if !self.scene.stage.physics {
                        return Err("physics is off (set_physics enabled=true)".into());
                    }
                    let dt = 1.0 / hz;
                    cfg.fixed_step = dt;
                    let frame = self.scene.frame;
                    let m = &mut self.scene.models[mi];
                    if m.physics.is_none() {
                        return Err(format!("“{}” has no physics", m.name()));
                    }
                    let mut st: Vec<Option<crate::physics::BodyMotion>> = vec![None; names.len()];
                    for k in 0..steps {
                        m.evaluate(frame, Some(dt), true, &cfg, (k + 1) as f32 * dt);
                        let Some(p) = m.physics.as_ref() else { break };
                        for (i, s) in st.iter_mut().enumerate() {
                            *s = p.body_motion(i);
                        }
                        record(&st);
                    }
                }
                let r = |x: f32| (x as f64 * 1e5).round() / 1e5;
                Ok(json!({
                    "model": self.scene.models[mi].name(), "live": live, "step_hz": hz, "steps": steps,
                    "sample": "[time s, x, y, z, vx, vy, vz]",
                    "bodies": picked.iter().zip(&tracks).map(|(&i, t)| json!({
                        "name": names[i], "index": i,
                        "follows_bone": t.pos.is_empty(),
                        "rms_movement": t.rms(), "max_speed": t.max_speed(), "drift": t.drift(), "frequency_hz": t.frequency(hz),
                        "samples": t.pos.iter().zip(&t.vel).enumerate().map(|(k, (p, v))| json!([r((k + 1) as f32 / hz), r(p.x), r(p.y), r(p.z), r(v.x), r(v.y), r(v.z)])).collect::<Vec<_>>(),
                    })).collect::<Vec<_>>(),
                }))
            })(),
            "set_view" => (|| {
                let mut flags = crate::viewpreset::ViewFlags { track: self.track, follow_model: self.follow_model, follow_bone: self.follow_bone };
                let was_track = self.track;
                let mut out = crate::viewpreset::set_view_cmd(&mut self.scene, &mut flags, a)?;
                if (flags.follow_model && !self.follow_model) || (flags.follow_bone && !self.follow_bone) {
                    // following starts on the point
                    self.follow_anchor = Default::default();
                }
                (self.track, self.follow_model, self.follow_bone) = (flags.track, flags.follow_model, flags.follow_bone);
                if self.track && !was_track {
                    self.scene.camera_edited = false;
                }
                out["track_applies_now"] = json!(self.track_applies());
                self.apply_view_follow();
                Ok(out)
            })(),
            "get_render_settings" => {
                let r = &self.render_settings;
                let mut tmp = r.clone();
                tmp.anim_fps = self.scene.fps;
                Ok(json!({
                    "width": r.width, "height": r.height, "video_fps": r.fps, "animation_fps": self.scene.fps,
                    "start": r.start, "end": r.end, "seconds": tmp.seconds(), "video_frames": tmp.video_frames(),
                    "format": format!("{:?}", r.format).to_lowercase(), "quality": r.quality, "include_audio": r.include_audio,
                    "msaa": r.msaa, "open_when_done": r.open_when_done, "path": r.path.display().to_string(),
                    "ffmpeg": crate::export::ffmpeg_path().map(|p| p.display().to_string()),
                    "rendering": self.job.as_ref().map(|j| json!({"progress": j.progress(), "frame": j.next, "frames": j.total()})),
                    "last_result": self.last_render.as_ref().map(|r| match r {
                        Ok(m) => json!({"ok": true, "message": m}),
                        Err(e) => json!({"ok": false, "message": e}),
                    }),
                }))
            }
            "set_render_settings" => (|| {
                let r = &mut self.render_settings;
                if let Some(v) = n("width") { r.width = (v as u32).clamp(64, 7680); }
                if let Some(v) = n("height") { r.height = (v as u32).clamp(64, 7680); }
                if let Some(v) = n("fps") { r.fps = v.clamp(1.0, 240.0); }
                if let Some(v) = n("start") { r.start = (v.max(0.0) as u32).min(MAX_FRAME); }
                if let Some(v) = n("end") { r.end = (v.max(0.0) as u32).min(MAX_FRAME).max(r.start); }
                if let Some(v) = n("quality") { r.quality = (v as u32).clamp(12, 32); }
                if let Some(v) = ob("include_audio") { r.include_audio = v; }
                if let Some(v) = ob("msaa") { r.msaa = v; }
                if let Some(v) = ob("open_when_done") { r.open_when_done = v; }
                let tier = |v: String| crate::quality::Tier::ALL.into_iter().find(|t| t.label().eq_ignore_ascii_case(&v)).ok_or(format!("unknown level {v} (low, medium, high or ultra)"));
                if let Some(v) = s("picture_quality") { r.render_quality = tier(v)?; }
                if let Some(v) = s("view_quality") { self.prefs.view_quality = crate::quality::ViewQuality::parse(&v).ok_or(format!("unknown view level {v} (low, medium, high or same as render)"))?; }
                if let Some(v) = n("render_samples") { r.render_samples = (v.max(0.0) as u32).min(crate::quality::MAX_SAMPLES); }
                if let Some(v) = n("view_samples") { self.prefs.view_samples = (v.max(0.0) as u32).min(crate::quality::MAX_SAMPLES); }
                if let Some(p) = s("path") {
                    let pb = std::path::PathBuf::from(p);
                    if !pb.is_absolute() {
                        return Err(format!("path must be absolute (got “{}”)", pb.display()));
                    }
                    r.path = pb;
                }
                if let Some(f) = s("format") {
                    use crate::export::OutFormat;
                    r.format = match f.as_str() {
                        "mp4" => OutFormat::Mp4,
                        "webm" => OutFormat::WebM,
                        "mov" => OutFormat::Mov,
                        "png" => OutFormat::PngSequence,
                        _ => return Err("format must be mp4, webm, mov or png".into()),
                    };
                    r.path = if r.format.ext().is_empty() { r.path.with_extension("") } else { r.path.with_extension(r.format.ext()) };
                }
                let r = &self.render_settings;
                Ok(json!(format!("{}×{} · {} fps · frames {}–{} · {:?} → {} · picture {} · view {}", r.width, r.height, r.fps, r.start, r.end, r.format, r.path.display(), r.render_quality.label(), self.prefs.view_quality.label())))
            })(),
            "cancel_render" => {
                if let Some(m) = self.cancel_still_job() {
                    return Some(Ok(json!(m)));
                }
                Ok(json!(self.cancel_render_job().unwrap_or_else(|| "no render running".into())))
            }
            _ => return None,
        })
    }
}
