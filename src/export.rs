//! Offline rendering: PNG sequences (encoded in parallel) or video through ffmpeg.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum OutFormat {
    Mp4,
    WebM,
    Mov,
    PngSequence,
}

impl OutFormat {
    pub const ALL: [OutFormat; 4] = [OutFormat::Mp4, OutFormat::WebM, OutFormat::Mov, OutFormat::PngSequence];
    pub fn label(self) -> &'static str {
        match self {
            OutFormat::Mp4 => "MP4 video (H.264)",
            OutFormat::WebM => "WebM video (VP9)",
            OutFormat::Mov => "MOV (ProRes, for editing apps)",
            OutFormat::PngSequence => "PNG image sequence",
        }
    }
    pub fn ext(self) -> &'static str {
        match self {
            OutFormat::Mp4 => "mp4",
            OutFormat::WebM => "webm",
            OutFormat::Mov => "mov",
            OutFormat::PngSequence => "",
        }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct RenderSettings {
    pub width: u32,
    pub height: u32,
    /// Video frame rate. Separate from the animation's own rate (`anim_fps`): a 30 fps
    /// animation rendered at 60 fps gets in-between frames, with the same speed and length.
    pub fps: f32,
    /// First and last frame to render, in animation (timeline) frames.
    pub start: u32,
    pub end: u32,
    /// The animation's frame rate, filled in from the project when the render starts.
    pub anim_fps: f32,
    /// Open the folder with the result when the render finishes.
    pub open_when_done: bool,
    pub format: OutFormat,
    pub quality: u32,
    pub include_audio: bool,
    pub msaa: bool,
    pub path: PathBuf,
    /// Picture quality of renders (Low…Ultra; the view has its own level in the preferences).
    pub render_quality: crate::quality::Tier,
    /// Refinement samples of renders (0: the level's).
    pub render_samples: u32,
}

impl RenderSettings {
    /// The picture size the file gets: MP4 (H.264, 4:2:0) can't have an odd width or height, so
    /// those are rounded up to even.
    pub fn written_size(&self) -> (u32, u32) {
        let even = |v: u32| if self.format == OutFormat::Mp4 { v + (v & 1) } else { v };
        (even(self.width), even(self.height))
    }

    /// Length of the range in seconds (end frame included).
    pub fn seconds(&self) -> f32 {
        (self.end.saturating_sub(self.start) + 1) as f32 / self.anim_fps.max(1.0)
    }
    pub fn video_frames(&self) -> u32 {
        (self.end.saturating_sub(self.start) as f32 / self.anim_fps.max(1.0) * self.fps.max(1.0)).round() as u32 + 1
    }
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
            fps: 60.0,
            start: 0,
            end: 240,
            anim_fps: 30.0,
            open_when_done: true,
            format: OutFormat::Mp4,
            quality: 18,
            include_audio: true,
            msaa: true,
            path: dirs_home().join("hanabi_render.mp4"),
            render_quality: crate::quality::Tier::High,
            render_samples: 0,
        }
    }
}

