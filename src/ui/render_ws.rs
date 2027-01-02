//! Render workspace: quick presets, picture size, length, video frame rate (kept separate from
//! the animation's own frame rate), file type, a summary, the framed preview and progress.

use crate::app::App;
use crate::export::{ffmpeg_available, OutFormat, RenderSettings};
use crate::ui::theme;
use egui::{vec2, Color32, Rect, RichText};

/// 8.0 s → "0:08.0", 75 s → "1:15.0"
pub fn fmt_len(secs: f32) -> String {
    let s = secs.max(0.0);
    format!("{}:{:04.1}", (s / 60.0).floor() as u32, s % 60.0)
}

fn aspect(w: u32, h: u32) -> String {
    fn gcd(a: u32, b: u32) -> u32 {
        if b == 0 { a } else { gcd(b, a % b) }
    }
    let g = gcd(w, h).max(1);
    let (a, b) = (w / g, h / g);
    match (a, b) {
        (16, 9) | (9, 16) | (1, 1) | (4, 3) | (21, 9) => format!("{a}:{b}"),
        _ => format!("{:.2}:1", w as f32 / h.max(1) as f32),
    }
}

/// The output picture size: size chips, width / height, swap and the aspect. The one place these
/// controls are built: the Render page's Picture card and the viewport's Output button use it.
/// True when the size changed.
pub fn size_controls(ui: &mut egui::Ui, s: &mut RenderSettings) -> bool {
    let before = (s.width, s.height);
    ui.horizontal_wrapped(|ui| {
        for (n, w, h) in [("720p", 1280, 720), ("1080p", 1920, 1080), ("1440p", 2560, 1440), ("4K", 3840, 2160), ("Vertical", 1080, 1920), ("Square", 1080, 1080)] {
            if ui.selectable_label(s.width == w && s.height == h, n).clicked() {
                s.width = w;
                s.height = h;
            }
        }
    });
    ui.horizontal(|ui| {
        ui.add(egui::DragValue::new(&mut s.width).range(64..=7680).suffix(" px"));
        if ui.small_button("⇄").on_hover_text("Swap width and height (landscape ↔ portrait)").clicked() {
            std::mem::swap(&mut s.width, &mut s.height);
        }
        ui.add(egui::DragValue::new(&mut s.height).range(64..=7680).suffix(" px"));
        ui.label(RichText::new(aspect(s.width, s.height)).size(11.0).color(theme::TEXT_DIM));
    });
    (s.width, s.height) != before
}

struct Preset {
    name: &'static str,
    sub: &'static str,
    w: u32,
    h: u32,
    fps: f32,
    format: OutFormat,
}

const PRESETS: [Preset; 6] = [
    Preset { name: "YouTube HD", sub: "1080p · 60 fps · MP4", w: 1920, h: 1080, fps: 60.0, format: OutFormat::Mp4 },
    Preset { name: "YouTube 4K", sub: "2160p · 60 fps · MP4", w: 3840, h: 2160, fps: 60.0, format: OutFormat::Mp4 },
    Preset { name: "Shorts / TikTok", sub: "1080×1920 · 60 fps", w: 1080, h: 1920, fps: 60.0, format: OutFormat::Mp4 },
    Preset { name: "Classic 30 fps", sub: "1080p · 30 fps · MP4", w: 1920, h: 1080, fps: 30.0, format: OutFormat::Mp4 },
    Preset { name: "For editing", sub: "1080p · 60 fps · ProRes MOV", w: 1920, h: 1080, fps: 60.0, format: OutFormat::Mov },
    Preset { name: "Image frames", sub: "1080p · PNG sequence", w: 1920, h: 1080, fps: 30.0, format: OutFormat::PngSequence },
];

fn set_format(s: &mut RenderSettings, f: OutFormat) {
    s.format = f;
    s.path = if f.ext().is_empty() { s.path.with_extension("") } else { s.path.with_extension(f.ext()) };
}

