//! The Physics choice: Always, While playing, Off (scene.rs `PhysicsMode`).

use crate::scene::PhysicsMode;
use glam::{Mat4, Quat, Vec3};

/// An app with the demo mannequin (hair on physics, dancing), paused on frame 40 and settled.
fn mannequin(mode: PhysicsMode) -> crate::app::App {
    let mut app = crate::selftest_tlperf::headless_app(&egui::Context::default());
    let mi = app.scene.add_model(crate::demo::mannequin());
    app.scene.models[mi].motion = crate::demo::dance();
    app.scene.stage.set_physics_mode(mode);
    app.scene.frame = 40.0;
    app.scene.force_reset_physics();
    app.scene.update(1.0 / 60.0);
    app
}

fn bone(app: &crate::app::App, name: &str) -> usize {
    app.scene.models[0].data.bones.iter().position(|b| b.name == name).unwrap()
}

/// Where the hair hangs, relative to the head: (head-relative transforms, world points).
fn hair(app: &crate::app::App) -> (Vec<Mat4>, Vec<Vec3>) {
    let m = &app.scene.models[0];
    let parent = m.data.bones[bone(app, "hair 0")].parent as usize;
    let ids: Vec<usize> = (0..4).map(|k| bone(app, &format!("hair {k}"))).collect();
    let pg = m.skel.states[parent].global;
    (ids.iter().map(|&i| pg.inverse() * m.skel.states[i].global).collect(), ids.iter().map(|&i| m.skel.global_pos(i)).collect())
}

fn far(a: &[Vec3], b: &[Vec3]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x.distance(*y)).fold(0.0, f32::max)
}

#[test]
fn while_playing_holds_hair_still_when_paused_and_it_follows_the_body_when_posed() {
    // If this fails, "While playing" still simulates while paused (the view never settles and
    // costs frames), or hair is left behind in the air when the user poses the model.
    let mut app = mannequin(PhysicsMode::WhilePlaying);
    let (rel0, pts0) = hair(&app);
    app.scene.update(1.0 / 60.0);
    let (_, first) = hair(&app);
    assert!(far(&pts0, &first) < 1e-4, "paused: the hair didn't keep its shape: {}", far(&pts0, &first));
    for _ in 0..30 {
        app.scene.update(1.0 / 60.0);
    }
    let (rel1, pts1) = hair(&app);
    assert_eq!(first, pts1, "paused: the hair moved by itself (the view could never settle)");
    // the head turns (a pose edit on the hair's parent): the hair turns with it, same shape
    let head = app.scene.models[0].data.bones[bone(&app, "hair 0")].parent as usize;
    app.scene.models[0].pose_edit.insert(head, (Vec3::ZERO, Quat::from_rotation_y(0.8)));
    app.scene.update(1.0 / 60.0);
    let (rel2, pts2) = hair(&app);
    assert!(far(&pts1, &pts2) > 0.5, "posing the head didn't move the hair: {}", far(&pts1, &pts2));
    for (a, b) in rel1.iter().zip(&rel2) {
        assert!(a.abs_diff_eq(*b, 1e-4), "the hair's shape changed while it followed the head");
    }
    assert_eq!(rel0.len(), rel2.len());
    // and in Always it keeps simulating while paused (the difference is real)
    let mut app = mannequin(PhysicsMode::Always);
    let (_, a0) = hair(&app);
    app.scene.models[0].pose_edit.insert(head, (Vec3::ZERO, Quat::from_rotation_y(0.8)));
    for _ in 0..30 {
        app.scene.update(1.0 / 60.0);
    }
    let (rel, a1) = hair(&app);
    assert!(far(&a0, &a1) > 0.1 && !rel.iter().zip(&rel1).all(|(a, b)| a.abs_diff_eq(*b, 1e-4)), "Always didn't simulate while paused");
}

