//! Timeline "Curves" mode: the selected bones' rotation (degrees) and position values plotted
//! over time. Keys are dots on the curves: drag sideways to change their frame, up and down to
//! change their value.

use crate::app::{App, CurveDrag};
use crate::motion::{euler_deg, quat_from_euler_deg, TrackId};
use crate::ui::theme;
use egui::{pos2, vec2, Color32, Pos2, Rect, RichText, Sense, Stroke};

/// Most bones plotted at once (the active bone first).
const MAX_BONES: usize = 4;
const CH_NAMES: [&str; 6] = ["Rotation X", "Rotation Y", "Rotation Z", "Position X", "Position Y", "Position Z"];

fn ch_color(ch: usize) -> Color32 {
    [theme::AXIS_X, theme::AXIS_Y, theme::AXIS_Z][ch % 3]
}

/// The six channel values of a pose: rotation as degrees, then position.
fn values(p: glam::Vec3, r: glam::Quat) -> [f32; 6] {
    let e = euler_deg(r);
    [e.x, e.y, e.z, p.x, p.y, p.z]
}

/// One lane of the plot (rotation or position) with its value range.
struct Lane {
    rect: Rect,
    rot: bool,
    lo: f32,
    hi: f32,
}

impl Lane {
    fn y(&self, v: f32) -> f32 {
        let r = self.rect.shrink2(vec2(0.0, 6.0));
        r.bottom() - (v - self.lo) / (self.hi - self.lo).max(1e-6) * r.height()
    }
    fn units_per_px(&self) -> f32 {
        (self.hi - self.lo).max(1e-6) / (self.rect.height() - 12.0).max(1.0)
    }
}

