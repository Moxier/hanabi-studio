//! Keyframes of effect and light settings, by the settings' permanent IDs (src/params.rs).
//! Each setting has its own list of keys; between two keys a number or colour changes
//! linearly, with an ease, or not at all until the next key (Step, e.g. a light that blinks
//! to the beat). Switches and choices always step.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How a value goes from a key to the next one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Interp {
    /// Straight from one value to the next.
    #[default]
    Linear,
    /// Slow out of the key, slow into the next.
    Ease,
    /// Holds the value until the next key, then jumps.
    Step,
}

impl Interp {
    pub const ALL: [Interp; 3] = [Interp::Linear, Interp::Ease, Interp::Step];
    pub fn label(self) -> &'static str {
        match self {
            Interp::Linear => "Linear",
            Interp::Ease => "Ease",
            Interp::Step => "Step",
        }
    }
}

/// A keyed value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum KeyVal {
    /// A number.
    F(f32),
    /// A colour or three numbers (a position).
    C([f32; 3]),
    /// One of a list (by its place).
    I(usize),
    /// On or off.
    B(bool),
}

impl KeyVal {
    /// Between this value and `to`, `t` (0–1) of the way. Lists and switches don't blend.
    pub fn lerp(&self, to: &KeyVal, t: f32) -> KeyVal {
        match (self, to) {
            (KeyVal::F(a), KeyVal::F(b)) => KeyVal::F(a + (b - a) * t),
            (KeyVal::C(a), KeyVal::C(b)) => KeyVal::C([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]),
            _ => self.clone(),
        }
    }

    /// Close enough to count as the same (the ◆ shows "changed" otherwise).
    pub fn same(&self, o: &KeyVal) -> bool {
        match (self, o) {
            (KeyVal::F(a), KeyVal::F(b)) => (a - b).abs() <= 1e-4 * (1.0 + a.abs().max(b.abs())),
            (KeyVal::C(a), KeyVal::C(b)) => (0..3).all(|i| (a[i] - b[i]).abs() <= 1e-4 * (1.0 + a[i].abs().max(b[i].abs()))),
            _ => self == o,
        }
    }

    /// The number the curves editor draws (colours: their brightness; switches 0 / 1).
    pub fn scalar(&self) -> f32 {
        match self {
            KeyVal::F(x) => *x,
            KeyVal::C(c) => (c[0] + c[1] + c[2]) / 3.0,
            KeyVal::I(i) => *i as f32,
            KeyVal::B(b) => f32::from(u8::from(*b)),
        }
    }
}

impl From<&crate::effects::PVal> for KeyVal {
    fn from(v: &crate::effects::PVal) -> Self {
        use crate::effects::PVal;
        match v {
            PVal::F(x) => KeyVal::F(*x),
            PVal::C(c) => KeyVal::C(*c),
            PVal::I(i) => KeyVal::I(*i),
            PVal::B(b) => KeyVal::B(*b),
        }
    }
}

impl From<&KeyVal> for crate::effects::PVal {
    fn from(v: &KeyVal) -> Self {
        use crate::effects::PVal;
        match v {
            KeyVal::F(x) => PVal::F(*x),
            KeyVal::C(c) => PVal::C(*c),
            KeyVal::I(i) => PVal::I(*i),
            KeyVal::B(b) => PVal::B(*b),
        }
    }
}

/// One key: a value at a frame, and how it goes on to the next key.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PKey {
    pub frame: u32,
    pub v: KeyVal,
    #[serde(default, skip_serializing_if = "is_linear")]
    pub interp: Interp,
}

fn is_linear(i: &Interp) -> bool {
    *i == Interp::Linear
}

/// Keys by setting ID, each list in frame order.
pub type Tracks = BTreeMap<String, Vec<PKey>>;