/// A wide selectable tile with a title and a small second line.
fn tile(ui: &mut egui::Ui, selected: bool, title: &str, sub: &str, w: f32) -> egui::Response {
    let resp = egui::Frame::new()
        .fill(if selected { theme::ACCENT.linear_multiply(0.18) } else { theme::BG2 })
        .stroke(egui::Stroke::new(1.0, if selected { theme::ACCENT } else { theme::BG3 }))
        .corner_radius(egui::CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.set_width(w - 16.0);
            // two lines, cut to the tile: a long line would widen every row under it
            ui.vertical(|ui| {
                ui.add(egui::Label::new(RichText::new(title).size(12.5).strong().color(Color32::WHITE)).truncate());
                ui.add(egui::Label::new(RichText::new(sub).size(10.5).color(theme::TEXT_DIM)).truncate());
            });
        })
        .response
        .interact(egui::Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

impl App {
    /// Render's left panel: the settings scroll, the summary and the Render button stay in view
    /// at the bottom.
    pub(crate) fn render_left(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        egui::Panel::bottom("render_go").frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(0, 8))).show(ui, |ui| self.render_footer(ui, frame));
        egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| self.render_settings_ui(ui));
    }

    /// Render's view: the output preview framed in the room there is, or the free view filling it.
    pub(crate) fn render_view(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame, room: Rect) {
        let preview = self.output_preview();
        if !preview {
            // Free view: the normal view, filling the room as in the other modes; the switch
            // floats at its bottom left
            self.viewport(ui, frame, room, false);
            let at = room.left_bottom() + vec2(10.0, -10.0 - theme::ACTION_H - 8.0);
            egui::Area::new(ui.scope_id().with("render_view_pick")).fixed_pos(at).order(egui::Order::Middle).show(ui.ctx(), |ui| {
                egui::Frame::new().fill(theme::OVERLAY_BG).corner_radius(theme::RADIUS).inner_margin(4).show(ui, |ui| self.render_view_pick(ui));
            });
            return;
        }
        let avail = room.shrink(18.0);
        let aspect_r = self.render_settings.width as f32 / self.render_settings.height.max(1) as f32;
        let (mut w, mut h) = (avail.width(), avail.width() / aspect_r);
        if h > avail.height() - 70.0 {
            h = avail.height() - 70.0;
            w = h * aspect_r;
        }
        let fit = Rect::from_center_size(avail.center() - vec2(0.0, 30.0), vec2(w.max(32.0), h.max(32.0)));
        // 100 %: the picture gets the whole room above the text, and is cut to it
        let rect = if self.render_100 { Rect::from_min_max(avail.min, egui::pos2(avail.max.x, avail.max.y - 70.0)) } else { fit };
        ui.painter().rect_filled(rect.expand(3.0), 4.0, Color32::BLACK);
        self.viewport(ui, frame, rect, false);
        self.render_zoom_buttons(ui, rect);
        let below = Rect::from_min_size(rect.left_bottom() + vec2(0.0, 12.0), vec2(rect.width(), 60.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(below), |ui| {
            if let Some((p, w, h, k, n)) = self.still_job.clone() {
                ui.add(egui::ProgressBar::new(k as f32 / n.max(1) as f32).text(format!("Picture {w}×{h} · sample {} / {} → {}", group_digits(k), group_digits(n), p.display())).fill(theme::ACCENT));
                if theme::button(ui, "Cancel").clicked() {
                    if let Some(m) = self.cancel_still_job() {
                        self.set_status(m);
                    }
                }
            } else if let Some(job) = &self.job {
                // the share done counts the current frame's samples, so the time left shows
                // up during the first frame and the bar moves within a slow frame
                let p = job.progress();
                let elapsed = job.started.elapsed().as_secs_f32();
                let eta = if p > 0.0001 { elapsed / p - elapsed } else { 0.0 };
                let frames_done = p * job.total() as f32;
                let samples = if job.samples > 1 { format!("  ·  sample {} / {}", group_digits(job.sample), group_digits(job.samples)) } else { String::new() };
                let left = if p > 0.0001 { format!("about {} left", fmt_len(eta)) } else { "working out the time left".into() };
                ui.add(egui::ProgressBar::new(p).text(format!(
                    "Video frame {} / {}{samples}  ·  {:.0}%  ·  {}  ·  {left}",
                    (job.next + 1).min(job.total()),
                    job.total(),
                    p * 100.0,
                    crate::export::fmt_rate(frames_done / elapsed.max(0.001)),
                )).fill(theme::ACCENT));
                if theme::button(ui, "Cancel").clicked() {
                    self.cancel_render_job();
                }
            } else {
                let mut s = self.render_settings.clone();
                s.anim_fps = self.scene.fps;
                ui.label(RichText::new(format!("What the render will write · {} · {} fps video · {} long", self.sar_summary(), s.fps, fmt_len(s.seconds()))).color(theme::TEXT_DIM));
                self.render_view_pick(ui);
            }
        });
    }

    /// The render's own picture on the camera keys, or the view of the other modes.
    fn render_view_pick(&mut self, ui: &mut egui::Ui) {
        let pick = ui.allocate_ui_with_layout(vec2(240.0, theme::ACTION_H), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            theme::chips(ui, &[
                ("Output preview", "What the video will show: the render's picture on the camera keys", !self.render_free),
                ("Free view", "The view of the other modes, to look around · the video still uses the camera keys", self.render_free),
            ])
        });
        if let Some(i) = pick.inner {
            self.render_free = i == 1;
        }
    }

    /// Fit / 100 % at the picture's bottom right corner (the top right keeps the "camera moved"
    /// line).
    fn render_zoom_buttons(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let size = vec2(92.0, 22.0);
        let r = Rect::from_min_size(rect.right_bottom() - size - vec2(8.0, 8.0), size);
        ui.painter().rect_filled(r, theme::RADIUS, theme::OVERLAY_BG);
        ui.scope_builder(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if ui.selectable_label(!self.render_100, RichText::new("Fit").size(theme::TEXT_SM)).on_hover_text("The whole picture in the room there is").clicked() {
                self.render_100 = false;
                self.render_pan = vec2(0.0, 0.0);
            }
            if ui.selectable_label(self.render_100, RichText::new("100 %").size(theme::TEXT_SM)).on_hover_text("One picture pixel per screen pixel · drag with the left button to move it").clicked() {
                self.render_100 = true;
            }
        });
    }

    pub(crate) fn render_settings_ui(&mut self, ui: &mut egui::Ui) {
        let mut fixes: Vec<crate::app::ValueFix> = Vec::new();
        let _busy = self.job.is_some();
        let anim_fps = self.scene.fps;
        let has_ff = ffmpeg_available();
        let has_song = self.scene.audio.is_some();
        let song_muted = self.scene.audio.as_ref().map(|a| a.gain() <= 0.0).unwrap_or(false);
        let (pstart, pend, last) = (self.scene.play_start, self.scene.play_end, self.scene.end_frame().max(1));
        let cur = self.scene.frame.round() as u32;
        if !self.effects_preview {
            ui.label(RichText::new("Effects are off on the Animation page (E) · this picture and the render use them").size(theme::TEXT_SM).color(theme::ACCENT_TEXT));
        }
        self.render_settings.anim_fps = anim_fps;

        // ── Quick setup
        theme::section(ui, "Quick setup");
        let s = &mut self.render_settings;
        let tw = ((ui.available_width() - 6.0) / 2.0).max(120.0);
        for pair in PRESETS.chunks(2) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for p in pair {
                    let usable = p.format == OutFormat::PngSequence || has_ff;
                    let sel = s.width == p.w && s.height == p.h && s.fps == p.fps && s.format == p.format;
                    let r = ui.add_enabled_ui(usable, |ui| tile(ui, sel, p.name, p.sub, tw)).inner;
                    let r = if usable { r } else { r.on_hover_text("Needs ffmpeg for video files (see Output below)") };
                    if usable && r.clicked() {
                        s.width = p.w;
                        s.height = p.h;
                        s.fps = p.fps;
                        set_format(s, p.format);
                    }
                }
            });
            ui.add_space(4.0);
        }

        // ── Picture
        theme::section(ui, "Picture");
        theme::card(ui, |ui| {
            ui.set_width(ui.available_width());
            size_controls(ui, s);
            ui.checkbox(&mut s.msaa, "Smooth edges (4× anti-aliasing)");
            ui.horizontal(|ui| {
                ui.label("Quality");
                quality_buttons(ui, &mut s.render_quality);
            })
            .response
            .on_hover_text("Picture quality of the render: shadow sharpness, samples in blur, ambient occlusion, reflections and light shafts, particles drawn. The view has its own level (top bar)");
        });
        // kept in the preferences, not the project (the same switch as Preferences → Rendering)
        ui.checkbox(&mut self.prefs.grid_in_renders, "Floor grid in the render").on_hover_text("Off: the grid is only a guide in the view. The view's Grid setting must be on too · also in Preferences → Rendering");

        // ── Length
        theme::section(ui, "Length");
        theme::card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label("From frame");
                ui.add(egui::DragValue::new(&mut s.start).range(0..=1_000_000));
                ui.label("to");
                let st = s.start;
                ui.add(egui::DragValue::new(&mut s.end).range(st..=1_000_000));
            });
            ui.horizontal_wrapped(|ui| {
                if ui.selectable_label(s.start == pstart && s.end == pend, "Timeline range").on_hover_text("The play range set on the timeline").clicked() {
                    s.start = pstart;
                    s.end = pend;
                }
                if ui.selectable_label(s.start == 0 && s.end == last, "Whole animation").clicked() {
                    s.start = 0;
                    s.end = last;
                }
                if ui.small_button("From playhead").on_hover_text("Start at the current frame").clicked() {
                    s.start = cur.min(s.end);
                }
            });
            ui.label(RichText::new(format!("{} long · animation frames {}–{} at {} fps", fmt_len(s.seconds()), s.start, s.end, anim_fps)).size(11.0).color(theme::TEXT_DIM));
        });

        // ── Animation frame rate (the project's key rate; its only place)
        theme::section_tip(ui, "Animation frame rate", "Keyframes per second of this project · keep 30 for VMD dances · new projects start at the rate in Preferences");
        theme::card(ui, |ui| {
            ui.set_width(ui.available_width());
            anim_fps_buttons(ui, &mut self.scene.fps);
        });

        // ── Video frame rate
        theme::section_tip(ui, "Video frame rate", &format!("Video frames per second · the animation's rate ({anim_fps} fps) is just above"));
        theme::card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                for v in [24.0, 30.0, 60.0] {
                    let label = if (v - anim_fps).abs() < 0.01 { format!("{v} fps (= animation)") } else { format!("{v} fps") };
                    let tip = if (v - anim_fps).abs() < 0.01 {
                        "One video frame for every animation frame".to_string()
                    } else if v > anim_fps {
                        format!("Smoother: frames between the {anim_fps} fps keys are calculated")
                    } else {
                        format!("Fewer frames than the {anim_fps} fps animation; same speed and length")
                    };
                    if ui.add(egui::Button::selectable(s.fps == v, RichText::new(label).size(13.0)).min_size(vec2(70.0, 26.0))).on_hover_text(tip).clicked() {
                        s.fps = v;
                    }
                }
            });
            ui.label(RichText::new(format!("→ {} video frames", s.video_frames())).size(11.0).color(theme::TEXT_DIM));
        });

        // ── Output
        theme::section(ui, "Output");
        theme::card(ui, |ui| {
            ui.set_width(ui.available_width());
            for (f, what) in [
                (OutFormat::Mp4, "Plays everywhere; best for uploading and sharing."),
                (OutFormat::WebM, "Open web format; smaller files."),
                (OutFormat::Mov, "Large, top quality; for video editing apps."),
                (OutFormat::PngSequence, "One picture per frame; works without ffmpeg."),
            ] {
                let enabled = f == OutFormat::PngSequence || has_ff;
                ui.add_enabled_ui(enabled, |ui| {
                    ui.horizontal(|ui| {
                        if ui.radio(s.format == f, f.label()).on_hover_text(what).clicked() {
                            set_format(s, f);
                        }
                    });
                });
            }
            if !has_ff {
                ui.label(RichText::new("Video files need ffmpeg · PNG frames work now").size(11.0).color(theme::KEY));
            }
            if matches!(s.format, OutFormat::Mp4 | OutFormat::WebM) {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Quality");
                    for (n, q) in [("Best", 14), ("High", 18), ("Balanced", 23), ("Small file", 28)] {
                        if ui.selectable_label(s.quality == q, n).clicked() {
                            s.quality = q;
                        }
                    }
                });
                ui.collapsing(RichText::new("Fine quality setting").size(11.0), |ui| {
                    ui.horizontal(|ui| {
                        ui.add(crate::ui::theme::slider(&mut s.quality, 12..=32)).on_hover_text("Lower = better picture, bigger file");
                        vlabel!(ui, fixes, "Quality value", 0.0, s.quality, crate::export::RenderSettings::default().quality, [] |a| Some(&mut a.render_settings.quality));
                    });
                });
            }
            ui.add_space(4.0);
            ui.add_enabled_ui(has_song && !song_muted && s.format != OutFormat::PngSequence, |ui| {
                ui.checkbox(&mut s.include_audio, "Include the song");
            });
            if !has_song {
                ui.label(RichText::new("No song in this project.").size(10.5).color(theme::TEXT_DIM));
            } else if song_muted {
                ui.label(RichText::new("Song muted · left out of the video").size(10.5).color(theme::TEXT_DIM));
            }
            ui.add_space(4.0);
            ui.label(RichText::new(if s.format == OutFormat::PngSequence { "Folder" } else { "File" }).size(11.0).color(theme::TEXT_DIM));
            ui.add(egui::Label::new(RichText::new(s.path.display().to_string()).size(11.0).monospace()).truncate().selectable(true)).on_hover_text(s.path.display().to_string());
            ui.horizontal(|ui| {
                if theme::button(ui, "Choose where to save…").clicked() {
                    let picked = if s.format == OutFormat::PngSequence {
                        rfd::FileDialog::new().pick_folder()
                    } else {
                        rfd::FileDialog::new().set_file_name(format!("render.{}", s.format.ext())).save_file()
                    };
                    if let Some(p) = picked {
                        s.path = p;
                    }
                }
                ui.checkbox(&mut s.open_when_done, "Open folder when done");
            });
        });
        if !has_ff && theme::button(ui, "Set up video export…").clicked() {
            self.show_video_help = true;
        }

        theme::hint(ui, "Frames are drawn on the GPU as fast as possible (not in real time), with physics stepped once per video frame, so the result matches playback.");
        self.apply_value_fixes(fixes);
    }

    pub(crate) fn render_footer(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let busy = self.job.is_some() || self.still_job.is_some();
        let has_ff = ffmpeg_available();
        let has_song = self.scene.audio.is_some();
        let song_muted = self.scene.audio.as_ref().map(|a| a.gain() <= 0.0).unwrap_or(false);
        self.render_settings.anim_fps = self.scene.fps;
        // ── Summary and render
        let s = self.render_settings.clone();
        let song = if s.include_audio && has_song && !song_muted && s.format != OutFormat::PngSequence { " · with song" } else { "" };
        egui::Frame::new().fill(theme::BG2).stroke(egui::Stroke::new(1.0, theme::BG3)).corner_radius(egui::CornerRadius::same(7)).inner_margin(egui::Margin::same(9)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(format!("{}×{} · {} fps · {} · {}{song}", s.width, s.height, s.fps, fmt_len(s.seconds()), match s.format {
                OutFormat::Mp4 => "MP4",
                OutFormat::WebM => "WebM",
                OutFormat::Mov => "MOV",
                OutFormat::PngSequence => "PNG frames",
            })).strong());
            ui.label(RichText::new(format!("{} frames to render", s.video_frames())).size(11.0).color(theme::TEXT_DIM));
            let (w, h) = s.written_size();
            if (w, h) != (s.width, s.height) {
                ui.label(RichText::new(format!("Written as {w}×{h}: MP4 needs an even width and height")).size(11.0).color(theme::TEXT_DIM));
            }
        });
        ui.add_space(6.0);
        let can_render = !busy && self.renderer.is_some() && (s.format == OutFormat::PngSequence || has_ff);
        ui.add_enabled_ui(can_render, |ui| {
            let b = egui::Button::new((crate::ui::icons::img(crate::ui::icons::WS_RENDER, 18.0, Color32::WHITE), RichText::new("Render animation").size(15.0).color(Color32::WHITE))).fill(theme::ACCENT).min_size(vec2(ui.available_width(), 36.0));
            if ui.add(b).on_hover_text("Draws every frame on the GPU, physics stepped per frame, so it matches playback").clicked() {
                self.start_render_job();
            }
        });
        ui.add_enabled_ui(!busy && self.renderer.is_some(), |ui| {
            if ui.add(egui::Button::new((crate::ui::icons::img(crate::ui::icons::CAMERA, 15.0, ui.visuals().text_color()), "Save current frame as image…")).min_size(vec2(ui.available_width(), 26.0))).clicked() {
                self.render_still_dialog(frame);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, PointerButton, Pos2};

    /// Draw the shared size controls once with these events; returns the clickable widgets'
    /// rectangles in drawing order.
    fn draw(ctx: &egui::Context, s: &mut RenderSettings, events: Vec<Event>, t: f64) -> Vec<Rect> {
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0))), events, time: Some(t), ..Default::default() };
        let _ = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                size_controls(ui, s);
            });
        });
        ctx.viewport(|v| v.prev_pass.widgets.layers().flat_map(|(_, w)| w.iter()).filter(|w| w.sense.senses_click() && w.rect.width() < 200.0).map(|w| w.rect).collect())
    }

    #[test]
    fn picking_a_size_in_the_shared_controls_changes_the_output_and_marks_the_project_changed() {
        // If this fails, the size chips (on the Render page and in the viewport's Output popup)
        // no longer set the output size, or the change doesn't show the unsaved-changes dot.
        let ctx = egui::Context::default();
        let mut app = crate::selftest_tlperf::headless_app(&ctx);
        app.mark_saved();
        let mut s = app.render_settings.clone();
        assert_eq!((s.width, s.height), (1920, 1080));
        let widgets = draw(&ctx, &mut s, vec![], 0.0);
        // the chips come first: 720p, 1080p, 1440p, 4K, Vertical, Square
        let vertical = widgets[4].center();
        draw(&ctx, &mut s, vec![Event::PointerMoved(vertical)], 0.1);
        draw(&ctx, &mut s, vec![Event::PointerButton { pos: vertical, button: PointerButton::Primary, pressed: true, modifiers: Default::default() }], 0.2);
        let mut changed = false;
        let raw_up = Event::PointerButton { pos: vertical, button: PointerButton::Primary, pressed: false, modifiers: Default::default() };
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0))), events: vec![raw_up], time: Some(0.3), ..Default::default() };
        let _ = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default().show(ui, |ui| changed = size_controls(ui, &mut s));
        });
        assert!(changed, "the controls say the size changed");
        assert_eq!((s.width, s.height), (1080, 1920), "Vertical is 1080×1920");
        app.render_settings = s;
        app.refresh_dirty(true);
        assert!(app.dirty, "the project shows unsaved changes");
    }

    #[test]
    fn the_render_page_changes_the_projects_animation_frame_rate() {
        // If this fails, the project's animation fps (removed from the timeline) can't be
        // changed anywhere.
        let ctx = egui::Context::default();
        let mut fps = 30.0f32;
        let run = |ctx: &egui::Context, fps: &mut f32, events: Vec<Event>, t: f64| -> bool {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0))), events, time: Some(t), ..Default::default() };
            let mut picked = false;
            let _ = ctx.run_ui(raw, |ui| {
                egui::CentralPanel::default().show(ui, |ui| picked = super::anim_fps_buttons(ui, fps));
            });
            picked
        };
        run(&ctx, &mut fps, vec![], 0.0);
        let buttons: Vec<Rect> = ctx.viewport(|v| v.prev_pass.widgets.layers().flat_map(|(_, w)| w.iter()).filter(|w| w.sense.senses_click()).map(|w| w.rect).collect());
        assert_eq!(buttons.len(), 3, "24, 30, 60");
        let p = buttons[2].center();
        run(&ctx, &mut fps, vec![Event::PointerMoved(p)], 0.1);
        run(&ctx, &mut fps, vec![Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: true, modifiers: Default::default() }], 0.2);
        let picked = run(&ctx, &mut fps, vec![Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: false, modifiers: Default::default() }], 0.3);
        assert!(picked && fps == 60.0, "60 fps picked: {fps}");
    }
}

