//! One bone picker for every place a bone is chosen (prop attach, Depth of Field focus…).
//! Closed it reads "Wrist R · 右手首". Open: an eyedropper (the next click in the view picks a
//! bone), a search box (friendly and original names), Common bones, Recent ones, and every
//! bone grouped by the model's display frames. ↑/↓ move, Enter picks, Esc closes.

use crate::model::ModelData;
use crate::physparts::friendly_bone;
use crate::ui::{icons, theme};
use egui::{Id, RichText};
use std::collections::HashMap;

/// Eyedropper requests and answers, and the recently picked bones (kept by the app).
#[derive(Clone, Default)]
pub struct BonePickState {
    /// A picker waiting for a click in the view: (picker, model id).
    pub request: Option<(Id, u64)>,
    /// The bone that click picked, for that picker.
    pub done: Option<(Id, usize)>,
    /// The last bones picked, newest first, per model id.
    pub recent: HashMap<u64, Vec<usize>>,
}

impl BonePickState {
    pub fn remember(&mut self, model: u64, bone: usize) {
        let r = self.recent.entry(model).or_default();
        r.retain(|&b| b != bone);
        r.insert(0, bone);
        r.truncate(RECENT);
    }
}

const RECENT: usize = 5;

/// "Wrist R · 右手首" (only the name when there's nothing to translate).
pub fn bone_label(data: &ModelData, i: usize) -> String {
    let Some(b) = data.bones.get(i) else { return "?".into() };
    let f = friendly_bone(&b.name);
    if f == b.name {
        b.name.clone()
    } else {
        format!("{f} · {}", b.name)
    }
}

/// The Common bones this model has: (name shown, bone).
pub fn common_bones(data: &ModelData) -> Vec<(&'static str, usize)> {
    const COMMON: &[(&str, &[&str])] = &[
        ("Hand R", &["右手首", "右手先", "右手", "wrist_R", "hand_R"]),
        ("Hand L", &["左手首", "左手先", "左手", "wrist_L", "hand_L"]),
        ("Head", &["頭", "head"]),
        ("Center", &["センター", "center"]),
        ("Upper body", &["上半身", "upper body"]),
        ("Root", &["全ての親", "root"]),
    ];
    COMMON.iter().filter_map(|(label, names)| names.iter().find_map(|n| data.bone_index(n)).map(|i| (*label, i))).collect()
}

/// Does bone `i` match the search text (friendly or original name, any case)?
pub fn bone_matches(data: &ModelData, i: usize, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    let Some(b) = data.bones.get(i) else { return false };
    let words = |s: &str| s.to_lowercase().contains(&q);
    // "hand" also finds the wrists (MMD's hand bone is the wrist)
    let hand = q == "hand" && (b.name.contains("手首") || b.name.contains('手'));
    words(&b.name) || words(&friendly_bone(&b.name)) || words(&b.name_en) || hand
}

/// Search results, best first: friendly or original names that match before English-only
/// matches (a model's English names often say "wrist" for other arm bones).
pub fn search(data: &ModelData, query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    let mut hits: Vec<(u8, usize)> = (0..data.bones.len())
        .filter(|&i| bone_matches(data, i, query))
        .map(|i| {
            let b = &data.bones[i];
            let f = friendly_bone(&b.name).to_lowercase();
            let rank = if f.starts_with(&q) || b.name.starts_with(query.trim()) {
                0
            } else if f.contains(&q) || b.name.contains(query.trim()) {
                1
            } else {
                2
            };
            (rank, i)
        })
        .collect();
    hits.sort();
    hits.into_iter().map(|h| h.1).take(300).collect()
}

/// The bones of each display frame (表示枠) in the model's order, then those in none.
fn frame_groups(data: &ModelData) -> Vec<(String, Vec<usize>)> {
    let mut seen = vec![false; data.bones.len()];
    let mut out: Vec<(String, Vec<usize>)> = Vec::new();
    for f in &data.frames {
        let bones: Vec<usize> = f.items.iter().filter(|(morph, i)| !*morph && *i >= 0 && (*i as usize) < data.bones.len()).map(|(_, i)| *i as usize).collect();
        if bones.is_empty() {
            continue;
        }
        for &b in &bones {
            seen[b] = true;
        }
        let fname = friendly_bone(&f.name);
        let name = if fname == f.name { f.name.clone() } else { format!("{fname} · {}", f.name) };
        out.push((name, bones));
    }
    let rest: Vec<usize> = (0..data.bones.len()).filter(|&i| !seen[i]).collect();
    if !rest.is_empty() {
        out.push((if out.is_empty() { "All bones".into() } else { "Other bones".into() }, rest));
    }
    out
}

