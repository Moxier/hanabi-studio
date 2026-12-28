//! A video shows the keys only (BRIEF-render-preview, Step 1 bug A): edits that weren't keyed
//! are left out while it renders and come back, with the playhead, however it ends.

use crate::app::App;
use crate::motion::Curve;
use glam::{Mat4, Quat, Vec3};

/// pose_app's rig (左腕 keyed) with camera keys at 0 and 60, the playhead at 30, and a video job
/// of frames 10–20 ready to start (a PNG sequence, so no ffmpeg).
fn video_app(ctx: &egui::Context, name: &str) -> App {
    let mut app = super::autokey_tests::pose_app(ctx);
    let k = |f| app.scene.camera.to_key(f, [Curve::LINEAR; 6]);
    let (a, b) = (k(0), k(60));
    app.scene.camera_motion.set_camera_key(a);
    app.scene.camera_motion.set_camera_key(b);
    app.scene.camera_follows_motion = true;
    let s = &mut app.render_settings;
    s.format = crate::export::OutFormat::PngSequence;
    s.path = std::env::temp_dir().join(format!("hanabi-render-job-{}-{name}", std::process::id()));
    (s.start, s.end) = (10, 20);
    app.scene.update(0.0);
    app
}

fn arm(app: &App) -> Mat4 {
    app.scene.models[0].skel.states[1].global
}

/// Turn the view (unkeyed camera) and the left arm (unkeyed bone); the keys' own camera distance
/// and arm before that.
fn edit(app: &mut App) -> (f32, Mat4) {
    let keyed = (app.scene.camera.distance, arm(app));
    app.scene.camera.distance += 25.0;
    app.scene.camera_edited = true;
    app.scene.models[0].pose_edit.insert(1, (Vec3::ZERO, Quat::from_rotation_x(1.0)));
    app.scene.update(0.0);
    assert!(!arm(app).abs_diff_eq(keyed.1, 1e-4), "the edit moves the arm");
    keyed
}

/// Video frame 15: both camera keys are the same view and the arm's one key holds from 0, so the
/// keys give what they give at the playhead (30).
fn assert_frame_uses_keys(app: &mut App, keyed: (f32, Mat4)) {
    app.show_job_frame(15.0);
    assert!((app.scene.camera.distance - keyed.0).abs() < 1e-4, "the video frame uses the camera keys, not the turned view");
    assert!(arm(app).abs_diff_eq(keyed.1, 1e-4), "the video frame uses the arm's key, not the unkeyed pose");
}

fn assert_edits_back(app: &App) {
    assert_eq!(app.scene.frame, 30.0, "the playhead is back where it was");
    assert!(app.scene.camera_edited, "the turned view is back");
    assert!(app.scene.models[0].pose_edit.contains_key(&1), "the unkeyed arm is back");
    assert!(app.job.is_none() && app.render_unkeyed.is_none());
}

#[test]
fn a_video_uses_the_keys_and_unkeyed_edits_and_the_playhead_come_back_when_it_finishes() {
    // If this fails, a video is shot from a view turned by hand (or with a bone moved but not
    // keyed) instead of the keys, or those edits are lost when it finishes.
    let ctx = egui::Context::default();
    let mut app = video_app(&ctx, "finish");
    let keyed = edit(&mut app);
    let dist = app.scene.camera.distance;
    app.start_render_job();
    assert!(app.job.is_some(), "the job started: {}", app.status);
    assert_frame_uses_keys(&mut app, keyed);
    // a wheel turn on the Render page while it renders is left out too
    app.scene.camera.distance += 5.0;
    app.scene.camera_edited = true;
    assert_frame_uses_keys(&mut app, keyed);
    app.end_render_job(Ok("Saved".into()), false);
    assert_edits_back(&app);
    assert_eq!(app.scene.camera.distance, dist, "the view is the one turned before the render");
    assert!(app.status.contains("Edits you haven't keyed aren't in the video"), "{}", app.status);
    let _ = std::fs::remove_dir_all(&app.render_settings.path);
}

#[test]
fn cancelling_a_video_from_the_button_or_mcp_puts_unkeyed_edits_and_the_playhead_back() {
    // If this fails, Cancel (the Render page's button or MCP cancel_render) leaves the scene on
    // the video's frame with the edits that weren't keyed thrown away.
    let ctx = egui::Context::default();
    for mcp in [false, true] {
        let mut app = video_app(&ctx, if mcp { "mcp" } else { "button" });
        let keyed = edit(&mut app);
        app.start_render_job();
        assert_frame_uses_keys(&mut app, keyed);
        if mcp {
            let mut frame = eframe::Frame::_new_kittest();
            app.tool("cancel_render", &serde_json::json!({}), &mut frame).unwrap();
        } else {
            assert!(app.cancel_render_job().is_some());
        }
        assert_edits_back(&app);
        let _ = std::fs::remove_dir_all(&app.render_settings.path);
    }
}

#[test]
fn a_video_with_no_unkeyed_edits_says_nothing_about_them() {
    // If this fails, every finished video tells the user about edits they never made.
    let ctx = egui::Context::default();
    let mut app = video_app(&ctx, "clean");
    app.start_render_job();
    app.end_render_job(Ok("Saved".into()), false);
    assert_eq!(app.status, "Saved");
    assert_eq!(app.scene.frame, 30.0, "the playhead is back where it was");
    let _ = std::fs::remove_dir_all(&app.render_settings.path);
}

#[test]
fn thumbnails_saved_while_a_render_runs_wait_until_it_ends_and_the_scene_is_back() {
    // If this fails, saving the project (or a pose) during a video draws the thumbnail in the
    // render's slot: the frame being drawn starts its samples over (jagged edges, no Motion
    // Blur), or the thumbnail shows the video's last frame instead of the scene.
    let ctx = egui::Context::default();
    for still in [false, true] {
        let mut app = video_app(&ctx, if still { "thumb-still" } else { "thumb-video" });
        let mut frame = eframe::Frame::_new_kittest();
        if still {
            app.start_still_job(app.render_settings.path.join("still.png"), 64, 64).unwrap();
        } else {
            app.start_render_job();
        }
        app.pending_thumb = Some(std::path::PathBuf::from("/nonexistent/p.hproj"));
        app.pending_pose_thumb = Some(std::path::PathBuf::from("/nonexistent/pose.png"));
        if !still {
            app.show_job_frame(15.0);
        }
        app.take_pending_thumbnail(&mut frame);
        app.take_pending_pose_thumb(&mut frame);
        assert!(app.pending_thumb.is_some() && app.pending_pose_thumb.is_some(), "still pending while the render runs");
        if still {
            app.cancel_still_job();
        } else {
            app.cancel_render_job();
            assert!(!app.thumbnail_now(), "the playhead is back but not evaluated yet: the scene would show the video's frame");
            app.take_pending_thumbnail(&mut frame);
            assert!(app.pending_thumb.is_some());
            app.scene.update(0.0);
        }
        assert!(app.thumbnail_now(), "the render is over and the scene shows the playhead");
        app.take_pending_thumbnail(&mut frame);
        app.take_pending_pose_thumb(&mut frame);
        assert!(app.pending_thumb.is_none() && app.pending_pose_thumb.is_none(), "drawn once the render is over");
        let _ = std::fs::remove_dir_all(&app.render_settings.path);
    }
}
