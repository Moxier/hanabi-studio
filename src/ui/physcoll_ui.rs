//! Collisions people can read: the 16 collision groups get names after what's in them
//! ("Body", "Hair", "Skirt"…), a part's row says what it collides with as chips, and "Fix
//! clipping" makes a chain bump into the body (one undo step).

use crate::app::App;
use crate::physparts::{group_names, used_groups, Category};
use crate::ui::{icons, theme};
use egui::RichText;

/// A colour per collision group (for "Colour by group" in the view).
pub fn group_color(g: u8) -> egui::Color32 {
    const P: [(u8, u8, u8); 16] = [
        (90, 200, 255), (255, 170, 60), (140, 230, 120), (255, 110, 150), (190, 140, 255), (255, 230, 90), (80, 220, 200), (255, 140, 100),
        (150, 170, 255), (210, 255, 120), (255, 120, 220), (120, 255, 180), (230, 190, 140), (160, 220, 255), (255, 200, 200), (200, 200, 200),
    ];
    let (r, gg, b) = P[(g as usize).min(15)];
    egui::Color32::from_rgba_unmultiplied(r, gg, b, 170)
}

impl App {
    /// The collision rows for the picked parts (one or several): which group they're in and
    /// which groups they collide with, by name; with several moving parts, "Fix clipping".
    pub fn collisions_ui(&mut self, ui: &mut egui::Ui, mi: usize, parts: &[usize]) {
        if parts.is_empty() {
            return;
        }
        let chains = self.chains_of(mi);
        let d = self.scene.models[mi].data.clone();
        let names = group_names(&d, &chains);
        let used = used_groups(&d);
        let mut bodies: Vec<_> = parts.iter().map(|&i| d.rigid_bodies[i].clone()).collect();
        let mut changed = false;
        let own = bodies.iter().all(|b| b.group == bodies[0].group).then_some(bodies[0].group);
        theme::labelled_row(ui, "In group", "The collision group these parts belong to", |ui| {
            let text = own.map(|g| names[g as usize].clone()).unwrap_or_else(|| "—".into());
            egui::ComboBox::from_id_salt(("coll_group", mi)).selected_text(text).width(140.0).show_ui(ui, |ui| {
                for g in 0..16usize {
                    let label = if used.contains(&g) { names[g].clone() } else { format!("{} (empty)", names[g]) };
                    if ui.selectable_label(own == Some(g as u8), label).clicked() {
                        for b in &mut bodies {
                            b.group = g as u8;
                        }
                        changed = true;
                    }
                }
            });
        });
        ui.label(RichText::new("Collides with").size(theme::TEXT_SM).color(theme::TEXT_DIM)).on_hover_text("Click a group to switch colliding with it on or off");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(theme::SP_2, theme::SP_2);
            for &g in &used {
                let n = bodies.iter().filter(|b| b.mask & (1 << g) != 0).count();
                let on = if n == bodies.len() { Some(true) } else if n == 0 { Some(false) } else { None };
                let tip = match on {
                    Some(true) => format!("Collides with {} · click: go through it", names[g]),
                    Some(false) => format!("Goes through {} · click: collide with it", names[g]),
                    None => format!("Some of the picked parts collide with {} · click: all of them", names[g]),
                };
                if theme::chip(ui, &names[g], on, &tip).clicked() {
                    let set = on != Some(true);
                    for b in &mut bodies {
                        if set {
                            b.mask |= 1 << g;
                        } else {
                            b.mask &= !(1 << g);
                        }
                    }
                    changed = true;
                }
            }
        });
        if changed {
            self.commit_parts(mi, parts.iter().copied().zip(bodies).collect(), Vec::new());
        }
        // Fix clipping: for moving parts (a skirt through the legs)
        let moving: Vec<usize> = parts.iter().copied().filter(|&i| d.rigid_bodies[i].mode != crate::model::RigidMode::FollowBone).collect();
        if moving.len() >= 2 {
            let mut fix = false;
            theme::action_grid(ui, 1, |g| {
                fix = g.button(true, icons::PHYSICS, "Fix clipping: collide with the body", "These parts bump into the body (and the body into them), and their shapes grow a little · one undo step").clicked();
            });
            if fix {
                self.fix_clipping(mi, &moving);
            }
        }
    }

    /// Make parts collide with the body groups both ways and nudge their shapes 8 % bigger.
    pub fn fix_clipping(&mut self, mi: usize, parts: &[usize]) {
        let chains = self.chains_of(mi);
        let d = self.scene.models[mi].data.clone();
        let Some(changes) = crate::physparts::fix_clipping_changes(&d, &chains, parts) else {
            self.set_error("No body collision shapes on this model to collide with");
            return;
        };
        let what = parts
            .first()
            .and_then(|&i| chains.place[i])
            .map(|(c, ..)| chains.chains[c].name.clone())
            .filter(|_| parts.iter().all(|&i| chains.category_of(i) != Category::Body))
            .unwrap_or_else(|| format!("{} parts", parts.len()));
        self.commit_parts(mi, changes, Vec::new());
        self.set_status(format!("{what} now collides with the body"));
        self.phys_note = Some(format!("{what} now collides with the body"));
    }
}
