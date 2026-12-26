//! App preferences: settings that follow the person, not the project (preferences.json in the
//! config folder). Missing, unknown or wrongly typed fields fall back to their defaults one by
//! one; a file that isn't JSON at all is kept as preferences.broken.json and the defaults are
//! used. Files are written atomically (a .tmp file renamed over the old one).

use crate::motion::Curve;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub const VERSION: u32 = 1;

/// Which key the Interpolation editor shows.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum CurveFollow {
    /// The selected (last clicked) key, wherever the playhead is.
    SelectedKey,
    /// Only the key under the playhead (the older behaviour).
    Playhead,
}

impl CurveFollow {
    pub fn label(self) -> &'static str {
        match self {
            CurveFollow::SelectedKey => "Selected key",
            CurveFollow::Playhead => "Key at playhead",
        }
    }
}

/// The navigation gizmo in the viewport's top-right corner.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum NavGizmo {
    /// An axis ball whose ends are MMD's view names (frt, bck, lft, rgt, top, btm); the View
    /// panel then drops its six direction buttons.
    ViewNames,
    /// A Blender-style axis ball: X, Y, Z (solid = + side, ring = − side).
    Axes,
    /// A Maya / 3ds Max-style view cube: faces, edges and corners (26 directions).
    Cube,
}

impl NavGizmo {
    pub const ALL: [NavGizmo; 3] = [NavGizmo::ViewNames, NavGizmo::Axes, NavGizmo::Cube];
    pub fn label(self) -> &'static str {
        match self {
            NavGizmo::ViewNames => "Axis ball with view names",
            NavGizmo::Axes => "Axis ball",
            NavGizmo::Cube => "View cube",
        }
    }
    pub fn tip(self) -> &'static str {
        match self {
            NavGizmo::ViewNames => "A ball with MMD's view names: frt · bck · lft · rgt · top · btm",
            NavGizmo::Axes => "A ball with X · Y · Z ends (solid = + side)",
            NavGizmo::Cube => "A cube: click a face, an edge or a corner (26 directions)",
        }
    }
}

/// What the app shows when it starts without files to open.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum StartScreen {
    Welcome,
    LastProject,
    Empty,
}

