//! The computer's resources for the top bar: this app's share of the CPU, its memory and graphics
//! memory, and how busy it keeps the graphics card, read once a second from what the system
//! reports (Linux: /proc and the graphics driver's per-app numbers; Windows: kernel32). What a
//! system doesn't report is left out (None), never guessed.

use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sample {
    /// This app's CPU use, % of the whole machine (all cores together).
    pub cpu: Option<f32>,
    /// This app's memory, and the machine's total and still available (bytes).
    pub ram_app: Option<u64>,
    pub ram_total: Option<u64>,
    pub ram_avail: Option<u64>,
    /// This app's graphics memory (bytes), and the card's total and free when the driver says.
    pub vram_app: Option<u64>,
    pub vram_total: Option<u64>,
    pub vram_free: Option<u64>,
    /// How busy this app keeps the graphics card, % of the time (the busiest engine).
    pub gpu_busy: Option<f32>,
}

impl Sample {
    /// Memory nearly full: less than 8% of the machine's memory (or graphics memory) is left.
    pub fn ram_tight(&self) -> bool {
        matches!((self.ram_total, self.ram_avail), (Some(t), Some(a)) if t > 0 && (a as f64) < t as f64 * 0.08)
    }
    pub fn vram_tight(&self) -> bool {
        matches!((self.vram_total, self.vram_free), (Some(t), Some(f)) if t > 0 && (f as f64) < t as f64 * 0.08)
    }
}

pub struct SysMon {
    pub now: Sample,
    last: Option<Instant>,
    cpu_prev: Option<(Instant, f64)>,
    gpu_prev: Option<(Instant, DrmUse)>,
    cores: usize,
    /// The graphics driver's numbers from OpenGL (the card's memory, and free), filled in by
    /// the renderer once a second (`gl_due`).
    pub gl_vram: (Option<u64>, Option<u64>),
    gl_last: Option<Instant>,
    /// Readings taken (rates such as CPU % need two).
    pub readings: u32,
}

impl SysMon {
    pub fn new() -> Self {
        Self { now: Sample::default(), last: None, cpu_prev: None, gpu_prev: None, cores: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1), gl_vram: (None, None), gl_last: None, readings: 0 }
    }

    /// A new reading is due (once a second).
    pub fn due(&self) -> bool {
        self.last.is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
    }

    /// Time for the renderer to ask the driver for its memory figures again (once a second).
    pub fn gl_due(&mut self) -> bool {
        let due = self.gl_last.is_none_or(|t| t.elapsed() >= Duration::from_secs(1));
        if due {
            self.gl_last = Some(Instant::now());
        }
        due
    }

    /// Read the system again if a second has passed. Returns whether it did.
    pub fn tick(&mut self) -> bool {
        if !self.due() {
            return false;
        }
        let t = Instant::now();
        self.last = Some(t);
        let mut s = Sample::default();
        if let Some(c) = os::cpu_seconds() {
            if let Some((t0, c0)) = self.cpu_prev {
                let wall = t.duration_since(t0).as_secs_f64();
                if wall > 0.0 {
                    s.cpu = Some(((c - c0) / wall / self.cores as f64 * 100.0).clamp(0.0, 100.0) as f32);
                }
            }
            self.cpu_prev = Some((t, c));
        }
        (s.ram_app, s.ram_total, s.ram_avail) = os::ram();
        if let Some(d) = os::drm_use() {
            s.vram_app = d.vram;
            s.vram_total = d.vram_total;
            s.vram_free = d.vram_total.zip(d.vram_used).map(|(t, u)| t.saturating_sub(u));
            if let Some((t0, d0)) = &self.gpu_prev {
                s.gpu_busy = d.busy_since(d0, t.duration_since(*t0));
            }
            self.gpu_prev = Some((t, d));
        }
        let (total, free) = self.gl_vram;
        if total.is_some() {
            s.vram_total = total;
            s.vram_free = free;
        }
        self.now = s;
        self.readings += 1;
        true
    }
}

/// When the computer is really struggling, for a gentle note (never in advance, never for how
/// many effects or lights there are): the view playing well below the project's frame rate for
/// several seconds, or memory / graphics memory nearly full for a few seconds.
#[derive(Clone, Debug, Default)]
pub struct Struggle {
    slow_since: Option<Instant>,
    fine_since: Option<Instant>,
    /// Showing `example` (readings don't change it).
    example: bool,
    tight_since: Option<Instant>,
    /// The view can't keep up with playback.
    pub slow: bool,
    /// Memory (machine) or graphics memory nearly full.
    pub ram: bool,
    pub vram: bool,
    /// The last readings, for the note.
    fps: f32,
    target: f32,
    ram_left: Option<u64>,
    vram_left: Option<u64>,
}

