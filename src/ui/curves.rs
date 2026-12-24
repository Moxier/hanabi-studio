//! Timeline "Curves" mode: the selected bones' rotation (degrees) and position values plotted
//! over time. Keys are dots on the curves: drag sideways to change their frame, up and down to
//! change their value.

use crate::app::{App, CamDrag, CurveDrag, HandleDrag};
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
        // a selected effect or light key: that setting's curve
        if let Some(t) = self.curve_param_track() {
            self.param_curves(ui, t, label, plot, ppf, fx, xf, grid, marker_lines);
            return;
        }
        if self.sel_camera {
            self.camera_curves(ui, label, plot, ppf, fx, xf, grid, marker_lines);
            return;
        }

        // ── left column: which bones, which channels
        let bones: Vec<usize> = self.selected_bones();
        let mi = self.anim_model();
        // a detached child, so the column doesn't move the timeline's layout cursor
        let mut col = ui.new_child(egui::UiBuilder::new().max_rect(label.shrink2(vec2(8.0, 6.0))).layout(egui::Layout::top_down(egui::Align::Min)));
        (|ui: &mut egui::Ui| {
            ui.spacing_mut().item_spacing.y = theme::SP_1;
            let names: Vec<String> = match mi {
                Some(mi) => bones.iter().take(MAX_BONES).map(|&b| self.scene.models[mi].data.bones[b].name.clone()).collect(),
                None => Vec::new(),
            };
            if names.is_empty() {
                ui.label(RichText::new("No bone selected · pick bones to see their curves").size(theme::TEXT_SM).color(theme::TEXT_DIM));
            } else {
                let more = bones.len().saturating_sub(MAX_BONES);
                let mut t = names.join(", ");
                if more > 0 {
                    t.push_str(&format!(" +{more} more"));
                }
                ui.label(RichText::new(t).size(theme::TEXT_SM).strong()).on_hover_text("The active bone is drawn brightest; up to 4 bones are shown");
            }
            for (row, base) in [("Rotation", 0usize), ("Position", 3usize)] {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = theme::SP_2;
                    ui.add_sized(vec2(52.0, 16.0), egui::Label::new(RichText::new(row).size(theme::TEXT_SM).color(theme::TEXT_DIM)));
                    for k in 0..3 {
                        let ch = base + k;
                        let on = self.tl.curve_ch[ch];
                        let txt = RichText::new(["X", "Y", "Z"][k]).size(theme::TEXT_SM).strong().color(if on { ch_color(ch) } else { theme::TEXT_DIM });
                        if ui.add(egui::Button::selectable(on, txt).min_size(vec2(22.0, 16.0))).on_hover_text(format!("Show or hide {}", CH_NAMES[ch])).clicked() {
                            self.tl.curve_ch[ch] = !on;
                            self.tl.curve_frozen = None;
                        }
                    }
                });
            }
            theme::hint(ui, "Drag a key: sideways = frame, up / down = value. Shift: no snapping.");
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
            pp.text(plot.center(), egui::Align2::CENTER_CENTER, "Select one or more bones to see their curves", egui::FontId::proportional(theme::TEXT_MD), theme::TEXT_DIM);
            return;
        };
        let rot_on = self.tl.curve_ch[..3].iter().any(|&c| c);
        let pos_on = self.tl.curve_ch[3..].iter().any(|&c| c);
        if !rot_on && !pos_on {
            pp.text(plot.center(), egui::Align2::CENTER_CENTER, "Turn on a channel on the left (X, Y or Z)", egui::FontId::proportional(theme::TEXT_MD), theme::TEXT_DIM);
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
            pp.rect_filled(l.rect, 0.0, theme::BG1);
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
                pp.text(pos2(plot.left() + 4.0, y - 1.0), egui::Align2::LEFT_BOTTOM, txt, egui::FontId::monospace(theme::TEXT_XS), theme::TEXT_DIM);
                v += nice;
            }
            pp.text(pos2(plot.right() - 6.0, l.rect.top() + 3.0), egui::Align2::RIGHT_TOP, if l.rot { "Rotation (°)" } else { "Position" }, egui::FontId::proportional(theme::TEXT_XS), theme::TEXT_DIM);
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
        // interpolation handles of the key the panel's Interpolation shows (curve_bone_key, so both
        // edit the same key): X / Y / Z move use their own curves, rotation one curve
        // (bone name, curve index, second handle?, screen point, channel, f0, f1, v0, v1, lane)
        let mut bhandles: Vec<(String, usize, bool, Pos2, usize, f32, f32, f32, f32, (f32, f32, f32, f32))> = Vec::new();
        if let Some((bname, kf)) = self.sel_bone.and_then(|b| self.curve_bone_key(mi, b)) {
            let keys = self.scene.models[mi].motion.bones.get(&bname).cloned().unwrap_or_default();
            if let Some(i) = keys.iter().position(|k| k.frame == kf).filter(|&i| i > 0) {
                let (ka, kb) = (&keys[i - 1], &keys[i]);
                let (va, mut vb) = (values(ka.pos, ka.rot), values(kb.pos, kb.rot));
                for c in 0..3 {
                    while vb[c] - va[c] > 180.0 {
                        vb[c] -= 360.0;
                    }
                    while vb[c] - va[c] < -180.0 {
                        vb[c] += 360.0;
                    }
                }
                let (f0, f1) = (ka.frame as f32, kb.frame as f32);
                for l in &lanes {
                    let chs = if l.rot { 0..3 } else { 3..6 };
                    for c in chs.filter(|&c| self.tl.curve_ch[c]) {
                        let (v0, v1) = (va[c], vb[c]);
                        if (v1 - v0).abs() < 1e-5 {
                            continue;
                        }
                        let ci = if c < 3 { 3 } else { c - 3 };
                        let cv = kb.curves[ci];
                        let at = |x: u8, y: u8| pos2(fx(f0 + x as f32 / 127.0 * (f1 - f0)), l.y(v0 + y as f32 / 127.0 * (v1 - v0)));
                        let (h1, h2) = (at(cv.x1, cv.y1), at(cv.x2, cv.y2));
                        let (p0, p1) = (pos2(fx(f0), l.y(v0)), pos2(fx(f1), l.y(v1)));
                        pp.line_segment([p0, h1], Stroke::new(1.0, ch_color(c).linear_multiply(0.6)));
                        pp.line_segment([p1, h2], Stroke::new(1.0, ch_color(c).linear_multiply(0.6)));
                        pp.rect_filled(Rect::from_center_size(h1, vec2(7.0, 7.0)), 1.5, theme::ACCENT);
                        pp.rect_filled(Rect::from_center_size(h2, vec2(7.0, 7.0)), 1.5, theme::ACCENT2);
                        let geo = (l.rect.shrink2(vec2(0.0, 6.0)).bottom(), l.rect.height() - 12.0, l.lo, l.hi);
                        bhandles.push((bname.clone(), ci, false, h1, c, f0, f1, v0, v1, geo));
                        bhandles.push((bname.clone(), ci, true, h2, c, f0, f1, v0, v1, geo));
                    }
                }
            }
        }
        let near_bhandle = |mp: Pos2| bhandles.iter().filter(|h| (h.3 - mp).length() < 7.0).min_by(|a, b| (a.3 - mp).length().total_cmp(&(b.3 - mp).length())).cloned();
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
            pp.circle(pt, r, if is_sel { theme::TEXT_HI } else { ch_color(*c) }, Stroke::new(1.0, theme::DOT_EDGE));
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
        let hover_bh = pointer.filter(|p| plot.contains(*p)).and_then(|mp| near_bhandle(mp));
        if let Some(h) = &hover_bh {
            let what = ["X move", "Y move", "Z move", "Rotation"][h.1];
            resp.clone().on_hover_text(format!("{} · {what} curve, handle {}: drag to shape how it eases into this key", h.0, if h.2 { 2 } else { 1 }));
        } else if let Some(h) = &hover {
            resp.clone().on_hover_text(format!("{} · {} · frame {}", h.0, CH_NAMES[h.2], h.1));
        } else {
            resp.clone().on_hover_text("Drag a key: sideways = frame, up/down = value · Shift: no snapping");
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
                    if !(mods.shift || mods.command) {
                        self.sel_keys.clear();
                    }
                }
            }
        }
        if resp.drag_started_by(egui::PointerButton::Primary) {
            if let Some((bname, ci, second, _, _, f0, f1, v0, v1, geo)) = ui.input(|i| i.pointer.press_origin()).and_then(|mp| near_bhandle(mp)) {
                // a handle: the panel follows (this key, this curve)
                self.tl.bone_handle = Some((bname.clone(), HandleDrag { frame: f1 as u32, curve: ci, second, f0, f1, v0, v1, lane: geo, checkpointed: false }));
                self.active_key = Some((TrackId::Bone(bname), f1 as u32));
                self.bone_curve_ch = ci;
                self.tl.curve_frozen = Some(lanes.iter().map(|l| (l.lo, l.hi)).collect());
            }
        }
        if resp.drag_started_by(egui::PointerButton::Primary) && self.tl.bone_handle.is_none() {
            let origin = ui.input(|i| i.pointer.press_origin());
            let hit = origin.and_then(|mp| key_pts.iter().filter(|k| (k.3 - mp).length() < 7.0).min_by(|a, b| (a.3 - mp).length().total_cmp(&(b.3 - mp).length())).cloned());
            match (hit, origin) {
                (Some((name, f, c, _)), Some(mp)) => {
                    let lane = lanes.iter().find(|l| l.rot == (c < 3));
                    let orig = self.scene.models[mi].motion.bones.get(&name).and_then(|v| v.iter().find(|k| k.frame == f)).cloned();
                    if let (Some(lane), Some(orig)) = (lane, orig) {
                        self.sel_keys = vec![(TrackId::Bone(name.clone()), f)];
                        self.active_key = Some((TrackId::Bone(name.clone()), f));
                        self.tl.curve_drag = Some(CurveDrag { bone: name, ch: c, orig, start: mp, units_per_px: lane.units_per_px(), df: 0, dv: 0.0, checkpointed: false });
                        self.tl.curve_frozen = Some(lanes.iter().map(|l| (l.lo, l.hi)).collect());
                    }
                }
                (None, Some(mp)) => {
                    // dragging empty space scrubs the playhead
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
                if let Some(d) = self.tl.curve_drag.as_mut() {
                    d.df = d.df.max(-(d.orig.frame as i32));
                }
                self.apply_curve_drag(mi, false);
                if let Some((bname, h)) = self.tl.bone_handle.as_ref() {
                    let (bottom, height, lo, hi) = h.lane;
                    let value = lo + (bottom - mp.y) / height.max(1.0) * (hi - lo);
                    let x = ((xf(mp.x) - h.f0) / (h.f1 - h.f0).max(1e-3)).clamp(0.0, 1.0);
                    let y = ((value - h.v0) / (h.v1 - h.v0)).clamp(0.0, 1.0);
                    let (xv, yv) = ((x * 127.0).round() as u8, (y * 127.0).round() as u8);
                    let (bname, frame, ci, second, ck) = (bname.clone(), h.frame, h.curve, h.second, h.checkpointed);
                    if !ck {
                        self.checkpoint();
                        if let Some((_, h)) = self.tl.bone_handle.as_mut() {
                            h.checkpointed = true;
                        }
                    }
                    // "Same curve for move & rotate": all four curves get the handle
                    let linked = self.prefs.same_curve_move_rotate;
                    if let Some(k) = self.scene.models[mi].motion.bones.get_mut(&bname).and_then(|v| v.iter_mut().find(|k| k.frame == frame)) {
                        let which: Vec<usize> = if linked { (0..4).collect() } else { vec![ci] };
                        for i in which {
                            let cv = &mut k.curves[i];
                            if second {
                                cv.x2 = xv;
                                cv.y2 = yv;
                            } else {
                                cv.x1 = xv;
                                cv.y1 = yv;
                            }
                        }
                    }
                    ui.ctx().request_repaint();
                }
            }
        }
        if resp.drag_stopped() {
            self.tl.curve_scrub = false;
            self.tl.snap_line = None;
            if let Some((bname, h)) = self.tl.bone_handle.take() {
                if h.checkpointed {
                    self.set_status(format!("{bname}: {} curve into frame {} changed", ["X move", "Y move", "Z move", "Rotation"][h.curve], h.frame));
                }
            }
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
            self.active_key = Some((TrackId::Bone(bone.clone()), to));
            let what = if ch < 3 { format!("{:+.1}°", dv) } else { format!("{:+.2}", dv) };
            let when = if to != orig.frame { format!(", frame {} → {to}", orig.frame) } else { String::new() };
            self.set_status(format!("{bone}: {} {what}{when}", CH_NAMES[ch]));
        }
    }

    /// Curves mode with the camera selected: target X/Y/Z and distance in one lane, rotation
    /// X/Y/Z (degrees) and FOV in another. Drag a key's dot to change its value (sideways: its
    /// frame); a selected key shows the handles of the curve leading into it.
    #[allow(clippy::too_many_arguments)]
    fn camera_curves(&mut self, ui: &mut egui::Ui, label: Rect, plot: Rect, ppf: f32, fx: impl Fn(f32) -> f32, xf: impl Fn(f32) -> f32, grid: &[(f32, bool)], marker_lines: &[f32]) {
        // left column
        let mut col = ui.new_child(egui::UiBuilder::new().max_rect(label.shrink2(vec2(8.0, 6.0))).layout(egui::Layout::top_down(egui::Align::Min)));
        (|ui: &mut egui::Ui| {
            ui.spacing_mut().item_spacing.y = theme::SP_1;
            ui.label(RichText::new("Camera").size(theme::TEXT_SM).strong());
            for (row, chans) in [("Target", &[0usize, 1, 2][..]), ("Rotation", &[3, 4, 5][..]), ("Distance", &[6][..]), ("FOV", &[7][..])] {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = theme::SP_2;
                    ui.add_sized(vec2(56.0, 16.0), egui::Label::new(RichText::new(row).size(theme::TEXT_SM).color(theme::TEXT_DIM)));
                    for &c in chans {
                        let on = self.tl.cam_ch[c];
                        let t = if chans.len() == 1 { "on" } else { ["X", "Y", "Z"][c % 3] };
                        let txt = RichText::new(t).size(theme::TEXT_SM).strong().color(if on { cam_color(c) } else { theme::TEXT_DIM });
                        if ui.add(egui::Button::selectable(on, txt).min_size(vec2(22.0, 16.0))).on_hover_text(format!("Show or hide {}", CAM_NAMES[c])).clicked() {
                            self.tl.cam_ch[c] = !on;
                            self.tl.curve_frozen = None;
                        }
                    }
                });
            }
            theme::hint(ui, "Drag a key: up/down = value, sideways = frame. Select a key for its curve handles.");
        })(&mut col);
        let pp = ui.painter_at(plot);
        for &(x, bar) in grid {
            pp.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(1.0, theme::ACCENT2.linear_multiply(if bar { 0.22 } else { 0.09 })));
        }
        for &x in marker_lines {
            pp.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(1.0, theme::KEY.linear_multiply(0.35)));
        }
        let keys = self.scene.camera_motion.camera.clone();
        if keys.is_empty() {
            pp.text(plot.center(), egui::Align2::CENTER_CENTER, "The camera has no keys yet (Key camera, or Enter)", egui::FontId::proportional(theme::TEXT_MD), theme::TEXT_DIM);
            return;
        }
        let lane_on = [[0usize, 1, 2, 6].iter().any(|&c| self.tl.cam_ch[c]), [3usize, 4, 5, 7].iter().any(|&c| self.tl.cam_ch[c])];
        if !lane_on[0] && !lane_on[1] {
            pp.text(plot.center(), egui::Align2::CENTER_CENTER, "Turn on a line on the left", egui::FontId::proportional(theme::TEXT_MD), theme::TEXT_DIM);
            return;
        }
        // samples over the visible frames (keys are exact points)
        let (vf, vt) = (xf(plot.left() - 4.0).floor().max(0.0) as u32, xf(plot.right() + 4.0).ceil() as u32);
        let step = ((2.0 / ppf).ceil() as u32).max(1);
        let kf: Vec<u32> = keys.iter().map(|k| k.frame).collect();
        let mut frames: Vec<u32> = (vf..=vt).step_by(step as usize).collect();
        frames.extend(kf.iter().copied().filter(|f| *f + 1 >= vf && *f <= vt + 1));
        frames.sort_unstable();
        frames.dedup();
        let mut samples: Vec<(u32, [f32; 8])> = Vec::with_capacity(frames.len());
        let mut prev: Option<[f32; 8]> = None;
        for f in frames {
            let Some(k) = self.scene.camera_motion.eval_camera(f as f32) else { continue };
            let mut v = cam_values(&k);
            if let Some(pr) = prev {
                for c in 3..6 {
                    while v[c] - pr[c] > 180.0 {
                        v[c] -= 360.0;
                    }
                    while v[c] - pr[c] < -180.0 {
                        v[c] += 360.0;
                    }
                }
            }
            prev = Some(v);
            samples.push((f, v));
        }
        // lanes
        let kinds: Vec<usize> = (0..2).filter(|&i| lane_on[i]).collect();
        let gap = 6.0;
        let lane_h = (plot.height() - gap * (kinds.len() as f32 - 1.0)) / kinds.len() as f32;
        let mut lanes: Vec<(usize, Lane)> = Vec::new();
        for (i, &kind) in kinds.iter().enumerate() {
            let top = plot.top() + i as f32 * (lane_h + gap);
            let rect = Rect::from_min_max(pos2(plot.left(), top), pos2(plot.right(), top + lane_h));
            let chans = CAM_LANES[kind];
            let (mut lo, mut hi) = (f32::MAX, f32::MIN);
            for (_, v) in &samples {
                for &c in chans.iter().filter(|&&c| self.tl.cam_ch[c]) {
                    lo = lo.min(v[c]);
                    hi = hi.max(v[c]);
                }
            }
            if lo > hi {
                (lo, hi) = (0.0, 0.0);
            }
            let min_span = if kind == 1 { 10.0 } else { 1.0 };
            if hi - lo < min_span {
                let c = (hi + lo) * 0.5;
                (lo, hi) = (c - min_span * 0.5, c + min_span * 0.5);
            }
            let pad = (hi - lo) * 0.08;
            let (mut lo, mut hi) = (lo - pad, hi + pad);
            if let Some(fr) = self.tl.curve_frozen.as_ref().and_then(|f| f.get(i)).copied() {
                (lo, hi) = fr;
            }
            lanes.push((kind, Lane { rect, rot: kind == 1, lo, hi }));
        }
        if (self.tl.cam_drag.is_some() || self.tl.cam_handle.is_some()) && self.tl.curve_frozen.is_none() {
            self.tl.curve_frozen = Some(lanes.iter().map(|(_, l)| (l.lo, l.hi)).collect());
        }
        let lane_of = |c: usize| lanes.iter().find(|(k, _)| CAM_LANES[*k].contains(&c)).map(|(_, l)| l);
        for (kind, l) in &lanes {
            pp.rect_filled(l.rect, 0.0, theme::BG1.gamma_multiply(1.05));
            let span = l.hi - l.lo;
            let raw = span / 4.0;
            let mag = 10f32.powf(raw.log10().floor());
            let nice = [1.0, 2.0, 5.0, 10.0].iter().map(|m| m * mag).find(|s| *s >= raw).unwrap_or(raw);
            let mut v = (l.lo / nice).ceil() * nice;
            while v <= l.hi {
                let y = l.y(v);
                pp.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.0, if v.abs() < nice * 1e-3 { theme::BG3 } else { theme::BG2 }));
                let txt = if *kind == 1 { format!("{v:.0}°") } else if nice >= 1.0 { format!("{v:.0}") } else { format!("{v:.1}") };
                pp.text(pos2(plot.left() + 4.0, y - 1.0), egui::Align2::LEFT_BOTTOM, txt, egui::FontId::monospace(theme::TEXT_XS), theme::TEXT_DIM);
                v += nice;
            }
            pp.text(pos2(plot.right() - 6.0, l.rect.top() + 3.0), egui::Align2::RIGHT_TOP, if *kind == 1 { "Rotation (°) · FOV (°)" } else { "Target · Distance" }, egui::FontId::proportional(theme::TEXT_XS), theme::TEXT_DIM);
        }
        // lines and key dots
        let mut key_pts: Vec<(u32, usize, Pos2)> = Vec::new();
        for c in 0..8 {
            if !self.tl.cam_ch[c] {
                continue;
            }
            let Some(l) = lane_of(c) else { continue };
            let pts: Vec<Pos2> = samples.iter().map(|(f, v)| pos2(fx(*f as f32), l.y(v[c]))).collect();
            if pts.len() > 1 {
                pp.add(egui::Shape::line(pts, Stroke::new(1.6, cam_color(c))));
            }
            for (f, v) in samples.iter().filter(|(f, _)| kf.binary_search(f).is_ok()) {
                key_pts.push((*f, c, pos2(fx(*f as f32), l.y(v[c]))));
            }
        }
        // handles of the curve into the key the right panel's Camera interpolation shows (the same
        // choice, so both always edit one key)
        let sel_frame = self.curve_camera_key();
        // (curve index, second handle?, screen point, channel, segment f0 f1 v0 v1)
        let mut handles: Vec<(usize, bool, Pos2, usize, f32, f32, f32, f32)> = Vec::new();
        if let Some(sf) = sel_frame {
            if let Some(i) = keys.iter().position(|k| k.frame == sf).filter(|&i| i > 0) {
                let (ka, kb) = (&keys[i - 1], &keys[i]);
                let (va, vb) = (cam_values(ka), cam_values(kb));
                let (f0, f1) = (ka.frame as f32, kb.frame as f32);
                if kb.frame > ka.frame + 1 {
                    for c in (0..8).filter(|&c| self.tl.cam_ch[c]) {
                        let Some(l) = lane_of(c) else { continue };
                        let Some((v0, v1)) = cam_span(va[c], vb[c]) else { continue };
                        let ci = CAM_CURVE[c];
                        let cv = kb.curves[ci];
                        let at = |x: u8, y: u8| pos2(fx(f0 + x as f32 / 127.0 * (f1 - f0)), l.y(v0 + y as f32 / 127.0 * (v1 - v0)));
                        let (h1, h2) = (at(cv.x1, cv.y1), at(cv.x2, cv.y2));
                        let (p0, p1) = (pos2(fx(f0), l.y(v0)), pos2(fx(f1), l.y(v1)));
                        pp.line_segment([p0, h1], Stroke::new(1.0, cam_color(c).linear_multiply(0.6)));
                        pp.line_segment([p1, h2], Stroke::new(1.0, cam_color(c).linear_multiply(0.6)));
                        pp.rect_filled(Rect::from_center_size(h1, vec2(7.0, 7.0)), 1.5, theme::ACCENT);
                        pp.rect_filled(Rect::from_center_size(h2, vec2(7.0, 7.0)), 1.5, theme::ACCENT2);
                        handles.push((ci, false, h1, c, f0, f1, v0, v1));
                        handles.push((ci, true, h2, c, f0, f1, v0, v1));
                    }
                }
            }
        }
        let sel: std::collections::HashSet<(TrackId, u32)> = self.sel_keys.iter().cloned().collect();
        let drag_view = self.tl.cam_drag.as_ref().map(|d| (d.orig.frame, d.df));
        let pointer = ui.input(|i| i.pointer.hover_pos()).filter(|p| plot.contains(*p));
        let near_key = |mp: Pos2| key_pts.iter().filter(|k| (k.2 - mp).length() < 7.0).min_by(|a, b| (a.2 - mp).length().total_cmp(&(b.2 - mp).length())).copied();
        let near_handle = |mp: Pos2| handles.iter().filter(|h| (h.2 - mp).length() < 7.0).min_by(|a, b| (a.2 - mp).length().total_cmp(&(b.2 - mp).length())).copied();
        let hover_key = pointer.and_then(near_key);
        let hover_handle = pointer.and_then(near_handle);
        for (f, c, pt) in &key_pts {
            let mut pt = *pt;
            if let Some((of, df)) = drag_view {
                if of == *f {
                    pt.x = fx((of as i64 + df as i64).max(0) as f32);
                }
            }
            let is_sel = sel.contains(&(TrackId::Camera, *f));
            let hot = hover_key.map(|h| h.0 == *f && h.1 == *c).unwrap_or(false);
            pp.circle(pt, if is_sel || hot { 4.5 } else { 3.2 }, if is_sel { theme::TEXT_HI } else { cam_color(*c) }, Stroke::new(1.0, theme::DOT_EDGE));
        }
        let x = fx(self.scene.frame);
        if x >= plot.left() {
            pp.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(1.5, theme::ACCENT));
        }

        // interaction
        let resp = ui.interact(plot, ui.scope_id().with("cam_curves_plot"), Sense::click_and_drag());
        if let Some(h) = hover_handle {
            let shared = if (3..6).contains(&h.3) { " · one curve is shared by all 3 rotation axes (MMD rule)" } else { "" };
            resp.clone().on_hover_text(format!("{} curve, handle {}: drag to shape how the camera eases into this key{shared}", crate::ui::anim::CAMERA_CHANNELS[h.0], if h.1 { 2 } else { 1 }));
        } else if let Some(h) = hover_key {
            let shared = if (3..6).contains(&h.1) { " (uses the Rotation curve, shared by all 3 axes)" } else { "" };
            resp.clone().on_hover_text(format!("Camera · {} · frame {}{shared}", CAM_NAMES[h.1], h.0));
        } else {
            resp.clone().on_hover_text("Drag a key: up/down = value, sideways = frame · select a key for its handles");
        }
        let mods = ui.input(|i| i.modifiers);
        if resp.clicked() {
            match hover_key {
                Some((f, _, _)) => {
                    let k = (TrackId::Camera, f);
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
                None if hover_handle.is_none() => {
                    if let Some(mp) = resp.interact_pointer_pos() {
                        self.scene.user_set_frame(xf(mp.x).round());
                    }
                    if !(mods.shift || mods.command) {
                        self.sel_keys.clear();
                    }
                }
                None => {}
            }
        }
        if resp.drag_started_by(egui::PointerButton::Primary) {
            let origin = ui.input(|i| i.pointer.press_origin());
            if let Some(mp) = origin {
                if let Some((ci, second, _, c, f0, f1, v0, v1)) = near_handle(mp) {
                    let l = lane_of(c).map(|l| (l.rect.shrink2(vec2(0.0, 6.0)).bottom(), l.rect.height() - 12.0, l.lo, l.hi)).unwrap_or((0.0, 1.0, 0.0, 1.0));
                    self.tl.cam_handle = Some(HandleDrag { frame: f1 as u32, curve: ci, second, f0, f1, v0, v1, lane: l, checkpointed: false });
                    // the panel follows: this key, and the dragged curve's channel
                    self.active_key = Some((TrackId::Camera, f1 as u32));
                    self.camera_curve_ch = ci;
                    self.tl.curve_frozen = Some(lanes.iter().map(|(_, l)| (l.lo, l.hi)).collect());
                } else if let Some((f, c, _)) = near_key(mp) {
                    let lane = lane_of(c);
                    if let (Some(l), Some(orig)) = (lane, keys.iter().find(|k| k.frame == f).cloned()) {
                        self.sel_keys = vec![(TrackId::Camera, f)];
                        self.active_key = Some((TrackId::Camera, f));
                        self.tl.cam_drag = Some(CamDrag { ch: c, orig, start: mp, units_per_px: l.units_per_px(), df: 0, dv: 0.0, checkpointed: false });
                        self.tl.curve_frozen = Some(lanes.iter().map(|(_, l)| (l.lo, l.hi)).collect());
                    }
                } else {
                    self.tl.curve_scrub = true;
                    self.scene.user_set_frame(xf(mp.x).round());
                }
            }
        }
        if resp.dragged() {
            if let Some(mp) = ui.input(|i| i.pointer.hover_pos()) {
                if self.tl.curve_scrub {
                    self.scene.user_set_frame(xf(mp.x).round());
                }
                if let Some(d) = self.tl.cam_drag.as_mut() {
                    d.df = (((mp.x - d.start.x) / ppf).round() as i32).max(-(d.orig.frame as i32));
                    d.dv = -(mp.y - d.start.y) * d.units_per_px;
                }
                if let Some(h) = self.tl.cam_handle.as_ref() {
                    let (bottom, height, lo, hi) = h.lane;
                    let value = lo + (bottom - mp.y) / height.max(1.0) * (hi - lo);
                    let x = ((xf(mp.x) - h.f0) / (h.f1 - h.f0).max(1e-3)).clamp(0.0, 1.0);
                    let y = ((value - h.v0) / (h.v1 - h.v0)).clamp(0.0, 1.0);
                    let (xv, yv) = ((x * 127.0).round() as u8, (y * 127.0).round() as u8);
                    let (frame, ci, second, ck) = (h.frame, h.curve, h.second, h.checkpointed);
                    if !ck {
                        self.checkpoint();
                        if let Some(h) = self.tl.cam_handle.as_mut() {
                            h.checkpointed = true;
                        }
                    }
                    let linked = self.camera_curves_linked;
                    if let Some(k) = self.scene.camera_motion.camera.iter_mut().find(|k| k.frame == frame) {
                        // "Same curve for all" in the panel: every channel gets the handle
                        let which: Vec<usize> = if linked { (0..6).collect() } else { vec![ci] };
                        for i in which {
                            let cv = &mut k.curves[i];
                            if second {
                                cv.x2 = xv;
                                cv.y2 = yv;
                            } else {
                                cv.x1 = xv;
                                cv.y1 = yv;
                            }
                        }
                    }
                    ui.ctx().request_repaint();
                }
                self.apply_cam_drag(false);
            }
        }
        if resp.drag_stopped() {
            self.tl.curve_scrub = false;
            self.apply_cam_drag(true);
            if let Some(h) = self.tl.cam_handle.take() {
                if h.checkpointed {
                    self.set_status(format!("Camera {} curve into frame {} changed", crate::ui::anim::CAMERA_CHANNELS[h.curve], h.frame));
                }
            }
            self.tl.cam_drag = None;
            self.tl.curve_frozen = None;
        }
    }

    /// Write the dragged camera key's value now (the view follows); on release also move it.
    fn apply_cam_drag(&mut self, finish: bool) {
        let Some(d) = self.tl.cam_drag.as_ref() else { return };
        let (ch, orig, df, dv) = (d.ch, d.orig.clone(), d.df, d.dv);
        if !(df != 0 || dv.abs() > 1e-5) && !d.checkpointed {
            return;
        }
        if !d.checkpointed {
            self.checkpoint();
            if let Some(d) = self.tl.cam_drag.as_mut() {
                d.checkpointed = true;
            }
        }
        let mut k = orig.clone();
        match ch {
            0..=2 => k.target[ch] += dv,
            3..=5 => k.rot[ch - 3] += dv.to_radians(),
            6 => k.distance += dv,
            _ => k.fov = (k.fov + dv).clamp(1.0, 179.0),
        }
        self.scene.camera_motion.set_camera_key(k);
        self.scene.camera_edited = false;
        if finish {
            let to = (orig.frame as i64 + df as i64).max(0) as u32;
            if to != orig.frame {
                self.scene.camera_motion.move_key(&TrackId::Camera, orig.frame, to);
            }
            self.sel_keys = vec![(TrackId::Camera, to)];
            self.active_key = Some((TrackId::Camera, to));
            self.set_status(format!("Camera {}: {:+.2}{}", CAM_NAMES[ch], dv, if to != orig.frame { format!(", frame {} → {to}", orig.frame) } else { String::new() }));
        }
    }
}