impl StartScreen {
    pub const ALL: [StartScreen; 3] = [StartScreen::Welcome, StartScreen::LastProject, StartScreen::Empty];
    pub fn label(self) -> &'static str {
        match self {
            StartScreen::Welcome => "Welcome screen",
            StartScreen::LastProject => "Last project",
            StartScreen::Empty => "Empty stage",
        }
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Preferences {
    pub version: u32,
    // ── General
    pub start_screen: StartScreen,
    /// Minutes between automatic backups while there are unsaved changes (0 = off).
    pub autosave_minutes: f32,
    pub undo_steps: usize,
    // ── Interface
    /// 0.9 – 1.5.
    pub ui_scale: f32,
    /// Beginner hints: short how-to and description lines under panel sections (default off).
    pub show_hints: bool,
    // ── Animation
    /// Name of the curve preset new keys get.
    pub new_key_curve: String,
    pub same_curve_move_rotate: bool,
    /// Which key the Interpolation editor shows (missing in older files → selected key).
    pub curve_editor_follows: CurveFollow,
    pub new_project_fps: f32,
    pub snap_default: bool,
    pub follow_default: bool,
    /// Mark bones keyed on the current frame (a small yellow dot in the bone's symbol).
    pub mark_keyed_bones: bool,
    /// Draw the yellow "keyed here" marks on bones while playing (off: only when still).
    pub key_rings_while_playing: bool,
    // ── Viewport (multipliers of today's feel)
    pub orbit_speed: f32,
    pub pan_speed: f32,
    pub zoom_speed: f32,
    pub invert_zoom: bool,
    /// Keep the view from orbiting over the top or under the floor (game-style, ±88.8°).
    /// Off (default, like MMD): orbit freely through the top and bottom.
    pub limit_vertical_orbit: bool,
    /// How clicks in the view select bones when the app starts (dots, surface or both).
    pub select_method_default: crate::meshpick::SelectMethod,
    /// A click on the lower leg or foot selects the leg's IK bone (when IK drives the leg).
    pub feet_pick_ik: bool,
    /// The navigation gizmo's style (the view-names ball unless changed).
    pub nav_gizmo: NavGizmo,
    /// The navigation gizmo's size: 0.6 to 1.5 (60–150%), drawing, labels and click area together.
    pub nav_gizmo_size: f32,
    /// The move / rotate gizmo's size on screen: 0 small, 1 medium, 2 large (− / = change it).
    pub gizmo_size: u8,
    /// How strong the floor grid lines are in the view: 0 to 2 (0–200 %), 1 = the usual look.
    pub grid_strength: f32,
    /// How big bones are drawn in the view: 0.5 to 2 (50–200 %): symbols, links and click area.
    pub bone_size: f32,
    // ── Rendering
    /// The floor grid in rendered pictures and videos (off: only in the view).
    pub grid_in_renders: bool,
    /// Picture quality in the view (Low, Medium, High or Same as Render; renders use the
    /// project's own level). Kept here because it depends on the computer.
    pub view_quality: crate::quality::ViewQuality,
    /// Refinement samples in the view (0: the level's).
    pub view_samples: u32,
    /// Playback in the view: false = Interactive (smooth, quick frames), true = Full quality
    /// (each shown frame refined; frames may be skipped).
    pub playback_full: bool,
    /// ffmpeg picked by hand (None = look for it automatically).
    pub ffmpeg_path: Option<PathBuf>,
    /// Where NEW projects save their video (None = the home folder).
    pub render_folder: Option<PathBuf>,
    // ── Advanced
    pub mcp_enabled: bool,
    pub mcp_port: u16,
    /// Show build times and GPU numbers in panels (debug info; off by default).
    pub show_timings: bool,
    // ── Physics
    /// Bullet-like physics experiments (all off by default; kept here, not in projects).
    pub physics_bullet: crate::physics::BulletToggles,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            version: VERSION,
            start_screen: StartScreen::Welcome,
            autosave_minutes: 3.0,
            undo_steps: 80,
            ui_scale: 1.0,
            show_hints: false,
            new_key_curve: "Smooth".into(),
            same_curve_move_rotate: true,
            curve_editor_follows: CurveFollow::SelectedKey,
            new_project_fps: 30.0,
            snap_default: true,
            follow_default: true,
            mark_keyed_bones: true,
            key_rings_while_playing: false,
            orbit_speed: 1.0,
            pan_speed: 1.0,
            zoom_speed: 1.0,
            invert_zoom: false,
            limit_vertical_orbit: false,
            select_method_default: crate::meshpick::SelectMethod::Both,
            feet_pick_ik: true,
            nav_gizmo: NavGizmo::ViewNames,
            nav_gizmo_size: 1.0,
            gizmo_size: 1,
            grid_strength: 1.0,
            bone_size: 1.0,
            grid_in_renders: false,
            view_quality: crate::quality::ViewQuality::High,
            view_samples: 0,
            playback_full: false,
            ffmpeg_path: None,
            render_folder: None,
            mcp_enabled: true,
            mcp_port: 7860,
            show_timings: false,
            physics_bullet: Default::default(),
        }
    }
}

impl Preferences {
    /// The curve new keys get.
    pub fn curve(&self) -> Curve {
        Curve::presets().into_iter().find(|(n, _)| n.eq_ignore_ascii_case(&self.new_key_curve)).map(|(_, c)| c).unwrap_or(Curve::EASE_IN_OUT)
    }

    /// Keep every value in a range the app can use.
    pub fn sanitize(&mut self) {
        let fin = |v: f32, d: f32| if v.is_finite() { v } else { d };
        self.version = VERSION;
        self.autosave_minutes = fin(self.autosave_minutes, 3.0).clamp(0.0, 120.0);
        self.undo_steps = self.undo_steps.clamp(2, 1000);
        self.ui_scale = fin(self.ui_scale, 1.0).clamp(0.9, 1.5);
        if ![24.0, 30.0, 60.0].contains(&self.new_project_fps) {
            self.new_project_fps = 30.0;
        }
        for s in [&mut self.orbit_speed, &mut self.pan_speed, &mut self.zoom_speed] {
            *s = fin(*s, 1.0).clamp(0.1, 5.0);
        }
        self.grid_strength = fin(self.grid_strength, 1.0).clamp(0.0, 2.0);
        self.bone_size = fin(self.bone_size, 1.0).clamp(0.5, 2.0);
        let d = &mut self.physics_bullet.spring_motor_damping;
        *d = fin(*d, crate::physics::BULLET_SPRING_MOTOR_DAMPING).clamp(1e-3, 1e9);
        if self.mcp_port == 0 {
            self.mcp_port = 7860;
        }
    }

