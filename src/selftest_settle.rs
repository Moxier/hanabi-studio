//! Does cloth settle while paused? A model is posed at one frame of its dance, physics is put
//! back on the bones, and the paused scene keeps simulating (as it does while the user poses).
//! How far the simulated bones still move after 7–10 s says whether it settled. This is the
//! same check as rendering the paused view at 10.0 s and 10.3 s and comparing the pictures, but
//! with fixed 1/60 s steps, so it gives the same numbers every run.

use crate::scene::Scene;
use std::path::Path;

pub struct Settle {
    /// How far the simulated bones moved between 10.0 s and 10.3 s (largest, average).
    pub last: (f32, f32),
    /// The largest move in each half second from 7 to 10 s, averaged (the plateau).
    pub plateau: f32,
}

/// Model units; None when the files don't open or the model has no physics.
pub fn measure(model: &Path, motion: &Path, frame: f32) -> Option<Settle> {
    let mut s = Scene::new();
    s.models.clear();
    s.load_path(model).ok()?;
    s.load_path(motion).ok()?;
    s.stage.physics = true;
    s.playing = false;
    s.frame = frame;
    s.still_step = 1.0 / 60.0;
    s.force_reset_physics();
    s.evaluate();
    let mi = s.selected?;
    let sim = s.models[mi].physics.as_ref()?.simulated_bones();
    let at = |s: &Scene| -> Vec<glam::Vec3> { sim.iter().map(|&b| s.models[mi].skel.states[b].global.w_axis.truncate()).collect() };
    let largest = |a: &[glam::Vec3], b: &[glam::Vec3]| a.iter().zip(b).map(|(x, y)| (*x - *y).length()).fold(0.0, f32::max);
    // 10 s of paused simulation at 60 steps a second
    let mut prev = at(&s);
    let mut plateau = Vec::new();
    for k in 1..=600 {
        s.evaluate();
        if k % 30 == 0 {
            let now = at(&s);
            if k > 420 {
                plateau.push(largest(&prev, &now));
            }
            prev = now;
        }
    }
    // then 0.3 s more
    let a = at(&s);
    for _ in 0..18 {
        s.evaluate();
    }
    let b = at(&s);
    let d: Vec<f32> = a.iter().zip(&b).map(|(x, y)| (*x - *y).length()).collect();
    let mean = d.iter().sum::<f32>() / d.len().max(1) as f32;
    Some(Settle { last: (largest(&a, &b), mean), plateau: plateau.iter().sum::<f32>() / plateau.len().max(1) as f32 })
}

/// `--physics-settle MODEL MOTION FRAME`: print the numbers.
pub fn run_cli(model: &Path, motion: &Path, frame: f32) -> i32 {
    match measure(model, motion, frame) {
        Some(r) => {
            println!("moved between 10.0 s and 10.3 s while paused: largest {:.4}, average {:.5} (model units)", r.last.0, r.last.1);
            println!("plateau (7-10 s, largest move per 0.5 s, averaged): {:.4}", r.plateau);
            0
        }
        None => {
            eprintln!("couldn't open the model or motion, or it has no physics");
            1
        }
    }
}
