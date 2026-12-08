//! The stage's background (Stage → Background): a colour, a picture or a video drawn behind
//! everything. Its settings are saved in the project; the pictures themselves are read here
//! and handed to the renderer as `render::BackdropFrame`.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What is behind the stage.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum BgKind {
    #[default]
    Colour,
    Picture,
    Video,
}

impl BgKind {
    pub const ALL: [BgKind; 3] = [BgKind::Colour, BgKind::Picture, BgKind::Video];
    pub fn name(self) -> &'static str {
        match self {
            BgKind::Colour => "Colour",
            BgKind::Picture => "Picture",
            BgKind::Video => "Video",
        }
    }
}

/// How a picture or video fills the frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum BgFit {
    /// Covers the whole frame; what sticks out is cut off.
    #[default]
    Fill,
    /// All of it shows; the background colour fills the rest.
    Fit,
    /// Squeezed or stretched to the frame.
    Stretch,
}

impl BgFit {
    pub const ALL: [BgFit; 3] = [BgFit::Fill, BgFit::Fit, BgFit::Stretch];
    pub fn name(self) -> &'static str {
        match self {
            BgFit::Fill => "Fill",
            BgFit::Fit => "Fit",
            BgFit::Stretch => "Stretch",
        }
    }
    pub fn tip(self) -> &'static str {
        match self {
            BgFit::Fill => "Cover the whole frame (the edges that stick out are cut off)",
            BgFit::Fit => "Show all of it (the background colour fills the rest)",
            BgFit::Stretch => "Stretch it to the frame",
        }
    }
}

/// The background settings (saved in the project; paths are found again like the song's).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Backdrop {
    pub kind: BgKind,
    pub picture: Option<PathBuf>,
    pub picture_fit: BgFit,
    /// Off: the picture is only a reference in the view, renders show the colour.
    pub picture_in_render: bool,
    pub video: Option<PathBuf>,
    pub video_fit: BgFit,
    /// The video's first frame plays at this timeline frame.
    pub video_offset: i32,
    /// Opacity behind the stage.
    pub video_opacity: f32,
    /// Usually a dance reference, so not in renders unless asked.
    pub video_in_render: bool,
    /// Draw the video over the stage (to match a pose against it) instead of behind.
    pub video_overlay: bool,
    /// Opacity when drawn over the stage.
    pub overlay_opacity: f32,
}

impl Default for Backdrop {
    fn default() -> Self {
        Self {
            kind: BgKind::Colour,
            picture: None,
            picture_fit: BgFit::Fill,
            picture_in_render: true,
            video: None,
            video_fit: BgFit::Fit,
            video_offset: 0,
            video_opacity: 1.0,
            video_in_render: false,
            video_overlay: false,
            overlay_opacity: 0.4,
        }
    }
}

impl Backdrop {
    /// Keep loaded values in range.
    pub fn sanitize(&mut self) {
        let fin = |v: f32, d: f32, lo: f32, hi: f32| if v.is_finite() { v.clamp(lo, hi) } else { d };
        self.video_opacity = fin(self.video_opacity, 1.0, 0.0, 1.0);
        self.overlay_opacity = fin(self.overlay_opacity, 0.4, OVERLAY_MIN, OVERLAY_MAX);
    }
}

/// The reference overlay's opacity range.
pub const OVERLAY_MIN: f32 = 0.3;
pub const OVERLAY_MAX: f32 = 0.5;

/// How much of the picture's texture spans the frame: texture coordinates are
/// `(p − 0.5) × scale + 0.5` for `p` going 0 → 1 across the frame. Below 1 the picture is
/// cropped on that axis (Fill), above 1 it doesn't reach the edges (Fit).
pub fn uv_scale(fit: BgFit, frame_aspect: f32, picture_aspect: f32) -> [f32; 2] {
    let (fa, pa) = (frame_aspect.max(1e-4), picture_aspect.max(1e-4));
    let wider = pa > fa;
    match fit {
        BgFit::Stretch => [1.0, 1.0],
        BgFit::Fill if wider => [fa / pa, 1.0],
        BgFit::Fill => [1.0, pa / fa],
        BgFit::Fit if wider => [1.0, pa / fa],
        BgFit::Fit => [fa / pa, 1.0],
    }
}