#[test]
fn while_playing_goes_on_from_the_held_shape_when_playback_starts_and_a_jump_settles() {
    // If this fails, pressing play after posing in "While playing" snaps the hair back to the
    // bones (a jolt), or a jump of the playhead leaves the hair in its old shape.
    let mut app = mannequin(PhysicsMode::WhilePlaying);
    let head = app.scene.models[0].data.bones[bone(&app, "hair 0")].parent as usize;
    app.scene.models[0].pose_edit.insert(head, (Vec3::ZERO, Quat::from_rotation_y(0.8)));
    app.scene.update(1.0 / 60.0);
    let (held, held_pts) = hair(&app);
    app.scene.playing = true;
    app.scene.update(1.0 / 60.0);
    let (moved, moved_pts) = hair(&app);
    assert!(app.scene.frame > 40.0);
    assert!(far(&held_pts, &moved_pts) < 0.5, "playback started away from the held shape: {}", far(&held_pts, &moved_pts));
    assert!(held.iter().zip(&moved).any(|(a, b)| !a.abs_diff_eq(*b, 1e-5)), "playing, the hair didn't simulate");
    // paused again, then a jump: the new frame settles (not the old shape carried along)
    app.scene.playing = false;
    app.scene.update(1.0 / 60.0);
    app.scene.models[0].pose_edit.clear();
    app.scene.frame = 120.0;
    app.scene.update(1.0 / 60.0);
    let (_, jumped) = hair(&app);
    let mut fresh = mannequin(PhysicsMode::Always);
    fresh.scene.frame = 120.0;
    fresh.scene.force_reset_physics();
    fresh.scene.update(1.0 / 60.0);
    let (_, want) = hair(&fresh);
    assert!(far(&jumped, &want) < 1e-3, "a jump in While playing didn't settle as Always does: {}", far(&jumped, &want));
}

#[test]
fn videos_are_the_same_in_always_and_while_playing() {
    // If this fails, a video's hair and cloth depend on whether physics also ran while paused.
    let mut a = mannequin(PhysicsMode::Always);
    let mut b = mannequin(PhysicsMode::WhilePlaying);
    for app in [&mut a, &mut b] {
        // different paused histories before the render
        for _ in 0..20 {
            app.scene.update(1.0 / 60.0);
        }
        app.scene.frame = 0.0;
        app.scene.force_reset_physics();
    }
    for f in 0..90 {
        a.show_job_frame(f as f32);
        b.show_job_frame(f as f32);
        assert_eq!(a.scene.models[0].skin, b.scene.models[0].skin, "video frame {f} differs");
    }
}