pub fn dirs_home() -> PathBuf {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

/// Where ffmpeg was found (looked up once and on "Check again"; starting a process every frame
/// made the UI lag). ffmpeg is a separate program the person installs; it is never bundled.
static FFMPEG: std::sync::Mutex<Option<Option<PathBuf>>> = std::sync::Mutex::new(None);

/// ffmpeg picked by hand (from the preferences); tried first.
static FFMPEG_PICKED: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

/// Use this ffmpeg (from the preferences), or look for one again (None).
pub fn set_preferred_ffmpeg(p: Option<PathBuf>) {
    *FFMPEG_PICKED.lock().unwrap_or_else(|e| e.into_inner()) = p;
    *FFMPEG.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn runs(p: &std::path::Path) -> bool {
    let mut c = Command::new(p);
    c.arg("-version").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // no console window
    }
    c.status().map(|s| s.success()).unwrap_or(false)
}

fn find_ffmpeg() -> Option<PathBuf> {
    let exe = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Some(p) = FFMPEG_PICKED.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        cands.push(p);
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
        cands.push(dir.join(exe));
        cands.push(dir.join("ffmpeg").join("bin").join(exe));
        cands.push(dir.join("ffmpeg").join(exe));
    }
    cands.push(PathBuf::from(exe));
    if cfg!(windows) {
        for (var, rel) in [
            ("LOCALAPPDATA", "Microsoft\\WinGet\\Links\\ffmpeg.exe"),
            ("USERPROFILE", "scoop\\shims\\ffmpeg.exe"),
            ("ProgramData", "chocolatey\\bin\\ffmpeg.exe"),
            ("ProgramFiles", "ffmpeg\\bin\\ffmpeg.exe"),
        ] {
            if let Some(v) = std::env::var_os(var) {
                cands.push(PathBuf::from(v).join(rel));
            }
        }
        cands.push(PathBuf::from("C:\\ffmpeg\\bin\\ffmpeg.exe"));
    } else {
        for p in ["/usr/bin/ffmpeg", "/usr/local/bin/ffmpeg", "/snap/bin/ffmpeg", "/opt/homebrew/bin/ffmpeg"] {
            cands.push(PathBuf::from(p));
        }
    }
    cands.into_iter().find(|p| runs(p))
}

pub fn ffmpeg_path() -> Option<PathBuf> {
    let mut g = FFMPEG.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() {
        *g = Some(find_ffmpeg());
    }
    g.clone().flatten()
}

pub fn ffmpeg_available() -> bool {
    ffmpeg_path().is_some()
}

/// Look for ffmpeg again (after the person installed it).
pub fn recheck_ffmpeg() -> bool {
    *FFMPEG.lock().unwrap_or_else(|e| e.into_inner()) = None;
    ffmpeg_available()
}

/// Use an ffmpeg program the person picked (the caller stores it in the preferences).
/// Returns false if it doesn't run.
pub fn set_ffmpeg_path(p: &std::path::Path) -> bool {
    if !runs(p) {
        return false;
    }
    set_preferred_ffmpeg(Some(p.to_path_buf()));
    recheck_ffmpeg()
}

/// The file a render with these settings would replace: the video, or the frames' folder when
/// it already holds a first frame.
pub fn would_replace(s: &RenderSettings) -> Option<PathBuf> {
    match s.format {
        OutFormat::PngSequence => s.path.join("frame_00000.png").exists().then(|| s.path.clone()),
        _ => s.path.exists().then(|| s.path.clone()),
    }
}

/// The next free name beside `p`: "dance.mp4" → "dance 2.mp4", then "dance 3.mp4" (a folder
/// "frames" → "frames 2"); a name that already ends in a number counts on from it.
pub fn next_free(p: &std::path::Path) -> PathBuf {
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "render".into());
    let base = match stem.rsplit_once(' ') {
        Some((a, n)) if n.parse::<u32>().is_ok() => a.to_string(),
        _ => stem,
    };
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (2u32..).map(|n| p.with_file_name(format!("{base} {n}{ext}"))).find(|q| !q.exists()).expect("a free name")
}

enum Sink {
    Video { tx: Option<SyncSender<Vec<u8>>>, writer: Option<std::thread::JoinHandle<Result<(), String>>>, child: Child, said: Option<std::thread::JoinHandle<String>> },
    /// Frames are written on threads; each says whether its file was written, and the first
    /// failure is kept (`failed`: how many, and the first message).
    Png { dir: PathBuf, pending: Vec<std::thread::JoinHandle<Result<(), String>>>, failed: (u32, Option<String>) },
}

pub struct RenderJob {
    pub settings: RenderSettings,
    pub next: u32,
    pub started: Instant,
    sink: Sink,
    pub error: Option<String>,
    pub done: bool,
    pub last_frame_ms: f32,
    /// Refinement samples of the current frame drawn so far (the frame is saved when all are),
    /// and how many each frame takes.
    pub sample: u32,
    pub samples: u32,
}