impl App {
    #[allow(clippy::too_many_arguments)]
    pub fn curves_view(&mut self, ui: &mut egui::Ui, height: f32, full: Rect, keys_left: f32, ppf: f32, scroll: f32, grid: &[(f32, bool)], marker_lines: &[f32]) {
        let (area, _) = ui.allocate_exact_size(vec2(full.width(), height), Sense::hover());
        let fx = move |f: f32| keys_left + (f - scroll) * ppf;
        let xf = move |x: f32| ((x - keys_left) / ppf + scroll).max(0.0);
        let label = Rect::from_min_max(area.min, pos2(keys_left, area.bottom()));
        let plot = Rect::from_min_max(pos2(keys_left, area.top()), area.max);
        let p = ui.painter_at(area);
        p.rect_filled(area, 0.0, theme::BG1);
        p.rect_filled(label, 0.0, theme::BG2);

        // ── left column: which bones, which channels
        let bones: Vec<usize> = self.selected_bones();
        let mi = self.anim_model();
        // a detached child, so the column doesn't move the timeline's layout cursor
        let mut col = ui.new_child(egui::UiBuilder::new().max_rect(label.shrink2(vec2(8.0, 6.0))).layout(egui::Layout::top_down(egui::Align::Min)));
        (|ui: &mut egui::Ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            let names: Vec<String> = match mi {
                Some(mi) => bones.iter().take(MAX_BONES).map(|&b| self.scene.models[mi].data.bones[b].name.clone()).collect(),
                None => Vec::new(),
            };
            if names.is_empty() {
                ui.label(RichText::new("Curves of the selected bones").size(11.5).color(theme::TEXT_DIM));
            } else {
                let more = bones.len().saturating_sub(MAX_BONES);
                let mut t = names.join(", ");
                if more > 0 {
                    t.push_str(&format!(" +{more} more"));
                }
                ui.label(RichText::new(t).size(11.5).strong()).on_hover_text("The active bone is drawn brightest; up to 4 bones are shown");
            }
            for (row, base) in [("Rotation", 0usize), ("Position", 3usize)] {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    ui.add_sized(vec2(52.0, 16.0), egui::Label::new(RichText::new(row).size(11.0).color(theme::TEXT_DIM)));
                    for k in 0..3 {
                        let ch = base + k;
                        let on = self.tl.curve_ch[ch];
                        let txt = RichText::new(["X", "Y", "Z"][k]).size(11.0).strong().color(if on { ch_color(ch) } else { theme::TEXT_DIM });
                        if ui.add(egui::Button::selectable(on, txt).frame_when_inactive(true).min_size(vec2(22.0, 16.0))).on_hover_text(format!("Show or hide {} (no shortcut)", CH_NAMES[ch])).clicked() {
                            self.tl.curve_ch[ch] = !on;
                            self.tl.curve_frozen = None;
                        }
                    }
                });
            }
            ui.label(RichText::new("Drag a key: sideways = frame, up / down = value. Shift: no snapping.").size(10.5).color(theme::TEXT_DIM));
        })(&mut col);

        // ── plot background: beats, markers
        let pp = ui.painter_at(plot);
        for &(x, bar) in grid {
            pp.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(1.0, theme::ACCENT2.linear_multiply(if bar { 0.22 } else { 0.09 })));
        }
        for &x in marker_lines {
            pp.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(1.0, theme::KEY.linear_multiply(0.35)));
        }
        let Some(mi) = mi.filter(|_| !bones.is_empty()) else {
            pp.text(plot.center(), egui::Align2::CENTER_CENTER, "Select one or more bones to see their curves", egui::FontId::proportional(13.0), theme::TEXT_DIM);
            return;
        };
        let rot_on = self.tl.curve_ch[..3].iter().any(|&c| c);
        let pos_on = self.tl.curve_ch[3..].iter().any(|&c| c);
        if !rot_on && !pos_on {
            pp.text(plot.center(), egui::Align2::CENTER_CENTER, "Turn on a channel on the left (X, Y or Z)", egui::FontId::proportional(13.0), theme::TEXT_DIM);
            return;
        }

        // ── sample the curves over the visible frames (keys are exact sample points)
        let names: Vec<String> = bones.iter().take(MAX_BONES).map(|&b| self.scene.models[mi].data.bones[b].name.clone()).collect();
        let (vf, vt) = (xf(plot.left() - 4.0).floor().max(0.0) as u32, xf(plot.right() + 4.0).ceil() as u32);
        let step = ((2.0 / ppf).ceil() as u32).max(1);
        // per bone: samples (frame, values) and key frames
        let mut series: Vec<(String, Vec<(u32, [f32; 6])>, Vec<u32>)> = Vec::new();
        {
            let motion = &self.scene.models[mi].motion;
            for name in &names {
                let Some(keys) = motion.bones.get(name).filter(|v| !v.is_empty()) else {
                    series.push((name.clone(), Vec::new(), Vec::new()));
                    continue;
                };
                let kf: Vec<u32> = keys.iter().map(|k| k.frame).filter(|f| *f + 1 >= vf && *f <= vt + 1).collect();
                let mut frames: Vec<u32> = (vf..=vt).step_by(step as usize).collect();
                frames.extend(kf.iter().copied());
                frames.sort_unstable();
                frames.dedup();
                let mut out: Vec<(u32, [f32; 6])> = Vec::with_capacity(frames.len());
                let mut prev: Option<[f32; 6]> = None;
                for f in frames {
                    let Some((pv, rv)) = motion.eval_bone(name, f as f32) else { continue };
                    let mut v = values(pv, rv);
                    // keep rotation curves continuous across ±180°
                    if let Some(pr) = prev {
                        for c in 0..3 {
                            while v[c] - pr[c] > 180.0 {
                                v[c] -= 360.0;
                            }
                            while v[c] - pr[c] < -180.0 {
                                v[c] += 360.0;
                            }
                        }
                    }
                    prev = Some(v);
                    out.push((f, v));
                }
                series.push((name.clone(), out, kf));
            }
        }

        // ── lanes and their value ranges (frozen while a key is dragged)
        let mut lanes: Vec<Lane> = Vec::new();
        let gap = 6.0;
        let kinds: Vec<bool> = [rot_on.then_some(true), pos_on.then_some(false)].into_iter().flatten().collect();
        let lane_h = (plot.height() - gap * (kinds.len() as f32 - 1.0)) / kinds.len() as f32;
        for (i, &rot) in kinds.iter().enumerate() {
            let top = plot.top() + i as f32 * (lane_h + gap);
            let rect = Rect::from_min_max(pos2(plot.left(), top), pos2(plot.right(), top + lane_h));
            let chs = if rot { 0..3 } else { 3..6 };
            let (mut lo, mut hi) = (f32::MAX, f32::MIN);
            for (_, s, _) in &series {
                for (_, v) in s {
                    for c in chs.clone().filter(|&c| self.tl.curve_ch[c]) {
                        lo = lo.min(v[c]);
                        hi = hi.max(v[c]);
                    }
                }
            }
            if lo > hi {
                (lo, hi) = (0.0, 0.0);
            }
            let min_span = if rot { 10.0 } else { 0.5 };
            if hi - lo < min_span {
                let c = (hi + lo) * 0.5;
                (lo, hi) = (c - min_span * 0.5, c + min_span * 0.5);
            }
            let pad = (hi - lo) * 0.08;
            let (mut lo, mut hi) = (lo - pad, hi + pad);
            if let Some(fr) = self.tl.curve_frozen.as_ref().and_then(|f| f.get(i)).copied() {
                (lo, hi) = fr;
            }
            lanes.push(Lane { rect, rot, lo, hi });
        }
        if self.tl.curve_drag.is_some() && self.tl.curve_frozen.is_none() {
            self.tl.curve_frozen = Some(lanes.iter().map(|l| (l.lo, l.hi)).collect());
        }

        // ── draw lanes: value lines with labels, then curves, then keys
        for l in &lanes {
            pp.rect_filled(l.rect, 0.0, Color32::from_rgb(24, 26, 32));
            let span = l.hi - l.lo;
            let raw = span / 4.0;
            let mag = 10f32.powf(raw.log10().floor());
            let nice = [1.0, 2.0, 5.0, 10.0].iter().map(|m| m * mag).find(|s| *s >= raw).unwrap_or(raw);
            let mut v = (l.lo / nice).ceil() * nice;
            while v <= l.hi {
                let y = l.y(v);
                let zero = v.abs() < nice * 1e-3;
                pp.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.0, if zero { theme::BG3 } else { theme::BG2 }));
                let txt = if l.rot { format!("{v:.0}°") } else if nice >= 1.0 { format!("{v:.0}") } else { format!("{v:.1}") };
                pp.text(pos2(plot.left() + 4.0, y - 1.0), egui::Align2::LEFT_BOTTOM, txt, egui::FontId::monospace(9.5), theme::TEXT_DIM);
                v += nice;
            }
            pp.text(pos2(plot.right() - 6.0, l.rect.top() + 3.0), egui::Align2::RIGHT_TOP, if l.rot { "Rotation (°)" } else { "Position" }, egui::FontId::proportional(10.5), theme::TEXT_DIM);
        }
        let sel: std::collections::HashSet<(TrackId, u32)> = self.sel_keys.iter().cloned().collect();
        let pointer = ui.input(|i| i.pointer.hover_pos());
        // (bone, frame, channel, screen point)
        let mut key_pts: Vec<(String, u32, usize, Pos2)> = Vec::new();
        for (bi, (name, s, kf)) in series.iter().enumerate().rev() {
            let alpha = if bi == 0 { 1.0 } else { 0.45 };
            for l in &lanes {
                let chs = if l.rot { 0..3 } else { 3..6 };
                for c in chs.filter(|&c| self.tl.curve_ch[c]) {
                    let pts: Vec<Pos2> = s.iter().map(|(f, v)| pos2(fx(*f as f32), l.y(v[c]))).collect();
                    if pts.len() > 1 {
                        pp.add(egui::Shape::line(pts, Stroke::new(if bi == 0 { 1.6 } else { 1.0 }, ch_color(c).linear_multiply(alpha))));
                    }
                    for (f, v) in s.iter().filter(|(f, _)| kf.binary_search(f).is_ok()) {
                        key_pts.push((name.clone(), *f, c, pos2(fx(*f as f32), l.y(v[c]))));
                    }
                }
            }
        }
        // the dragged key shows at its new frame
        let drag_view = self.tl.curve_drag.as_ref().map(|d| (d.bone.clone(), d.orig.frame, d.df));
        let hover = pointer.filter(|p| plot.contains(*p)).and_then(|mp| {
            key_pts.iter().filter(|k| (k.3 - mp).length() < 7.0).min_by(|a, b| (a.3 - mp).length().total_cmp(&(b.3 - mp).length())).cloned()
        });
        for (name, f, c, pt) in &key_pts {
            let is_sel = sel.contains(&(TrackId::Bone(name.clone()), *f));
            let mut pt = *pt;
            if let Some((b, of, df)) = &drag_view {
                if b == name && of == f {
                    pt.x = fx((*of as i64 + *df as i64).max(0) as f32);
                }
            }
            let hot = hover.as_ref().map(|h| &h.0 == name && h.1 == *f && h.2 == *c).unwrap_or(false);
            let r = if is_sel || hot { 4.5 } else { 3.2 };
            pp.circle(pt, r, if is_sel { Color32::WHITE } else { ch_color(*c) }, Stroke::new(1.0, Color32::from_black_alpha(200)));
        }
        // playhead
        let x = fx(self.scene.frame);
        if x >= plot.left() {
            pp.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(1.5, theme::ACCENT));
        }
        if let Some(s) = self.tl.snap_line.filter(|_| self.tl.curve_drag.is_some()) {
            let x = fx(s as f32);
            pp.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(2.0, theme::KEY));
        }

        // ── interaction
        let resp = ui.interact(plot, ui.scope_id().with("curves_plot"), Sense::click_and_drag());
        if let Some(h) = &hover {
            resp.clone().on_hover_text(format!("{} · {} · frame {}", h.0, CH_NAMES[h.2], h.1));
        }
        let mods = ui.input(|i| i.modifiers);
        if resp.clicked() {
            match &hover {
                Some((name, f, _, _)) => {
                    let k = (TrackId::Bone(name.clone()), *f);
                    if mods.shift || mods.command {
                        if let Some(i) = self.sel_keys.iter().position(|x| *x == k) {
                            self.sel_keys.remove(i);
                        } else {
                            self.sel_keys.push(k);
                        }
                    } else {
                        self.sel_keys = vec![k];
                    }
                }
                None => {
                    if let Some(mp) = resp.interact_pointer_pos() {
                        self.scene.set_frame(xf(mp.x).round());
                    }
                    if !(mods.shift || mods.command) {
                        self.sel_keys.clear();
                    }
                }
            }
        }
        if resp.drag_started_by(egui::PointerButton::Primary) {
            let origin = ui.input(|i| i.pointer.press_origin());
            let hit = origin.and_then(|mp| key_pts.iter().filter(|k| (k.3 - mp).length() < 7.0).min_by(|a, b| (a.3 - mp).length().total_cmp(&(b.3 - mp).length())).cloned());
            match (hit, origin) {
                (Some((name, f, c, _)), Some(mp)) => {
                    let lane = lanes.iter().find(|l| l.rot == (c < 3));
                    let orig = self.scene.models[mi].motion.bones.get(&name).and_then(|v| v.iter().find(|k| k.frame == f)).cloned();
                    if let (Some(lane), Some(orig)) = (lane, orig) {
                        self.sel_keys = vec![(TrackId::Bone(name.clone()), f)];
                        self.tl.curve_drag = Some(CurveDrag { bone: name, ch: c, orig, start: mp, units_per_px: lane.units_per_px(), df: 0, dv: 0.0, checkpointed: false });
                        self.tl.curve_frozen = Some(lanes.iter().map(|l| (l.lo, l.hi)).collect());
                    }
                }
                (None, Some(mp)) => {
                    // dragging empty space scrubs the playhead
                    self.tl.curve_scrub = true;
                    self.scene.set_frame(xf(mp.x).round());
                }
                _ => {}
            }
        }
        if resp.dragged() {
            if let Some(mp) = ui.input(|i| i.pointer.hover_pos()) {
                if self.tl.curve_scrub {
                    self.scene.set_frame(xf(mp.x).round());
                }
                let snap = self.tl.snap && !mods.shift;
                let mut snapped = None;
                if let Some(d) = self.tl.curve_drag.as_mut() {
                    let raw = (mp.x - d.start.x) / ppf;
                    d.df = raw.round() as i32;
                    d.dv = -(mp.y - d.start.y) * d.units_per_px;
                    if snap {
                        snapped = Some((d.orig.frame as f32 + raw, d.orig.frame));
                    }
                }
                self.tl.snap_line = None;
                if let Some((target, of)) = snapped {
                    if let Some(s) = self.snap_frame(target, (8.0 / ppf).max(0.5)) {
                        if let Some(d) = self.tl.curve_drag.as_mut() {
                            d.df = s as i32 - of as i32;
                        }
                        self.tl.snap_line = Some(s);
                    }
                }
                self.apply_curve_drag(mi, false);
            }
        }
        if resp.drag_stopped() {
            self.tl.curve_scrub = false;
            self.tl.snap_line = None;
            self.apply_curve_drag(mi, true);
            self.tl.curve_drag = None;
            self.tl.curve_frozen = None;
        }
    }

    /// Write the dragged key's new value now (so the pose and curves follow live); on release
    /// also move it to its new frame.
    fn apply_curve_drag(&mut self, mi: usize, finish: bool) {
        let Some(d) = self.tl.curve_drag.as_ref() else { return };
        let (bone, ch, orig, df, dv) = (d.bone.clone(), d.ch, d.orig.clone(), d.df, d.dv);
        let changed = df != 0 || dv.abs() > 1e-5;
        // nothing moved yet; or moved back to the start, which still has to restore the key
        if !changed && !d.checkpointed {
            return;
        }
        if !d.checkpointed {
            self.checkpoint();
            if let Some(d) = self.tl.curve_drag.as_mut() {
                d.checkpointed = true;
            }
        }
        let mut k = orig.clone();
        if ch < 3 {
            let mut e = euler_deg(k.rot);
            e[ch] += dv;
            k.rot = quat_from_euler_deg(e);
        } else {
            k.pos[ch - 3] += dv;
        }
        let m = &mut self.scene.models[mi];
        m.motion.set_bone_key(&bone, k);
        if finish {
            let to = (orig.frame as i64 + df as i64).max(0) as u32;
            if to != orig.frame {
                m.motion.move_key(&TrackId::Bone(bone.clone()), orig.frame, to);
            }
            self.sel_keys = vec![(TrackId::Bone(bone.clone()), to)];
            let what = if ch < 3 { format!("{:+.1}°", dv) } else { format!("{:+.2}", dv) };
            let when = if to != orig.frame { format!(", frame {} → {to}", orig.frame) } else { String::new() };
            self.set_status(format!("{bone}: {} {what}{when}", CH_NAMES[ch]));
        }
    }
}