/// A decoded picture (RGBA8, top row first).
pub struct Image {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

/// Largest side of a background picture kept in memory (bigger ones are scaled down).
const MAX_SIDE: u32 = 4096;

/// Read a picture file (PNG / JPG…), scaled down when it is very large.
pub fn load_picture(path: &Path) -> Result<Image, String> {
    let (w, h, rgba) = crate::render::decode_image(path).ok_or_else(|| format!("{} isn't a picture this app can read (PNG or JPG)", path.display()))?;
    if w.max(h) <= MAX_SIDE {
        return Ok(Image { w, h, rgba });
    }
    let img = image::RgbaImage::from_raw(w, h, rgba).ok_or("the picture's size doesn't match its data")?;
    let k = MAX_SIDE as f32 / w.max(h) as f32;
    let (nw, nh) = (((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1));
    let small = image::imageops::resize(&img, nw, nh, image::imageops::FilterType::Triangle);
    Ok(Image { w: nw, h: nh, rgba: small.into_raw() })
}

/// The pictures the background needs, kept between frames (not saved).
#[derive(Default)]
pub struct Runtime {
    /// The last picture asked for: its file and what reading it gave.
    picture: Option<(PathBuf, Result<Arc<Image>, String>)>,
}

impl Runtime {
    /// The background picture for `path` (read once; a broken file is remembered, not retried
    /// every frame).
    pub fn picture(&mut self, path: &Path) -> Result<Arc<Image>, String> {
        if self.picture.as_ref().map(|p| p.0 != path).unwrap_or(true) {
            self.picture = Some((path.to_path_buf(), load_picture(path).map(Arc::new)));
        }
        self.picture.as_ref().map(|p| p.1.clone()).unwrap_or_else(|| Err("no picture".into()))
    }

    /// Read the picture again (after picking the same file again, e.g. once it was fixed).
    pub fn forget(&mut self) {
        self.picture = None;
    }
}

/// What to draw for the background this frame (None: just the colour). `render`: a final
/// render, which leaves out what isn't "Show in render".
pub fn frame_for(b: &Backdrop, rt: &mut Runtime, render: bool) -> Option<crate::render::BackdropFrame> {
    match b.kind {
        BgKind::Colour => None,
        BgKind::Picture => {
            if render && !b.picture_in_render {
                return None;
            }
            let path = b.picture.as_ref()?;
            let img = rt.picture(path).ok()?;
            Some(crate::render::BackdropFrame { key: (path.clone(), 0), image: img, fit: b.picture_fit, opacity: 1.0, overlay: false })
        }
        BgKind::Video => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_covers_the_frame_and_fit_shows_the_whole_picture() {
        // If this fails, a background picture is squashed, leaves gaps with Fill, or is cut off
        // with Fit.
        let wide = 16.0 / 9.0;
        let four_three = 4.0 / 3.0;
        // a 4:3 picture in a 16:9 frame: Fill crops top and bottom, Fit leaves bars at the sides
        let fill = uv_scale(BgFit::Fill, wide, four_three);
        assert!((fill[0] - 1.0).abs() < 1e-6 && (fill[1] - 0.75).abs() < 1e-6, "{fill:?}");
        let fit = uv_scale(BgFit::Fit, wide, four_three);
        assert!((fit[0] - wide / four_three).abs() < 1e-6 && (fit[1] - 1.0).abs() < 1e-6, "{fit:?}");
        // a very wide picture: Fill crops the sides, Fit leaves bars above and below
        let pano = 3.0;
        assert!(uv_scale(BgFit::Fill, wide, pano)[0] < 1.0);
        assert!(uv_scale(BgFit::Fit, wide, pano)[1] > 1.0);
        assert_eq!(uv_scale(BgFit::Stretch, wide, pano), [1.0, 1.0]);
        // the same shape: every fit shows it exactly
        for f in BgFit::ALL {
            let s = uv_scale(f, wide, wide);
            assert!((s[0] - 1.0).abs() < 1e-6 && (s[1] - 1.0).abs() < 1e-6);
        }
        // Fill never shows past the picture's edge; Fit never cuts it
        for pa in [0.5, 1.0, 1.5, 2.5] {
            assert!(uv_scale(BgFit::Fill, wide, pa).iter().all(|&s| s <= 1.0 + 1e-6));
            assert!(uv_scale(BgFit::Fit, wide, pa).iter().all(|&s| s >= 1.0 - 1e-6));
        }
    }

    #[test]
    fn a_picture_shows_in_renders_only_when_asked() {
        // If this fails, a reference picture marked "not in render" ends up in the video (or a
        // normal background picture is missing from it).
        let dir = std::env::temp_dir().join(format!("hanabi-bg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bg.png");
        image::RgbaImage::from_pixel(8, 4, image::Rgba([200, 30, 30, 255])).save(&path).unwrap();
        let mut rt = Runtime::default();
        let mut b = Backdrop { kind: BgKind::Picture, picture: Some(path.clone()), ..Default::default() };
        let view = frame_for(&b, &mut rt, false).expect("the picture shows in the view");
        assert_eq!((view.image.w, view.image.h), (8, 4));
        assert_eq!(&view.image.rgba[..4], &[200, 30, 30, 255]);
        assert!(frame_for(&b, &mut rt, true).is_some(), "shown in renders by default");
        b.picture_in_render = false;
        assert!(frame_for(&b, &mut rt, false).is_some());
        assert!(frame_for(&b, &mut rt, true).is_none());
        // Colour, or a missing file: just the colour
        b.kind = BgKind::Colour;
        assert!(frame_for(&b, &mut rt, false).is_none());
        b.kind = BgKind::Picture;
        b.picture = Some(dir.join("nope.png"));
        assert!(frame_for(&b, &mut rt, false).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