impl RenderJob {
    pub fn start(mut s: RenderSettings, audio: Option<(PathBuf, f32, f32)>) -> Result<Self, String> {
        // the frames are drawn at the size the file gets
        (s.width, s.height) = s.written_size();
        let sink = match s.format {
            OutFormat::PngSequence => {
                std::fs::create_dir_all(&s.path).map_err(|e| format!("{}: {e}", s.path.display()))?;
                Sink::Png { dir: s.path.clone(), pending: Vec::new(), failed: (0, None) }
            }
            f => {
                let Some(ff) = ffmpeg_path() else {
                    return Err("Video export needs ffmpeg. Open Help → Set up video export, or choose “PNG image sequence”.".into());
                };
                let mut cmd = Command::new(ff);
                #[cfg(target_os = "windows")]
                {
                    use std::os::windows::process::CommandExt;
                    cmd.creation_flags(0x0800_0000);
                }
                cmd.args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{}x{}", s.width, s.height), "-r", &format!("{}", s.fps), "-i", "-"]);
                if let (true, Some((a, offset, gain))) = (s.include_audio, &audio) {
                    let start_sec = s.start as f32 / s.anim_fps.max(1.0) + offset;
                    cmd.args(["-ss", &format!("{:.3}", start_sec.max(0.0)), "-i"]).arg(a);
                    cmd.args(["-map", "0:v", "-map", "1:a", "-shortest"]);
                    // A song that starts after the first rendered frame is delayed; volume as set.
                    let mut filters = Vec::new();
                    if start_sec < 0.0 {
                        filters.push(format!("adelay={}:all=1", (-start_sec * 1000.0).round() as i64));
                    }
                    if (gain - 1.0).abs() > 1e-3 {
                        filters.push(format!("volume={gain:.3}"));
                    }
                    if !filters.is_empty() {
                        cmd.args(["-af", &filters.join(",")]);
                    }
                }
                match f {
                    OutFormat::Mp4 => {
                        cmd.args(["-c:v", "libx264", "-preset", "fast", "-crf", &s.quality.to_string(), "-c:a", "aac", "-b:a", "192k"]);
                    }
                    OutFormat::WebM => {
                        cmd.args(["-c:v", "libvpx-vp9", "-b:v", "0", "-crf", &(s.quality + 12).to_string(), "-row-mt", "1", "-c:a", "libopus"]);
                    }
                    _ => {
                        cmd.args(["-c:v", "prores_ks", "-profile:v", "3", "-c:a", "pcm_s16le"]);
                    }
                }
                // HD players read video as BT.709: convert with its matrix (ffmpeg's default is
                // the old BT.601) and say so in the file
                let pix = if f == OutFormat::Mov { "yuv422p10le" } else { "yuv420p" };
                cmd.args(["-vf", &format!("scale=out_color_matrix=bt709:out_range=tv,format={pix}")]);
                cmd.args(["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-color_range", "tv"]);
                cmd.arg(&s.path);
                let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().map_err(|e| format!("could not start ffmpeg: {e}"))?;
                let mut stdin = child.stdin.take().unwrap();
                let said = child.stderr.take().map(read_tail);
                let (tx, rx): (SyncSender<Vec<u8>>, Receiver<Vec<u8>>) = sync_channel(6);
                let writer = std::thread::spawn(move || {
                    for f in rx {
                        stdin.write_all(&f).map_err(|e| format!("ffmpeg stopped: {e}"))?;
                    }
                    Ok(())
                });
                Sink::Video { tx: Some(tx), writer: Some(writer), child, said }
            }
        };
        Ok(Self { next: 0, settings: s, started: Instant::now(), sink, error: None, done: false, last_frame_ms: 0.0, sample: 0, samples: 1 })
    }

    /// Number of video frames: the range's length in seconds times the video frame rate.
    pub fn total(&self) -> u32 {
        self.settings.video_frames()
    }

    /// The share done, counting the current frame's samples (so it moves within a frame).
    pub fn progress(&self) -> f32 {
        let part = if self.next < self.total() { self.sample.min(self.samples) as f32 / self.samples.max(1) as f32 } else { 0.0 };
        ((self.next as f32 + part) / self.total().max(1) as f32).min(1.0)
    }

    /// The timeline position (in animation frames, may be fractional) of video frame `k`.
    pub fn timeline_frame(&self, k: u32) -> f32 {
        self.settings.start as f32 + k as f32 * self.settings.anim_fps.max(1.0) / self.settings.fps.max(1.0)
    }

