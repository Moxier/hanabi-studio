//! The timeline's "Effects" and "Lights" lanes: one row per keyed effect or light setting
//! (TrackId::FxParam / TrackId::LightParam). Their keys are selected, moved, copied by
//! dragging, deleted and given Linear / Ease / Step like any other key, and the Curves view
//! plots a setting's value (see `param_curves`).

use crate::app::App;
use crate::motion::TrackId;
use crate::paramkeys::{Interp, PKey};
use crate::ui::keying::KeyOwner;

/// Whose setting a track is, and the setting's ID.
pub fn param_of(t: &TrackId) -> Option<(KeyOwner, &str)> {
    match t {
        TrackId::FxParam(id, pid) => Some((KeyOwner::Fx(*id), pid.as_str())),
        TrackId::LightParam(id, pid) => Some((KeyOwner::Light(*id), pid.as_str())),
        _ => None,
    }
}

/// Delete (`to` None), move or copy (`keep`) the key at `from` of a list in frame order. True
/// when there was a key at `from`.
pub fn key_op(v: &mut Vec<PKey>, from: u32, to: Option<u32>, keep: bool) -> bool {
    let Some(i) = v.iter().position(|k| k.frame == from) else { return false };
    let Some(to) = to else {
        v.remove(i);
        return true;
    };
    if to == from {
        return true;
    }
    let mut k = if keep { v[i].clone() } else { v.remove(i) };
    k.frame = to;
    v.retain(|x| x.frame != to);
    let p = v.partition_point(|x| x.frame < to);
    v.insert(p, k);
    true
}

impl App {
    /// The keys of an effect or light setting's track.
    pub fn param_track_keys(&self, t: &TrackId) -> Option<&Vec<PKey>> {
        match t {
            TrackId::FxParam(id, pid) => self.graph.keys.get(id)?.get(pid),
            TrackId::LightParam(id, pid) => self.scene.lights[self.scene.light_by_id(*id)?].keys.get(pid),
            _ => None,
        }
    }

    fn param_track_keys_mut(&mut self, t: &TrackId) -> Option<&mut Vec<PKey>> {
        match t {
            TrackId::FxParam(id, pid) => self.graph.keys.get_mut(id)?.get_mut(pid),
            TrackId::LightParam(id, pid) => {
                let i = self.scene.light_by_id(*id)?;
                self.scene.lights[i].keys.get_mut(pid)
            }
            _ => None,
        }
    }

    /// Key frames of an effect or light setting's track.
    pub fn param_track_frames(&self, t: &TrackId) -> Vec<u32> {
        self.param_track_keys(t).map(|v| v.iter().map(|k| k.frame).collect()).unwrap_or_default()
    }

    /// Delete / move / copy a key of an effect or light setting (see `key_op`). A setting left
    /// without keys loses its row.
    pub fn param_key_op(&mut self, t: &TrackId, from: u32, to: Option<u32>, keep: bool) -> bool {
        let r = self.param_track_keys_mut(t).is_some_and(|v| key_op(v, from, to, keep));
        self.prune_param_tracks();
        self.param_keys_frame = -1.0;
        r
    }

    /// Run `f` on the key list of every setting track, for tools that rework keys in place.
    pub fn param_keys_mut_each(&mut self, t: &TrackId, f: impl FnOnce(&mut Vec<PKey>)) {
        if let Some(v) = self.param_track_keys_mut(t) {
            f(v);
        }
        self.prune_param_tracks();
        self.param_keys_frame = -1.0;
    }

    /// Drop settings left without keys, and effects left without keyed settings.
    pub fn prune_param_tracks(&mut self) {
        for t in self.graph.keys.values_mut() {
            t.retain(|_, v| !v.is_empty());
        }
        self.graph.keys.retain(|_, t| !t.is_empty());
        for l in &mut self.scene.lights {
            l.keys.retain(|_, v| !v.is_empty());
        }
    }

    /// Give the selected effect and light keys an interpolation. Returns how many changed.
    pub fn set_selected_param_interp(&mut self, ip: Interp) -> usize {
        let keys: Vec<(TrackId, u32)> = self.sel_keys.iter().filter(|k| param_of(&k.0).is_some()).cloned().collect();
        if keys.is_empty() {
            return 0;
        }
        self.checkpoint();
        let mut n = 0;
        for (t, f) in keys {
            if let Some(k) = self.param_track_keys_mut(&t).and_then(|v| v.iter_mut().find(|k| k.frame == f)) {
                k.interp = ip;
                n += 1;
            }
        }
        self.param_keys_frame = -1.0;
        self.set_status(format!("{} to the next key on {n} key(s)", ip.label()));
        n
    }

