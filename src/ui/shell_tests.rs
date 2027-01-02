//! The shared screen: modes, panels, Home, the timeline's states and what a click may do.

#[test]
fn japanese_names_show_in_both_weights() {
    // If this fails, a Japanese group or model name turns into boxes where the text is bold.
    use egui::FontFamily;
    let f = crate::ui::theme::font_definitions();
    let (normal, bold) = (&f.families[&FontFamily::Proportional], &f.families[&FontFamily::Name("semibold".into())]);
    assert_eq!((normal[0].as_str(), bold[0].as_str()), ("inter", "inter-semibold"));
    assert_eq!(bold[1..], normal[..], "the same fallbacks, in the same order");
}

#[test]
fn a_dropdown_and_a_panel_button_are_26_high() {
    // If this fails, buttons and dropdowns in one row have different heights and the rows jump.
    let ctx = egui::Context::default();
    crate::ui::theme::apply(&ctx);
    let mut h = (0.0, 0.0, 0.0);
    for _ in 0..3 {
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            let c = crate::ui::theme::combo("test_combo", "Same as scene").show_ui(ui, |_| {}).response.rect.height();
            let b = crate::ui::theme::button(ui, "Load…").rect.height();
            let plain = ui.button("Load…").rect.height();
            h = (c, b, plain);
        });
    }
    assert_eq!((h.0, h.1), (26.0, 26.0), "combo and panel button (egui's own: {})", h.2);
}