    pub fn push_frame(&mut self, frame: u32, w: u32, h: u32, rgba: Vec<u8>) {
        match &mut self.sink {
            Sink::Video { tx, .. } => {
                if let Some(tx) = tx {
                    if tx.send(rgba).is_err() {
                        self.error = Some("ffmpeg stopped unexpectedly".into());
                    }
                }
            }
            Sink::Png { dir, pending, failed } => {
                let path = dir.join(format!("frame_{frame:05}.png"));
                // collect the frames already written (and any failure)
                let (done, open): (Vec<_>, Vec<_>) = pending.drain(..).partition(|h| h.is_finished());
                *pending = open;
                for h in done {
                    note_png(failed, h.join());
                }
                // Bound memory: wait if too many frames are still encoding.
                while pending.len() > 16 {
                    if let Some(h) = pending.pop() {
                        note_png(failed, h.join());
                    }
                }
                pending.push(std::thread::spawn(move || {
                    image::save_buffer(&path, &rgba, w, h, image::ColorType::Rgba8).map_err(|e| format!("{}: {e}", path.display()))
                }));
            }
        }
    }

    pub fn finish(&mut self) -> Result<String, String> {
        self.done = true;
        let total = self.total();
        match &mut self.sink {
            Sink::Video { tx, writer, child, said } => {
                drop(tx.take());
                let write_err = match writer.take().map(|w| w.join()) {
                    Some(Ok(Err(e))) => Some(e),
                    _ => None,
                };
                // Always wait for ffmpeg and read what it said: its message explains a failure
                // far better than "broken pipe".
                let out = child.wait().map_err(|e| e.to_string())?;
                let err = said.take().and_then(|h| h.join().ok()).unwrap_or_default();
                let said: Vec<&str> = err.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
                let said = said.iter().rev().take(3).rev().cloned().collect::<Vec<_>>().join(" · ");
                if !out.success() || write_err.is_some() {
                    let _ = std::fs::remove_file(&self.settings.path);
                    return Err(if said.is_empty() {
                        format!("Video export failed: {}", write_err.unwrap_or_else(|| format!("ffmpeg exited with {out}")))
                    } else {
                        format!("Video export failed (ffmpeg: {said})")
                    });
                }
                let size = std::fs::metadata(&self.settings.path).map(|m| m.len()).unwrap_or(0);
                if size == 0 {
                    let _ = std::fs::remove_file(&self.settings.path);
                    return Err(format!("Video export failed: ffmpeg wrote an empty file{}", if said.is_empty() { String::new() } else { format!(" ({said})") }));
                }
            }
            Sink::Png { pending, dir, failed } => {
                for h in pending.drain(..) {
                    note_png(failed, h.join());
                }
                // this render's own frames count, not PNG files already in the folder
                if let (n, Some(first)) = &*failed {
                    return Err(format!("Image export failed: {n} of {} frames couldn't be written to {} ({first})", total, dir.display()));
                }
            }
        }
        let secs = self.started.elapsed().as_secs_f32();
        Ok(format!(
            "Rendered {} frames in {:.1} s ({:.1} fps) → {}",
            self.total(),
            secs,
            self.total() as f32 / secs.max(0.001),
            self.settings.path.display()
        ))
    }

    /// Stop a render. A half-written video file is removed (PNG frames already written stay).
    pub fn cancel(&mut self) -> String {
        self.done = true;
        if let Sink::Video { tx, child, .. } = &mut self.sink {
            drop(tx.take());
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&self.settings.path);
            return format!("Render cancelled after {} of {} frames; the unfinished video file was removed", self.next, self.total());
        }
        format!("Render cancelled after {} of {} frames; the frames already written stay in {}", self.next, self.total(), self.settings.path.display())
    }
}

/// Count a frame-writing thread's result.
fn note_png(failed: &mut (u32, Option<String>), r: std::thread::Result<Result<(), String>>) {
    let e = match r {
        Ok(Ok(())) => return,
        Ok(Err(e)) => e,
        Err(_) => "a frame's writer stopped".into(),
    };
    failed.0 += 1;
    failed.1.get_or_insert(e);
}