/// The project's animation frame rate as a row of buttons; true when one was picked.
pub fn anim_fps_buttons(ui: &mut egui::Ui, fps: &mut f32) -> bool {
    let mut picked = false;
    ui.horizontal(|ui| {
        for v in [24.0, 30.0, 60.0] {
            let label = if v == 30.0 { "30 fps (VMD)".to_string() } else { format!("{v} fps") };
            let tip = if v == 30.0 { "30 keyframes per second: the VMD standard, for MMD dances" } else { "Keyframes per second · VMD dances are made at 30" };
            if ui.add(egui::Button::selectable(*fps == v, RichText::new(label).size(13.0)).min_size(vec2(70.0, 26.0))).on_hover_text(tip).clicked() {
                *fps = v;
                picked = true;
            }
        }
    });
    picked
}

/// Low / Medium / High / Ultra as a row of buttons (each with what it changes).
pub fn quality_buttons(ui: &mut egui::Ui, t: &mut crate::quality::Tier) {
    for q in crate::quality::Tier::ALL {
        if ui.selectable_label(*t == q, q.label()).on_hover_text(q.about()).clicked() {
            *t = q;
        }
    }
}

/// Low / Medium / High / Same as Render: the view's choices as a row of buttons.
pub fn view_quality_buttons(ui: &mut egui::Ui, t: &mut crate::quality::ViewQuality) {
    for q in crate::quality::ViewQuality::ALL {
        if ui.selectable_label(*t == q, q.label()).on_hover_text(q.about()).clicked() {
            *t = q;
        }
    }
}

