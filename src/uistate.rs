//! How the window was left (ui-state.json in the config folder): remembered silently, not
//! shown in Preferences. Never remembered on purpose: auto key, playback speed and the Tools
//! tab values (always their defaults at launch).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct UiState {
    pub version: u32,
    /// Outer position and inner size of the window, in points.
    pub window_pos: Option<[f32; 2]>,
    pub window_size: Option<[f32; 2]>,
    pub maximized: bool,
    /// Size of the monitor the window was on (to notice a changed screen setup).
    pub monitor_size: Option<[f32; 2]>,
    pub inspector_full: bool,
    /// The left panel is showing (missing in older files: yes).
    pub left_open: bool,
    /// Each mode's timeline state where it differs from the mode's first one ("animate" →
    /// "short"); a word it doesn't know counts as the first state.
    pub tl_views: std::collections::BTreeMap<String, String>,
    pub outliner_split: f32,
    /// The divider under the Scene list was dragged: `outliner_split` is its place. Until then
    /// (and after a double-click on it) the list is as tall as its rows, at most 35 %.
    pub outliner_split_set: bool,
    /// The right panel's last tab for each kind of selection ("bone" → "tools", …).
    pub insp_tabs: std::collections::BTreeMap<String, String>,
    /// Right-panel sections folded or opened by hand, by id ("interp" → false, …).
    pub sections: std::collections::BTreeMap<String, bool>,
    pub gizmo_move: bool,
    pub gizmo_local: bool,
    pub onion: bool,
    pub motion_path: bool,
    /// 0 full view, 1 render area guide, 2 render area only.
    pub frame_mode: u8,
    /// The toolbar's selection method (0 bones, 1 mesh, 2 both) and the Preferences default
    /// when it was saved (a changed default wins at the next start).
    pub select_method: Option<u8>,
    pub select_method_pref: Option<u8>,
    // Display toggles
    pub show_bones: bool,
    pub show_rigid: bool,
    pub show_joints: bool,
    pub show_physics_bones: bool,
    pub show_other_bones: bool,
    /// The Physics tool's own Shapes / Joints chips (missing in older files: shapes on,
    /// joints off, as before).
    pub phys_tool_shapes: bool,
    pub phys_tool_joints: bool,
    /// Effects in the Animation page's view (missing in older files: on).
    pub effects_preview: bool,
    pub show_floor: bool,
    pub show_grid: bool,
    // Timeline
    pub tl_zoom: f32,
    /// Timeline → Show (missing in older files: the defaults below).
    pub tl_show_everything: bool,
    pub tl_always_camera: bool,
    pub tl_show_audio: bool,
    pub tl_show_markers: bool,
    pub tl_show_morphs: bool,
    /// 0 all tracks, 1 keyed, 2 selected, 3 keyed + selected.
    pub tl_tracks: u8,
    pub tl_always_groups: Vec<String>,
    pub tl_hidden_groups: Vec<String>,
    pub tl_curves: bool,
    pub tl_curve_ch: [bool; 6],
    /// Track (the view follows the camera keys while a model is selected).
    pub track: bool,
    /// The old View panel was open (the panel is gone; kept so older files read the same).
    pub view_panel_open: bool,
    // Effects page
    pub fx_simple: bool,
    /// 0 lights, 1 materials, 2 stage, 3 camera & screen.
    pub fx_tab: u8,
    // Welcome screen
    pub home_list_view: bool,
    pub home_sort_by_name: bool,
    pub audio_scrub: bool,
    pub grade_split: bool,
    pub grade_split_pos: f32,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            version: 1,
            window_pos: None,
            window_size: None,
            maximized: false,
            monitor_size: None,
            inspector_full: false,
            left_open: true,
            tl_views: Default::default(),
            outliner_split: 0.55,
            outliner_split_set: false,
            insp_tabs: Default::default(),
            sections: Default::default(),
            gizmo_move: false,
            gizmo_local: false,
            onion: false,
            motion_path: false,
            frame_mode: 1,
            select_method: None,
            select_method_pref: None,
            show_bones: true,
            show_rigid: false,
            show_joints: false,
            show_physics_bones: false,
            show_other_bones: true,
            phys_tool_shapes: true,
            phys_tool_joints: false,
            effects_preview: true,
            show_floor: true,
            show_grid: true,
            tl_zoom: 6.0,
            tl_show_everything: false,
            tl_always_camera: false,
            tl_show_audio: true,
            tl_show_markers: true,
            tl_show_morphs: true,
            tl_tracks: 3,
            tl_always_groups: Vec::new(),
            tl_hidden_groups: Vec::new(),
            tl_curves: false,
            tl_curve_ch: [true; 6],
            track: false,
            view_panel_open: true,
            fx_simple: true,
            fx_tab: 0,
            home_list_view: false,
            home_sort_by_name: false,
            audio_scrub: false,
            grade_split: false,
            grade_split_pos: 0.5,
        }
    }
}