#[test]
fn off_has_no_physics_and_old_projects_open_with_on_as_always() {
    // If this fails, an old project opens with the wrong physics, or the choice isn't saved.
    let dir = std::env::temp_dir().join(format!("hs-physmode-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("p.hproj");
    let app = crate::selftest_tlperf::headless_app(&egui::Context::default());
    for mode in PhysicsMode::ALL {
        let mut scene = crate::scene::Scene::new();
        scene.stage.set_physics_mode(mode);
        let text = crate::project::save(&scene, &app.graph, &app.grade, &app.render_settings, Some(&file)).unwrap();
        // an older version wrote only "physics_on"
        assert_eq!(text.contains("physics_while_playing"), mode == PhysicsMode::WhilePlaying, "{mode:?}");
        let (back, _, _) = crate::project::open_scene(&text, &file).unwrap();
        assert_eq!(back.stage.physics_mode(), mode);
    }
    let mut scene = crate::scene::Scene::new();
    for (on, want) in [(true, PhysicsMode::Always), (false, PhysicsMode::Off)] {
        scene.stage.physics = on;
        let text = crate::project::save(&scene, &app.graph, &app.grade, &app.render_settings, Some(&file)).unwrap();
        let (back, _, _) = crate::project::open_scene(&text, &file).unwrap();
        assert_eq!(back.stage.physics_mode(), want);
    }
    let _ = std::fs::remove_dir_all(&dir);
    // Off: the hair stays on its bones (the animation pose), however long it's paused
    let mut off = mannequin(PhysicsMode::Off);
    let (rel, _) = hair(&off);
    for _ in 0..10 {
        off.scene.update(1.0 / 60.0);
    }
    assert_eq!(rel, hair(&off).0);
}

#[test]
fn the_ai_connection_sets_and_reads_the_physics_mode_and_enabled_still_works() {
    // If this fails, an AI script can't choose the mode, or the old "enabled" stopped working.
    let mut app = mannequin(PhysicsMode::Always);
    let call = |app: &mut crate::app::App, name: &str, a: serde_json::Value| app.tool_more(name, &a).expect("the tool exists").unwrap();
    call(&mut app, "set_physics", serde_json::json!({"settings": {"mode": "while_playing"}}));
    assert_eq!(app.scene.stage.physics_mode(), PhysicsMode::WhilePlaying);
    assert_eq!(call(&mut app, "get_physics", serde_json::json!({}))["mode"], "while_playing");
    call(&mut app, "set_physics", serde_json::json!({"settings": {"enabled": false}}));
    assert_eq!(app.scene.stage.physics_mode(), PhysicsMode::Off);
    call(&mut app, "set_physics", serde_json::json!({"settings": {"enabled": true}}));
    assert_eq!(app.scene.stage.physics_mode(), PhysicsMode::WhilePlaying, "enabled=true keeps While playing");
    call(&mut app, "set_physics", serde_json::json!({"settings": {"mode": "always"}}));
    assert_eq!(call(&mut app, "get_physics", serde_json::json!({}))["enabled"], true);
    assert!(app.tool_more("set_physics", &serde_json::json!({"settings": {"mode": "sometimes"}})).unwrap().is_err());
}

#[test]
fn an_edit_made_while_the_view_rests_still_shows_and_idle_physics_waits() {
    // If this fails, an expression slider held still for a moment and then dragged on (or a
    // pose set over the AI connection) leaves the face on the old value: the scene isn't worked
    // out while the view rests. Or idle physics moves while the view refines one picture.
    let mut app = mannequin(PhysicsMode::Always);
    app.prefs.view_quality = crate::quality::ViewQuality::Medium;
    let t0 = std::time::Instant::now();
    let target = app.view_level().1.max(4);
    let sig = |app: &crate::app::App| app.refine_sig(320, 180, false, None);
    app.refine.step(t0, sig(&app), false, false, false, target);
    app.refine.step(t0 + std::time::Duration::from_millis(400), sig(&app), false, false, false, target);
    // the view rests on this picture (`still` reads the clock)
    std::thread::sleep(crate::refine::SETTLE);
    assert!(app.refine.still() && app.hold_scene(), "the view should be resting");
    let (_, hair0) = hair(&app);
    for _ in 0..5 {
        app.advance_scene(1.0 / 60.0, false);
    }
    assert!(far(&hair0, &hair(&app).1) < 1e-4, "idle physics moved while the view rests: {}", far(&hair0, &hair(&app).1));
    // the slider moves on: the expression shows at once, and the view's check sees it
    let before = sig(&app);
    app.scene.models[0].morph_edit.insert(0, 0.7);
    app.advance_scene(1.0 / 60.0, false);
    assert_eq!(app.scene.models[0].morph_weights[0], 0.7, "the expression didn't follow the slider");
    assert!(!sig(&app).same(&before), "the view didn't see the change");
    // a pose over the AI connection too
    let before = sig(&app);
    let neck = bone(&app, "neck");
    app.scene.models[0].pose_edit.insert(neck, (Vec3::ZERO, Quat::from_rotation_x(0.5)));
    app.advance_scene(1.0 / 60.0, false);
    assert!(!sig(&app).same(&before), "a pose edit while resting wasn't seen");
}