/// Read a child's error output on its own thread while it runs, keeping only the last few KiB
/// (enough for its error message). Read only at the end, a chatty ffmpeg filled the pipe (64
/// KiB) and stopped, waiting for a reader, while the app waited for it to finish.
fn read_tail(mut r: impl std::io::Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        const KEEP: usize = 8192;
        let mut tail: Vec<u8> = Vec::new();
        let mut buf = [0u8; 4096];
        while let Ok(n) = r.read(&mut buf) {
            if n == 0 {
                break;
            }
            tail.extend_from_slice(&buf[..n]);
            if tail.len() > 2 * KEEP {
                tail.drain(..tail.len() - KEEP);
            }
        }
        let start = tail.len().saturating_sub(KEEP);
        String::from_utf8_lossy(&tail[start..]).into_owned()
    })
}

/// A render's speed in words: frames a second, or seconds a frame when slower than one a second
/// (so a slow render never reads "0.0 frames/s").
pub fn fmt_rate(frames_per_s: f32) -> String {
    if frames_per_s >= 1.0 {
        format!("{frames_per_s:.1} frames/s")
    } else if frames_per_s > 0.0 {
        let s = 1.0 / frames_per_s;
        if s < 100.0 { format!("{s:.1} s per frame") } else { format!("{:.0} s per frame", s) }
    } else {
        "starting".into()
    }
}

#[cfg(test)]
mod progress_tests {
    use super::fmt_rate;

