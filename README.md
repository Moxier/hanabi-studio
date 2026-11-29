# Hanabi Studio

An original, MIT-licensed 3D dance-animation studio written in Rust, with a workflow
familiar to people who animate characters with PMX/PMD models and VMD motions.
It is **not** MMD and contains no code, data or artwork from MMD or from any
third-party effect pack. The file formats are implemented from their published layouts.

## Workspaces

| Workspace | What it does |
|-----------|--------------|
| **Animation** | Separate Load Model / Motion / Audio buttons (plus accessory and pose), a render-area guide or render-area-only view matching the output size, pose bones with the rotate/move gizmo, register keys, dope-sheet timeline with a scroll bar and playhead follow, curve editor, morph sliders, IK, physics, camera & light keys, quick tools (mirror pose, copy/paste pose, paste mirrored, key all, smooth keys, generate idle/wave/nod/beat-bounce motion). |
| **Effects** | Four sections. **Lights**: lighting style (classic / polished / bright anime / realistic Ray Lighting), sky, the main sun, and placed point lights, spotlights and directional lights (drag their icons in the view), with light rigs you can save. **Materials**: each model part gets a type (cloth, skin, hair, metal, glass…), your own normal, height, metallic and roughness maps, special kinds (glass, water with ripples, wet + rain, fur, grass, glow), and a *luminous* switch that turns a part into a light source; open any material in a node editor (textures, colours, noise, fresnel, maths) to build your own; save materials as presets for every project. **Stage**: particles, light beams, water surface, mirror floor. **Camera & Screen**: an ordered list of screen effects including lens depth of field (focus on a model's bone, the camera target, a fixed or picked distance; lens from the camera's field of view; sharp zone; focus pull that snaps at cuts; f-stop, hexagon/octagon bokeh; a Show focus check view), bloom, reflections, auto exposure, motion blur and more, with presets you can save. A full node graph is still available under “Node graph (advanced)”. MME effect files are intentionally not supported. |
| **Color** | Lift / gamma / gain wheels, exposure, contrast, highlights, shadows, temperature, tint, saturation, vibrance, film looks, presets, before/after split and a live RGB histogram. |
| **Render** | Offline GPU rendering to MP4 (H.264), WebM (VP9), MOV (ProRes) via ffmpeg, or PNG sequences; any size up to 8K; physics stepped once per frame so renders match playback; song muxed in. |

## Motion tools

* **Modifiers** (Animation → Pose tab, and the Camera panel → Modifiers): live changes stacked on top of the keys, which stay as they are. Turn one off, or hold **Compare**, to see the original; a grey ghost shows it while the panel is open. They run after the curves and before IK and physics (so smoothed arms still swing the hair), skip bones moved by physics and bones inside IK chains, never touch expressions, and are saved in the project.
  * **Smooth**: *Spring* eases into poses and overshoots a little at the ends of moves (Smoothness, Bounce, Settle); *Remove jitter* averages nearby frames. Worked out once per frame, so scrubbing matches playback.
  * **Noise**: seeded smooth wobble (move, turn, speed, detail, seed, X/Y/Z), the same on every playback and render. Presets: Handheld, Walking cam, Earthquake, Drone float (camera); Idle breathing, Nervous, Wind sway (bones).
* **Bake modifiers to keys** and **Reduce keys** (Tools tab, and the Camera panel): fits a few MMD-style keys with curves within a tolerance (default 0.05 units / 0.3°) instead of a key on every frame; camera cuts stay cuts. Exporting a VMD while modifiers are on asks whether to bake them into the file (only the file changes).

* **Motion layers** (Layers panel at the top of the timeline): stack a base dance, hand fixes and tweaks instead of mixing them in one set of keys. Override layers replace the motion below on the bones they key, Additive layers add offsets; weight, mute, solo, lock and drag to reorder. Edits go to the active layer (the inspector shows the final pose). Move or copy keys between layers, Merge down, Flatten all, and Split selected bones (e.g. the fingers) into a new layer. Loading a dance onto a model that already moves can add it as a layer; a VMD export bakes all layers into a few keys.
* **Hands** tab: Fist, per-finger Curl and Spread, the thumb's Across palm, hand shapes (Relaxed, Open, Fist, Point, Peace, Thumbs up, OK, Grip, Rock), Mirror to other hand.
* **In-between** (Tools tab, or hold B and drag in the view): the selected bones between their previous and next keys, with overshoot and anticipation.
* **Pose library** (Tools tab): save the selected bones, the whole body, a hand or the face with a picture; click to apply, Alt+click mirrored, with a blend amount.