/// The value at `frame` (between keys as the earlier key's interpolation says; before the
/// first key its value, after the last key its value). None: no keys.
pub fn value_at(keys: &[PKey], frame: f32) -> Option<KeyVal> {
    let first = keys.first()?;
    if frame <= first.frame as f32 {
        return Some(first.v.clone());
    }
    let i = keys.partition_point(|k| (k.frame as f32) <= frame);
    let a = &keys[i - 1];
    let Some(b) = keys.get(i) else { return Some(a.v.clone()) };
    let t = (frame - a.frame as f32) / (b.frame - a.frame).max(1) as f32;
    let t = match a.interp {
        Interp::Linear => t,
        Interp::Ease => t * t * (3.0 - 2.0 * t),
        Interp::Step => 0.0,
    };
    Some(a.v.lerp(&b.v, t.clamp(0.0, 1.0)))
}

/// Key `v` at `frame` (replacing a key there, keeping its interpolation unless one is given).
pub fn set_key(tracks: &mut Tracks, id: &str, frame: u32, v: KeyVal, interp: Option<Interp>) {
    let keys = tracks.entry(id.to_string()).or_default();
    match keys.binary_search_by_key(&frame, |k| k.frame) {
        Ok(i) => {
            keys[i].v = v;
            if let Some(ip) = interp {
                keys[i].interp = ip;
            }
        }
        Err(i) => keys.insert(i, PKey { frame, v, interp: interp.unwrap_or_default() }),
    }
}

/// Remove the key at `frame`; true when there was one. A setting left without keys is dropped.
pub fn remove_key(tracks: &mut Tracks, id: &str, frame: u32) -> bool {
    let Some(keys) = tracks.get_mut(id) else { return false };
    let before = keys.len();
    keys.retain(|k| k.frame != frame);
    let gone = keys.len() != before;
    if keys.is_empty() {
        tracks.remove(id);
    }
    gone
}

/// The key at `frame`, if any.
pub fn key_at<'a>(tracks: &'a Tracks, id: &str, frame: u32) -> Option<&'a PKey> {
    tracks.get(id)?.iter().find(|k| k.frame == frame)
}

/// The nearest key frame after (`forward`) or before `frame`.
pub fn neighbour(keys: &[PKey], frame: u32, forward: bool) -> Option<u32> {
    if forward {
        keys.iter().map(|k| k.frame).find(|&f| f > frame)
    } else {
        keys.iter().rev().map(|k| k.frame).find(|&f| f < frame)
    }
}

/// Every frame with a key, in order (for the timeline's summary lane).
pub fn key_frames(tracks: &Tracks) -> Vec<u32> {
    let mut v: Vec<u32> = tracks.values().flatten().map(|k| k.frame).collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// What a setting's ◆ button shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mark {
    /// No keys: a grey outline.
    #[default]
    None,
    /// Keys elsewhere, the value is what they give here: a yellow outline.
    Track,
    /// A key at this frame: filled yellow.
    Here,
    /// Keys, but the value was changed by hand and not keyed: filled orange.
    Changed,
}

/// The ◆ state of a setting whose value now is `now`.
pub fn mark(keys: Option<&Vec<PKey>>, frame: f32, now: &KeyVal) -> Mark {
    let Some(keys) = keys.filter(|k| !k.is_empty()) else { return Mark::None };
    let f = frame.round().max(0.0) as u32;
    let keyed = value_at(keys, frame);
    if keyed.as_ref().is_some_and(|k| !k.same(now)) {
        return Mark::Changed;
    }
    if keys.iter().any(|k| k.frame == f) {
        Mark::Here
    } else {
        Mark::Track
    }
}

/// What a click on a ◆ (or its menu) asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum KeyClick {
    /// Key the value now at the playhead.
    Set,
    Delete,
    Prev,
    Next,
    /// The key at the playhead goes on to the next one like this.
    Interp(Interp),
    /// Remove every key of the setting.
    Clear,
}

