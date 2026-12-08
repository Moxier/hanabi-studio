//! The "Attached to" panel of props and models: what the object (or one of its bones)
//! follows at the playhead, set with the one bone picker; changes are attach keys at the
//! playhead that keep the object where it is (no jump).

use crate::app::App;
use crate::attach::{keep_world, AttachKey, AttachTrack};
use crate::ui::{icons, theme};
use egui::RichText;
use glam::Mat4;

impl App {
    /// Make the object (`which` None) or its bone follow `to` (None: the world), keyed at
    /// the playhead (see `Scene::key_attach`). One undo step; refused loops say why.
    pub fn set_attach_key(&mut self, mi: usize, which: Option<usize>, to: Option<(u64, usize)>) -> bool {
        if mi >= self.scene.models.len() {
            return false;
        }
        if let Err(e) = self.scene.attach_check(mi, to) {
            self.set_error(e);
            return false;
        }
        let has = self.scene.models[mi].attach_tracks.iter().any(|t| t.bone == which && !t.keys.is_empty());
        if !has && to.is_none() {
            return false;
        }
        self.checkpoint();
        match self.scene.key_attach(mi, which, to) {
            Ok(f) => {
                let what = self.attach_name(to);
                let from = if f == 0 && !has { String::new() } else { format!(" from frame {f}") };
                self.set_status(match to {
                    Some(_) => format!("Attached to {what}{from}"),
                    None => format!("Free (not attached){from}"),
                });
                true
            }
            Err(e) => {
                self.set_error(e);
                false
            }
        }
    }

    /// "Mei_Lin · Wrist R · 右手首" / "Ground".
    pub fn attach_name(&self, to: Option<(u64, usize)>) -> String {
        match to.and_then(|(pid, bi)| self.scene.model_by_id(pid).map(|i| (i, bi))) {
            Some((i, bi)) => format!("{} · {}", self.scene.models[i].name(), crate::ui::bonepick::bone_label(&self.scene.models[i].data, bi)),
            None => "Ground".into(),
        }
    }