const CAM_NAMES: [&str; 8] = ["Target X", "Target Y", "Target Z", "Rotation X", "Rotation Y", "Rotation Z", "Distance", "FOV"];
/// Which of the camera key's 6 curves each line uses (rotation shares one, MMD rule).
const CAM_CURVE: [usize; 8] = [0, 1, 2, 3, 3, 3, 4, 5];
/// The two lanes: positions (target, distance) and angles (rotation, FOV).
const CAM_LANES: [&[usize]; 2] = [&[0, 1, 2, 6], &[3, 4, 5, 7]];

fn cam_color(c: usize) -> Color32 {
    match c {
        6 => theme::ACCENT2,
        7 => theme::KEY,
        _ => [theme::AXIS_X, theme::AXIS_Y, theme::AXIS_Z][c % 3],
    }
}

/// The 8 plotted values of a camera key (rotation in degrees).
/// The values a camera curve's handles sit between: as the keys hold them, turns of more than
/// 180° included (playback goes the long way round too). None when flat (no visible effect).
fn cam_span(v0: f32, v1: f32) -> Option<(f32, f32)> {
    ((v1 - v0).abs() >= 1e-5).then_some((v0, v1))
}

#[test]
fn camera_curve_handles_follow_turns_of_more_than_180_degrees() {
    // If this fails, the camera Curves view wraps a big turn to the short way round, so its
    // handles don't sit on the line playback follows (a full 360° turn shows none).
    assert_eq!(cam_span(0.0, 360.0), Some((0.0, 360.0)));
    assert_eq!(cam_span(10.0, -260.0), Some((10.0, -260.0)));
    assert_eq!(cam_span(5.0, 5.0), None);
}

fn cam_values(k: &crate::motion::CameraKey) -> [f32; 8] {
    [k.target.x, k.target.y, k.target.z, k.rot.x.to_degrees(), k.rot.y.to_degrees(), k.rot.z.to_degrees(), k.distance, k.fov]
}