## Roadmap

* Keyable layer weight (fade a layer in and out over time).
* "Fit to model": arm rotation rate, leg length offset, camera height fit, virtual semi-standard bones.
* Feet staying on the floor (grounding), and merging multi-stage bones into layers.
* Importing video-mocap VMDs with an automatic Smooth + Reduce.

## Files

* Opens: `.pmx` (2.0/2.1), `.pmd`, `.x` (text DirectX accessories), `.vmd` (bone, morph, camera, light, shadow, visibility/IK keys), `.vpd` poses, `.wav` audio, `.hproj` projects, `.hmo` motions.
* Real-world downloads: textures are found even when letter case differs, paths are Windows-style or absolute, files were moved into sub-folders, or an unzip tool garbled Japanese/Chinese file names. Motions saved on Chinese PCs (GBK names) and bone/morph names cut to 15 bytes by VMD are matched to the model. Broken numbers in models are repaired on load.
* Projects (`.hproj`, version 2) store keyframes in a compact binary block: a 191,000-key captured dance went from 180 MB to 12 MB and opens in 0.02 s. Older projects still open. Saving keeps the previous file as `.bak`; projects with unsaved changes are backed up every three minutes (File → Open last autosave).
* Help → Credits of loaded files shows the readme / terms-of-use files found next to every model, stage, motion and song, and copies a credits list for a video description.
* Saves: motions as **`.vmd`** (MMD-compatible) or **`.hmo`** (this app's readable JSON), camera/light motion as `.vmd`, poses as `.vpd`, whole projects as `.hproj`.
* Project-save formats of other programs (`.pmm` etc.) are not read.

## AI control (MCP)

While running, the studio serves the Model Context Protocol on `http://127.0.0.1:7860/mcp`.
To let an AI client launch and drive it, add:

```json
{ "mcpServers": { "hanabi-studio": { "command": "/path/to/hanabi-studio", "args": ["--mcp-stdio"] } } }
```

With Claude Code, run once: `claude mcp add hanabi-studio -- /path/to/hanabi-studio --mcp-stdio`
(or `claude mcp add --transport http hanabi-studio http://127.0.0.1:7860/mcp` for an app that's already open).
Help → AI connection shows these with the real path and a Copy button.

The 62 tools cover what the app can do:

* **Project & app:** `get_status`, `get_scene`, `set_workspace`, `new_project`, `load_file`, `save_project`, `get_credits`, `undo` / `redo`, `undo_history`.
* **Scene:** `list_objects`, `select_model`, `set_object` (visibility, rename, physics, outline, group, prop placement and attachment), `duplicate_object`, `delete_object`, `object_group`.
* **Song & timeline:** `set_audio` (volume, mute, start frame, play WAV with frame), `set_timeline` (range, fps, loop, beat grid, snapping), `markers`, `set_frame`, `playback` (play / pause / stop, preview speed), `view_aids` (onion skin, motion path, timeline Curves mode).
* **Animation:** `list_bones`, `list_morphs`, `pose_bone`, `set_morph`, `select_bones`, `key_bones`, `reset_bones`, `transform_bones` (multiply / offset pose or keys), `retime` (insert / delete frames, stretch, reverse), `pose_tools` (mirror, copy, paste, smooth, auto-key), `delete_keys`, `set_camera`, `set_light`, `key_camera_light`, `save_motion`, `generate_motion`.
* **Physics:** `get_physics`, `set_physics` (gravity, time step, sub-steps, damping and spring multipliers, wind, stability), `list_rigid_bodies`, `list_joints`, `edit_rigid_body`, `edit_joint` (stability-checked, saved per model), `revert_physics`, `physics_undo` / `physics_redo`, `reset_physics`.
* **Look:** effect presets and nodes, `set_material`, `set_material_type`, `add_light`, `set_color_grade` (wheels, looks, `.cube` LUTs).
* **Render:** `get_render_settings`, `set_render_settings`, `render_image`, `render_video`, `cancel_render`.

Actions that delete things need `confirm=true`. The server only listens on this computer and refuses requests from web pages; see `SECURITY.md`. Start with `--mcp-port 0` to turn it off. `--quit-after <seconds>` closes the app by itself, for automated tests.

## Build

```
cargo build --release
./target/release/hanabi-studio [files…]
```

Options: `--mcp-stdio`, `--mcp-port N` (0 = off), `--workspace animation|effects|color|render`,
`--preset "Water Stage"`, `--empty`, `--screenshot out.png`, `--window 1280x800`, `--test-input "60 click 990 98; 90 key ctrl+z"`, `--frame N`, `--show credits|video-help|physics|mcp`,
`--selftest <folder>`, `--resave old.hproj new.hproj`.

Builds for Linux and Windows are made by `.github/workflows/build.yml` when the project is pushed to GitHub (tags like `v0.2.0` become releases).

Requirements: OpenGL 3.3, Linux or Windows 10/11. Songs play through the app's own player (ALSA on Linux, the Windows sound service on Windows).
Optional: `ffmpeg` for MP4/WebM/MOV export. It is not bundled (it has its own licence); Help → Set up video export walks through installing it (winget on Windows, the package manager on Linux) and finds it on the PATH, next to the app, or wherever the person points.

Testing against community files: `hanabi-studio --selftest <folder>` loads every model, stage, motion and song under a folder, checks textures, saves every VMD and reads it back, plays real dances on every dancer with physics (looking for broken numbers and torn chains), and times five dancers on the largest stage together. `--frame N` plays to frame N before a `--screenshot`, and `--show credits|video-help` opens a window for pictures.

## Running the tests

```
cargo test --release
```

- The first run builds everything and takes several minutes. After that, a run takes about
  20 seconds (mostly building); the tests themselves finish in under a second.
- No graphics card or window is needed, and no files outside the repository: the tests make
  their own small models, dances and poses.
- What they check: saving and opening projects (`src/project.rs`), and reading model, dance and
  pose files (`src/formats/pmx.rs`, `pmd.rs`, `vmd.rs`, `vpd.rs`), plus the motion, layer,
  physics-part and other helpers.
- A test marked `ignored` with a reason starting `bug:` has found a known problem that isn't
  fixed yet. `cargo test --release -- --ignored` runs them (one of them closes the test program
  on purpose; see its reason).

If a test fails:

1. Read its name and the comment above it ("If this fails, …"): it says what broke for people.
2. Run only that test to see the details: `cargo test --release <part of its name>`.
3. If your change caused it, fix the change. If the test itself is out of date (the behaviour
   was changed on purpose), update the test in the same pull request and say why.
4. Never delete a failing test to make the build pass.

For checks on real community files (models, stages, dances, songs on your computer), use
`hanabi-studio --selftest <folder>` (see Build above). It is separate from `cargo test`, because
those files can't be put in the repository.

## Shortcuts

Space play/pause · ←/→ frame · ↑/↓ next/previous key · Enter register key · R/T rotate/move ·
K auto-key · Ctrl+C/V copy/paste · Ctrl+Shift+V paste mirrored · Del delete keys ·
Ctrl+Z/Y undo/redo · F1–F4 workspaces · right-drag orbit · middle-drag pan · wheel zoom.

## Third-party libraries

Built with open-source crates under MIT, Apache-2.0, Zlib, ISC and BSD licences, including egui/eframe,
glow, glam, rapier3d (physics), image, encoding_rs, serde/serde_json, rfd, rayon and libloading.
The full list with versions and licences is in `THIRD-PARTY.md`.
See `cargo tree` / each crate for its licence text. Toon ramps and the demo mannequin are
generated in code.
