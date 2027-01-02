# Contributing to Hanabi Studio

Thank you for helping. This page is short on purpose: how to build, how to test, where things
are, and how to report a bug.

## Build

You need Rust (stable) from https://rustup.rs. On Linux you also need the usual desktop
development packages (OpenGL, X11/Wayland and ALSA headers).

```
cargo build --release
./target/release/hanabi-studio
```

## Test

```
cargo test --release
```

- Every pull request must pass `cargo test` (the build on GitHub runs it on Linux and Windows).
- Tests live next to the code they check, in a `#[cfg(test)] mod tests` block at the end of the
  file. Name a test as a sentence (`saved_project_keeps_renamed_model_name`) and put a comment
  above it saying what breaks for people if it fails.
- Tests must not need a graphics card, a window, the internet, or files outside the repository.
  Make small test files in the test itself. Never add other people's models, stages, dances or
  songs to the repository: most of them may not be shared.
- A test that finds a bug you are not fixing in the same change is marked
  `#[ignore = "bug: what goes wrong"]`, so the list of known problems stays visible.

To check real community files you have on your computer:

```
./target/release/hanabi-studio --selftest <folder with models, stages, dances, songs>
```

It loads every file, plays dances with physics, saves and re-reads motions, and prints
`ok` / `WARN` / `FAIL` per file with a count of problems at the end.

## How changes get in

- Every change is made on its own branch, named by kind: `feat/` (a new feature), `fix/` (a bug
  fix), `refactor/` (no change in behaviour), `docs/` or `chore/` (build, CI, tooling), e.g.
  `fix/skirt-jitter`.
- Every change goes into `main` through a pull request. Nothing is pushed to `main` directly.
- A pull request is merged only when CI passes and its template is filled in.
- A change people will notice adds a line to `CHANGELOG.md` under `[Unreleased]`.
- **Releasing:** rename `[Unreleased]` to `[x.y.z] - YYYY-MM-DD`, add a new empty `[Unreleased]`
  above it, bump `version` in `Cargo.toml`, merge that pull request, then tag `vx.y.z` on `main`
  and push the tag. The release job builds and attaches the zip files.

## Where things are (`src/`)

Core

- `main.rs`: starts the app and reads the command line.
- `app.rs`: the app's state, main loop, menus, status bar, undo history.
- `scene.rs`: the stage: models, props, camera, light, song, the current frame.
- `model.rs`: model data shared by all model formats.
- `skeleton.rs`: bones: keyframe pose, inherited rotation, IK.
- `motion.rs`: keyframes, curves and playing them back.
- `motionbin.rs`: compact form of a motion inside project files.
- `layers.rs`, `layerops.rs`: motion layers and moving work between them.
- `modifiers.rs`: live motion modifiers (Smooth, Noise…).
- `keyfit.rs`: turning per-frame motion back into a few keys (bake and reduce).
- `tools.rs`: mirroring, pose clipboard, motion helpers.
- `hands.rs`: finger bones and hand shapes.
- `poselib.rs`: the pose library on disk.
- `physics.rs`: hair, skirt and accessory physics (Rapier).
- `physparts.rs`, `phystune.rs`: physics parts in plain words, and saved physics changes.
- `meshpick.rs`: which bone a click on the model's surface picks.
- `focus.rs`: depth of field focus.
- `effects.rs`, `material.rs`, `grade.rs`, `lut.rs`: effects, materials, colour grading, LUTs.
- `export.rs`: rendering pictures and video (with ffmpeg).
- `quality.rs`: picture quality levels (Low…Ultra), Custom values and Shadow quality.
- `refine.rs`: the progressive view (quick frames while you work, samples added up when still).
- `depthfit.rs`: fitting the camera's near and far planes to what's in view.
- `sysmon.rs`: the computer's resources for the status bar, and the "Can't keep up" note.
- `audio.rs`: playing the song in time with the timeline.
- `project.rs`: the `.hproj` project file (save, open, backups).
- `prefs.rs`, `uistate.rs`: preferences, and how the window was left.
- `findfile.rs`: finding texture files a model refers to.
- `demo.rs`: the built-in demo character and dance.
- `mcp.rs`, `commands.rs`, `commands2.rs`: the AI connection (MCP) and its tools.
- `selftest*.rs`: the `--selftest` checks on real files.

File formats (`formats/`)

- `pmx.rs`, `pmd.rs`: model readers. `xfile.rs`: `.x` props.
- `vmd.rs`: dance and camera files (read and write). `vpd.rs`: pose files.
- `wav.rs`: songs. `reader.rs`: the small byte reader/writer they share.

Drawing (`render/`)

- `mod.rs`: the renderer. `shaders.rs`: shader code. `gl.rs`: OpenGL helpers.
  `pick.rs`: the GPU pass that finds the bone under the cursor. `timing.rs`: GPU time per part
  of a frame (the effects' heaviness labels).

Screens (`ui/`)

- `shell.rs`: the screen every mode shares: the mode rail, the left and right panels, the
  timeline's states, the floating bar over the view.
- `viewport.rs`: the 3D view. `timeline.rs`, `curves.rs`: the timeline and its curves.
- `inspector.rs`: the right panel and its tabs; `anim.rs`, `animtools.rs`, `layers_ui.rs`,
  `modifiers_ui.rs`, `hands_ui.rs`, `poselib_ui.rs`: what those tabs show.
- `phystune_ui.rs`, `physpick_ui.rs`, `physfeel_ui.rs`, `physcoll_ui.rs`, `phystest_ui.rs`: the
  Physics tool.
- `meshpick_ui.rs`: clicking the model's surface to pick a bone.
- `outliner.rs`: the scene list. `nodes.rs`, `fxstack.rs`, `lights.rs`, `materials.rs`,
  `projgraph.rs`: Look and the node graph. `color.rs`: Color.
  `render_ws.rs`: Render, the Quality popover and the Shadow quality box.
  `resources.rs`: the resource bar and the "This computer" window.
- `home.rs`, `welcome.rs`: Home (the project library) and the questions before actions. `prefs_ui.rs`: Preferences.
- `theme.rs`, `icons.rs`: colours, fonts, buttons and icons. `credits.rs`, `links.rs`,
  `videohelp.rs`: credits, links and the ffmpeg set-up help.

## Reporting a bug

Open an issue with:

1. What you did, step by step, so someone else can make it happen again.
2. What you expected, and what happened instead (a screenshot or screen recording helps).
3. Your computer: operating system and version (for example Windows 11 23H2 or Ubuntu 24.04),
   graphics card, and the Hanabi Studio version (shown on the welcome screen, or the release name).
4. If a file is involved: say which model, dance or song (with a link to where it can be
   downloaded) instead of attaching it, unless it is your own work.

For security problems, follow `SECURITY.md` instead of opening a public issue.