/// Seconds below the frame rate before the note, and back up before it goes.
const SLOW_AFTER: f32 = 4.0;
const FINE_AFTER: f32 = 3.0;
/// Seconds memory must stay nearly full.
const TIGHT_AFTER: f32 = 3.0;

impl Struggle {
    /// Called every frame with the view's fps (only while playing does it count: a still view
    /// redraws only when something changes) and the project's.
    pub fn update(&mut self, now: Instant, playing: bool, fps: f32, target: f32, s: &Sample) {
        if self.example {
            return;
        }
        self.fps = fps;
        self.target = target;
        let behind = playing && target > 0.0 && fps < target * 0.85;
        let held = |since: Option<Instant>, secs: f32| since.is_some_and(|t| now.duration_since(t).as_secs_f32() >= secs);
        if behind {
            self.fine_since = None;
            self.slow_since.get_or_insert(now);
            if held(self.slow_since, SLOW_AFTER) {
                self.slow = true;
            }
        } else {
            self.slow_since = None;
            self.fine_since.get_or_insert(now);
            if held(self.fine_since, FINE_AFTER) {
                self.slow = false;
            }
        }
        let (ram, vram) = (s.ram_tight(), s.vram_tight());
        if ram || vram {
            self.tight_since.get_or_insert(now);
        } else {
            self.tight_since = None;
        }
        let tight = held(self.tight_since, TIGHT_AFTER);
        self.ram = tight && ram;
        self.vram = tight && vram;
        self.ram_left = s.ram_avail;
        self.vram_left = s.vram_free;
    }

    /// The note as it looks when playback can't keep up (for pictures: --show struggle).
    pub fn example(&mut self) {
        self.example = true;
        self.slow = true;
        self.fps = 21.0;
        self.target = 30.0;
    }

    #[cfg(test)]
    fn any(&self) -> bool {
        self.slow || self.ram || self.vram
    }

    /// The note, in plain words with what helps (None: all is well).
    pub fn note(&self) -> Option<String> {
        let mut v = Vec::new();
        if self.slow {
            v.push(format!("The view plays at {:.0} of the project's {:.0} fps. A lower View quality (top bar) or a lower Quality on a heavy effect helps it keep up; renders are not affected.", self.fps, self.target));
        }
        if self.vram {
            v.push(format!("Graphics memory is nearly full ({} left). A lower View quality or shadow resolution frees some.", self.vram_left.map(bytes).unwrap_or_default()));
        }
        if self.ram {
            v.push(format!("The computer's memory is nearly full ({} left). Closing other programs helps.", self.ram_left.map(bytes).unwrap_or_default()));
        }
        (!v.is_empty()).then(|| v.join("\n"))
    }
}

/// The graphics driver's numbers for this app (Linux: /proc/self/fdinfo).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DrmUse {
    /// Graphics memory this app holds (bytes).
    pub vram: Option<u64>,
    /// The card's total and used graphics memory, where the driver shows them (amdgpu).
    pub vram_total: Option<u64>,
    pub vram_used: Option<u64>,
    /// Per engine: busy cycles and total cycles (xe), or busy nanoseconds (i915, amdgpu…).
    pub cycles: HashMap<String, (u64, u64)>,
    pub busy_ns: HashMap<String, u64>,
}

impl DrmUse {
    /// % of the time the busiest engine worked for this app since `before`.
    pub fn busy_since(&self, before: &DrmUse, wall: Duration) -> Option<f32> {
        let mut best: Option<f64> = None;
        for (e, (c, tot)) in &self.cycles {
            if let Some((c0, tot0)) = before.cycles.get(e) {
                let dt = tot.saturating_sub(*tot0);
                if dt > 0 {
                    let f = c.saturating_sub(*c0) as f64 / dt as f64;
                    best = Some(best.map_or(f, |b: f64| b.max(f)));
                }
            }
        }
        let w = wall.as_nanos() as f64;
        for (e, ns) in &self.busy_ns {
            if let (Some(n0), true) = (before.busy_ns.get(e), w > 0.0) {
                let f = ns.saturating_sub(*n0) as f64 / w;
                best = Some(best.map_or(f, |b: f64| b.max(f)));
            }
        }
        best.map(|f| (f * 100.0).clamp(0.0, 100.0) as f32)
    }
}

