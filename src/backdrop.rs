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
    /// Average brightness 0–1, worked out once when the picture (or video frame) is read: the
    /// floor grid over it picks light or dark lines from it.
    pub luma: f32,
}

impl Image {
    pub fn new(w: u32, h: u32, rgba: Vec<u8>) -> Self {
        let luma = average_luma(&rgba);
        Self { w, h, rgba, luma }
    }
}

/// Average brightness (0–1) of RGBA pixels, from about 4000 of them spread over the picture.
pub fn average_luma(rgba: &[u8]) -> f32 {
    let n = rgba.len() / 4;
    if n == 0 {
        return 0.0;
    }
    let step = (n / 4096).max(1);
    let (mut sum, mut count) = (0.0f64, 0usize);
    for i in (0..n).step_by(step) {
        let p = &rgba[i * 4..i * 4 + 3];
        sum += (0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64) / 255.0;
        count += 1;
    }
    (sum / count as f64) as f32
}

/// Largest side of a background picture kept in memory (bigger ones are scaled down).
const MAX_SIDE: u32 = 4096;

/// Read a picture file (PNG / JPG…), scaled down when it is very large.
pub fn load_picture(path: &Path) -> Result<Image, String> {
    let (w, h, rgba) = crate::render::decode_image(path).ok_or_else(|| format!("{} isn't a picture this app can read (PNG or JPG)", path.display()))?;
    if w.max(h) <= MAX_SIDE {
        return Ok(Image::new(w, h, rgba));
    }
    let img = image::RgbaImage::from_raw(w, h, rgba).ok_or("the picture's size doesn't match its data")?;
    let k = MAX_SIDE as f32 / w.max(h) as f32;
    let (nw, nh) = (((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1));
    let small = image::imageops::resize(&img, nw, nh, image::imageops::FilterType::Triangle);
    Ok(Image::new(nw, nh, small.into_raw()))
}

// ------------------------------------------------------------------ video

/// What ffmpeg says about a video.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VideoInfo {
    pub w: u32,
    pub h: u32,
    pub fps: f32,
    /// Length in seconds.
    pub duration: f32,
}

impl VideoInfo {
    /// Number of frames (from the length; the decoder corrects it at the real end).
    pub fn frames(&self) -> i64 {
        (self.duration * self.fps).round().max(1.0) as i64
    }
    /// The size frames are decoded at: at most `DECODE_W` wide, even sizes.
    pub fn decode_size(&self) -> (u32, u32) {
        let (w, h) = (self.w.max(2), self.h.max(2));
        let (w, h) = if w > DECODE_W { (DECODE_W, (h as f32 * DECODE_W as f32 / w as f32).round() as u32) } else { (w, h) };
        (w.max(2) & !1, h.max(2) & !1)
    }
}

/// Widest a background video is decoded at (it is a backdrop or a pose reference; this keeps
/// decoding fast and the frame cache small).
const DECODE_W: u32 = 1280;
/// Decoded frames kept, and how many frames ahead of the wanted one are decoded early.
const CACHE: usize = 20;
const PREFETCH: i64 = 6;
/// Read on instead of restarting ffmpeg when the wanted frame is at most this far ahead.
const READ_ON: i64 = 45;

/// Read `ffmpeg -i file`'s report: size, frame rate and length of the first video stream.
pub fn parse_probe(text: &str) -> Option<VideoInfo> {
    let mut duration = 0.0f32;
    if let Some(i) = text.find("Duration:") {
        let t = text[i + 9..].trim_start();
        let hms: Vec<f32> = t.split(',').next()?.trim().split(':').filter_map(|x| x.parse().ok()).collect();
        if hms.len() == 3 {
            duration = hms[0] * 3600.0 + hms[1] * 60.0 + hms[2];
        }
    }
    let line = text.lines().find(|l| l.contains("Stream #") && l.contains("Video:"))?;
    let after = &line[line.find("Video:")? + 6..];
    let mut size = None;
    for part in after.split(',') {
        for tok in part.split_whitespace() {
            if tok.starts_with("0x") {
                continue;
            }
            if let Some((a, b)) = tok.split_once('x') {
                if let (Ok(w), Ok(h)) = (a.parse::<u32>(), b.parse::<u32>()) {
                    if w >= 2 && h >= 2 && size.is_none() {
                        size = Some((w, h));
                    }
                }
            }
        }
    }
    let rate = |unit: &str| after.split(',').map(str::trim).find(|p| p.ends_with(unit)).and_then(|p| p.trim_end_matches(unit).trim().parse::<f32>().ok());
    let fps = rate(" fps").or_else(|| rate(" tbr")).filter(|f| f.is_finite() && *f > 0.0)?;
    let (w, h) = size?;
    Some(VideoInfo { w, h, fps, duration })
}