    /// The interpolation the selected effect and light keys share (None: mixed or none).
    pub fn selected_param_interp(&self) -> Option<Interp> {
        let mut out = None;
        for (t, f) in &self.sel_keys {
            let Some(k) = self.param_track_keys(t).and_then(|v| v.iter().find(|k| k.frame == *f)) else { continue };
            match out {
                None => out = Some(k.interp),
                Some(i) if i != k.interp => return None,
                _ => {}
            }
        }
        out
    }

    /// A setting row's name: "Bloom · Intensity", "Spot 1 · Turned on".
    pub fn param_track_label(&self, t: &TrackId) -> String {
        let Some((owner, pid)) = param_of(t) else { return String::new() };
        let what = crate::params::find(pid).map(|p| p.label.to_string()).unwrap_or_else(|| pid.to_string());
        let who = match owner {
            KeyOwner::Fx(id) => self.graph.node(id).map(|n| n.kind.info().title.to_string()).unwrap_or_else(|| "Effect".into()),
            KeyOwner::Light(id) => self.scene.light_by_id(id).map(|i| self.scene.lights[i].light.name.clone()).unwrap_or_else(|| "Light".into()),
        };
        format!("{who} · {what}")
    }

    /// The keyed effect settings (one track each, in the effects' order) and keyed light
    /// settings (in the Scene list's order).
    pub fn param_rows(&self) -> (Vec<TrackId>, Vec<TrackId>) {
        let mut fx = Vec::new();
        for n in &self.graph.nodes {
            if let Some(t) = self.graph.keys.get(&n.id) {
                fx.extend(t.iter().filter(|(_, v)| !v.is_empty()).map(|(pid, _)| TrackId::FxParam(n.id, pid.clone())));
            }
        }
        let mut lights = Vec::new();
        for l in &self.scene.lights {
            lights.extend(l.keys.iter().filter(|(_, v)| !v.is_empty()).map(|(pid, _)| TrackId::LightParam(l.id, pid.clone())));
        }
        (fx, lights)
    }
}

/// The value range a lane needs for `vals` (at least `min_span` tall, with a margin).
fn value_range(vals: impl Iterator<Item = f32>, min_span: f32) -> (f32, f32) {
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for v in vals {
        lo = lo.min(v);
        hi = hi.max(v);
    }
    if lo > hi {
        (lo, hi) = (0.0, 0.0);
    }
    if hi - lo < min_span {
        let c = (hi + lo) * 0.5;
        (lo, hi) = (c - min_span * 0.5, c + min_span * 0.5);
    }
    let pad = (hi - lo) * 0.08;
    (lo - pad, hi + pad)
}

impl App {
    /// The effect or light setting the Curves view plots: the one being dragged, else the
    /// active key's, else the first selected one's.
    pub fn curve_param_track(&self) -> Option<TrackId> {
        if let Some(d) = &self.tl.param_drag {
            return Some(d.track.clone());
        }
        let active = self.active_key.as_ref().filter(|k| param_of(&k.0).is_some() && self.sel_keys.contains(k)).map(|k| k.0.clone());
        active.or_else(|| self.sel_keys.iter().find(|k| param_of(&k.0).is_some()).map(|k| k.0.clone())).filter(|t| self.param_track_keys(t).is_some())
    }

