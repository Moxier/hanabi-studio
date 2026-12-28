//! Keyframes of effect and light settings in the app: the keyed values are put on the effects
//! and lights whenever the playhead moves (the view, renders and video export alike), and the
//! settings' ◆ buttons key, delete and step between keys.

use crate::app::App;
use crate::paramkeys::{self, KeyClick, KeyVal, Mark};

/// Whose setting a key belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyOwner {
    /// An effect node (its id in the graph).
    Fx(u32),
    /// An extra light (its id in the scene).
    Light(u64),
}

/// Put the values keyed for `frame` on the effects and the lights.
pub fn apply_keys(graph: &mut crate::effects::EffectGraph, lights: &mut [crate::lightobj::LightObj], frame: f32) {
    for (nid, tracks) in &graph.keys {
        let Some(n) = graph.nodes.iter_mut().find(|n| n.id == *nid) else { continue };
        for (pid, keys) in tracks {
            if let Some(v) = paramkeys::value_at(keys, frame) {
                n.set_param(pid, crate::effects::PVal::from(&v));
            }
        }
    }
    for l in lights {
        for (pid, keys) in &l.keys {
            if let Some(v) = paramkeys::value_at(keys, frame) {
                crate::lightobj::light_set(&mut l.light, pid, &v);
            }
        }
    }
}

impl App {
    /// Put the keyed values of the playhead's frame on the effects and lights. Only when the
    /// playhead moved since the last time (or `force`): a value changed by hand stays until then,
    /// like a bone's.
    pub fn apply_param_keys(&mut self, force: bool) {
        let f = self.scene.frame;
        if !force && (f - self.param_keys_frame).abs() < 1e-4 {
            return;
        }
        // an effect edit not recorded yet gets its undo step before the keys change values
        self.record_look();
        self.param_keys_frame = f;
        apply_keys(&mut self.graph, &mut self.scene.lights, f);
        self.look_keyed_seen();
    }

    /// A setting's value now.
    pub fn param_value(&self, owner: KeyOwner, pid: &str) -> Option<KeyVal> {
        match owner {
            KeyOwner::Fx(id) => self.graph.node(id)?.get_param(pid).map(KeyVal::from),
            KeyOwner::Light(id) => crate::lightobj::light_get(&self.scene.lights[self.scene.light_by_id(id)?].light, pid),
        }
    }

    fn tracks(&self, owner: KeyOwner) -> Option<&paramkeys::Tracks> {
        match owner {
            KeyOwner::Fx(id) => self.graph.keys.get(&id),
            KeyOwner::Light(id) => Some(&self.scene.lights[self.scene.light_by_id(id)?].keys),
        }
    }

    fn tracks_mut(&mut self, owner: KeyOwner) -> Option<&mut paramkeys::Tracks> {
        match owner {
            KeyOwner::Fx(id) => {
                self.graph.node(id)?;
                Some(self.graph.keys.entry(id).or_default())
            }
            KeyOwner::Light(id) => {
                let k = self.scene.light_by_id(id)?;
                Some(&mut self.scene.lights[k].keys)
            }
        }
    }

    /// A setting's ◆ state, and the interpolation of its key at the playhead (if any).
    pub fn param_mark(&self, owner: KeyOwner, pid: &str) -> (Mark, Option<paramkeys::Interp>) {
        let Some(now) = self.param_value(owner, pid) else { return (Mark::None, None) };
        let tracks = self.tracks(owner);
        let keys = tracks.and_then(|t| t.get(pid));
        let here = tracks.and_then(|t| paramkeys::key_at(t, pid, self.key_frame())).map(|k| k.interp);
        (paramkeys::mark(keys, self.scene.frame, &now), here)
    }