    #[test]
    fn a_frame_that_cannot_be_written_fails_the_image_export() {
        // If this fails, a PNG-sequence render whose frames couldn't be written (disk full, the
        // folder gone) reports success. (It no longer counts PNG files in the folder, so older
        // ones there can't stand in for this render's frames either.)
        let dir = std::env::temp_dir().join(format!("hst-png-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let s = super::RenderSettings { format: super::OutFormat::PngSequence, path: dir.clone(), width: 2, height: 2, start: 0, end: 0, ..Default::default() };
        let mut job = super::RenderJob::start(s, None).expect("starts");
        // the folder turns into a file: frames can't go in
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::write(&dir, b"not a folder").unwrap();
        job.push_frame(0, 2, 2, vec![0; 16]);
        let r = job.finish();
        let _ = std::fs::remove_file(&dir);
        let e = r.expect_err("the export failed");
        assert!(e.contains("1 of 1 frames couldn't be written"), "{e}");
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_writes_a_lot_of_error_text_never_hangs_the_export() {
        // If this fails, an ffmpeg that writes more than a pipe holds (64 KiB) to its error
        // output waits for a reader forever, and the render never finishes.
        use std::process::{Command, Stdio};
        let mut child = Command::new("sh").args(["-c", "head -c 300000 /dev/zero | tr '\\0' x >&2; echo last words >&2"]).stderr(Stdio::piped()).spawn().expect("sh runs");
        let said = super::read_tail(child.stderr.take().unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(child.wait().map(|s| s.success()));
        });
        let done = rx.recv_timeout(std::time::Duration::from_secs(20)).expect("the program finished (no hang)");
        assert!(done.unwrap());
        let text = said.join().unwrap();
        assert!(text.ends_with("last words\n") && text.len() <= 8192, "kept the last part: {} bytes", text.len());
    }

    #[test]
    fn a_slow_render_says_seconds_per_frame_instead_of_zero_frames_a_second() {
        // If this fails, a render slower than one frame a second shows "0.0 frames/s" again (it
        // looks stuck) or a fast one loses its frames-a-second reading.
        assert_eq!(fmt_rate(12.34), "12.3 frames/s");
        assert_eq!(fmt_rate(1.0 / 28.0), "28.0 s per frame");
        assert_eq!(fmt_rate(1.0 / 400.0), "400 s per frame");
        assert_eq!(fmt_rate(0.0), "starting");
    }

    #[test]
    fn an_mp4_with_an_odd_width_or_height_is_written_one_pixel_bigger() {
        // If this fails, an MP4 export at an odd size (1921×1081, a custom crop) fails again with
        // "width not divisible by 2", or other formats get resized when they needn't be.
        use super::{OutFormat, RenderSettings};
        let s = |format, width, height| RenderSettings { format, width, height, ..Default::default() };
        assert_eq!(s(OutFormat::Mp4, 641, 481).written_size(), (642, 482));
        assert_eq!(s(OutFormat::Mp4, 640, 480).written_size(), (640, 480));
        for f in [OutFormat::WebM, OutFormat::Mov, OutFormat::PngSequence] {
            assert_eq!(s(f, 641, 481).written_size(), (641, 481), "{f:?}");
        }
        let Some(ff) = super::ffmpeg_path() else {
            eprintln!("skipped the export: no ffmpeg");
            return;
        };
        let path = std::env::temp_dir().join(format!("hst-odd-{}.mp4", std::process::id()));
        let st = RenderSettings { path: path.clone(), fps: 30.0, anim_fps: 30.0, start: 0, end: 1, include_audio: false, ..s(OutFormat::Mp4, 65, 33) };
        let mut job = super::RenderJob::start(st, None).expect("starts");
        let (w, h) = (job.settings.width, job.settings.height);
        assert_eq!((w, h), (66, 34), "the job draws at the written size");
        for i in 0..2 {
            job.push_frame(i, w, h, vec![128; (w * h * 4) as usize]);
        }
        let r = job.finish();
        let info = String::from_utf8_lossy(&std::process::Command::new(&ff).arg("-i").arg(&path).output().unwrap().stderr).to_string();
        let _ = std::fs::remove_file(&path);
        r.expect("the odd-size MP4 is written");
        assert!(info.contains("66x34"), "{info}");
    }
    #[test]
    fn exported_videos_keep_the_apps_colours_when_played_as_hd_video() {
        // If this fails, MP4, WebM or ProRes videos come out with shifted colours again (teal
        // greener, red more orange: converted with the old BT.601 matrix) or without the BT.709
        // tag players need. Skipped when ffmpeg isn't installed.
        let Some(ff) = super::ffmpeg_path() else {
            eprintln!("skipped: no ffmpeg");
            return;
        };
        let colours: [[u8; 3]; 6] = [[57, 197, 187], [219, 64, 80], [120, 70, 190], [240, 200, 40], [30, 60, 140], [128, 128, 128]];
        let (w, h) = (64u32, 64u32);
        for f in [super::OutFormat::Mp4, super::OutFormat::WebM, super::OutFormat::Mov] {
            let path = std::env::temp_dir().join(format!("hst-bt709-{}.{}", std::process::id(), f.ext()));
            let s = super::RenderSettings { format: f, path: path.clone(), width: w, height: h, fps: 30.0, anim_fps: 30.0, start: 0, end: 5, include_audio: false, ..Default::default() };
            let mut job = super::RenderJob::start(s, None).expect("starts");
            for (i, c) in colours.iter().enumerate() {
                job.push_frame(i as u32, w, h, (0..w * h).flat_map(|_| [c[0], c[1], c[2], 255]).collect());
            }
            job.finish().expect("the video is written");
            let out = std::process::Command::new(&ff)
                .args(["-v", "error", "-i"])
                .arg(&path)
                .args(["-vf", "scale=in_color_matrix=bt709:in_range=tv,format=rgb24", "-f", "rawvideo", "-"])
                .output()
                .expect("ffmpeg decodes");
            let info = String::from_utf8_lossy(&std::process::Command::new(&ff).arg("-i").arg(&path).output().unwrap().stderr).to_string();
            let _ = std::fs::remove_file(&path);
            assert!(info.contains("bt709"), "{f:?}: the file says it is BT.709: {info}");
            let frame = (w * h * 3) as usize;
            assert!(out.stdout.len() >= frame * colours.len(), "{f:?}: all frames decoded");
            for (i, c) in colours.iter().enumerate() {
                let at = i * frame + ((h / 2 * w + w / 2) * 3) as usize;
                let got = &out.stdout[at..at + 3];
                let err = (0..3).map(|k| (got[k] as i32 - c[k] as i32).abs()).max().unwrap();
                assert!(err <= 4, "{f:?}: {c:?} came back as {got:?}");
            }
        }
    }
}