/// A small "View: High" drop-down (the "This computer" window).
pub fn quality_combo(ui: &mut egui::Ui, id: &str, what: &str, t: &mut crate::quality::ViewQuality, tip: &str) {
    theme::combo(id, RichText::new(format!("{what}: {}", t.label())).size(theme::TEXT_SM))
        .width(150.0)
        .show_ui(ui, |ui| {
            for q in crate::quality::ViewQuality::ALL {
                ui.selectable_value(t, q, q.label()).on_hover_text(q.about());
            }
        })
        .response
        .on_hover_text(tip);
}

/// The Shadow quality box, the same everywhere it appears (Quality popover, Effects → Stage,
/// Camera & Light → Stage): follow the overall level, pick a level, or set the map size,
/// filter and refinement samples yourself; edge softness and the farthest reach at any level.
/// Shows what the view and renders get, and the shadow maps' measured time.
impl App {
    pub fn shadow_quality_box(&mut self, ui: &mut egui::Ui, salt: &str) {
        use crate::quality::{shadows, target_samples, MAX_SAMPLES, MODES, SHADOW_MAX_RADIUS, SHADOW_SIZES, SHADOW_SIZE_LABELS};
        let ((view, vn), render) = (self.view_level(), self.render_settings.render_quality);
        let rset = self.render_settings.render_samples;
        let max_tex = self.renderer.as_ref().map(|r| r.max_texture).unwrap_or(16384);
        let shadow_ms = self.renderer.as_ref().and_then(|r| r.timer.ms(crate::render::timing::Part::Shadows));
        let lit = self.scene.lights.iter().filter(|o| o.shown() && o.shadows && o.light.enabled).count();
        let st = &mut self.scene.stage;
        let (q, dist) = (&mut st.shadow_quality, &mut st.shadow_distance);
        theme::card(ui, |ui| {
            ui.set_width(ui.available_width());
            let head = match shadow_ms {
                Some(t) => format!("Shadow quality · {} · {t:.1} ms", crate::render::timing::Cost::of_ms(t).label()),
                None => "Shadow quality".into(),
            };
            ui.label(RichText::new(head).size(theme::TEXT_SM).strong());
            ui.horizontal(|ui| {
                ui.label("Quality");
                theme::combo((salt, "shadow_q_mode"), MODES[q.mode.min(MODES.len() - 1)]).show_ui(ui, |ui| {
                    for (i, m) in MODES.iter().enumerate() {
                        let tip = match i {
                            0 => "The overall level: the view's in the view, the render's in renders",
                            5 => "Set the shadow map size, filter and samples yourself",
                            _ => crate::quality::Tier::ALL[i - 1].about(),
                        };
                        ui.selectable_value(&mut q.mode, i, *m).on_hover_text(tip);
                    }
                });
            });
            if q.mode == 5 {
                ui.horizontal(|ui| {
                    ui.label("Resolution");
                    theme::combo((salt, "shadow_q_size"), SHADOW_SIZE_LABELS[q.size.min(SHADOW_SIZES.len() - 1)]).show_ui(ui, |ui| {
                        for (i, l) in SHADOW_SIZE_LABELS.iter().enumerate() {
                            let ok = SHADOW_SIZES[i] <= max_tex;
                            ui.add_enabled_ui(ok, |ui| ui.selectable_value(&mut q.size, i, *l)).inner.on_disabled_hover_text(format!("This graphics card takes at most {max_tex}"));
                        }
                    });
                })
                .response
                .on_hover_text("Shadow map size in pixels: bigger is sharper and uses more graphics memory (extra lights get half this each)");
                ui.horizontal(|ui| {
                    ui.label("Filter");
                    ui.add(crate::ui::theme::slider(&mut q.samples, 0..=SHADOW_MAX_RADIUS).custom_formatter(|v, _| {
                        let n = 2 * v as usize + 1;
                        format!("{}×{}", n, n)
                    }));
                })
                .response
                .on_hover_text("Taps read along the edge each frame (also while you work): wider is smoother while moving, and slower");
                ui.horizontal(|ui| {
                    ui.label("Samples");
                    ui.add(egui::DragValue::new(&mut q.refine).range(0..=MAX_SAMPLES).speed(2.0).custom_formatter(|v, _| if v < 1.0 { "level's".into() } else { format!("{v:.0}") }));
                })
                .response
                .on_hover_text("Refinement samples added up while the view is still, and in renders: more gives smoother soft edges (0: the level's)");
            }
            // extra lights: their own size and filter, or the sun's (at any level)
            use crate::quality::LIGHT_SIZES;
            let tile_of = |q: &crate::quality::ShadowQuality, t| shadows(q, t).light_tile.min(max_tex / 4);
            let mb = |tile: i32, n: usize| crate::render::xshadow_bytes(n, tile) as f64 / 1048576.0;
            let (vt, rt) = (tile_of(q, view), tile_of(q, render));
            let mem = if lit == 0 {
                format!("No extra light throws shadows now; one would take {:.0} MB of graphics memory at {} px", mb(vt.max(rt), 1), vt.max(rt))
            } else {
                format!("{lit} extra light(s) with shadows: {:.0} MB of graphics memory in the view ({vt} px), {:.0} MB in renders ({rt} px). The maps are kept in sets of 4 or 8, so 8 lights at 4096 take several hundred MB", mb(vt, lit), mb(rt, lit))
            };
            ui.horizontal(|ui| {
                ui.label("Extra lights");
                let label = |i: usize| if i == 0 { "Same as sun".to_string() } else { LIGHT_SIZES[i - 1].to_string() };
                theme::combo((salt, "shadow_q_light"), label(q.light_size.min(LIGHT_SIZES.len()))).show_ui(ui, |ui| {
                    for i in 0..=LIGHT_SIZES.len() {
                        let ok = i == 0 || LIGHT_SIZES[i - 1] * 4 <= max_tex;
                        ui.add_enabled_ui(ok, |ui| ui.selectable_value(&mut q.light_size, i, label(i))).inner.on_disabled_hover_text(format!("This graphics card takes at most {} per light", max_tex / 4));
                    }
                });
                ui.label(RichText::new(format!("≈ {:.0} MB", mb(vt.max(rt), lit.max(1)))).size(theme::TEXT_SM).color(theme::TEXT_DIM));
            })
            .response
            .on_hover_text(format!("Shadow map size of each extra light (Same as sun: half the sun's map): bigger is sharper and uses more graphics memory. {mem}"));
            ui.horizontal(|ui| {
                ui.label("Extra light filter");
                ui.add(crate::ui::theme::slider(&mut q.light_filter, 0..=SHADOW_MAX_RADIUS + 1).custom_formatter(|v, _| {
                    if v < 0.5 {
                        "Same as sun".into()
                    } else {
                        let n = 2 * v as usize - 1;
                        format!("{n}×{n}")
                    }
                }));
            })
            .response
            .on_hover_text("Taps read along the edge of extra lights' shadows each frame: wider is smoother, and slower (Same as sun: the sun's filter)");
            ui.horizontal(|ui| {
                ui.label("Edge softness");
                ui.add(crate::ui::theme::slider(&mut q.softness, 0.0..=1.0));
            })
            .response
            .on_hover_text("0: a hard edge · 0.5: the usual edge · 1: soft. The width stays the same on the model at any distance");
            ui.horizontal(|ui| {
                ui.label("Max reach");
                ui.add(crate::ui::theme::slider(dist, 10.0..=300.0));
            })
            .response
            .on_hover_text("Shadows fit the models that throw them, so this usually changes nothing. It matters with something wider in the scene, such as a stage: then shadows reach this far round the camera's target. If the stage needn't throw shadows, switch its Casts shadows off and they stay sharp");
            let q = &*q;
            let line = |t: crate::quality::Tier, n: u32| format!("{} px · {} samples", shadows(q, t).map.min(max_tex), n);
            ui.label(RichText::new(format!("View: {} · Render: {}", line(view, vn), line(render, target_samples(render, rset, q)))).size(theme::TEXT_SM).color(theme::TEXT_DIM));
        });
    }
}