/// The video frame to show at timeline frame `frame`: (frame − start offset) / animation fps
/// × video fps. None before the video starts and after it ends.
pub fn video_frame_at(frame: f32, offset: i32, anim_fps: f32, video_fps: f32, frames: i64) -> Option<i64> {
    let t = (frame - offset as f32) / anim_fps.max(1.0);
    if t < -1e-4 {
        return None;
    }
    let n = (t * video_fps + 1e-3).floor() as i64;
    (n >= 0 && n < frames.max(1)).then_some(n.max(0))
}

fn ffmpeg_cmd(ffmpeg: &Path) -> std::process::Command {
    let mut c = std::process::Command::new(ffmpeg);
    c.stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // no console window
    }
    c
}

/// Ask ffmpeg what the video is.
pub fn probe(ffmpeg: &Path, path: &Path) -> Result<VideoInfo, String> {
    let out = ffmpeg_cmd(ffmpeg)
        .args(["-hide_banner", "-i"])
        .arg(path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .output()
        .map_err(|e| format!("couldn't run ffmpeg: {e}"))?;
    parse_probe(&String::from_utf8_lossy(&out.stderr)).ok_or_else(|| format!("{} isn't a video ffmpeg can read", path.display()))
}

#[derive(Default)]
struct Shared {
    /// The frame the app wants now.
    want: Option<i64>,
    cache: std::collections::VecDeque<(i64, Arc<Image>)>,
    /// Frames from here on don't exist (the real end, found while decoding).
    end: Option<i64>,
    error: Option<String>,
    stop: bool,
}

/// A background video, decoded on its own thread into a small cache of frames. Asking for a
/// frame never waits (the view shows the nearest decoded one), except `wait` for renders.
pub struct VideoSource {
    pub info: VideoInfo,
    shared: Arc<(std::sync::Mutex<Shared>, std::sync::Condvar)>,
}

impl VideoSource {
    pub fn open(path: &Path) -> Result<Self, String> {
        if !path.is_file() {
            return Err(format!("File not found: {}", path.display()));
        }
        let ffmpeg = crate::export::ffmpeg_path().ok_or("Background videos need ffmpeg (the same one video export uses); it wasn't found")?;
        let info = probe(&ffmpeg, path)?;
        let shared: Arc<(std::sync::Mutex<Shared>, std::sync::Condvar)> = Default::default();
        let (sh, p) = (shared.clone(), path.to_path_buf());
        std::thread::Builder::new().name("background-video".into()).spawn(move || decode_loop(ffmpeg, p, info, sh)).map_err(|e| e.to_string())?;
        Ok(Self { info, shared })
    }

    /// Number of frames (the real end once the decoder reached it).
    pub fn frames(&self) -> i64 {
        let s = self.shared.0.lock().unwrap_or_else(|e| e.into_inner());
        s.end.unwrap_or_else(|| self.info.frames())
    }

    /// Ask for frame `n`, and take it if it's decoded, else the nearest decoded frame (frames
    /// are dropped rather than waited for). Returns (frame, picture, exact).
    pub fn frame(&self, n: i64) -> Option<(i64, Arc<Image>, bool)> {
        let (m, cv) = &*self.shared;
        let mut s = m.lock().unwrap_or_else(|e| e.into_inner());
        if s.want != Some(n) {
            s.want = Some(n);
            cv.notify_all();
        }
        if let Some((k, img)) = s.cache.iter().find(|c| c.0 == n) {
            return Some((*k, img.clone(), true));
        }
        // the latest frame before it, else the nearest after it
        let before = s.cache.iter().filter(|c| c.0 < n).max_by_key(|c| c.0);
        let near = before.or_else(|| s.cache.iter().min_by_key(|c| (c.0 - n).abs()));
        near.map(|(k, img)| (*k, img.clone(), false))
    }

    /// Frame `n` exactly, waiting for it (renders); None if it can't be decoded in time.
    pub fn wait(&self, n: i64, timeout: std::time::Duration) -> Option<Arc<Image>> {
        let t0 = std::time::Instant::now();
        let (m, cv) = &*self.shared;
        let mut s = m.lock().unwrap_or_else(|e| e.into_inner());
        s.want = Some(n);
        cv.notify_all();
        loop {
            if let Some((_, img)) = s.cache.iter().find(|c| c.0 == n) {
                return Some(img.clone());
            }
            if s.error.is_some() || s.end.is_some_and(|e| n >= e) {
                return None;
            }
            let left = timeout.checked_sub(t0.elapsed())?;
            s = cv.wait_timeout(s, left.min(std::time::Duration::from_millis(50))).unwrap_or_else(|e| e.into_inner()).0;
            if s.want != Some(n) {
                s.want = Some(n);
                cv.notify_all();
            }
        }
    }

    /// Something went wrong while decoding.
    pub fn error(&self) -> Option<String> {
        self.shared.0.lock().unwrap_or_else(|e| e.into_inner()).error.clone()
    }
}

impl Drop for VideoSource {
    fn drop(&mut self) {
        let (m, cv) = &*self.shared;
        m.lock().unwrap_or_else(|e| e.into_inner()).stop = true;
        cv.notify_all();
    }
}

/// A running ffmpeg that writes raw RGBA frames from frame `next` on.
struct Decoder {
    child: std::process::Child,
    out: std::process::ChildStdout,
    next: i64,
}

impl Drop for Decoder {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start_decoder(ffmpeg: &Path, path: &Path, info: &VideoInfo, from: i64) -> Result<Decoder, String> {
    let (w, h) = info.decode_size();
    // a quarter frame early, so frame `from` is the first one out (input seeking is exact
    // when decoding)
    let ss = ((from as f64 - 0.25) / info.fps as f64).max(0.0);
    let mut child = ffmpeg_cmd(ffmpeg)
        .args(["-hide_banner", "-nostdin", "-ss", &format!("{ss:.4}"), "-i"])
        .arg(path)
        .args(["-an", "-sn", "-vf", &format!("scale={w}:{h}"), "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
        .stdout(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("couldn't run ffmpeg: {e}"))?;
    let out = child.stdout.take().ok_or("ffmpeg gave no output")?;
    Ok(Decoder { child, out, next: from })
}

fn decode_loop(ffmpeg: PathBuf, path: PathBuf, info: VideoInfo, shared: Arc<(std::sync::Mutex<Shared>, std::sync::Condvar)>) {
    use std::io::Read;
    let (w, h) = info.decode_size();
    let size = (w * h * 4) as usize;
    let (m, cv) = &*shared;
    let mut dec: Option<Decoder> = None;
    loop {
        // what to decode next: the wanted frame, else the next few after it
        let need = {
            let mut s = m.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if s.stop {
                    return;
                }
                let end = s.end.unwrap_or(i64::MAX);
                let next = s.want.and_then(|want| (want..want + 1 + PREFETCH).find(|f| *f < end && !s.cache.iter().any(|c| c.0 == *f)));
                match next {
                    Some(n) if s.error.is_none() => break n,
                    _ => s = cv.wait_timeout(s, std::time::Duration::from_millis(100)).unwrap_or_else(|e| e.into_inner()).0,
                }
            }
        };
        let reuse = dec.as_ref().is_some_and(|d| need >= d.next && need - d.next <= READ_ON);
        if !reuse {
            dec = None;
            match start_decoder(&ffmpeg, &path, &info, need) {
                Ok(d) => dec = Some(d),
                Err(e) => {
                    m.lock().unwrap_or_else(|e| e.into_inner()).error = Some(e);
                    cv.notify_all();
                    continue;
                }
            }
        }
        let Some(d) = dec.as_mut() else { continue };
        // read up to the needed frame (keeping those on the way)
        while d.next <= need {
            let mut buf = vec![0u8; size];
            if d.out.read_exact(&mut buf).is_err() {
                // the real end of the video
                let mut s = m.lock().unwrap_or_else(|e| e.into_inner());
                let at = d.next;
                s.end = Some(s.end.map_or(at, |e| e.min(at)).max(1));
                dec = None;
                cv.notify_all();
                break;
            }
            let f = d.next;
            d.next += 1;
            let mut s = m.lock().unwrap_or_else(|e| e.into_inner());
            if !s.cache.iter().any(|c| c.0 == f) {
                s.cache.push_back((f, Arc::new(Image::new(w, h, buf))));
            }
            // keep the frames nearest the wanted one
            while s.cache.len() > CACHE {
                let want = s.want.unwrap_or(f);
                let far = s.cache.iter().enumerate().max_by_key(|(_, c)| if c.0 >= want { c.0 - want } else { (want - c.0) * 2 }).map(|(i, _)| i).unwrap_or(0);
                s.cache.remove(far);
            }
            cv.notify_all();
        }
    }
}

// ------------------------------------------------------------------ runtime

/// The pictures the background needs, kept between frames (not saved).
#[derive(Default)]
pub struct Runtime {
    /// The last picture asked for: its file and what reading it gave.
    picture: Option<(PathBuf, Result<Arc<Image>, String>)>,
    /// The open background video (or why it couldn't be opened).
    video: Option<(PathBuf, Result<VideoSource, String>)>,
    /// The view is showing a stand-in frame while the right one decodes (draw again soon).
    pub waiting: bool,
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

    /// The background video for `path` (opened once).
    pub fn video(&mut self, path: &Path) -> Result<&VideoSource, String> {
        if self.video.as_ref().map(|v| v.0 != path).unwrap_or(true) {
            self.video = Some((path.to_path_buf(), VideoSource::open(path)));
        }
        match &self.video {
            Some((_, Ok(v))) => Ok(v),
            Some((_, Err(e))) => Err(e.clone()),
            None => Err("no video".into()),
        }
    }

    /// Read the picture and open the video again (after picking a file again, e.g. once it
    /// was fixed, or after ffmpeg was installed).
    pub fn forget(&mut self) {
        self.picture = None;
        self.video = None;
    }
}

/// What to draw for the background this frame (None: just the colour). `render`: a final
/// render, which leaves out what isn't "Show in render" and waits for the exact video frame;
/// the view never waits. `frame` / `anim_fps`: the timeline's frame and rate (for a video).
/// `render`: the "Show in render" rule applies; `wait`: a video waits for its exact frame (a
/// render; the view never waits).
pub fn frame_for(b: &Backdrop, rt: &mut Runtime, render: bool, wait: bool, frame: f32, anim_fps: f32) -> Option<crate::render::BackdropFrame> {
    if !wait {
        rt.waiting = false;
    }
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
        BgKind::Video => {
            if render && !b.video_in_render {
                return None;
            }
            let path = b.video.clone()?;
            let v = rt.video(&path).ok()?;
            let n = video_frame_at(frame, b.video_offset, anim_fps, v.info.fps, v.frames())?;
            let (k, image) = if wait {
                (n, v.wait(n, std::time::Duration::from_secs(15))?)
            } else {
                let (k, img, exact) = v.frame(n)?;
                rt.waiting = !exact;
                (k, img)
            };
            let opacity = if b.video_overlay { b.overlay_opacity } else { b.video_opacity };
            Some(crate::render::BackdropFrame { key: (path, k), image, fit: b.video_fit, opacity, overlay: b.video_overlay })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bright_picture_measures_bright_and_a_dark_one_dark() {
        // If this fails, the floor grid over a background picture picks the wrong line colour
        // (light lines on a bright sky, dark ones on a night picture).
        let white = Image::new(64, 64, vec![255; 64 * 64 * 4]);
        let black = Image::new(64, 64, [0, 0, 0, 255].repeat(64 * 64));
        let big_sky = Image::new(400, 300, [230, 235, 245, 255].repeat(400 * 300));
        assert!(white.luma > 0.99, "{}", white.luma);
        assert!(black.luma < 0.01, "{}", black.luma);
        assert!(big_sky.luma > 0.62, "a bright sky counts as bright: {}", big_sky.luma);
        assert_eq!(average_luma(&[]), 0.0);
    }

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
        let view = frame_for(&b, &mut rt, false, false, 0.0, 30.0).expect("the picture shows in the view");
        assert_eq!((view.image.w, view.image.h), (8, 4));
        assert_eq!(&view.image.rgba[..4], &[200, 30, 30, 255]);
        assert!(frame_for(&b, &mut rt, true, true, 0.0, 30.0).is_some(), "shown in renders by default");
        b.picture_in_render = false;
        assert!(frame_for(&b, &mut rt, false, false, 0.0, 30.0).is_some());
        assert!(frame_for(&b, &mut rt, true, true, 0.0, 30.0).is_none());
        // Colour, or a missing file: just the colour
        b.kind = BgKind::Colour;
        assert!(frame_for(&b, &mut rt, false, false, 0.0, 30.0).is_none());
        b.kind = BgKind::Picture;
        b.picture = Some(dir.join("nope.png"));
        assert!(frame_for(&b, &mut rt, false, false, 0.0, 30.0).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ffmpeg_report_gives_the_video_size_rate_and_length() {
        // If this fails, a background video opens with the wrong size, frame rate or length,
        // so it drifts from the timeline.
        let text = "Input #0, mov,mp4,m4a,3gp,3g2,mj2, from 'dance.mp4':\n  Duration: 00:01:02.50, start: 0.000000, bitrate: 2000 kb/s\n  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(tv, bt709, progressive), 1920x1080 [SAR 1:1 DAR 16:9], 1800 kb/s, 29.97 fps, 29.97 tbr, 30k tbn (default)\n  Stream #0:1[0x2](und): Audio: aac (LC), 48000 Hz, stereo\n";
        let i = parse_probe(text).expect("read");
        assert_eq!((i.w, i.h), (1920, 1080));
        assert!((i.fps - 29.97).abs() < 1e-3 && (i.duration - 62.5).abs() < 1e-3, "{i:?}");
        assert_eq!(i.frames(), 1873);
        assert_eq!(i.decode_size(), (1280, 720));
        // no "fps": the tbr rate
        let webm = "  Duration: 00:00:03.00, start: 0.000000\n  Stream #0:0: Video: vp9 (Profile 0), yuv420p(tv), 64x48, SAR 1:1 DAR 4:3, 10 tbr, 1k tbn (default)\n";
        let i = parse_probe(webm).expect("read webm");
        assert_eq!((i.w, i.h, i.fps), (64, 48, 10.0));
        assert!(parse_probe("  Stream #0:0: Audio: mp3, 44100 Hz\n").is_none(), "no video stream");
    }

    #[test]
    fn the_video_frame_follows_the_timeline_frame() {
        // If this fails, a background video runs too fast or slow against the animation, or
        // ignores its start frame.
        // 30 fps animation, 10 fps video: three timeline frames per video frame
        assert_eq!(video_frame_at(0.0, 0, 30.0, 10.0, 30), Some(0));
        assert_eq!(video_frame_at(2.0, 0, 30.0, 10.0, 30), Some(0));
        assert_eq!(video_frame_at(3.0, 0, 30.0, 10.0, 30), Some(1));
        assert_eq!(video_frame_at(89.0, 0, 30.0, 10.0, 30), Some(29));
        assert_eq!(video_frame_at(90.0, 0, 30.0, 10.0, 30), None, "after the end");
        // start offset
        assert_eq!(video_frame_at(9.0, 10, 30.0, 10.0, 30), None, "before the start");
        assert_eq!(video_frame_at(10.0, 10, 30.0, 10.0, 30), Some(0));
        assert_eq!(video_frame_at(16.0, 10, 30.0, 10.0, 30), Some(2));
        assert_eq!(video_frame_at(-5.0, -20, 30.0, 10.0, 30), Some(5), "a negative offset starts part-way in");
        // a 60 fps video on a 30 fps timeline skips every other frame; 29.97 rounds down
        assert_eq!(video_frame_at(1.0, 0, 30.0, 60.0, 600), Some(2));
        assert_eq!(video_frame_at(30.0, 0, 30.0, 29.97, 600), Some(29));
    }

    /// A 3 s, 10 fps, 64×48 grey video whose frame N has brightness ≈ N × 8.
    fn ramp_video(dir: &Path) -> Option<PathBuf> {
        let ffmpeg = crate::export::ffmpeg_path()?;
        let path = dir.join("ramp.mkv");
        let ok = std::process::Command::new(ffmpeg)
            .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "nullsrc=s=64x48:r=10:d=3,format=yuv420p,geq=lum='16+N*7':cb=128:cr=128", "-c:v", "ffv1"])
            .arg(&path)
            .status()
            .ok()?
            .success();
        ok.then_some(path)
    }

    /// Which ramp frame a decoded picture is.
    fn ramp_index(img: &Image) -> i64 {
        let mid = ((img.h / 2 * img.w + img.w / 2) * 4) as usize;
        (img.rgba[mid] as f32 / (255.0 * 7.0 / 219.0)).round() as i64
    }

    #[test]
    fn a_video_stays_in_sync_while_scrubbing_playing_and_looping() {
        // If this fails, a background video shows the wrong frame after a jump on the timeline,
        // stalls the view while playing, or comes back wrong after the loop wraps.
        let dir = std::env::temp_dir().join(format!("hanabi-bgvideo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let Some(path) = ramp_video(&dir) else {
            eprintln!("ffmpeg not found: skipped");
            return;
        };
        let v = VideoSource::open(&path).expect("open");
        assert_eq!((v.info.w, v.info.h, v.info.fps), (64, 48, 10.0));
        let t = std::time::Duration::from_secs(20);
        // scrubbing: jumps back and forth give exactly that frame
        for n in [20, 3, 27, 0, 15, 14, 29] {
            let img = v.wait(n, t).unwrap_or_else(|| panic!("frame {n}"));
            assert_eq!(ramp_index(&img), n, "scrub to {n}");
        }
        // playing: asking never waits; what shows is the frame asked for or one just before it
        let mut exact = 0;
        for n in 0..30 {
            let t0 = std::time::Instant::now();
            let got = v.frame(n);
            assert!(t0.elapsed() < std::time::Duration::from_millis(100), "frame {n} stalled the view");
            if let Some((k, img, is)) = got {
                assert_eq!(ramp_index(&img), k, "cache holds frame {k} under the wrong number");
                exact += is as i32;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        assert!(exact >= 10, "only {exact} of 30 frames were ready in time while playing");
        // looping: the end, then the start again
        for n in [28, 29, 0, 1, 2] {
            let img = v.wait(n, t).unwrap_or_else(|| panic!("loop frame {n}"));
            assert_eq!(ramp_index(&img), n, "loop frame {n}");
        }
        assert!(v.wait(30, std::time::Duration::from_secs(10)).is_none(), "nothing past the end");
        assert_eq!(v.frames(), 30);
        // through the timeline: 30 fps animation, starting at frame 6
        let mut rt = Runtime::default();
        let mut b = Backdrop { kind: BgKind::Video, video: Some(path.clone()), video_offset: 6, ..Default::default() };
        assert!(frame_for(&b, &mut rt, true, true, 30.0, 30.0).is_none(), "videos stay out of renders by default");
        b.video_in_render = true;
        let f = frame_for(&b, &mut rt, true, true, 6.0 + 3.0 * 12.0, 30.0).expect("render frame");
        assert_eq!((f.key.1, ramp_index(&f.image)), (12, 12));
        assert!(!f.overlay && (f.opacity - 1.0).abs() < 1e-6, "behind the stage, solid");
        assert!(frame_for(&b, &mut rt, true, true, 5.0, 30.0).is_none(), "before the start: just the colour");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_reference_overlay_draws_on_top_at_40_percent() {
        // If this fails, the reference video hides the models (or is drawn behind them), or its
        // opacity leaves the 30–50 % range.
        let dir = std::env::temp_dir().join(format!("hanabi-bgoverlay-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let Some(path) = ramp_video(&dir) else {
            eprintln!("ffmpeg not found: skipped");
            return;
        };
        let mut rt = Runtime::default();
        let b = Backdrop { kind: BgKind::Video, video: Some(path), video_overlay: true, ..Default::default() };
        assert!((b.overlay_opacity - 0.4).abs() < 1e-6, "40 % by default");
        // the view never waits: ask until the frame has been decoded
        let t0 = std::time::Instant::now();
        let f = loop {
            if let Some(f) = frame_for(&b, &mut rt, false, false, 0.0, 30.0) {
                break f;
            }
            assert!(t0.elapsed() < std::time::Duration::from_secs(20), "the first frame never came");
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        assert!(f.overlay, "drawn on top");
        assert!((f.opacity - 0.4).abs() < 1e-6, "{}", f.opacity);
        let mut loud = b.clone();
        loud.overlay_opacity = 0.9;
        loud.sanitize();
        assert!((loud.overlay_opacity - OVERLAY_MAX).abs() < 1e-6, "kept within 30–50 %");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
