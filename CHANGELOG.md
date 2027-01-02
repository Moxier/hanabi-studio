# Changelog

All notable changes to Hanabi Studio. Newest first.

## [Unreleased]
### Added
- Lighting (Effects → Stage → Lighting): Ray Lighting's Sun mode (Manual / By sun height, with Haze), Shadow strength and colour (models and the floor), Sky light in shade, Sky diffuse and Sky reflection; Ambient Occlusion's "AO affects: Sky light only" (direct sun and extra lights keep their brightness), Distance fade and Max darkness; extra lights' own shadow map size and filter, with the graphics memory they take; Motion Blur up to 128 samples (Ultra and Custom). Old projects keep their picture.
- View quality "Same as Render" (Quality menu: Low / Medium / High / Same as Render): the view draws the render's own picture (its size, level, samples, effects, Motion Blur from the previous video frame, Auto Exposure as a still). In "Show render area", effects are worked out for the marked area. A view that was on Ultra opens as Same as Render. The Render page always shows it ("What the render will write"), with Fit / 100 % buttons, and says when the video will use the camera keys instead of the turned view.
- Clicking the same spot in the view again selects the next bone underneath (bones in the timeline first, then nearest); the hover label shows "左腕 · 1/3".
- Bones in none of the model's display groups get an "Other bones" group in the timeline; in the view they are smaller and dimmer, and View → "Bones not in the timeline" hides them unless selected or keyed.
- "Copy whole pose" in the Pose tab.
- Auto key also keys the camera (while it is selected and already has keys), the light and props (once they have keys), when the drag or zoom ends; turning Auto key on or off says so in the status bar.
- Lights are scene objects: add them or load a light rig from the Scene list, move them with the gizmo, attach them to a bone (a hand, the head), and give each one its own shadows.
- Keyframes for every effect and light setting (◆ buttons; Linear, Ease or Step), with Effects and Lights lanes on the timeline and their curves in the Curves view.
- Per-material looks: realistic skin on a toon model, your own toon ramps, outlines per part, flat or head-following face shading, sphere maps / matcaps, hair shadow on the face, eyes showing through hair, and a one-click Game toon setup.
- Picture effects can be limited to some models, or to everything except them ("Apply to").
- Particles can come from a bone.
- Picture quality levels Low / Medium / High / Ultra, one for the view and one for renders, with a Quality button in the top bar; heavy effects have their own Quality settings; Custom values have no ceiling.
- The view refines a still picture over time (smooth shadows, ambient occlusion, depth of field and edges) and stays quick while you work; renders use the same quality.
- A resource bar (CPU, GPU, RAM, graphics memory) in the status bar, a speed label on every effect, and a gentle note only when the computer really can't keep up.
- Materials page: point at a part in the list or on the model to see which is which, search and group parts by kind, choose several parts, and hide a part in the view, or everywhere including renders.
- "Casts shadows" for each object and each part (sky domes, roofs, hair that shouldn't throw a shadow).
- Video renders show the sample of the current frame and the time left from the first frame on.
- Timeline → Show → Expressions (on by default): the selected model's expression tracks, grouped Eyebrows / Eyes / Mouth / Other like the Expressions tab; opening the tab or picking an expression scrolls to them.
- A warning when two expressions of a model share a name (their keys are shared).
- Animation page: a "Model" tab (first in the right panel) with the model's file, counts, animation (Load motion…) and settings; the panel's top line is just the name and how many bones are selected.
- A folded group, the folded Scene list and a folded bone group still show what's selected inside, so it stays visible and clickable.
- Move / rotate gizmo: size S / M / L in Preferences (− / = in the view), free rotate by dragging inside the rings, plane squares and a centre dot for moving, and the change shown by the cursor while dragging.
### Changed
- A layer's weight moves in steps of 10 % (10 to 100 %), however it is set; switching a layer off is Mute's job. Projects with another weight open and play as saved.
- New interface fonts: Inter for text and JetBrains Mono for numbers (Japanese and Chinese names still come from the computer's fonts, in both weights). Text is a little smaller, buttons and dropdowns are 26 px high, and everything that is on or selected has one look: a soft pink fill with white text.
- Names on screen, in the help and in the AI tools follow the new modes: Animate, Look, Color, Render, the node graph and Home (the Preferences start screen "Welcome screen" is now "Home"); `--workspace` also takes animate and look; the README's screenshot and mode table are new.
- Render from anywhere: the top bar's Render goes to Render on the output preview and starts the render as it is set up (so does "Render animation"). When the file is already there it asks first: Replace, Keep both (writes "dance 2.mp4", which becomes the output path; PNG frames get "frames 2") or Cancel. While a video or picture renders the button shows the percentage, the timeline is dimmed, and only F1–F5, Ctrl+S and Ctrl+, work (Space, the arrows and Delete no longer act on the scene behind the render). Nothing replaces the project during a render: New, Open, a recent project, Start from a model, the sample, a dropped file and the AI tools say "Wait for the render or cancel it first".
- A floating bar over the view in Animate and Look (the bar above the view is gone): Rotate, Move, Local axes · Select by bones / mesh / both · Display (effects, bones, floor & grid, physics shapes, render area), Physics, Onion skin, Motion path · Render area, Animation camera, Follow (with Reset view). In a narrow view the last groups go into ⋯. Outside Animate the posing buttons are dimmed. Render has its own bar: Output preview, Free view, Fit, 100 %. The render area is one thin line with room around it (nothing dimmed), "Output 1920×1080" sits under its corner, and notes over the view start under the bar. View menu: Render area, Node graph (F5) and Reset view.
- The timeline has three states, remembered for each mode: Full, Short (the camera and keyed effect and light settings only; Look and Render start here) and Folded (one line with Play, the frame and a small ruler; Color starts here). The left panel's shown or hidden state is remembered too. Delete, Ctrl+V, Ctrl+Shift+V, Alt+S and M work in Look, Color and Render after a click in the timeline; F (right panel full height) works in Look; C, 1–6 and 0 work in Render only in Free view.
- One layout for every mode: the left panel (Scene, Look, Color or Render) has one width everywhere and can be hidden with its header button or a click on the lit mode, and while it is hidden the same button at the view's top left brings it back; the right panel has text tabs (Model is now the last one); the timeline runs under both panels in every mode; Color's wheels and Look's material nodes sit between the view and the timeline. Changing mode no longer moves the view.
- A mode rail on the left (Home, Animate, Look, Color, Render, Settings) and a new top bar: project name with an unsaved dot, undo and redo, fps, Quality and a Render button. Home is a mode like the others: going there keeps the project open and asks nothing; New, Open, Start from a model, the sample and other recent projects ask first when there is unsaved work, and keys that change the scene do nothing while Home is showing. F5 opens the node graph; its "Back to Look" button, or F5 again, goes back.
- The view stays where you put it in every page, not only on the Animation page: going to Effects, Color or Render and back never moves it. Render shows **Output preview** (the picture the video will write, on the camera keys) or **Free view** (the normal view); turning the output preview with the mouse switches to Free view, and the camera keys stay as they are. Saving or autosaving while the output preview shows keeps the free view in the file. Bones and lights no longer light up through anything lying over the view.
- Physics is a choice (Stage panel, the Physics tool and View menu): Always (as before, also while paused), While playing (only while playing or moving the playhead; paused, hair and cloth keep their shape and move with the body when you pose it, so the view settles and the app stays quick) or Off. Old projects open as before (on = Always). Videos are the same in Always and While playing.
- The view at "Same as Render" draws one picture per update while you orbit, drag or play, and adds its samples only once the picture is still: holding a button on the interface no longer draws anything, and the view no longer slows down to 30 fps while you work.
- The view notices every change by its value (sliders, expressions, the before/after split, preferences, undo and redo, AI commands, files that finish loading), not by clicks, and treats physics movement under a quarter pixel as still.
- Shadows are sharp where the camera looks (the shadow area follows the view), and every extra light can throw shadows, not only the first four.
- Pictures from the Save image button, the AI connection and the pose library no longer freeze the app; they render in the background with a Cancel button.
- The app stays responsive during long 4K renders.
- An MME effect file (.x) now says it isn't supported and suggests a built-in effect instead of loading silently.
- Compare in the Modifiers tab is a click on / click off switch that only affects that model (or the camera); it turns off when you leave the tab, and the status bar says when it's on.
- The animation frame rate moved from the timeline to the Render page; Auto key moved next to the key-curve dropdown; the bar above the view has bigger 30 px buttons, a new order and a ⋯ menu when narrow.
- The gizmo is easier to hit: 10 px around each ring and arrow, the part under the mouse lights up, and the front of a ring wins over its back half (drawn dimmed).
### Fixed
- Camera motions that move through their target (Distance 0 or more) no longer turn the view round; the Distance slider goes up to +50.
- In close views, a model's shadow on the floor is no longer cut off in a straight line.
- Deleting camera keys together with keys of a locked layer can be undone again (the camera keys were gone for good).
- Keys dragged onto other keys still replace them, but the status bar now says how many ("(10 key(s) there were replaced)").
- After Undo, or in a project just opened or started, keys nobody picked are no longer selected (Delete removed them): Undo and Redo bring back the keys that were selected, and New and Open start with none.
- Timing changes that move no key (Tools → Insert, Delete, Stretch, Reverse) no longer leave an empty undo step; the status bar says "No keys to move there".
- Mirror (Paste mirrored, Mirror pose, Add mirror side) no longer turns bones like "Upright" into "Upleft" or "Hair Long" into "Hair Rong"; Left / Right / L / R count only as a word of their own (arm_L, J_L_Arm, LeftHand).
- A far-away first beat (from an AI tool or a project file) no longer freezes the app for good.
- Two models tied to each other (or a model to itself) by an AI tool no longer both vanish: the tool is refused. A saved project with such a loop opens with one side let go, and the opening message names it.
- A key on a muted layer, or one under 10 %, is no longer stored with a wildly wrong pose ("Registered", then the pose snapped back): it is refused and the status bar says why ("Not keyed: layer “L2” is muted"); the pose stays on screen. The same for a turn a weak layer can't hold (at 40 % a layer turns a bone by 72° at most), which came out the other way round.
- Camera and light keys can be copied and pasted with no model selected.
- Clicking another model no longer keeps the old model's selected keys (Delete removed them from the new one) or picks another bone by its number: the same bone and expression stay selected by name, when the new model has them.
- Insert, Delete, Stretch and Reverse frames with a locked active layer: they now stop and say the layer is locked, instead of moving the other layers and leaving this one behind (which Undo couldn't repair).
- Undo after generated motion (AI tool) also gives the play range back.
- AI tools check their frame numbers: a huge length for generated motion no longer hangs the app and fills the memory, deleting keys at frame −1 no longer deletes the key at 0, huge frame numbers no longer throw keys to frame 4 294 967 295, and with no model selected the tools say so instead of reporting an old success.
- Tools → Multiply (×0.5 and other factors) no longer turns some bones the long way round.
- Typing `nan`, `inf` or a huge number into a number box (Rotation, Position, the camera, a prop) no longer makes the model or the whole view vanish: the box keeps its value. AI tools with such numbers are refused, and a broken pose is never stored as a key.
- With Edge softness under 0.5, the model no longer throws dark spots on itself from its own facets (sleeves, cuffs, shoulders), from the sun and from extra lights. Small spots can remain at 0; 0.5 and above look the same as before.
- Water Surface seen from under the water (the camera lower than Level): the surface was drawn as if seen from above, so the model's top half went dark, white jagged copies of her arms showed at the waterline, and the water vanished at a high Level. From below it now shows the underwater side, and mirrors what is in the water at a low angle.
- MP4 export at an odd width or height (1921×1081, a custom size) no longer fails: the video is written one pixel bigger to an even size, and the Render page says the size that will be written.
- Light that went wrong when a setting was moved (Classic): with Sun strength 0 the sun's shadow stayed on the floor and in the model's sky light, and water still glittered; the sky's light on the model darkened as the sun went behind it; Light Beams showed black dashes at their ends; two-sided glass and water showed hard patches; the Gold material was grey on white cloth. What changes in saved projects: scenes with the sun at its default strength and in front stay the same; backlit scenes get brighter in the shade; floor shadows get lighter where the sun is weaker or the sky stronger than the defaults, and in the toon look where the main light is dimmer than its default. Gold picked from now on is golden; parts that already have it keep their saved values.
- Shadows from the sun and directional lights no longer change shape with Max reach (none at a small one when the camera aimed past the model, bright wedges on the legs at a large one): the shadow area fits the models that throw shadows. Edge softness is now a width on the model, so 1.0 is less soft than before.
- Shadows reach the surfaces right next to what throws them: the fringe on the face, an arm on the body, a skirt on the thigh, a foot on the floor (before, nothing closer than 3 to 14 cm threw a shadow, and the shadow started with a hard bright wedge). The same for extra lights' shadows.
- Exported MP4, WebM and ProRes videos keep the app's colours (they were converted with the old standard-definition matrix and untagged, so players shifted teal towards green and red towards orange, up to 16 of 255).
- The Quality button in the top bar opens its menu again when clicked (it did nothing on every page), and the dropdowns inside it (Shadow quality, Extra lights) can be used without the menu closing.
- Undo and Redo now cover every effect setting (sliders, typed values, colours, menus, switches), adding, removing, reordering and switching effects on or off, presets, the lighting style, the Shadow quality box, the Color page, material settings, and the Graph page (moving nodes, links, groups). One drag is one step, the Undo history names what changed ("Ray Lighting: Sun strength 3.00 → 6.30"), and undoing it never takes back a pose or key edit. AI tool calls get one step each.
- Saving the project or a pose while a video renders no longer damages the frame being drawn (jagged edges, lost Motion Blur); the thumbnail is made after the render, of the scene as it was.
- A render started less than a second after another no longer blurs its first frame with the old render's camera (Motion Blur), and a picture no longer keeps the old render's brightness (Auto Exposure).
- The view no longer stays on the old frame after the playhead moves on a slow graphics card. "Save current frame as image" now follows "Smooth edges". Two renders of the same frame with Ambient Occlusion are now identical.
- Videos follow the keys: a view turned by hand or a bone moved but not keyed is no longer shot on every frame (the edits and the playhead come back after the video, also after Cancel), and the Color page's before/after split is never saved into videos, pictures or thumbnails.
- Saving a motion as .hmo keeps every layer (keys, blend, weight, mute / solo / lock, mask, the active one) and every modifier, also for the camera; opening it brings them back, and onto a model that already moves the Load question offers Replace or Add as new layer. Older .hmo files open as before; a file from a newer version says so.
- A click on a bone dot under the move / rotate gizmo selects it (a drag still uses the gizmo); the hovered dot's ring and name show over the gizmo.
- Copy pose with bones selected copies only those, so Paste mirrored puts one arm's pose on the other arm instead of swapping the whole body; New project and opening a project empty the copied pose.
- After typing a number in the Pose tab, Enter says "press Enter to key it" when the bone isn't keyed yet.
- With the Expressions or Hands tab open, moving the playhead wrote keys by itself (Auto key on) or froze the face during playback (Auto key off). Sliders now change a value only when you move them. Already damaged projects: use an earlier save, or key reduction on the affected expressions and fingers.
- Auto key: paste, mirror, reset whole pose, Scene list → Reset pose and a library pose's expressions are keyed too (only what changed); a gizmo drag or a typed value is one undo step; re-keying a frame keeps its hand-made curve; deselecting a bone mid-drag no longer stops Auto key.
- With Auto key off, Ctrl+Z now takes back a pose, expression, camera, light or prop edit that isn't keyed (on the frame it was made).
- K with Ctrl, Alt or Shift no longer toggles Auto key.
- Opening a panel with a colour button no longer marks the project as unsaved.
- Reduce keys pressed after switching layers (or after editing keys) no longer writes another layer's motion over this one.
- Tools → Timing → Reverse keeps each move's easing (it played with the wrong easing before); Insert / Delete / Stretch / Reverse also move self-shadow keys and every unlocked layer (the status says how many).
- Dragging keys left past frame 0 stops the first key at 0 instead of merging keys.
- Every extra-light edit (add, duplicate, delete, load rig, any setting) is its own undo step, so Ctrl+Z no longer also takes back what was done before it.
- Shortcuts do nothing behind an open question (Enter in "Load motion" no longer keys the bone), and Enter, Delete, Alt+R, Alt+G, K and Ctrl+V edit animation only on the Animation page.
- Breakdown and layer weight drags are one undo step (grabbing the handle exactly made none).
- Clicking a prop's row or key in the timeline keeps the prop selected.
- Pose library Rename: Enter saves, Esc cancels, clicking elsewhere saves.
- ◆ Previous / Next key no longer carries an unkeyed pose to another frame.
- Interpolation editor: dragging a handle across the other one keeps moving the one grabbed.
- Camera Curves view: handles sit on the line for turns of more than 180°; scrubbing in any Curves view no longer makes physics settle on every jump.
- Saving a project with a very high shadow sample count froze the app.
- Hair, lace and leaves with see-through textures threw solid square shadows.
- Telephoto shots flickered or cut through models (the camera's depth range now fits what's in view).
- "Show render area" stretched the picture.
- A pose file with an all-zero rotation broke the bone.
- A PNG sequence that couldn't be written reported success; a very talkative ffmpeg could hang a video export.
- MP3, OGG, FLAC and M4A songs loaded silent; now the app says only WAV plays for now.
- Expressions tab: dragging a slider with Auto key on couldn't be undone; now one Ctrl+Z removes the whole drag. The key icon and a click on it always mean the same frame, and long expression lists draw faster.
- Dragging the playhead stopped following the mouse once it left the ruler; now it follows until you let go and scrolls past the edges.
- Scrubbing the timeline quickly was slow with physics models (hair settled again on every frame); now it settles once when you let go.
- The bone list's scrollbar sat right after the longest name instead of at the panel's edge.
- Hands tab: moving one finger's slider no longer snaps the other fingers or loses the detail of a loaded motion; fingers no longer drift sideways while curling; Curl goes down to −20 % without a jump; Fist leaves the thumb and spread alone; Left / Right / Both is one choice; Enter also keys your other unkeyed changes.
### Removed

## [0.2.0] - 2026-12-14
### Added
- View presets like MMD: front, back, top, bottom, left, right and camera, number-row shortcuts, track mode, and the view following a model or a bone.
- A navigation gizmo (MMD view names, an axis ball or a view cube) with a size setting.
- Missing files: placeholders keep a missing file's data, moved files are found when a project opens, and File → Relink missing files… brings them back.
- Background picture or video behind the stage, or over it as a reference.
- Attach props and models to each other with keys that change parent without a jump; prop keys on the timeline.
- Self-shadow keys, applied in playback; Multiply & offset for the camera and expressions; Remove unchanged keys; a Draw order dialog.
- One box drag selects keys across every timeline row (Shift adds, Ctrl removes, Esc cancels).
- Effects on/off in the view (E), floor grid strength, and the grid in renders as an option.
- Bones in the view drawn like MMD, with a Bone size preference.
- A Locked joints setting in the Physics window (Flexible, like MMD, or Rigid).
### Changed
- Physics moved to a newer engine: fewer torn ribbons and better joints; Flexible locked joints are the default (older projects switch once).
- A cleaner Animation page: one look for controls, readable sizes and spacing, disabled controls say why, a simpler Scene list and a full-height right panel (F).
- UI scale is picked on first start and changed with Apply.
- The timeline stays fast with very dense motions.
### Fixed
- The timeline ⋯ menu's speed and frame-rate choices closed the menu instead of working.
- "Play WAV with frame" played the song when the playhead moved by itself.

## [0.1.1] - 2026-11-30
### Added
- Motion layers: animate on separate layers, blend them, move work between them, import and export them.
- Posing helpers: a Hands tab, an in-between slider and a pose library.
- Motion modifiers: Smooth and Noise for bones and the camera, live and non-destructive, with bake and reduce.
- Depth of field that focuses on a model's bone, the camera target or a distance, with a sharp zone, focus pull and a focus check view.
- On-mesh picking: click the model's surface to pick a bone.
- A Physics tool: pick rigid bodies and joints in the view, chains instead of a flat list, Feel sliders, readable collisions and a test without scrubbing.
- Curves for the camera, copy and paste of curves, a curves view on the timeline, onion skin (O), motion paths (P), an undo history window (Ctrl+H) and timeline markers with a beat grid.
- Preferences (Ctrl+,), and the app remembers how its window was left.
### Changed
- A new right panel with tabs on its edge and foldable sections, an icon toolbar and transport bar, and one-line tooltips.
- Projects keep render settings, the camera view, picture and physics settings, and physics part tweaks.
### Fixed
- Models with broken bone links, loops in bone parents, a PMD twist bone with a missing tail, or files claiming more data than they hold no longer crash the program.
- Unkeyed edits no longer freeze bones, expressions or the camera during playback.
- A reopened model was drawn with another model's mesh after a new project.

## [0.1.0] - 2026-11-18
### Added
- First public version: load PMX / PMD models, .x props and stages, VMD dances, VPD poses and WAV songs; animate with IK and physics; node-based effects with presets; colour grading with LUTs; render pictures and videos.
- The AI connection (MCP) covers the whole app.
- Safe, reversible physics editing and a physics tuning panel.