    /// The folder a new project's video goes to.
    pub fn render_folder_or_home(&self) -> PathBuf {
        self.render_folder.clone().filter(|p| p.is_dir()).unwrap_or_else(crate::export::dirs_home)
    }
}

pub fn path() -> PathBuf {
    crate::ui::home::config_dir().join("preferences.json")
}

/// What happened while loading a settings file.
pub enum Loaded {
    /// There was no file yet (first run): create it.
    Missing,
    Read,
    /// The file wasn't JSON: it was kept under this name and the defaults are used.
    Broken(PathBuf),
}

/// Build `T` from JSON leniently: start from the defaults and take each field from the file
/// only if it fits; unknown fields are ignored.
pub fn lenient<T: Default + Serialize + DeserializeOwned>(file: Value) -> T {
    let Ok(mut base) = serde_json::to_value(T::default()) else { return T::default() };
    if let (Value::Object(b), Value::Object(f)) = (&mut base, file) {
        for (k, v) in f {
            if !b.contains_key(&k) {
                continue;
            }
            let old = b.insert(k.clone(), v);
            if serde_json::from_value::<T>(Value::Object(b.clone())).is_err() {
                if let Some(o) = old {
                    b.insert(k, o);
                }
            }
        }
    }
    serde_json::from_value(base).unwrap_or_default()
}

/// Read a settings file (see `Loaded`).
pub fn load_json<T: Default + Serialize + DeserializeOwned>(path: &Path) -> (T, Loaded) {
    let Ok(text) = std::fs::read_to_string(path) else { return (T::default(), Loaded::Missing) };
    match serde_json::from_str::<Value>(&text) {
        Ok(v) => (lenient(v), Loaded::Read),
        Err(_) => {
            let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "settings".into());
            let broken = path.with_file_name(format!("{stem}.broken.json"));
            // never lose the person's file: move it aside (or copy it when moving fails)
            if std::fs::rename(path, &broken).is_err() {
                let _ = std::fs::copy(path, &broken);
            }
            (T::default(), Loaded::Broken(broken))
        }
    }
}

/// Write a file atomically: `<name>.tmp` first, then renamed over the old file.
pub fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn save_json<T: Serialize>(path: &Path, v: &T) -> Result<(), String> {
    let text = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    write_atomic(path, &text)
}

/// Load the preferences, moving the old ffmpeg-path.txt in. Returns the preferences, whether
/// they should be written now (first run / migration), and a message for the status line.
pub fn load() -> (Preferences, bool, Option<String>) {
    let (mut p, how) = load_json::<Preferences>(&path());
    p.sanitize();
    let mut save_now = false;
    let mut msg = None;
    match how {
        Loaded::Missing => save_now = true,
        Loaded::Read => {}
        Loaded::Broken(b) => {
            msg = Some(format!("The preferences file was damaged. It was kept as {} and the defaults are used.", b.display()));
            save_now = true;
        }
    }
    if p.ffmpeg_path.is_none() {
        if let Ok(s) = std::fs::read_to_string(old_ffmpeg_file()) {
            let s = s.trim();
            if !s.is_empty() {
                p.ffmpeg_path = Some(PathBuf::from(s));
                save_now = true;
            }
        }
    }
    (p, save_now, msg)
}

/// The UI scale that suits a screen of this size (in points at 100 %), chosen on the first start
/// and by the "Auto" button. The window is laid out for a 1920×1080 screen: bigger screens get a
/// bigger UI, smaller ones a smaller one (a little less than the size ratio, so a big screen still
/// shows more), in the slider's 5 % steps within 90–150 %.
pub fn auto_ui_scale(screen: [f32; 2]) -> f32 {
    let [w, h] = screen;
    if !(w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0) {
        return 1.0;
    }
    let ratio = (w / 1920.0).min(h / 1080.0);
    let s = 1.0 + (ratio - 1.0) * 0.75;
    ((s * 20.0).round() / 20.0).clamp(0.9, 1.5)
}

/// Where older versions kept the ffmpeg location.
pub fn old_ffmpeg_file() -> PathBuf {
    crate::ui::home::config_dir().join("ffmpeg-path.txt")
}