    /// Do what a ◆ click asked for.
    pub fn param_key(&mut self, owner: KeyOwner, pid: &str, click: KeyClick) {
        let frame = self.key_frame();
        let label = crate::params::find(pid).map(|p| p.label).unwrap_or("setting");
        match click {
            KeyClick::Set => {
                let Some(v) = self.param_value(owner, pid) else { return };
                self.checkpoint();
                if let Some(t) = self.tracks_mut(owner) {
                    paramkeys::set_key(t, pid, frame, v, None);
                }
                self.set_status(format!("Keyed {label} at frame {frame}"));
            }
            KeyClick::Delete => {
                self.checkpoint();
                if self.tracks_mut(owner).is_some_and(|t| paramkeys::remove_key(t, pid, frame)) {
                    self.set_status(format!("Deleted the {label} key at frame {frame}"));
                }
            }
            KeyClick::Interp(ip) => {
                self.checkpoint();
                if let Some(k) = self.tracks_mut(owner).and_then(|t| t.get_mut(pid)).and_then(|keys| keys.iter_mut().find(|k| k.frame == frame)) {
                    k.interp = ip;
                }
                self.set_status(format!("{label}: {} to the next key", ip.label()));
            }
            KeyClick::Clear => {
                self.checkpoint();
                if let Some(t) = self.tracks_mut(owner) {
                    t.remove(pid);
                }
                self.set_status(format!("Removed every {label} key"));
            }
            KeyClick::Prev | KeyClick::Next => {
                let to = self.tracks(owner).and_then(|t| t.get(pid)).and_then(|keys| paramkeys::neighbour(keys, frame, click == KeyClick::Next));
                match to {
                    Some(f) => self.go_to_frame(f),
                    None => self.set_status(if click == KeyClick::Next { "No later key" } else { "No earlier key" }),
                }
            }
        }
        if let KeyOwner::Fx(id) = owner {
            if self.graph.keys.get(&id).is_some_and(|t| t.is_empty()) {
                self.graph.keys.remove(&id);
            }
        }
    }

    /// Move the playhead to a frame (like clicking the timeline): the keyed values show.
    pub fn go_to_frame(&mut self, f: u32) {
        // like every other playhead move: an edit not keyed stays on its frame
        self.scene.user_set_frame(f as f32);
        self.apply_param_keys(true);
    }

    /// The ◆ of one setting, drawn in `ui`; does what it's asked.
    pub fn key_diamond(&mut self, ui: &mut egui::Ui, owner: KeyOwner, pid: &str) {
        let (m, here) = self.param_mark(owner, pid);
        if let Some(c) = paramkeys::diamond(ui, m, here) {
            self.param_key(owner, pid, c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::{EffectGraph, NodeKind};
    use crate::paramkeys::{set_key, Interp};

    #[test]
    fn keyed_bloom_and_a_blinking_light_take_their_values_at_each_frame() {
        // If this fails, keyed effect or light settings don't change as the playhead moves (in
        // the view or in a video export), a Step key fades instead of blinking, or keys of one
        // effect land on another.
        let mut g = EffectGraph::empty();
        let bloom = g.add(NodeKind::Bloom, [0.0, 0.0]);
        let other = g.add(NodeKind::Bloom, [0.0, 0.0]);
        let t = g.keys.entry(bloom).or_default();
        set_key(t, "fx.bloom.intensity", 0, KeyVal::F(0.5), None);
        set_key(t, "fx.bloom.intensity", 100, KeyVal::F(3.0), None);
        let mut lights = vec![crate::lightobj::LightObj::new(crate::material::SceneLight::new(crate::material::LightKind::Spot))];
        for (f, on) in [(0, true), (15, false), (30, true), (45, false)] {
            set_key(&mut lights[0].keys, "light.enabled", f, KeyVal::B(on), Some(Interp::Step));
        }
        set_key(&mut lights[0].keys, "light.intensity", 0, KeyVal::F(1.0), Some(Interp::Step));
        set_key(&mut lights[0].keys, "light.intensity", 30, KeyVal::F(8.0), None);
        apply_keys(&mut g, &mut lights, 50.0);
        assert!((g.node(bloom).unwrap().f("Intensity") - 1.75).abs() < 1e-4);
        assert_eq!(g.node(other).unwrap().f("Intensity"), crate::effects::Node::new(9, NodeKind::Bloom, [0.0, 0.0]).f("Intensity"), "the other bloom keeps its own value");
        assert!(!lights[0].light.enabled && lights[0].light.intensity == 8.0);
        apply_keys(&mut g, &mut lights, 29.0);
        assert!(!lights[0].light.enabled && lights[0].light.intensity == 1.0, "step holds the value until the next key");
        apply_keys(&mut g, &mut lights, 31.0);
        assert!(lights[0].light.enabled);
    }
}