impl App {
    /// The top bar's Quality button and its popover: the view's and the render's level and
    /// samples, playback, Shadow quality and the view's refinement. Fixed width, drawn before
    /// the fps, so it never moves.
    pub fn quality_popover(&mut self, ui: &mut egui::Ui) {
        // the settings icon and the level, at least 65 wide (Low to Ultra fit in that)
        let font = egui::FontId::proportional(theme::TEXT_MD);
        let tw = ui.painter().layout_no_wrap(self.prefs.view_quality.label().to_string(), font.clone(), theme::TEXT_HI).size().x;
        let (r, btn) = ui.allocate_exact_size(vec2((9.0 + 15.0 + 6.0 + tw + 9.0).max(65.0).ceil(), theme::ACTION_H), egui::Sense::click());
        let hot = btn.hovered() || self.quality_open;
        ui.painter().rect_filled(r, theme::RADIUS, if hot { theme::BG3 } else { theme::BG2 });
        let col = if hot { theme::TEXT_HI } else { theme::TEXT };
        crate::ui::icons::paint(ui, crate::ui::icons::SETTINGS, Rect::from_min_size(r.min + vec2(9.0, 0.0), vec2(15.0, r.height())), 15.0, col);
        ui.painter().text(egui::pos2(r.left() + 30.0, r.center().y), egui::Align2::LEFT_CENTER, self.prefs.view_quality.label(), font, col);
        theme::focus_ring(ui, &btn);
        let btn = btn.on_hover_text("Picture quality: the view's and the render's level, samples, playback and shadows");
        // like the timeline's ⋯ menu: the box's own open state, so a dropdown inside (which egui
        // keeps as its one open popup) doesn't close the box
        if btn.clicked() {
            self.quality_open = !self.quality_open;
        }
        // a click in an open dropdown's list is not a click outside the box
        let list_open = egui::Popup::is_any_open(ui.ctx());
        let mut open = self.quality_open;
        let shown = egui::Popup::from_response(&btn).open_bool(&mut open).close_behavior(egui::PopupCloseBehavior::IgnoreClicks).width(330.0).show(|ui| {
            ui.set_min_width(330.0);
            let samples = |ui: &mut egui::Ui, n: &mut u32, tip: &str| {
                ui.label("Samples");
                ui.add(egui::DragValue::new(n).range(0..=crate::quality::MAX_SAMPLES).speed(2.0).custom_formatter(|v, _| if v < 1.0 { "level's".into() } else { format!("{v:.0}") })).on_hover_text(tip);
            };
            theme::section(ui, "View");
            ui.horizontal(|ui| view_quality_buttons(ui, &mut self.prefs.view_quality));
            match self.prefs.view_quality.tier() {
                Some(t) => {
                    ui.horizontal(|ui| {
                        let lv = crate::quality::budget(t).samples;
                        samples(ui, &mut self.prefs.view_samples, &format!("Samples the view adds up while still (0: the level's, {lv}); you keep working while it does"));
                    });
                }
                None => {
                    ui.label(RichText::new(self.sar_summary() + " · from the Render page").size(theme::TEXT_SM).color(theme::TEXT_DIM));
                }
            }
            ui.horizontal(|ui| {
                ui.label("Playback");
                ui.selectable_value(&mut self.prefs.playback_full, false, "Interactive").on_hover_text("Smooth: quick frames while playing, refined when you stop");
                ui.selectable_value(&mut self.prefs.playback_full, true, "Full quality").on_hover_text("Every frame shown is refined (frames may be skipped to keep time)");
            });
            match self.refine.progress().filter(|_| self.job.is_none() && self.still_job.is_none()) {
                Some((n, of)) => ui.label(RichText::new(format!("Refining {n} / {of}")).size(theme::TEXT_SM).color(theme::ACCENT_TEXT)),
                None => ui.label(RichText::new(format!("View refined ({} samples)", self.refine.target.max(1))).size(theme::TEXT_SM).color(theme::TEXT_DIM)),
            };
            theme::section(ui, "Render");
            ui.horizontal(|ui| quality_buttons(ui, &mut self.render_settings.render_quality));
            ui.horizontal(|ui| {
                let lv = crate::quality::budget(self.render_settings.render_quality).samples;
                samples(ui, &mut self.render_settings.render_samples, &format!("Samples each rendered frame adds up (0: the level's, {lv}); no time limit"));
            });
            ui.add_space(4.0);
            self.shadow_quality_box(ui, "popover");
        });
        if shown.is_some_and(|r| r.response.clicked_elsewhere()) && !list_open && !btn.clicked() {
            open = false;
        }
        self.quality_open = open;
    }
}