    /// The "Attached to" panel. `mi`: a prop or a model; models also choose which of their
    /// bones follows (or the whole model).
    pub fn attach_row(&mut self, ui: &mut egui::Ui, mi: usize) {
        let me = self.scene.models[mi].id;
        let is_prop = self.scene.models[mi].is_accessory();
        let frame = self.scene.frame;
        // which part follows (models: the whole model or one bone, like MMD's outside parent)
        let mut which = if is_prop { None } else { self.attach_which.get(&me).copied().flatten() };
        if !is_prop {
            let data = self.scene.models[mi].data.clone();
            ui.horizontal(|ui| {
                ui.label(RichText::new("What follows").size(theme::TEXT_SM).color(theme::TEXT_DIM)).on_hover_text("The whole model, or one of its bones (e.g. a hand, to hold hands): its children follow, IK still solves after");
                let w = (ui.available_width() - 4.0).max(120.0);
                if let Some(c) = theme::bone_picker(ui, egui::Id::NULL.with(("attach_which", me)), &data, me, which, Some("Whole model"), w, &mut self.bone_pick) {
                    which = c;
                    self.attach_which.insert(me, c);
                }
            });
        }
        let track = self.scene.models[mi].attach_tracks.iter().find(|t| t.bone == which).cloned();
        let cur = track.as_ref().and_then(|t| t.at(frame)).and_then(|k| k.to);
        let parents: Vec<(u64, String)> = self.scene.models.iter().filter(|m| !m.is_accessory() && m.id != me).map(|m| (m.id, m.name().to_string())).collect();
        let mut set: Option<Option<(u64, usize)>> = None;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Attached to").size(theme::TEXT_SM).color(theme::TEXT_DIM));
            let name = cur.and_then(|(pid, _)| parents.iter().find(|p| p.0 == pid)).map(|p| p.1.clone()).unwrap_or_else(|| "Ground".into());
            egui::ComboBox::from_id_salt(("attach_model", me, which)).selected_text(name).width(140.0).show_ui(ui, |ui| {
                if ui.selectable_label(cur.is_none(), "Ground").on_hover_text("Not attached: stays where it is").clicked() && cur.is_some() {
                    set = Some(None);
                }
                for (pid, pname) in &parents {
                    if ui.selectable_label(cur.is_some_and(|c| c.0 == *pid), pname).clicked() && cur.map(|c| c.0) != Some(*pid) {
                        // a new model: its root (or first) bone to start with
                        let d = &self.scene.models[self.scene.model_by_id(*pid).unwrap_or(0)].data;
                        let root = crate::ui::bonepick::common_bones(d).iter().find(|c| c.0 == "Root").map(|c| c.1).unwrap_or(0);
                        set = Some(Some((*pid, root)));
                    }
                }
            });
        });
        // the bone, on its own line so long names fit
        if let Some((pid, bi)) = cur {
            if let Some(pi) = self.scene.model_by_id(pid) {
                let data = self.scene.models[pi].data.clone();
                let id = egui::Id::NULL.with(("attach_bone", me, which));
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Bone").size(theme::TEXT_SM).color(theme::TEXT_DIM));
                    let w = (ui.available_width() - 4.0).max(120.0);
                    if let Some(Some(b)) = theme::bone_picker(ui, id, &data, pid, Some(bi), None, w, &mut self.bone_pick) {
                        set = Some(Some((pid, b)));
                    }
                });
            }
        }
        // keys
        let nkeys = track.as_ref().map_or(0, |t| t.keys.len());
        let mut act = 0u8;
        ui.horizontal(|ui| {
            if (nkeys > 0 || cur.is_some()) && icons::icon_text_button(ui, icons::KEY_ADD, "Key attach", "Key what it follows now at the playhead (changing parent later starts from here, without a jump)").clicked() {
                act = 1;
            }
            let snapped = track.as_ref().and_then(|t| t.at(frame)).is_some_and(|k| k.offset == Mat4::IDENTITY);
            if which.is_none() && cur.is_some() && !snapped && icons::icon_text_button(ui, icons::SNAP, "Snap", "Put it right on the bone (drops the offset kept when it changed parent)").clicked() {
                act = 2;
            }
            if nkeys > 0 && icons::icon_button(ui, icons::TRASH, "Detach: remove all its attach keys", false).clicked() {
                act = 3;
            }
        });
        if nkeys > 1 {
            ui.label(RichText::new(format!("{nkeys} attach keys · changing it keys the playhead · the timeline's Attach row shows them")).size(theme::TEXT_XS).color(theme::TEXT_DIM));
        }
        if let Some(to) = set {
            self.set_attach_key(mi, which, to);
        }
        match act {
            1 => {
                let to = cur;
                if to.is_none() && nkeys == 0 {
                    self.set_status("Not attached: pick a model to follow first");
                } else if let Err(e) = self.scene.attach_check(mi, to) {
                    self.set_error(e);
                } else {
                    self.checkpoint();
                    let f = self.scene.frame.round().max(0.0) as u32;
                    let off = keep_world(self.scene.attach_target_now(to), self.scene.attach_frame_now(mi, which));
                    let m = &mut self.scene.models[mi];
                    match m.attach_tracks.iter_mut().find(|t| t.bone == which) {
                        Some(t) => t.set(AttachKey::new(f, to, off)),
                        None => m.attach_tracks.push(AttachTrack { bone: which, keys: vec![AttachKey::new(f, to, off)] }),
                    }
                    self.set_status(format!("Attach key at frame {f}: {}", self.attach_name(to)));
                }
            }
            2 => {
                self.checkpoint();
                let m = &mut self.scene.models[mi];
                if let Some(t) = m.attach_tracks.iter_mut().find(|t| t.bone == which) {
                    let f = frame.max(0.0).floor() as u32;
                    let i = t.keys.iter().rposition(|k| k.frame <= f).unwrap_or(0);
                    if let Some(k) = t.keys.get_mut(i) {
                        k.offset = Mat4::IDENTITY;
                    }
                }
                self.set_status("Snapped onto the bone");
            }
            3 => {
                self.checkpoint();
                self.scene.models[mi].attach_tracks.retain(|t| t.bone != which);
                self.set_status("Detached (attach keys removed)");
            }
            _ => {}
        }
    }
}