/// Save; after the first successful save the old ffmpeg-path.txt is removed (it's in here now).
pub fn save(p: &Preferences) -> Result<(), String> {
    save_json(&path(), p)?;
    let old = old_ffmpeg_file();
    if p.ffmpeg_path.is_some() && old.exists() {
        let _ = std::fs::remove_file(old);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{auto_ui_scale, Preferences};

    #[test]
    fn a_view_set_to_ultra_opens_as_same_as_render_and_save_reopen_keeps_it() {
        // If this fails, a view that was on Ultra silently drops to High after the update (the
        // lenient reader falls back without a word), or Same as Render is lost on the next launch.
        use crate::quality::ViewQuality;
        let dir = std::env::temp_dir().join(format!("hanabi-prefs-sar-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let read = |name: &str, text: &str| -> Preferences {
            let p = dir.join(name);
            std::fs::write(&p, text).unwrap();
            super::load_json::<Preferences>(&p).0
        };
        assert_eq!(read("ultra.json", r#"{"view_quality": "Ultra"}"#).view_quality, ViewQuality::SameAsRender);
        assert_eq!(read("high.json", r#"{"view_quality": "High"}"#).view_quality, ViewQuality::High);
        assert_eq!(read("odd.json", r#"{"view_quality": "Splendid"}"#).view_quality, ViewQuality::High);
        let p = Preferences { view_quality: ViewQuality::SameAsRender, ..Default::default() };
        let path = dir.join("saved.json");
        super::save_json(&path, &p).unwrap();
        assert_eq!(super::load_json::<Preferences>(&path).0.view_quality, ViewQuality::SameAsRender);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_old_preferences_file_keeps_the_usual_grid_and_leaves_it_out_of_renders() {
        // If this fails, people upgrading see a different floor grid, or the grid shows up in
        // their videos without asking.
        let mut p: Preferences = serde_json::from_str(r#"{"ui_scale": 1.0}"#).unwrap();
        p.sanitize();
        assert_eq!(p.grid_strength, 1.0);
        assert!(!p.grid_in_renders);
        let mut wild: Preferences = serde_json::from_str(r#"{"grid_strength": 9.0}"#).unwrap();
        wild.sanitize();
        assert_eq!(wild.grid_strength, 2.0, "Grid strength stays on the 0-200 % slider");
    }

    #[test]
    fn a_full_hd_screen_keeps_the_ui_at_100_percent() {
        // If this fails, a first start on the most common screen size no longer opens at 100 %.
        assert_eq!(auto_ui_scale([1920.0, 1080.0]), 1.0);
        assert_eq!(auto_ui_scale([1920.0, 1200.0]), 1.0);
    }

    #[test]
    fn bigger_screens_get_a_bigger_ui_and_smaller_ones_a_smaller_ui() {
        // If this fails, the first-start UI scale no longer follows the screen size.
        let s1440 = auto_ui_scale([2560.0, 1440.0]);
        assert!((s1440 - 1.25).abs() < 1e-4, "{s1440}");
        assert!(auto_ui_scale([1366.0, 768.0]) < 1.0);
        assert!(auto_ui_scale([3840.0, 2160.0]) > s1440);
    }

    #[test]
    fn the_auto_ui_scale_stays_on_the_slider_steps_and_range() {
        // If this fails, Auto can pick a value the UI scale slider can't show (or a broken one).
        for w in (400..=8000).step_by(37) {
            let w = w as f32;
            for s in [auto_ui_scale([w, w * 9.0 / 16.0]), auto_ui_scale([w, w * 0.8])] {
                assert!((0.9..=1.5).contains(&s), "{w}: {s}");
                assert!(((s * 20.0).round() - s * 20.0).abs() < 1e-3, "{w}: {s} not a 5 % step");
            }
        }
        for bad in [[0.0, 0.0], [f32::NAN, 1080.0], [-1.0, 5.0], [f32::INFINITY, 1080.0]] {
            assert_eq!(auto_ui_scale(bad), 1.0);
        }
    }
}

/// The move / rotate gizmo's sizes (S, M, L): the label and the ring's radius on screen (points).
pub const GIZMO_SIZES: [(&str, f32); 3] = [("S", 48.0), ("M", 64.0), ("L", 84.0)];

/// The gizmo's radius on screen for a size setting (anything out of range is the largest).
pub fn gizmo_radius(size: u8) -> f32 {
    GIZMO_SIZES[(size as usize).min(GIZMO_SIZES.len() - 1)].1
}
