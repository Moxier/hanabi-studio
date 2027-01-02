/// A value label (see `theme::value_label`) that resets / pastes the value in place and queues an
/// undo step. `$here` is the value's place now; the closure finds the same place later for Undo
/// / Redo (`[k = v, …]` are values moved into it). Evaluates to true when the value changed.
///
/// `vlabel!(ui, fixes, "Distance", 0.0, c.distance, d.distance, [] |a| Some(&mut a.scene.camera.distance))`
macro_rules! vlabel {
    ($ui:expr, $fixes:expr, $name:expr, $w:expr, $here:expr, $def:expr, [$($c:ident = $cv:expr),*] |$a:ident| $place:expr) => {{
        let __cur = $here;
        let __def = $def;
        match crate::ui::theme::value_label($ui, $name, $w, __cur, __def) {
            Some(__new) => {
                $here = __new;
                let mut __held = __cur;
                let __status = if crate::ui::theme::Val::same(&__new, &__def) {
                    format!("Reset {} to {}", $name, crate::ui::theme::Val::text(&__def))
                } else {
                    format!("Pasted {} = {}", $name, crate::ui::theme::Val::text(&__new))
                };
                $(let $c = $cv;)*
                $fixes.push(crate::app::ValueFix {
                    status: __status,
                    swap: Box::new(move |$a: &mut crate::app::App| {
                        if let Some(__p) = $place {
                            std::mem::swap(__p, &mut __held);
                        }
                    }),
                });
                true
            }
            None => false,
        }
    }};
}

pub mod anim;
#[cfg(test)]
mod autokey_tests;
#[cfg(test)]
mod anim_bug_tests;
#[cfg(test)]
mod shell_tests;
#[cfg(test)]
mod audit_tests;
#[cfg(test)]
mod picking_tests;
#[cfg(test)]
mod hmo_tests;
#[cfg(test)]
mod render_job_tests;
#[cfg(test)]
mod sar_tests;
pub mod attach_ui;
pub mod animtools;
pub mod bonepick;
pub mod color;
pub mod fxstack;
pub mod fxundo;
#[cfg(test)]
mod fxundo_tests;
#[cfg(test)]
mod physmode_tests;
pub mod hands_ui;
pub mod home;
pub mod inspector;
pub mod keying;
pub mod paramtracks;
pub mod layers_ui;
pub mod lightgizmo;
pub mod lightinsp;
pub mod materials;
pub mod matpick_ui;
pub mod meshpick_ui;
pub mod missing_ui;
pub mod navgizmo;
pub mod modifiers_ui;
pub mod nodes;
pub mod outliner;
pub mod phystune_ui;
pub mod physpick_ui;
pub mod physfeel_ui;
pub mod physcoll_ui;
pub mod phystest_ui;
pub mod projgraph;
pub mod render_ws;
pub mod shell;
pub mod resources;
pub mod theme;
pub mod timeline;
pub mod viewport;
pub mod videohelp;
pub mod welcome;
pub mod links;
pub mod credits;
pub mod draw_order;
pub mod curves;
pub mod icons;
pub mod poselib_ui;
pub mod prefs_ui;