/// A size from fdinfo ("155432 KiB", "12 MiB", "0").
fn fdinfo_bytes(v: &str) -> Option<u64> {
    let mut it = v.split_whitespace();
    let n: u64 = it.next()?.parse().ok()?;
    Some(match it.next() {
        Some("KiB") => n << 10,
        Some("MiB") => n << 20,
        Some("GiB") => n << 30,
        _ => n,
    })
}

/// Add one DRM file's fdinfo to `u` (the caller passes each client once).
pub fn parse_fdinfo(text: &str, u: &mut DrmUse) {
    for line in text.lines() {
        let Some((k, v)) = line.split_once(':') else { continue };
        let v = v.trim();
        if let Some(region) = k.strip_prefix("drm-resident-") {
            // graphics memory: xe "vram0", i915 "local0", amdgpu "vram"
            if region.starts_with("vram") || region.starts_with("local") {
                *u.vram.get_or_insert(0) += fdinfo_bytes(v).unwrap_or(0);
            }
        } else if k == "drm-memory-vram" {
            *u.vram.get_or_insert(0) += fdinfo_bytes(v).unwrap_or(0);
        } else if let Some(e) = k.strip_prefix("drm-total-cycles-") {
            u.cycles.entry(e.to_string()).or_default().1 += v.parse::<u64>().unwrap_or(0);
        } else if let Some(e) = k.strip_prefix("drm-cycles-") {
            u.cycles.entry(e.to_string()).or_default().0 += v.parse::<u64>().unwrap_or(0);
        } else if let Some(e) = k.strip_prefix("drm-engine-") {
            if !e.starts_with("capacity") {
                if let Some(ns) = v.strip_suffix("ns").and_then(|n| n.trim().parse::<u64>().ok()) {
                    *u.busy_ns.entry(e.to_string()).or_default() += ns;
                }
            }
        }
    }
}

/// CPU seconds from /proc/self/stat (utime + stime, in USER_HZ = 100 ticks a second).
pub fn parse_proc_stat(text: &str) -> Option<f64> {
    let rest = &text[text.rfind(')')? + 1..];
    let f: Vec<&str> = rest.split_whitespace().collect();
    let ticks = f.get(11)?.parse::<u64>().ok()? + f.get(12)?.parse::<u64>().ok()?;
    Some(ticks as f64 / 100.0)
}

/// A "Key:   1234 kB" line's bytes.
pub fn kb_field(text: &str, key: &str) -> Option<u64> {
    let line = text.lines().find(|l| l.starts_with(key) && l[key.len()..].starts_with(':'))?;
    let n: u64 = line[key.len() + 1..].split_whitespace().next()?.parse().ok()?;
    Some(n * 1024)
}

#[cfg(target_os = "linux")]
mod os {
    use super::*;

    pub fn cpu_seconds() -> Option<f64> {
        parse_proc_stat(&std::fs::read_to_string("/proc/self/stat").ok()?)
    }

    pub fn ram() -> (Option<u64>, Option<u64>, Option<u64>) {
        let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        let mem = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
        (kb_field(&status, "VmRSS"), kb_field(&mem, "MemTotal"), kb_field(&mem, "MemAvailable"))
    }

    pub fn drm_use() -> Option<DrmUse> {
        let mut u = DrmUse::default();
        let mut seen: Vec<String> = Vec::new();
        let mut pdev: Option<String> = None;
        for e in std::fs::read_dir("/proc/self/fdinfo").ok()?.flatten() {
            let Ok(text) = std::fs::read_to_string(e.path()) else { continue };
            if !text.contains("drm-driver:") {
                continue;
            }
            // several files can belong to one client: count it once
            let client = text.lines().find_map(|l| l.strip_prefix("drm-client-id:")).map(|s| s.trim().to_string()).unwrap_or_default();
            if seen.contains(&client) {
                continue;
            }
            seen.push(client);
            pdev = pdev.or_else(|| text.lines().find_map(|l| l.strip_prefix("drm-pdev:")).map(|s| s.trim().to_string()));
            parse_fdinfo(&text, &mut u);
        }
        if seen.is_empty() {
            return None;
        }
        // amdgpu shows the whole card's graphics memory in sysfs
        if let Some(p) = pdev {
            let read = |f: &str| std::fs::read_to_string(format!("/sys/bus/pci/devices/{p}/{f}")).ok().and_then(|s| s.trim().parse::<u64>().ok());
            u.vram_total = read("mem_info_vram_total");
            u.vram_used = read("mem_info_vram_used");
        }
        Some(u)
    }
}