pub fn path() -> PathBuf {
    crate::ui::home::config_dir().join("ui-state.json")
}

fn old_layout_file() -> PathBuf {
    crate::ui::home::config_dir().join("layout.json")
}

/// Load the saved state (a damaged file is kept as ui-state.broken.json). The old layout.json
/// is read in when there is no ui-state.json yet; returns whether to save at once (migration).
pub fn load() -> (UiState, bool) {
    let (mut s, how) = crate::prefs::load_json::<UiState>(&path());
    let mut save_now = false;
    if matches!(how, crate::prefs::Loaded::Missing) {
        if let Some(v) = std::fs::read_to_string(old_layout_file()).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) {
            s.inspector_full = v.get("inspector_full").and_then(|b| b.as_bool()).unwrap_or(false);
            save_now = true;
        }
    }
    // files from before the tab column kept one tab number (0 Pose, 1 Expressions, 2 Tools),
    // which belongs to the bones now
    if !s.insp_tabs.contains_key("bone") {
        let old = std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|v| v.get("insp_tab").and_then(|n| n.as_u64()));
        if let Some(t) = old.and_then(|n| match n {
            1 => Some("expressions"),
            2 => Some("tools"),
            _ => None,
        }) {
            s.insp_tabs.insert("bone".into(), t.into());
            save_now = true;
        }
    }
    let fin = |v: f32, d: f32, lo: f32, hi: f32| if v.is_finite() { v.clamp(lo, hi) } else { d };
    s.outliner_split = fin(s.outliner_split, 0.55, 0.05, 0.9);
    s.tl_zoom = fin(s.tl_zoom, 6.0, 0.6, 40.0);
    s.grade_split_pos = fin(s.grade_split_pos, 0.5, 0.0, 1.0);
    s.window_size = s.window_size.filter(|w| w[0].is_finite() && w[1].is_finite() && w[0] >= 400.0 && w[1] >= 300.0);
    s.window_pos = s.window_pos.filter(|p| p[0].is_finite() && p[1].is_finite());
    s.monitor_size = s.monitor_size.filter(|m| m[0].is_finite() && m[1].is_finite() && m[0] > 0.0 && m[1] > 0.0);
    (s, save_now)
}

/// Save; the old layout.json is removed once its setting is safely in here.
pub fn save(s: &UiState) -> Result<(), String> {
    crate::prefs::save_json(&path(), s)?;
    let old = old_layout_file();
    if old.exists() {
        let _ = std::fs::remove_file(old);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_ui_state_file_opens_the_physics_tool_with_shapes_on_and_joints_off() {
        // If this fails, people upgrading find the Physics tool's shapes hidden (or joints
        // shown) the first time, because the new phys_tool_* fields lost their defaults.
        let u: UiState = serde_json::from_str(r#"{"version":1,"show_rigid":false}"#).unwrap();
        assert!(u.phys_tool_shapes);
        assert!(!u.phys_tool_joints);
        // and the choice is kept through a save and load
        let mut v = UiState::default();
        v.phys_tool_shapes = false;
        let back: UiState = serde_json::from_str(&serde_json::to_string(&v).unwrap()).unwrap();
        assert!(!back.phys_tool_shapes);
    }

    #[test]
    fn effects_in_the_view_start_on_and_the_choice_is_remembered() {
        // If this fails, upgrading people see a flat view the first time (the effects toggle
        // lost its "on" default), or turning effects off is forgotten at the next start.
        let u: UiState = serde_json::from_str(r#"{"version":1}"#).unwrap();
        assert!(u.effects_preview);
        let v = UiState { effects_preview: false, ..UiState::default() };
        let back: UiState = serde_json::from_str(&serde_json::to_string(&v).unwrap()).unwrap();
        assert!(!back.effects_preview);
    }

    #[test]
    fn renders_always_use_the_effects_even_when_the_view_has_them_off() {
        // If this fails, a video or picture rendered while the view's effects are off (E) comes
        // out flat: only the viewport may use the plain graph.
        let app = include_str!("app.rs");
        let off = &app[app.find("fn render_frame_params").unwrap()..app.find("pub fn render_offline").unwrap()];
        assert!(off.contains("graph: &self.graph") && off.contains("grade: &self.grade"));
        assert!(!off.contains("plain_graph") && !off.contains("plain_grade"));
        let view = &app[app.find("pub fn render_viewport").unwrap()..app.find("fn render_frame_params").unwrap()];
        assert!(view.contains("self.effects_plain()"));
    }
}
