//! Same as Render: the view draws the render's own picture (BRIEF-render-preview). Here: how big
//! that picture is and where the render area sits in it.

use glam::Vec2;

/// Most pixels the view draws in Same as Render: 4K fits, also inside a taller view.
pub const MAX_PIXELS: f64 = 12.0e6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub w: i32,
    pub h: i32,
    /// The render area's share of the picture on whole pixels (ONE: all of it).
    pub area: Vec2,
    /// Drawn at this share of the output's size (1: full size; less above the limits).
    pub shown: f32,
}

/// The picture for an output of `out` pixels in a view of `view` pixels. `guide`: Show render
/// area, the area's share of the view; `only`: the Render page or Render area only (exactly the
/// output size); otherwise Full view (the output's height in the view's own shape). Above
/// `MAX_PIXELS` or the card's `max_tex` the same shape is drawn smaller.
pub fn size(out: (u32, u32), view: (i32, i32), guide: Option<Vec2>, only: bool, max_tex: i32) -> Size {
    let (ow, oh) = (out.0.max(1) as f64, out.1.max(1) as f64);
    let (vw, vh) = (view.0.max(1) as f64, view.1.max(1) as f64);
    // the whole picture at full size, to find how much it must shrink
    let (fw, fh) = match (guide, only) {
        (Some(g), _) => (ow / g.x.max(1e-3) as f64, oh / g.y.max(1e-3) as f64),
        (None, true) => (ow, oh),
        (None, false) => (oh * vw / vh, oh),
    };
    let tex = max_tex.max(16) as f64;
    let s = 1f64.min((MAX_PIXELS / (fw * fh)).sqrt()).min(tex / fw).min(tex / fh);
    let (sw, sh) = ((ow * s).round().max(1.0), (oh * s).round().max(1.0));
    let (w, h, area) = match (guide, only) {
        (Some(g), _) => {
            // the same margin on both sides, so the area sits on whole pixels
            let mx = ((sw / g.x.max(1e-3) as f64 - sw) * 0.5).round().max(0.0);
            let my = ((sh / g.y.max(1e-3) as f64 - sh) * 0.5).round().max(0.0);
            let (w, h) = (sw + 2.0 * mx, sh + 2.0 * my);
            (w, h, Vec2::new((sw / w) as f32, (sh / h) as f32))
        }
        (None, true) => (sw, sh, Vec2::ONE),
        (None, false) => ((sh * vw / vh).round().clamp(1.0, tex), sh, Vec2::ONE),
    };
    Size { w: w as i32, h: h as i32, area, shown: s as f32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_area_only_draws_exactly_the_output_size() {
        // If this fails, the Render page or Render area only draws at another size than the
        // render, so grain, bloom and outlines look different from the file.
        for out in [(1920, 1080), (1080, 1920), (3840, 2160), (1000, 1000)] {
            let s = size(out, (1311, 777), None, true, 16384);
            assert_eq!((s.w as u32, s.h as u32, s.area, s.shown), (out.0, out.1, Vec2::ONE, 1.0));
        }
    }

    #[test]
    fn show_render_area_puts_the_output_on_whole_pixels_with_equal_margins() {
        // If this fails, the marked area isn't exactly the output's pixels (everything inside
        // is half a pixel off) or it sits off centre.
        for out in [(1920u32, 1080u32), (1080, 1920), (1024, 1024)] {
            for view in [(1301, 777), (999, 1333), (1500, 1501), (640, 361)] {
                // the area's share of the view, as the viewport works it out
                let a = out.0 as f32 / out.1 as f32;
                let (mut fw, mut fh) = (view.0 as f32, view.0 as f32 / a);
                if fh > view.1 as f32 {
                    fh = view.1 as f32;
                    fw = fh * a;
                }
                let g = Vec2::new(fw / view.0 as f32, fh / view.1 as f32);
                let s = size(out, view, Some(g), false, 16384);
                let (mx, my) = (s.w - out.0 as i32, s.h - out.1 as i32);
                assert!(mx >= 0 && my >= 0 && mx % 2 == 0 && my % 2 == 0, "{out:?} in {view:?}: {s:?}");
                assert!((s.area.x * s.w as f32 - out.0 as f32).abs() < 1e-2 && (s.area.y * s.h as f32 - out.1 as f32).abs() < 1e-2, "{s:?}");
                // the picture keeps the view's shape (within a pixel each way)
                assert!((s.w as f32 / s.h as f32 - view.0 as f32 / view.1 as f32).abs() < 4.0 / s.h as f32, "{out:?} in {view:?}: {s:?}");
            }
        }
    }

    #[test]
    fn full_view_draws_the_output_height_in_the_view_shape() {
        // If this fails, Full view in Same as Render is stretched or drawn at the wrong height.
        let s = size((1920, 1080), (1000, 500), None, false, 16384);
        assert_eq!((s.w, s.h), (2160, 1080));
    }

    #[test]
    fn a_picture_above_twelve_million_pixels_or_the_card_limit_is_drawn_smaller() {
        // If this fails, a very big output (or a tall view round 4K) asks the card for buffers
        // it can't hold, or 4K itself gets shrunk.
        let k4 = size((3840, 2160), (1600, 900), None, true, 16384);
        assert_eq!((k4.w, k4.h, k4.shown), (3840, 2160, 1.0), "4K fits");
        let k8 = size((7680, 4320), (1600, 900), None, true, 16384);
        assert!((k8.w as f64 * k8.h as f64) <= MAX_PIXELS * 1.001 && k8.shown < 0.61, "{k8:?}");
        assert!((k8.w as f32 / k8.h as f32 - 16.0 / 9.0).abs() < 0.01, "same shape");
        let tall = size((3840, 2160), (900, 1600), Some(Vec2::new(1.0, 0.28125)), false, 16384);
        assert!((tall.w as f64 * tall.h as f64) <= MAX_PIXELS * 1.001, "{tall:?}");
        let card = size((3840, 2160), (1600, 900), None, true, 2048);
        assert!(card.w <= 2048 && card.h <= 2048, "{card:?}");
    }
}