#[cfg(windows)]
mod os {
    use super::*;
    use std::ffi::c_void;

    #[repr(C)]
    #[derive(Default)]
    struct FileTime {
        lo: u32,
        hi: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct MemoryStatusEx {
        length: u32,
        memory_load: u32,
        total_phys: u64,
        avail_phys: u64,
        total_page_file: u64,
        avail_page_file: u64,
        total_virtual: u64,
        avail_virtual: u64,
        avail_extended_virtual: u64,
    }

    #[repr(C)]
    #[derive(Default)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn GetProcessTimes(process: *mut c_void, creation: *mut FileTime, exit: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
        fn GlobalMemoryStatusEx(buffer: *mut MemoryStatusEx) -> i32;
        fn K32GetProcessMemoryInfo(process: *mut c_void, counters: *mut ProcessMemoryCounters, cb: u32) -> i32;
    }

    pub fn cpu_seconds() -> Option<f64> {
        let (mut c, mut e, mut k, mut u) = (FileTime::default(), FileTime::default(), FileTime::default(), FileTime::default());
        // SAFETY: GetCurrentProcess returns a pseudo handle; the four out pointers are valid.
        let ok = unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u) };
        let t = |f: &FileTime| ((f.hi as u64) << 32 | f.lo as u64) as f64 / 1.0e7;
        (ok != 0).then(|| t(&k) + t(&u))
    }

    pub fn ram() -> (Option<u64>, Option<u64>, Option<u64>) {
        let mut pm = ProcessMemoryCounters { cb: std::mem::size_of::<ProcessMemoryCounters>() as u32, ..Default::default() };
        // SAFETY: pm is a valid, correctly sized PROCESS_MEMORY_COUNTERS.
        let app = (unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut pm, pm.cb) } != 0).then_some(pm.working_set_size as u64);
        let mut ms = MemoryStatusEx { length: std::mem::size_of::<MemoryStatusEx>() as u32, ..Default::default() };
        // SAFETY: ms is a valid MEMORYSTATUSEX with its length set.
        let ok = unsafe { GlobalMemoryStatusEx(&mut ms) } != 0;
        (app, ok.then_some(ms.total_phys), ok.then_some(ms.avail_phys))
    }

    pub fn drm_use() -> Option<DrmUse> {
        None
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
mod os {
    use super::*;
    pub fn cpu_seconds() -> Option<f64> {
        None
    }
    pub fn ram() -> (Option<u64>, Option<u64>, Option<u64>) {
        (None, None, None)
    }
    pub fn drm_use() -> Option<DrmUse> {
        None
    }
}

/// "1.2 GB" / "350 MB".
pub fn bytes(n: u64) -> String {
    let mb = n as f64 / (1024.0 * 1024.0);
    if mb >= 1000.0 {
        format!("{:.1} GB", mb / 1024.0)
    } else {
        format!("{mb:.0} MB")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_graphics_drivers_numbers_give_this_apps_graphics_memory_and_how_busy_the_card_is() {
        // If this fails, the top bar's VRAM or GPU % is wrong or missing on Linux (read from the
        // driver's per-app numbers in /proc/self/fdinfo: xe counts busy cycles, i915 and amdgpu
        // busy nanoseconds).
        let xe = |cyc: u64, tot: u64| format!("drm-driver:\txe\ndrm-client-id:\t312\ndrm-total-vram0:\t155432 KiB\ndrm-shared-vram0:\t12 MiB\ndrm-resident-vram0:\t155432 KiB\ndrm-resident-gtt:\t4296 KiB\ndrm-cycles-rcs:\t{cyc}\ndrm-total-cycles-rcs:\t{tot}\ndrm-engine-capacity-vcs:\t2\n");
        let (mut a, mut b) = (DrmUse::default(), DrmUse::default());
        parse_fdinfo(&xe(1000, 10_000), &mut a);
        parse_fdinfo(&xe(4000, 20_000), &mut b);
        assert_eq!(b.vram, Some(155432 * 1024), "resident graphics memory only, not shared or system");
        assert_eq!(b.busy_since(&a, Duration::from_secs(1)), Some(30.0), "3000 busy of 10000 cycles");
        let amd = |ns: u64| format!("drm-driver:\tamdgpu\ndrm-memory-vram:\t2048 KiB\ndrm-engine-gfx:\t{ns} ns\n");
        let (mut a, mut b) = (DrmUse::default(), DrmUse::default());
        parse_fdinfo(&amd(0), &mut a);
        parse_fdinfo(&amd(250_000_000), &mut b);
        assert_eq!(b.vram, Some(2048 * 1024));
        assert_eq!(b.busy_since(&a, Duration::from_secs(1)), Some(25.0), "a quarter second busy in a second");
    }

    #[test]
    fn cpu_time_and_memory_are_read_from_the_systems_own_reports() {
        // If this fails, the top bar's CPU % or RAM is wrong on Linux.
        let stat = "1234 (hanabi studio) S 1 2 3 4 5 6 7 8 9 10 250 50 0 0 20 0 30 0";
        assert_eq!(parse_proc_stat(stat), Some(3.0), "utime 250 + stime 50 ticks, a name with spaces");
        let mem = "MemTotal:       32000000 kB\nMemFree:  100 kB\nMemAvailable:   16000000 kB\n";
        assert_eq!(kb_field(mem, "MemTotal"), Some(32_000_000 * 1024));
        assert_eq!(kb_field(mem, "MemAvailable"), Some(16_000_000 * 1024));
        assert_eq!(kb_field(mem, "Mem"), None, "a key is the whole name");
        let s = Sample { ram_total: Some(100), ram_avail: Some(5), ..Default::default() };
        assert!(s.ram_tight() && !Sample { ram_total: Some(100), ram_avail: Some(30), ..Default::default() }.ram_tight());
        assert_eq!(bytes(350 * 1024 * 1024), "350 MB");
        assert_eq!(bytes(3 * 1024 * 1024 * 1024 / 2), "1.5 GB");
    }

    #[test]
    fn the_struggle_note_comes_only_when_the_view_really_cant_keep_up_or_memory_is_nearly_full() {
        // If this fails, the gentle note shows when nothing is wrong (a still view, a short dip,
        // plenty of memory) or never shows when playback stays slow or memory stays nearly full.
        let t0 = Instant::now();
        let at = |s: f32| t0 + Duration::from_secs_f32(s);
        let ok = Sample { ram_total: Some(100), ram_avail: Some(50), ..Default::default() };
        let mut g = Struggle::default();
        // a still view redraws rarely: low fps but not playing
        for i in 0..100 {
            g.update(at(i as f32 * 0.1), false, 4.0, 30.0, &ok);
        }
        assert!(!g.any() && g.note().is_none());
        // a two-second dip while playing: no note
        for i in 0..20 {
            g.update(at(10.0 + i as f32 * 0.1), true, 20.0, 30.0, &ok);
        }
        g.update(at(12.1), true, 30.0, 30.0, &ok);
        assert!(!g.slow);
        // slow for five seconds: the note
        for i in 0..50 {
            g.update(at(20.0 + i as f32 * 0.1), true, 20.0, 30.0, &ok);
        }
        assert!(g.slow && g.note().unwrap().contains("20 of the project's 30 fps"));
        // back up to speed: it goes after a few seconds, not at once
        g.update(at(26.0), true, 30.0, 30.0, &ok);
        assert!(g.slow, "stays a moment");
        g.update(at(29.5), true, 30.0, 30.0, &ok);
        assert!(!g.slow);
        // memory nearly full for a few seconds
        let full = Sample { ram_total: Some(100), ram_avail: Some(3), ..Default::default() };
        g.update(at(40.0), false, 60.0, 30.0, &full);
        assert!(!g.ram, "not for a moment");
        g.update(at(43.5), false, 60.0, 30.0, &full);
        assert!(g.ram && g.note().unwrap().contains("memory is nearly full"));
        g.update(at(44.0), false, 60.0, 30.0, &ok);
        assert!(!g.any());
    }

    #[test]
    fn this_computer_reports_cpu_and_memory() {
        // If this fails, the resource bar shows nothing on this computer.
        let mut m = SysMon::new();
        assert!(m.tick());
        if cfg!(any(target_os = "linux", windows)) {
            assert!(m.now.ram_app.is_some_and(|b| b > 1 << 20) && m.now.ram_total.is_some());
        }
        assert!(!m.tick(), "once a second, not every frame");
    }
}
