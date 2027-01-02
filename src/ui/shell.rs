//! The one screen every mode shares: the mode rail, the left panel, the view, the right panel,
//! the mode's own dock and the timeline.

/// The mouse over the 3D view itself: None while it is over something on top of the view (the
/// floating bar, a menu, a window), so nothing under those lights up or can be picked.
pub fn view_pointer(ui: &egui::Ui) -> Option<egui::Pos2> {
    ui.input(|i| i.pointer.hover_pos()).filter(|p| ui.ctx().layer_id_at(*p).is_none_or(|l| l == ui.layer_id()))
}