    /// Curves mode for one effect or light setting: its value over time, keys as dots (drag
    /// up / down: the value of a number; sideways: the frame), and the selected key's
    /// interpolation on the left.
    #[allow(clippy::too_many_arguments)]
    pub fn param_curves(&mut self, ui: &mut egui::Ui, track: TrackId, label: egui::Rect, plot: egui::Rect, ppf: f32, fx: impl Fn(f32) -> f32, xf: impl Fn(f32) -> f32, grid: &[(f32, bool)], marker_lines: &[f32]) {
        use crate::paramkeys::{value_at, KeyVal};
        use crate::ui::theme;
        use egui::{pos2, vec2, RichText, Stroke};
        let Some(keys) = self.param_track_keys(&track).cloned() else { return };
        let name = self.param_track_label(&track);
        let numeric = keys.first().is_some_and(|k| matches!(k.v, KeyVal::F(_)));
        // the key the left column edits: the active one, else the first selected one on this row
        let sel_frame = self.active_key.as_ref().filter(|k| k.0 == track).map(|k| k.1).or_else(|| self.sel_keys.iter().find(|k| k.0 == track).map(|k| k.1));
        let sel_interp = sel_frame.and_then(|f| keys.iter().find(|k| k.frame == f)).map(|k| k.interp);
        let mut col = ui.new_child(egui::UiBuilder::new().max_rect(label.shrink2(vec2(8.0, 6.0))).layout(egui::Layout::top_down(egui::Align::Min)));
        let mut set_interp = None;
        (|ui: &mut egui::Ui| {
            ui.spacing_mut().item_spacing.y = theme::SP_1;
            ui.label(RichText::new(&name).size(theme::TEXT_SM).strong());
            match (sel_frame, sel_interp) {
                (Some(f), Some(cur)) => {
                    ui.label(RichText::new(format!("Key at frame {f} · to the next key")).size(theme::TEXT_SM).color(theme::TEXT_DIM));
                    ui.horizontal(|ui| {
                        for ip in Interp::ALL {
                            if ui.radio(cur == ip, ip.label()).clicked() {
                                set_interp = Some(ip);
                            }
                        }
                    });
                }
                _ => {
                    ui.label(RichText::new("Click a key to set its interpolation").size(theme::TEXT_SM).color(theme::TEXT_DIM));
                }
            }
            theme::hint(ui, if numeric { "Drag a key: up/down = value, sideways = frame. Shift: no snapping." } else { "Drag a key sideways to change its frame. Shift: no snapping." });
        })(&mut col);
        if let Some(ip) = set_interp {
            self.set_selected_param_interp(ip);
        }
        let pp = ui.painter_at(plot);
        for &(x, bar) in grid {
            pp.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(1.0, theme::ACCENT2.linear_multiply(if bar { 0.22 } else { 0.09 })));
        }
        for &x in marker_lines {
            pp.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(1.0, theme::KEY.linear_multiply(0.35)));
        }
        // samples over the visible frames, keys exact (a step jumps straight up)
        let (vf, vt) = (xf(plot.left() - 4.0).floor().max(0.0) as u32, xf(plot.right() + 4.0).ceil() as u32);
        let step = ((2.0 / ppf).ceil() as u32).max(1);
        let mut frames: Vec<u32> = (vf..=vt).step_by(step as usize).collect();
        for k in &keys {
            frames.push(k.frame);
            frames.push(k.frame.saturating_sub(1));
        }
        frames.sort_unstable();
        frames.dedup();
        let samples: Vec<(f32, f32)> = frames.iter().filter_map(|&f| value_at(&keys, f as f32).map(|v| (f as f32, v.scalar()))).collect();
        let (mut lo, mut hi) = value_range(samples.iter().map(|s| s.1).chain(keys.iter().map(|k| k.v.scalar())), 1.0);
        if let Some(fr) = self.tl.curve_frozen.as_ref().and_then(|f| f.first()).copied() {
            (lo, hi) = fr;
        }
        if self.tl.param_drag.is_some() && self.tl.curve_frozen.is_none() {
            self.tl.curve_frozen = Some(vec![(lo, hi)]);
        }
        let inner = plot.shrink2(vec2(0.0, 8.0));
        let y = |v: f32| inner.bottom() - (v - lo) / (hi - lo).max(1e-6) * inner.height();
        let units_per_px = (hi - lo).max(1e-6) / inner.height().max(1.0);
        // value lines
        let span = hi - lo;
        let raw = span / 4.0;
        let mag = 10f32.powf(raw.log10().floor());
        let nice = [1.0, 2.0, 5.0, 10.0].iter().map(|m| m * mag).find(|s| *s >= raw).unwrap_or(raw);
        let mut v = (lo / nice).ceil() * nice;
        while v <= hi {
            pp.line_segment([pos2(plot.left(), y(v)), pos2(plot.right(), y(v))], Stroke::new(1.0, if v.abs() < nice * 1e-3 { theme::BG3 } else { theme::BG2 }));
            let txt = if nice >= 1.0 { format!("{v:.0}") } else { format!("{v:.2}") };
            pp.text(pos2(plot.left() + 4.0, y(v) - 1.0), egui::Align2::LEFT_BOTTOM, txt, egui::FontId::monospace(theme::TEXT_XS), theme::TEXT_DIM);
            v += nice;
        }
        pp.text(pos2(plot.right() - 6.0, plot.top() + 3.0), egui::Align2::RIGHT_TOP, &name, egui::FontId::proportional(theme::TEXT_XS), theme::TEXT_DIM);
        let pts: Vec<egui::Pos2> = samples.iter().map(|&(f, v)| pos2(fx(f), y(v))).collect();
        if pts.len() > 1 {
            pp.add(egui::Shape::line(pts, Stroke::new(1.6, theme::KEY)));
        }
        let drag_view = self.tl.param_drag.as_ref().map(|d| (d.orig.frame, d.df));
        let key_pts: Vec<(u32, egui::Pos2)> = keys.iter().map(|k| (k.frame, pos2(fx(k.frame as f32), y(k.v.scalar())))).collect();
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let near = |mp: egui::Pos2| key_pts.iter().filter(|k| (k.1 - mp).length() < 7.0).min_by(|a, b| (a.1 - mp).length().total_cmp(&(b.1 - mp).length())).copied();
        let hover = pointer.filter(|p| plot.contains(*p)).and_then(near);
        for &(f, mut pt) in &key_pts {
            if let Some((of, df)) = drag_view {
                if of == f {
                    pt.x = fx((of as i64 + df as i64).max(0) as f32);
                }
            }
            let is_sel = self.sel_keys.iter().any(|k| k.0 == track && k.1 == f);
            let hot = hover.is_some_and(|h| h.0 == f);
            let r = if is_sel || hot { 4.5 } else { 3.2 };
            pp.circle(pt, r, if is_sel { theme::TEXT_HI } else { theme::KEY }, Stroke::new(1.0, theme::DOT_EDGE));
        }
        let x = fx(self.scene.frame);
        if x >= plot.left() {
            pp.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(1.5, theme::ACCENT));
        }
        if let Some(s) = self.tl.snap_line.filter(|_| self.tl.param_drag.is_some()) {
            pp.line_segment([pos2(fx(s as f32), plot.top()), pos2(fx(s as f32), plot.bottom())], Stroke::new(2.0, theme::KEY));
        }
        // interaction
        let resp = ui.interact(plot, ui.scope_id().with("param_curves_plot"), egui::Sense::click_and_drag());
        match hover {
            Some((f, _)) => {
                let v = keys.iter().find(|k| k.frame == f).map(|k| k.v.scalar()).unwrap_or(0.0);
                resp.clone().on_hover_text(format!("{name} · frame {f} · {v:.3}"));
            }
            None => {
                resp.clone().on_hover_text("Click a key to select it · drag empty space to scrub");
            }
        }
        let mods = ui.input(|i| i.modifiers);
        if resp.clicked() {
            match hover {
                Some((f, _)) => {
                    let k = (track.clone(), f);
                    if mods.shift || mods.command {
                        if let Some(i) = self.sel_keys.iter().position(|x| *x == k) {
                            self.sel_keys.remove(i);
                        } else {
                            self.sel_keys.push(k.clone());
                        }
                    } else {
                        self.sel_keys = vec![k.clone()];
                    }
                    if self.sel_keys.contains(&k) {
                        self.active_key = Some(k);
                    }
                }
                None => {
                    if let Some(mp) = resp.interact_pointer_pos() {
                        self.scene.user_set_frame(xf(mp.x).round());
                    }
                }
            }
        }
        if resp.drag_started_by(egui::PointerButton::Primary) {
            let origin = ui.input(|i| i.pointer.press_origin());
            match (origin.and_then(near), origin) {
                (Some((f, _)), Some(mp)) => {
                    if let Some(orig) = keys.iter().find(|k| k.frame == f).cloned() {
                        self.sel_keys = vec![(track.clone(), f)];
                        self.active_key = Some((track.clone(), f));
                        self.tl.param_drag = Some(crate::app::ParamDrag { track: track.clone(), orig, start: mp, units_per_px, df: 0, dv: 0.0, checkpointed: false });
                        self.tl.curve_frozen = Some(vec![(lo, hi)]);
                    }
                }
                (None, Some(mp)) => {
                    self.tl.curve_scrub = true;
                    self.scene.user_set_frame(xf(mp.x).round());
                }
                _ => {}
            }
        }
        if resp.dragged() {
            if let Some(mp) = ui.input(|i| i.pointer.hover_pos()) {
                if self.tl.curve_scrub {
                    self.scene.user_set_frame(xf(mp.x).round());
                }
                let snap = self.tl.snap && !mods.shift;
                let mut target = None;
                if let Some(d) = self.tl.param_drag.as_mut() {
                    let raw = (mp.x - d.start.x) / ppf;
                    d.df = raw.round() as i32;
                    d.dv = if numeric { -(mp.y - d.start.y) * d.units_per_px } else { 0.0 };
                    target = Some((d.orig.frame as f32 + raw, d.orig.frame));
                }
                self.tl.snap_line = None;
                if let (Some((t, of)), true) = (target, snap) {
                    if let Some(s) = self.snap_frame(t, (8.0 / ppf).max(0.5)) {
                        if let Some(d) = self.tl.param_drag.as_mut() {
                            d.df = s as i32 - of as i32;
                        }
                        self.tl.snap_line = Some(s);
                    }
                }
                self.apply_param_drag(false);
            }
        }
        if resp.drag_stopped() {
            self.tl.curve_scrub = false;
            self.tl.snap_line = None;
            self.apply_param_drag(true);
            self.tl.param_drag = None;
            self.tl.curve_frozen = None;
        }
    }

    /// Write the dragged key's new value now (the view follows live); on release also move it
    /// to its new frame.
    fn apply_param_drag(&mut self, finish: bool) {
        let Some(d) = self.tl.param_drag.as_ref() else { return };
        let (track, orig, df, dv) = (d.track.clone(), d.orig.clone(), d.df, d.dv);
        if df == 0 && dv.abs() < 1e-6 && !d.checkpointed {
            return;
        }
        if !d.checkpointed {
            self.checkpoint();
            if let Some(d) = self.tl.param_drag.as_mut() {
                d.checkpointed = true;
            }
        }
        let mut v = orig.v.clone();
        if let crate::paramkeys::KeyVal::F(x) = &mut v {
            *x += dv;
            // a setting's own limits (e.g. no negative intensity)
            if let Some(def) = param_of(&track).and_then(|(_, pid)| crate::params::find(pid)) {
                if let crate::params::ParamType::Float { min, max } = def.ty {
                    *x = x.clamp(min, max);
                }
            }
        }
        if let Some(k) = self.param_track_keys_mut(&track).and_then(|keys| keys.iter_mut().find(|k| k.frame == orig.frame)) {
            k.v = v;
        }
        self.param_keys_frame = -1.0;
        if finish {
            let to = (orig.frame as i64 + df as i64).max(0) as u32;
            if to != orig.frame {
                self.param_key_op(&track, orig.frame, Some(to), false);
            }
            self.sel_keys = vec![(track.clone(), to)];
            self.active_key = Some((track.clone(), to));
            let what = self.param_track_label(&track);
            let when = if to != orig.frame { format!(", frame {} → {to}", orig.frame) } else { String::new() };
            self.set_status(format!("{what}: {:+.3}{when}", dv));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paramkeys::KeyVal;

    fn keys(frames: &[u32]) -> Vec<PKey> {
        frames.iter().map(|&frame| PKey { frame, v: KeyVal::F(frame as f32), interp: Interp::Linear }).collect()
    }

    #[test]
    fn effect_and_light_keys_move_copy_and_delete_in_frame_order() {
        // If this fails, dragging an effect or light key in the timeline loses it, leaves the
        // keys out of order (the value would jump about), or Alt+drag moves instead of copying.
        let mut v = keys(&[0, 10, 20]);
        assert!(key_op(&mut v, 0, Some(15), false));
        assert_eq!(v.iter().map(|k| k.frame).collect::<Vec<_>>(), [10, 15, 20]);
        assert_eq!(v[1].v, KeyVal::F(0.0), "the key keeps its value when moved");
        assert!(key_op(&mut v, 20, Some(5), true));
        assert_eq!(v.iter().map(|k| k.frame).collect::<Vec<_>>(), [5, 10, 15, 20]);
        assert!(key_op(&mut v, 10, Some(15), false), "a key dropped on another replaces it");
        assert_eq!(v.iter().map(|k| (k.frame, k.v.clone())).collect::<Vec<_>>(), [(5, KeyVal::F(20.0)), (15, KeyVal::F(10.0)), (20, KeyVal::F(20.0))]);
        assert!(key_op(&mut v, 5, None, false) && !key_op(&mut v, 5, None, false));
        assert_eq!(v.len(), 2);
    }
}
