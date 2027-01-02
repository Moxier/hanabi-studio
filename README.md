<div align="center">

# 🎆 Hanabi Studio

**A free 3D dance-animation studio for PMX / PMD characters and VMD dances.**

Pose, key, add physics, light, grade and render your dance videos in one app.

![Status: alpha](https://img.shields.io/badge/status-alpha-orange)
![Version 0.2.0](https://img.shields.io/badge/version-0.2.0-blue)
![Platforms: Linux | Windows 10/11](https://img.shields.io/badge/platforms-Linux%20%7C%20Windows%2010%2F11-lightgrey)
![License: MIT](https://img.shields.io/badge/license-MIT-green)
![Made with Rust](https://img.shields.io/badge/made%20with-Rust-b7410e)

</div>

> [!CAUTION]
> **Hanabi Studio is alpha software.** It is still being built and tested, so expect bugs,
> missing pieces and changes between versions (including to the project file format).
>
> - **Save often and keep backups** of your projects. The app keeps a `.bak` of the previous
>   save and an autosave every few minutes, but don't rely on them alone.
> - **Don't use it for work with a deadline yet.**
> - Found a problem? Please [report it](#-help-and-contributing). It really helps.

![Hanabi Studio: Animate with the built-in demo character](docs/screenshot.png)

Hanabi Studio is original, MIT-licensed software written in Rust, with a workflow familiar to
people who animate MMD-style characters. It is **not** MMD and contains no code, data or artwork
from MMD or from any third-party effect pack. The file formats are implemented from their
published layouts.

## Contents

- [Highlights](#-highlights)
- [Getting started](#-getting-started)
- [Modes](#-modes)
- [Animation tools](#-animation-tools)
- [Physics](#-physics)
- [Files it opens and saves](#-files-it-opens-and-saves)
- [AI control (MCP)](#-ai-control-mcp)
- [Keyboard shortcuts](#-keyboard-shortcuts)
- [Building from source](#-building-from-source)
- [Running the tests](#-running-the-tests)
- [Help and contributing](#-help-and-contributing)
- [License and credits](#-license-and-credits)

## ✨ Highlights

- 💃 **Animate**: load a model and a dance, pose bones with a gizmo or by clicking the model's
  surface, key them, and edit timing on a dope sheet or in curves.
- 🧱 **Motion layers**: a base dance, hand fixes and tweaks in separate layers, mixed live.
- 🌀 **Live modifiers**: smooth jittery motion or add camera shake without touching your keys.
- 💇 **Physics you can tune**: click the hair or skirt in the view and change how it feels.
- 💡 **Look**: lights, materials, screen effects, depth of field and colour grading.
- 🎬 **Render**: MP4, WebM, MOV or PNG sequences up to 8K, with the song.
- 🤖 **AI control**: drive the whole studio from an AI assistant over MCP.

## 🚀 Getting started

1. **Download** the zip for your system from the
   [Releases page](https://github.com/Moxier/hanabi-studio/releases) (or the latest build
   under the repository's *Actions* tab) and unzip it anywhere.
2. **Run** `hanabi-studio` (Linux) or `hanabi-studio.exe` (Windows).
3. **Drop** a `.pmx` / `.pmd` model, a `.vmd` dance and a `.wav` song onto the window, or open
   `samples/demo-dance.hproj` to see the built-in demo.
4. Optional: for video export, install **ffmpeg**. Help → *Set up video export* walks you
   through it.

**Requirements:** a graphics card with OpenGL 3.3, and Linux or Windows 10/11.

## 🧩 Modes

The rail on the left switches between them (F1–F4); the left panel, the view and the timeline
stay in the same place in every mode.

| Mode | What you do there |
|------|-------------------|
| **Home** | Start a project (empty, from a model, or the sample), open recent ones, help and support links. The open project stays open while you look. |
| **Animate** | Load models, dances, songs, props and poses. Pose bones, register keys, edit the timeline and curves, expressions, IK, physics, camera and light keys. |
| **Look** | **Materials** (lighting styles and sky on top; cloth, skin, hair, metal, glass, water, glow…, your own texture maps, a node editor) · **Stage** (particles, light beams, water, mirror floor) · **Camera & Screen** (depth of field, bloom, reflections, auto exposure, motion blur…). |
| **Color** | Lift / gamma / gain wheels, exposure, contrast, temperature, saturation, film looks, `.cube` LUTs, before/after split and a live histogram. |
| **Render** | The output preview (the picture on the camera keys) or a free view, and the Render button in the top bar from any mode. Offline GPU render to MP4 (H.264), WebM (VP9), MOV (ProRes) or PNG sequences, any size up to 8K, physics stepped per frame so renders match playback, song included. |

MME effect files are intentionally not supported.

## 🕺 Animation tools

**In the right panel (one tab each)**

| Tab | What's in it |
|-----|--------------|
| **Pose** | The bone's values and curve, plus Key selected, Key all bones, Reset, Mirror, Copy and Paste pose. |
| **Layers** | Override and Additive layers with weight, mute, solo and lock; merge down, flatten, split bones into a new layer. |
| **Modifiers** | **Smooth** (spring or remove jitter) and **Noise** (handheld, walking cam, breathing…). Turn one off, or hold *Compare*, to see your original keys. |
| **Hands** | Fist, per-finger curl and spread, ready-made hand shapes, mirror to the other hand. |
| **Pose library** | Save poses with a picture; click to apply, Alt+click mirrored, with a blend amount. |
| **Expressions** | Morph sliders with keys. |
| **Tools** | Timing (insert / delete frames, stretch, reverse), multiply & offset, in-between, bake modifiers to keys, reduce dense keys. |
| **Physics** | See [Physics](#-physics). |

**In the view and timeline**

- Select bones by their dots, by clicking the model's surface, or both (**Q** switches).
  Alt+click picks the parent bone.
- **In-between**: hold **B** and drag left or right.
- **View panel** (bottom right of the view, like MMD's): front, back, top, left, right, bottom,
  the animation camera, track, and follow the model or a bone. Vertical orbit is free like MMD
  (Preferences can limit it, game-style).
- Onion skin, motion path, beat grid, markers and a Curves mode in the timeline.
- Loading a dance onto a model that already moves can add it as a new layer. Exporting a VMD
  bakes layers and modifiers into a few clean keys.

## 💇 Physics

Open **Physics…** in the toolbar: the tool docks in the right panel so the view stays clear.

- **Click hair, skirt or ribbons in the view** to pick them. Alt+click takes the whole chain.
- Parts are grouped into **chains with friendly names** ("Hair L", "Skirt"), with the original
  Japanese names alongside. Search works with both.
- **Feel sliders** for a whole chain: Stiffness, Bounce, Weight and Drag, strongest at the root
  or the tip, plus ready-made feels (Soft hair, Heavy skirt…). 0 is always the model's own value.
- **Collisions by name** ("collides with Body, Hair…") and a one-click **Fix clipping**.
- **Shake test** and **Loop 2 s** to see changes without scrubbing the dance.
- Changes are saved with your project; the model file is never changed.

**What's new in physics (December 2026):** the engine is now Rapier 0.36, tuned with a warm start
of 0.5 and 2 stabilization passes, so capes and skirts settle much more calmly. Joints that may
slide less than 0.05 units count as locked. **Locked joints** (Physics → Global → Simulation)
choose how parts locked on every axis (skirt and hair chains built as rigid links) move:
**Flexible (MMD-like)**, the default, keeps them as soft joints so skirts bend instead of buzzing
and tails swing and settle; **Rigid (classic)** joins them into one solid piece (the older
behaviour, faster). Very fast moves can stretch a Flexible chain a little, as they can in MMD.
Projects saved with the old rigid values switch to Flexible once when opened.

## 📁 Files it opens and saves

| | Formats |
|---|---|
| **Opens** | `.pmx` (2.0 / 2.1), `.pmd`, `.x` (text props and stages), `.vmd` (bone, morph, camera, light, shadow, IK keys), `.vpd` poses, `.wav` songs, `.hproj` projects, `.hmo` motions |
| **Saves** | `.hproj` projects, `.vmd` motions and camera (MMD-compatible), `.hmo` motions, `.vpd` poses |
| **Doesn't read** | Project files of other programs (`.pmm` etc.) |

Made for real-world downloads:

- Textures are found even when letter case differs, paths are Windows-style or absolute, files
  moved into sub-folders, or an unzip tool garbled Japanese or Chinese file names.
- Damaged models open with a warning ⚠ instead of crashing: broken links are repaired
  automatically, and the ⚠ next to the model's name says what was fixed.
- Help → *Credits of loaded files* collects the readme and terms-of-use files of everything you
  loaded, ready to copy into a video description.
- Saving keeps the previous file as `.bak`, and projects with unsaved changes are backed up every
  three minutes (File → *Open last autosave*).

## 🤖 AI control (MCP)

While running, the studio serves the Model Context Protocol on `http://127.0.0.1:7860/mcp`, with
63 tools covering the whole app: scene, timeline, posing and keys, view, physics, look, colour
and rendering. Help → *AI connection* shows the setup with the real path and a Copy button.

<details>
<summary>Setup and tool list</summary>

Let an AI client start and drive the studio:

```json
{ "mcpServers": { "hanabi-studio": { "command": "/path/to/hanabi-studio", "args": ["--mcp-stdio"] } } }
```

With Claude Code, run once:

```
claude mcp add hanabi-studio -- /path/to/hanabi-studio --mcp-stdio
```

or, for an app that's already open: `claude mcp add --transport http hanabi-studio http://127.0.0.1:7860/mcp`

- **Project & app:** `get_status`, `get_scene`, `set_workspace`, `new_project`, `load_file`, `save_project`, `get_credits`, `undo` / `redo`, `undo_history`.
- **Scene:** `list_objects`, `select_model`, `set_object`, `duplicate_object`, `delete_object`, `object_group`.
- **Song & timeline:** `set_audio`, `set_timeline`, `markers`, `set_frame`, `playback`, `view_aids`.
- **Animation:** `list_bones`, `list_morphs`, `pose_bone`, `set_morph`, `select_bones`, `key_bones`, `reset_bones`, `transform_bones`, `retime`, `pose_tools`, `delete_keys`, `set_camera`, `set_light`, `key_camera_light`, `save_motion`, `generate_motion`.
- **Physics:** `get_physics`, `set_physics`, `list_rigid_bodies`, `list_joints`, `edit_rigid_body`, `edit_joint`, `revert_physics`, `physics_undo` / `physics_redo`, `reset_physics`.
- **View:** `set_view` (front, back, top, bottom, left, right, camera; track; follow model or bone).
- **Look:** effect presets and nodes, `set_material`, `set_material_type`, `add_light`, `set_color_grade`.
- **Render:** `get_render_settings`, `set_render_settings`, `render_image`, `render_video`, `cancel_render`.

Actions that delete things need `confirm=true`. The server only listens on this computer and
refuses requests from web pages (see `SECURITY.md`). Start with `--mcp-port 0` to turn it off.

</details>

## 🔑 Keyboard shortcuts

| Keys | Action |
|------|--------|
| **Space** | Play / pause |
| **← / →** | Previous / next frame |
| **↑ / ↓** | Next / previous key |
| **Enter** | Register a key |
| **R / T** | Rotate / move gizmo |
| **1 / 2 / 3** | View from the front / back / top |
| **4 / 5 / 6** | View from the model's left / right side / from below |
| **0** | View from the animation camera |
| **Q** | Select by bones / mesh / both |
| **K** | Auto key on / off |
| **Ctrl+C / Ctrl+V** | Copy / paste keys or pose (**Ctrl+Shift+V**: mirrored) |
| **Delete** | Delete selected keys |
| **Ctrl+Z / Ctrl+Y** | Undo / redo (Ctrl+H: history) |
| **C** | Track: the view follows the camera keys while a model is selected |
| **Alt+P** | Reset physics to the animation pose |
| **F1–F4** | Animation / Effects / Color / Render |
| **Right drag · Middle drag · Wheel** | Orbit · pan · zoom |

Help → *Shortcuts & tips* in the app has the full list.

## 🔧 Building from source

You need [Rust](https://rustup.rs) (stable). On Linux, also the usual desktop development
packages (OpenGL, GTK 3 and xkbcommon headers).

```
cargo build --release
./target/release/hanabi-studio [files…]
```

Builds for Linux and Windows are made by `.github/workflows/build.yml` on every push; tags like
`v0.2.0` become releases.

<details>
<summary>Command-line options</summary>

| Option | What it does |
|--------|--------------|
| `--workspace animate\|look\|color\|render\|graph` | Start in a mode (the old names animation and effects work too) |
| `--preset "Water Stage"` | Start with an effect preset |
| `--empty` | Start without the demo character |
| `--mcp-stdio`, `--mcp-port N` | AI connection (port 0 = off) |
| `--resave old.hproj new.hproj` | Re-save a project in the current format |
| `--selftest <folder>` | Check every model, stage, dance and song in a folder (see below) |
| `--screenshot out.png`, `--window 1280x800`, `--frame N`, `--show …`, `--test-input "…"`, `--quit-after <seconds>` | Pictures and automated tests |

</details>

## 🧪 Running the tests

```
cargo test --release
```

- The first run builds everything and takes several minutes. After that, a run takes about
  20 seconds (mostly building); the tests themselves finish in under a second.
- No graphics card or window is needed, and no files outside the repository: the tests make
  their own small models, dances and poses.
- They check saving and opening projects, reading model, dance and pose files (including
  damaged ones), and the motion, layer and physics helpers.
- A test marked `ignored` with a reason starting `bug:` has found a known problem that isn't
  fixed yet (`cargo test --release -- --ignored` runs them).

**If a test fails:**

1. Read its name and the comment above it ("If this fails, …"): it says what broke for people.
2. Run only that test for the details: `cargo test --release <part of its name>`.
3. If your change caused it, fix the change. If the behaviour was changed on purpose, update
   the test in the same pull request and say why.
4. Never delete a failing test to make the build pass.

To check real community files on your computer (they can't go in the repository), use
`hanabi-studio --selftest <folder>`: it loads every model, stage, motion and song, plays dances
with physics, saves and re-reads motions, and prints `ok` / `WARN` / `FAIL` per file.

## 🤝 Help and contributing

- **Found a bug?** Open an [issue](https://github.com/Moxier/hanabi-studio/issues) with the
  steps to make it happen, what you expected, your system (OS, graphics card) and the app
  version (on Home). Please link to models or dances rather than attaching other
  people's files.
- **Security problems:** see [`SECURITY.md`](SECURITY.md) instead of opening a public issue.
- **Want to help with the code?** See [`CONTRIBUTING.md`](CONTRIBUTING.md): how to build and
  test, and where things are.

## 📜 License and credits

Hanabi Studio is released under the [MIT License](LICENSE).

It is built with open-source crates under MIT, Apache-2.0, Zlib, ISC and BSD licences,
including egui/eframe, glow, glam, rapier3d (physics), image, encoding_rs, serde/serde_json, rfd,
rayon and libloading. The full list with versions and licences is in
[`THIRD-PARTY.md`](THIRD-PARTY.md). Toon ramps, icons and the demo mannequin are made in code
for this project.

ffmpeg is not included; it has its own licence and is installed separately.