#[derive(Clone, Default)]
struct Open {
    query: String,
    hl: usize,
    focus: bool,
    /// The keyboard was used (typing or ↑/↓): show the highlighted row.
    keys: bool,
}

/// The bone picker. `bone`: the bone now (None: `none`, e.g. "Auto (頭)", or nothing chosen).
/// Returns the new choice when one was made (Some(None) = `none` picked).
#[allow(clippy::too_many_arguments)]
pub fn bone_picker(ui: &mut egui::Ui, id: Id, data: &ModelData, model_id: u64, bone: Option<usize>, none: Option<&str>, width: f32, st: &mut BonePickState) -> Option<Option<usize>> {
    // an eyedropper click from the view
    if let Some((pid, b)) = st.done {
        if pid == id {
            st.done = None;
            st.remember(model_id, b);
            return Some(Some(b));
        }
    }
    let dropping = st.request.is_some_and(|r| r.0 == id);
    let text = if dropping {
        "Click a bone in the view… (Esc)".to_string()
    } else {
        match bone {
            Some(b) => bone_label(data, b),
            None => none.unwrap_or("Choose a bone").to_string(),
        }
    };
    let popup_id = id.with("bone_popup");
    let resp = ui
        .add_sized([width, 22.0], egui::Button::new(RichText::new(format!("{text}  ⏷")).color(if dropping { theme::ACCENT } else { theme::TEXT_HI })).truncate())
        .on_hover_text(match bone {
            Some(b) => format!("{} · click to choose another bone (search, common bones, or pick it in the view)", bone_label(data, b)),
            None => "Choose a bone: search, common bones, or pick it in the view".into(),
        });
    let state_id = id.with("bone_popup_state");
    if resp.clicked() {
        ui.ctx().data_mut(|d| d.insert_temp(state_id, Open { focus: true, ..Default::default() }));
    }
    let mut out: Option<Option<usize>> = None;
    let mut eyedrop = false;
    let mut close = false;
    egui::Popup::from_toggle_button_response(&resp).id(popup_id).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).width(width.max(280.0)).show(|ui| {
        let mut o: Open = ui.ctx().data(|d| d.get_temp(state_id)).unwrap_or_default();
        ui.horizontal(|ui| {
            if icons::icon_button(ui, icons::EYEDROPPER, "Pick in the view: click a bone (the fastest way) · Esc cancels", false).clicked() {
                eyedrop = true;
            }
            let te = ui.add(egui::TextEdit::singleline(&mut o.query).hint_text("Search: wrist, 手首, hand…").desired_width(f32::INFINITY));
            if o.focus {
                te.request_focus();
                o.focus = false;
            }
            if te.changed() {
                o.hl = 0;
                o.keys = true;
            }
        });
        ui.separator();
        // the rows ↑/↓ move through
        let searching = !o.query.trim().is_empty();
        let mut nav: Vec<Option<usize>> = Vec::new();
        let (up, down, enter, esc) = ui.input(|i| (i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown), i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
        if up || down {
            o.keys = true;
        }
        let hl_shown = if o.keys { o.hl } else { usize::MAX };
        egui::ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
            let row = |ui: &mut egui::Ui, nav: &mut Vec<Option<usize>>, b: Option<usize>, label: String, hl: usize| {
                let k = nav.len();
                nav.push(b);
                let on = b == bone;
                let r = ui.add(egui::Button::selectable(on || k == hl, RichText::new(label).color(if on { theme::ACCENT } else { theme::TEXT_HI })));
                if k == hl && (up || down) {
                    r.scroll_to_me(None);
                }
                r.clicked()
            };
            if searching {
                let hits = search(data, &o.query);
                if hits.is_empty() {
                    ui.label(RichText::new("No bone matches").color(theme::TEXT_DIM));
                }
                for i in hits {
                    if row(ui, &mut nav, Some(i), bone_label(data, i), hl_shown) {
                        out = Some(Some(i));
                    }
                }
                return;
            }
            if let Some(n) = none {
                if row(ui, &mut nav, None, n.to_string(), hl_shown) {
                    out = Some(None);
                }
            }
            let common = common_bones(data);
            if !common.is_empty() {
                ui.label(RichText::new("Common").size(theme::TEXT_SM).color(theme::TEXT_DIM));
                for (label, i) in common {
                    let name = &data.bones[i].name;
                    let text = if label.eq_ignore_ascii_case(name) { label.to_string() } else { format!("{label} · {name}") };
                    if row(ui, &mut nav, Some(i), text, hl_shown) {
                        out = Some(Some(i));
                    }
                }
            }
            let recent: Vec<usize> = st.recent.get(&model_id).map(|r| r.iter().copied().filter(|&b| b < data.bones.len()).collect()).unwrap_or_default();
            if !recent.is_empty() {
                ui.label(RichText::new("Recent").size(theme::TEXT_SM).color(theme::TEXT_DIM));
                for i in recent {
                    if row(ui, &mut nav, Some(i), bone_label(data, i), hl_shown) {
                        out = Some(Some(i));
                    }
                }
            }
            ui.label(RichText::new("Every bone").size(theme::TEXT_SM).color(theme::TEXT_DIM));
            for (gi, (name, bones)) in frame_groups(data).into_iter().enumerate() {
                egui::CollapsingHeader::new(format!("{name} ({})", bones.len())).id_salt(id.with(("bone_group", gi))).default_open(false).show(ui, |ui| {
                    for i in bones {
                        let on = Some(i) == bone;
                        if ui.add(egui::Button::selectable(on, RichText::new(bone_label(data, i)).color(if on { theme::ACCENT } else { theme::TEXT_HI }))).clicked() {
                            out = Some(Some(i));
                        }
                    }
                });
            }
        });
        if !nav.is_empty() {
            if down {
                o.hl = (o.hl + 1).min(nav.len() - 1);
            }
            if up {
                o.hl = o.hl.saturating_sub(1);
            }
            o.hl = o.hl.min(nav.len() - 1);
            if enter && out.is_none() {
                out = Some(nav[o.hl]);
            }
        }
        if esc {
            close = true;
        }
        ui.ctx().data_mut(|d| d.insert_temp(state_id, o));
    });
    if eyedrop {
        st.request = Some((id, model_id));
        close = true;
    }
    if out.is_some() {
        close = true;
        if let Some(Some(b)) = out {
            st.remember(model_id, b);
        }
    }
    if close {
        egui::Popup::close_id(ui.ctx(), popup_id);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Bone;

    fn model(names: &[&str]) -> ModelData {
        let mut d = ModelData::default();
        for n in names {
            d.bones.push(Bone::new(n, glam::Vec3::ZERO, -1));
        }
        d
    }

    #[test]
    fn bone_names_read_in_plain_words_and_search_finds_them_both_ways() {
        // If this fails, the bone picker shows bare Japanese names, or typing "wrist" / "手首" /
        // "hand" doesn't find the wrist.
        let d = model(&["全ての親", "センター", "上半身", "頭", "右手首", "左手首", "右ひじ", "左足ＩＫ", "右人指１", "髪飾り"]);
        assert_eq!(bone_label(&d, 4), "Wrist R · 右手首");
        assert_eq!(friendly_bone("右ひじ"), "Elbow R");
        assert_eq!(friendly_bone("左足ＩＫ"), "Leg IK L");
        assert_eq!(friendly_bone("右人指１"), "Index 1 R");
        assert_eq!(friendly_bone("全ての親"), "Root");
        assert_eq!(friendly_bone("飾り"), "飾り", "unknown words keep the original");
        for q in ["wrist", "Wrist R", "手首", "hand"] {
            assert!(bone_matches(&d, 4, q), "{q}");
        }
        // English-only matches come after the friendly ones
        let mut d2 = model(&["右手捩", "右手首"]);
        d2.bones[0].name_en = "wrist twist R".into();
        assert_eq!(search(&d2, "wrist"), vec![1, 0]);
        assert!(!bone_matches(&d, 6, "wrist"));
        let common: Vec<&str> = common_bones(&d).iter().map(|c| c.0).collect();
        assert_eq!(common, ["Hand R", "Hand L", "Head", "Center", "Upper body", "Root"]);
        assert_eq!(common_bones(&d)[0].1, 4, "Common → Hand R is 右手首");
        let mut st = BonePickState::default();
        for b in [1, 2, 3, 4, 5, 6, 2] {
            st.remember(9, b);
        }
        assert_eq!(st.recent[&9], vec![2, 6, 5, 4, 3], "the last five, newest first");
    }
}