/// 4096 → "4,096".
fn group_digits(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod quality_button_tests {
    use egui::{LayerId, Pos2, Rect};

    fn frame(app: &mut crate::app::App, ctx: &egui::Context, t: &mut f64, events: Vec<egui::Event>) {
        *t += 1.0 / 60.0;
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(900.0, 900.0))), events, time: Some(*t), ..Default::default() };
        let _ = ctx.run_ui(raw, |ui| {
            egui::Panel::top("bar").show(ui, |ui| ui.horizontal(|ui| app.quality_popover(ui)));
        });
    }

    fn click(app: &mut crate::app::App, ctx: &egui::Context, t: &mut f64, p: Pos2) {
        for ev in [vec![egui::Event::PointerMoved(p)], press(p, true), press(p, false), vec![], vec![]] {
            frame(app, ctx, t, ev);
        }
        *t += 0.5;
    }

    fn press(p: Pos2, down: bool) -> Vec<egui::Event> {
        vec![egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: down, modifiers: egui::Modifiers::NONE }]
    }

    /// Clickable widgets drawn above the main layer (the box, a dropdown's list), by layer.
    fn floating(ctx: &egui::Context) -> Vec<(LayerId, Rect)> {
        ctx.viewport(|v| v.this_pass.widgets.layers().filter(|(l, _)| l.order != egui::Order::Background).flat_map(|(l, w)| w.iter().filter(|w| w.sense.senses_click() && !w.sense.senses_drag() && w.enabled).map(move |w| (*l, w.rect))).collect())
    }

    /// The first row of `n` buttons side by side below `below`.
    fn row_of(all: &[(LayerId, Rect)], n: usize, below: f32) -> Option<Vec<Rect>> {
        let mut tops: Vec<f32> = all.iter().map(|w| w.1.top()).filter(|y| *y > below).collect();
        tops.sort_by(f32::total_cmp);
        tops.into_iter().find_map(|top| {
            let mut r: Vec<Rect> = all.iter().map(|w| w.1).filter(|r| (r.top() - top).abs() < 2.0 && r.width() < 200.0).collect();
            r.sort_by(|a, b| a.left().total_cmp(&b.left()));
            (r.len() == n).then_some(r)
        })
    }

    #[test]
    fn the_quality_box_opens_its_dropdowns_stay_usable_and_it_closes_outside_on_the_button_or_escape() {
        // If this fails, clicking Quality in the top bar does nothing, a level picked in it
        // doesn't apply, opening a dropdown inside it (Shadow quality, Extra lights) closes the
        // whole box so nothing in the list can be picked, or the box won't close.
        let ctx = egui::Context::default();
        let mut app = crate::selftest_tlperf::headless_app(&ctx);
        app.prefs.view_quality = crate::quality::ViewQuality::SameAsRender;
        let mut t = 0.0;
        frame(&mut app, &ctx, &mut t, vec![]);
        frame(&mut app, &ctx, &mut t, vec![]);
        let button = ctx.viewport(|v| v.this_pass.widgets.layers().flat_map(|(_, w)| w.iter()).filter(|w| w.sense.senses_click()).map(|w| w.rect).next()).expect("button").center();
        click(&mut app, &ctx, &mut t, button);
        assert!(app.quality_open, "a click opens it");
        click(&mut app, &ctx, &mut t, button);
        assert!(!app.quality_open, "a second click closes it");
        click(&mut app, &ctx, &mut t, button);
        click(&mut app, &ctx, &mut t, Pos2::new(880.0, 880.0));
        assert!(!app.quality_open, "a click outside closes it");
        click(&mut app, &ctx, &mut t, button);
        frame(&mut app, &ctx, &mut t, vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }]);
        frame(&mut app, &ctx, &mut t, vec![]);
        assert!(!app.quality_open, "Escape closes it");

        // the View row, then the Render row: four level buttons each
        click(&mut app, &ctx, &mut t, button);
        let n = crate::quality::ViewQuality::ALL.len();
        let view = row_of(&floating(&ctx), n, 0.0).expect("the View row");
        let high = crate::quality::ViewQuality::ALL.iter().position(|q| *q == crate::quality::ViewQuality::High).unwrap();
        click(&mut app, &ctx, &mut t, view[high].center());
        assert_eq!(app.prefs.view_quality, crate::quality::ViewQuality::High);
        assert!(app.quality_open, "picking a level keeps the box open");
        let render = row_of(&floating(&ctx), crate::quality::Tier::ALL.len(), view[0].bottom()).expect("the Render row");

        // every dropdown below them (the Shadow quality box): open it, pick its second line
        let mut dropdowns = 0;
        let mut i = 0;
        loop {
            let box_widgets = floating(&ctx);
            let mut below: Vec<Rect> = box_widgets.iter().map(|w| w.1).filter(|r| r.top() > render[0].bottom() + 2.0).collect();
            below.sort_by(|a, b| a.top().total_cmp(&b.top()).then(a.left().total_cmp(&b.left())));
            let Some(w) = below.get(i).copied() else { break };
            i += 1;
            let layers: Vec<LayerId> = box_widgets.iter().map(|w| w.0).collect();
            click(&mut app, &ctx, &mut t, w.center());
            assert!(app.quality_open, "a click inside keeps the box open");
            let mut list: Vec<Rect> = floating(&ctx).into_iter().filter(|w| !layers.contains(&w.0)).map(|w| w.1).collect();
            if list.is_empty() {
                continue;
            }
            dropdowns += 1;
            // the lines, not the list's own frame
            list.retain(|r| r.height() < 40.0);
            list.sort_by(|a, b| a.top().total_cmp(&b.top()));
            let before = app.scene.stage.shadow_quality.clone();
            click(&mut app, &ctx, &mut t, list[1].center());
            assert!(app.quality_open, "picking a line in a dropdown keeps the box open");
            assert!(app.scene.stage.shadow_quality != before, "the line picked in dropdown {dropdowns} applies");
        }
        assert_eq!(dropdowns, 2, "Shadow quality and Extra lights");
        assert!(app.quality_open);
    }
}

#[cfg(test)]
mod digits_tests {
    #[test]
    fn sample_counts_are_grouped_by_thousands() {
        // If this fails, the render's "sample 1,850 / 4,096" reads as a run of digits.
        assert_eq!(super::group_digits(4096), "4,096");
        assert_eq!(super::group_digits(1850), "1,850");
        assert_eq!(super::group_digits(64), "64");
        assert_eq!(super::group_digits(1_000_000), "1,000,000");
    }
}