/// The ◆ button of a setting (`m` its state). A click keys it; right-click: delete the key
/// here, go to the previous / next key, the key's interpolation, remove all keys. Returns
/// what was asked.
pub fn diamond(ui: &mut egui::Ui, m: Mark, here: Option<Interp>) -> Option<KeyClick> {
    use crate::ui::theme;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(14.0, 16.0), egui::Sense::click());
    let c = rect.center();
    let r = if resp.hovered() { 5.6 } else { 5.0 };
    let pts = vec![c + egui::vec2(0.0, -r), c + egui::vec2(r, 0.0), c + egui::vec2(0.0, r), c + egui::vec2(-r, 0.0)];
    let (fill, line) = match m {
        Mark::None => (egui::Color32::TRANSPARENT, theme::TEXT_DIM),
        Mark::Track => (egui::Color32::TRANSPARENT, theme::KEY),
        Mark::Here => (theme::KEY, theme::KEY),
        Mark::Changed => (theme::ERROR_EDGE, theme::ERROR_EDGE),
    };
    ui.painter().add(egui::Shape::convex_polygon(pts, fill, egui::Stroke::new(1.3, line)));
    let tip = match m {
        Mark::None => "Key this setting at the playhead · right-click for more",
        Mark::Track => "Animated · click to key it here · right-click: previous / next key",
        Mark::Here => "Keyed at this frame · click to key the value again · right-click: delete, interpolation",
        Mark::Changed => "Changed but not keyed: click to key it (changing frame brings the keyed value back)",
    };
    let mut out = None;
    if resp.clicked() {
        out = Some(KeyClick::Set);
    }
    let resp = resp.on_hover_text(tip);
    resp.context_menu(|ui| {
        if ui.button("Key here").clicked() {
            out = Some(KeyClick::Set);
            ui.close();
        }
        if ui.add_enabled(here.is_some(), egui::Button::new("Delete key here")).clicked() {
            out = Some(KeyClick::Delete);
            ui.close();
        }
        ui.separator();
        if ui.add_enabled(m != Mark::None, egui::Button::new("◂ Previous key")).clicked() {
            out = Some(KeyClick::Prev);
            ui.close();
        }
        if ui.add_enabled(m != Mark::None, egui::Button::new("Next key ▸")).clicked() {
            out = Some(KeyClick::Next);
            ui.close();
        }
        if let Some(cur) = here {
            ui.separator();
            ui.label(egui::RichText::new("To the next key").size(theme::TEXT_SM).color(theme::TEXT_DIM));
            for ip in Interp::ALL {
                if ui.radio(cur == ip, ip.label()).clicked() {
                    out = Some(KeyClick::Interp(ip));
                    ui.close();
                }
            }
        }
        if m != Mark::None {
            ui.separator();
            if ui.button(egui::RichText::new("Remove all its keys").color(theme::ERROR)).clicked() {
                out = Some(KeyClick::Clear);
                ui.close();
            }
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(keys: &[(u32, f32, Interp)]) -> Vec<PKey> {
        keys.iter().map(|&(frame, v, interp)| PKey { frame, v: KeyVal::F(v), interp }).collect()
    }

    #[test]
    fn values_between_keys_follow_linear_ease_and_step() {
        // If this fails, an animated effect or light changes at the wrong speed between its
        // keys, a Step key doesn't hold until the next one (a blinking light fades instead),
        // or the value before the first / after the last key isn't that key's.
        let t = track(&[(10, 0.0, Interp::Linear), (20, 10.0, Interp::Ease), (30, 0.0, Interp::Step), (40, 5.0, Interp::Linear)]);
        let at = |f: f32| match value_at(&t, f) {
            Some(KeyVal::F(x)) => x,
            v => panic!("{v:?}"),
        };
        assert_eq!((at(0.0), at(10.0), at(15.0), at(20.0)), (0.0, 0.0, 5.0, 10.0));
        assert!(at(22.0) > 8.5 && at(22.0) < 10.0, "ease leaves the key slower than linear (8.0): {}", at(22.0));
        assert_eq!(at(25.0), 5.0, "half way is half way with ease too");
        assert_eq!((at(30.0), at(35.0), at(39.9), at(40.0), at(99.0)), (0.0, 0.0, 0.0, 5.0, 5.0), "step holds, then jumps");
        assert_eq!(value_at(&[], 3.0), None);
        // switches and lists step whatever the key says
        let b = vec![PKey { frame: 0, v: KeyVal::B(true), interp: Interp::Linear }, PKey { frame: 10, v: KeyVal::B(false), interp: Interp::Linear }];
        assert_eq!(value_at(&b, 9.0), Some(KeyVal::B(true)));
        // colours blend channel by channel
        let c = vec![PKey { frame: 0, v: KeyVal::C([0.0, 1.0, 0.0]), interp: Interp::Linear }, PKey { frame: 4, v: KeyVal::C([1.0, 0.0, 0.0]), interp: Interp::Linear }];
        assert_eq!(value_at(&c, 1.0), Some(KeyVal::C([0.25, 0.75, 0.0])));
    }

    #[test]
    fn keys_are_set_replaced_removed_and_found_in_frame_order() {
        // If this fails, keying a setting twice at one frame makes two keys, a key lands out of
        // order, removing the last key leaves an empty list behind, or previous / next key
        // jumps to the wrong frame.
        let mut t = Tracks::new();
        set_key(&mut t, "fx.bloom.intensity", 30, KeyVal::F(1.0), None);
        set_key(&mut t, "fx.bloom.intensity", 10, KeyVal::F(0.5), Some(Interp::Step));
        set_key(&mut t, "fx.bloom.intensity", 30, KeyVal::F(2.0), None);
        assert_eq!(t["fx.bloom.intensity"].iter().map(|k| (k.frame, k.v.clone())).collect::<Vec<_>>(), [(10, KeyVal::F(0.5)), (30, KeyVal::F(2.0))]);
        assert_eq!(key_at(&t, "fx.bloom.intensity", 10).map(|k| k.interp), Some(Interp::Step));
        set_key(&mut t, "fx.bloom.intensity", 10, KeyVal::F(0.7), None);
        assert_eq!(key_at(&t, "fx.bloom.intensity", 10).map(|k| k.interp), Some(Interp::Step), "keying again keeps the interpolation");
        let k = &t["fx.bloom.intensity"];
        assert_eq!((neighbour(k, 10, true), neighbour(k, 10, false), neighbour(k, 30, true), neighbour(k, 20, false)), (Some(30), None, None, Some(10)));
        set_key(&mut t, "light.intensity", 20, KeyVal::F(3.0), None);
        assert_eq!(key_frames(&t), [10, 20, 30]);
        assert!(remove_key(&mut t, "light.intensity", 20) && !t.contains_key("light.intensity"));
        assert!(!remove_key(&mut t, "light.intensity", 20));
    }

    #[test]
    fn the_diamond_says_keyed_here_animated_or_changed_but_not_keyed() {
        // If this fails, a setting's ◆ shows the wrong state: keyed at this frame, animated
        // elsewhere, or changed by hand without a key (which would be lost at the next frame).
        let t = track(&[(0, 1.0, Interp::Linear), (10, 3.0, Interp::Linear)]);
        assert_eq!(mark(None, 5.0, &KeyVal::F(2.0)), Mark::None);
        assert_eq!(mark(Some(&t), 0.0, &KeyVal::F(1.0)), Mark::Here);
        assert_eq!(mark(Some(&t), 5.0, &KeyVal::F(2.0)), Mark::Track);
        assert_eq!(mark(Some(&t), 5.0, &KeyVal::F(2.5)), Mark::Changed);
        assert_eq!(mark(Some(&t), 10.0, &KeyVal::F(9.0)), Mark::Changed);
    }

    #[test]
    fn keys_save_compactly_and_read_back() {
        // If this fails, saved keys come back different, or every key writes its (default)
        // Linear interpolation.
        let mut t = Tracks::new();
        set_key(&mut t, "light.color", 5, KeyVal::C([1.0, 0.5, 0.0]), None);
        set_key(&mut t, "light.enabled", 6, KeyVal::B(false), Some(Interp::Step));
        let text = serde_json::to_string(&t).unwrap();
        assert!(!text.contains("Linear") && text.contains("Step"), "{text}");
        assert_eq!(serde_json::from_str::<Tracks>(&text).unwrap(), t);
    }
}
