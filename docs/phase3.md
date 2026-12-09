# Phase 3: editor shell, ships and weapons

What the editor does in Phase 3 (`docs/roadmap.md`), package by package: what works, what could not be verified in a cloud container
(no game import, no display), and what the engine's `authoring` API is missing, written as requirements for the engine. The Phase 0
record stays in `docs/spike.md`.

Engine pin: `openprocyon` from git at rev `925d8e4` (OpenProcyon#631 on main, on top of #626: #625's authoring work, `--only-mod`, keyed merge, typed
`map.json`, and the public keyed-merge and scenery-transform helpers; Phase 3 was first built on `b2c01f5`, OpenProcyon#620), until a release tag includes it. Bevy's version and features are the engine's `game/Cargo.toml` at that rev. (Phase 3 was built on #620's head `0819c4c`; the merge only fixed bugs, and nothing the editor uses changed.)

## P1. Engine pin and API switch

Works (headless, `tools/check.sh` GATE OK):

- The editor's own JSON writer (`jsonfmt.rs`) is gone; every file is written with `authoring::to_json_string`. The spike's fixtures
  (written once by the engine's `tools/jsonio.py`) are now held against the engine's writer (`tests/engine_writer.rs`), including the
  Python exponent form (`2e-06`) that the spike's writer got wrong.
- Names for the rule dropdowns come from `authoring::defined_names`; findings are located by their structured fields
  (`rule_index`, `list`, `item`, `field`, `suggestion`) instead of parsing the printed `at` text.
- Map loading goes through `authoring::overlay_into` into the editor's own scratch folder (`<temp>/openprocyon-editor-<pid>/`) and
  `authoring::read_map`; with no mod the import is read directly (the engine builds nothing then).
- `ENGINE_VERSION`, `base_assets()` and `rule_schema()` come from `authoring`; the editor no longer repeats the version by hand.
- The crate is a library (`src/lib.rs`) plus a thin binary, so modules are testable from `tests/`; `src/edit.rs` holds the one edit
  type (a JSON pointer, old and new value) that forms, the undo stack and the 3D view share.

Not verified here: the map tab against a real import (needs assets and a display).

Engine requirements:

- `defined_names` gives `group` as the TWT groups only, but a group field accepts players and placed ships too (`known_names`). The editor
  offers `known_names` for `group` fields (PROVISIONAL). Requirement: per field kind, the names a field of that kind accepts.

## P2. Schema form engine

Works (headless): `src/form/` draws any document against a JSON Schema from `authoring::schemas()` and returns `Edit`s (it never
mutates). `form::model` (no egui) resolves `$ref`, optional types (`anyOf [X, null]`, `type: [X, "null"]`), enums, integer and number
ranges (`format: uint*` means a minimum of 0), maps (`additionalProperties`: guns by mount name, sections by label, bullet damage by
material), arrays and short number lists (`pos`, `rot`, `homing` as one row). A document that is laid over another (`FormCtx.base`) is the
MERGED result, and each field carries a badge: unchanged (equal to the base), changed or added (B6 below); only changed and added
fields have "Reset to parent". A key absent from the document but present in the base shows the base's value greyed with Set. Unknown
keys (`authoring::unknown_keys`) the mod writes are warning rows with Rename to / Remove; unknown keys the base has too (retail ships
carry `entity`, `response`, `skipped_guns`, ...) are shown read only, without a warning. Without a base (`mod.json`) Reset removes the key. Findings
are drawn under their field; a focus pointer opens and scrolls to a field. Map rename and remove set the whole map in one edit, so the
order of sections and mounts survives an undo.

Tested: every node of all five real schemas resolves; the shapes of the ship, guns, bullets and mod schemas; every edit helper applied
and undone byte for byte; the whole form drawn headless (`egui::Context::run_ui`) for every schema with unknown keys, findings and an
inherited document, with no edits and no panic.

Not verified here: layout, drags, clicks, focus scrolling (needs a display). Typing gives one edit per change; the undo stack
coalesces them (P3), buttons do not (the form says which it returned).

Engine requirements:

- `Finding.path` is a dotted path (`guns.Gun_A.arc_deg`, `engines[0].fx`), ambiguous for keys holding `.` or `[` or made of digits.
  Requirement: a JSON pointer in `Finding`. Done: the editor uses `Finding.pointer` (and `unknown_key_findings` for the form's
  unknown keys); its dotted-path conversion is gone.
- `unknown_keys` returns the keys known at that place but no nearest one; `check_mod` findings carry `suggestion`. Requirement: the
  nearest key from `unknown_keys` too (the form lists all, unranked).
- `beam` (guns), `blast`, `mine`, `travel_snd` (bullets) are untyped in the schemas, so the form edits them as raw JSON. Requirement:
  typed schemas for them.

## P3. Mod project shell

Works (headless):

- Open a mod folder or make one (`mod.json` only: `id` and `name` from the folder, `version` 0.1.0, `format` 1, `game_version` =
  `ENGINE_VERSION`; an existing `mod.json` is never overwritten). `mod.json` is edited through the P2 form (the "Mod" tab).
- Each project builds its own overlay (`authoring::overlay_into`) in its own scratch folder, rebuilt after a save or a reload.
- Documents keep what the mod's file says (`own`), what it is laid over (`base`: the `extends` parent or the import's file) and what the
  game will see (`edited`, read back through `read_merged`). A retail file the mod does not have opens on the import's version.
- Undo/redo is a command stack of `Edit`s across documents (Ctrl+Z, Ctrl+Shift+Z / Ctrl+Y); a failing edit changes nothing;
  consecutive sets of one field by typing or dragging are one step; a button (Reset to parent, Revert, Set, add, remove) is always a
  step of its own (it was merged into the typing before it, so Undo skipped the Reset), and a save ends the typing step (typing again
  after a save is a new step, so Undo goes back to the saved value). The form tells the project which it is (`form::show_typed`,
  `Project::apply_form`). The form's widget ids no longer depend on what is drawn above it: the first edit of a retail ship with no
  mod file made "Revert file" appear above the form, which gave every box a new id, so the box lost focus after the first keystroke
  (typing `70` saved `7`). Tested with a headless egui frame sequence (a click puts a number box in edit mode, buttons appear above,
  the same box keeps its id and focus; the test fails with the old `push_id`).
- The mod folder is watched as well as the open files: a file added or removed by hand shows in "Files of the mod" (the layers) at the next poll (once a
  second) with a notice, and the check runs again. Opening another mod folder clears the Ships, Weapons and 3D selections.
- Save as diff (`project::diff`): an `extends` file holds only the changed keys, with `set` pointers when only some array elements
  changed and that is shorter; a merged-path file (`guns.json`, `bullets.json`, ...) holds only the changed entries and keys; any other
  file is written whole. Keys the mod's own file already has stay (in their order), hand-written `set` entries stay. A clean document is
  never written, nor one whose new content equals the file in meaning. Every expected result is checked against the engine's own
  overlay: laying the written file over its base with `overlay_into` + `read_merged` gives back exactly what was edited.
- Code-first: open files are stamped (length, time, content hash) and polled about once a second. A file changed outside the editor
  reloads when it has no unsaved edits and says so; with unsaved edits it is a conflict with "Reload from disk" / "Keep my edits" (the
  latter re-applies this session's edits over the new file, so keys a script added are kept). The editor's own writes are not seen as
  outside changes.
- Layer view from the engine's `ModReport` (overridden, merged, extends, added, textures, skipped with the reason) plus unsaved files.
- Problems panel fed by `authoring::check_mod` on a background thread (on open, after each save, on "Check"); errors first, the
  suggestion as "did you mean"; a click sets `Focus { file, path }`, which the ship and weapon editors (P4) open.
  A misspelt key whose finding carries the engine's nearest known key (`suggestion`, confirmed by the engine's
  `unknown_key_findings` over the editor's document) has a "Fix" button on its row: it renames the key as one undoable step
  ("Rename sigth to sight") and checks again. Ships, guns, bullets and `mod.json` only (the files with a schema form).
  The drawer is closed while the mod has no error or warning (warnings from the game's own files do not count) and opens by itself
  when a finished check finds problems where the one before found none; one the user closed stays closed while problems remain.
  Only a finished check changes it (checks never run while typing), so it does not jump as fields are edited. The counts in the
  mod bar open and close it.

Not verified here: the panels and dialogs in a window, overlay rebuild time on a full import, `extends` parents from a real import.

Engine requirements:

- The path rule (merged / extends / replaced) and the merged-path list are restated in `project::merge_kind` (PROVISIONAL; the engine's
  `modding::MERGED` is not part of `authoring`). Requirement: `authoring::merge_rule(rel)`.
- A mod file cannot remove a key the file below it has; the editor warns on save and keeps the key. Requirement: a removal form for
  `extends` files (or say it is not wanted).
- The parent of an `extends` file is found by restating the rule (another ship's or map's file at depth 3, else a sibling
  `<parent>.json`), and `ModEntry` does not say which parent each `extends` file used. Requirement: the parent path per file in the
  report, or `authoring::read_parent(root, rel)`.

## P5. 3D ship view

Works (headless, pure parts tested):

- `ship_view::coords`: game axes to Bevy through the engine's `data::conv`, and its inverse (round trip tested against `conv`);
  positions are written as the f32's shortest decimal.
- `ship_view::points::hardpoints(ship.json, Facts)`: every point of a ship with where it comes from (a JSON pointer into `ship.json`,
  or a model node): gun mounts, engines, wakes, flags, tow (tower / towee), homing, boarding (model only) and crew nodes by kind. The
  model is read with the engine's `data::derive::read` (layers with their triangles, hardpoint nodes, game axes). The rules for which
  wins (ship.json over the model, `engines`/`wakes`/`flags` arrays replace the model's nodes, `tow` and `homing` win) follow
  `docs/data-format.md` (PROVISIONAL mirror, see the requirements).
- `ship_view::place`: moving a point writes `pos` (or `/tow/tower`, `/tow/towee`, `/homing`) into `ship.json`, never into the GLB; a
  model-only gun gets its own `guns` entry (`pos` plus `rot` with the node's yaw); a model-only flag restates the flags array from the
  model; model-only engines and wakes and boarding points are refused with a message (see requirements). Adding a point on the hull:
  guns (`pos`, `rot` [0,0,0], no `gun`/`arc_deg` guesses, so the checker asks for them), engines/wakes/flags where the array exists,
  crew nodes with the name grammar, tow ends, homing.
- `ship_view::pick`: ray against the model's triangles (Möller–Trumbore), nearest point to a ray, drag along an axis handle.
- A synthetic GLB built in a test goes through `derive::read` and `hardpoints`.
- The Bevy scene: the hull drawn from the same triangles the engine hits (one flat material per layer, the hovered layer highlighted
  with its `sections` entry, for the layers the engine keeps: damaged variants (`...Damage_...`) are neither drawn nor pickable, with an
  optional faint "Show damage variants" toggle, so a hovered layer names its section only because of that rule), an orbit camera (right/middle drag, wheel) in the central rect, gizmos per point (coloured by kind, crew
  by crew kind), gun facing and firing arc, engine and wake headings, the tow line, homing, axis handles on the selected point. A drag
  is one undo step (emitted on release).

Not verified here (no display): everything drawn; the 3D camera under the egui camera on one window (if the view is black or wipes
the panels, look at camera order and clear colour first); pick radius and handle distance (untuned). The cursor to viewport mapping
was wrong until `4fadcf9` (see "Seen running"); it was checked on synthetic data only. Until the damage-layer fix, a model's
`...Damage_...` layers were drawn over the intact ones and hovering them named no section; the claim that a hovered layer shows its
section held only for non-damage layers until then.
The textured GLB scene is not loaded (the triangle meshes are enough to place points); `model` (another ship's model) is not followed
by the stand-alone loader; P4 feeds the view from the project.

Engine requirements:

- A public inverse of `data::conv`, and the rotation of a `rot` triple (`mount_rotation`) and its inverse in `authoring`; the editor
  mirrors the private `mount_rotation` to draw facings and arcs (PROVISIONAL).
- The resolved hardpoints of a ship as the loader sees them (which of ship.json and the model wins), so the editor does not restate it.
- Crew nodes of the model in `derive::Facts`, and the crew node kinds as a public list (the editor mirrors the private `KINDS`).
- A way for `ship.json` to move one derived engine or wake without restating the whole array (the array needs values only the engine
  derives, such as an engine's `fx`), and a `ship.json` key for boarding points.
- Expose the damage-layer test in `authoring` (`is_damage_layer(name)`): the editor mirrors the engine's private `name.contains("Damage_")`
  (PROVISIONAL, `ship_view::points::is_damage_layer`).

## P4. Ship and weapon editors

Works (headless):

- Ships tab: every `ships/<id>/ship.json` of the project's overlay (import plus mod), or of the import alone when no mod is open
  (read only). Rows say retail / extends / overrides / added / new and unsaved; filter and sort. A ship opens through the project and is
  edited with the P2 form on the engine's ship schema (the merged ship, each field badged against the retail or `extends` parent), the problems of that
  file under their fields. A retail ship changed this way is saved as `{"extends": <id>, changed keys}` (tested: only the change).
- The ship, gun and bullet forms are split into the sections the engine's schemas name (`x-group` on each key, `x-groups` for their
  order; ships: Basics, Combat, Movement, Look and sound, Advanced; guns: Basics, Firing, Range and accuracy, Aiming, Look and sound;
  bullets: Basics, Flight, Payload, Look and sound). Until the engine carried them (issue #10) a table in the editor wrote them. A field that is not set and is optional is listed only with "Show all fields" (per form, for the session); a field
  with a value here or in the parent, a required one, one with a finding or the focus, or one already shown stays, so a field never
  moves when it is set or reset. A key with the engine's `x-default-from` reads "not set, the engine fills it in (<source>)".
- Labels and text boxes (issue #15, editor half): a field's own schema `title` is its label and the schema's `x-multiline`
  picks a one-line or a multi-line box. The engine's ship, gun, bullet and mod schemas carry both; a field of another schema
  without a title is the key made readable (`core_hp` as "Core HP", the key on hover) and without the hint gets a multi-line box by
  key name (`description`, `text`, `briefing`, `summary`, `notes`, `intro`, PROVISIONAL list).
- New ship: extending an existing one (it names the parent's `model` when the parent names none, and its `geometry` when the parent's folder has a geometry.json, since its own folder has neither; Revert to parent keeps them; written at the next save), or from the author's own GLB, which is copied to
  `ships/<id>/model.glb` with a minimal `ship.json`; a GLB byte-identical to any `ships/*/model.glb` of the import is refused.
- Weapons tab: `data/weapons/guns.json` and `bullets.json` entries (changed / added marks), each edited with the form on the entry
  schema; only the changed entries and keys are saved (merged-path files). A new gun or bullet is based on an existing entry (a
  "Based on" picker of the table's entries, the game's and the mod's) and written as `{"extends": "<parent>"}` alone (the engine's
  entry `extends`, `authoring::extend_entries`); the form shows the entry resolved, laid over its resolved parent (inherited /
  changed / added badges, Reset), and an edit is written back as the project's diff against the parent, so a value equal to the
  parent's is left out. "From scratch" is gone: an empty entry is refused by the mod check (no gun or bullet field has a schema
  default). Duplicate writes `{"extends": "<original>"}` for an original and for the mod's own entry alike, so a later change of the
  original flows through. An entry only the mod has shows "Extends entry" (the engine schema's title) as a picker of the entries
  that make no circle, and "Delete gun/bullet...", refused while a ship mounts the gun (merged view, unsaved ship edits included),
  a gun fires the bullet, a map lays it as a mine, or an entry is based on it. The form marks the fields of the schema's
  `x-required-new` with `*` only for a whole entry the import does not have (one written by hand). A gun's bullet fields get a
  picker of the bullet ids, drawn once (the form skips those rows, and `extends` and `set`). Guns and bullets keep separate name
  boxes for new entries.
- Compare (with the original): points, max speed, max thrust, mass, core HP, the sum of section HP, mounts and their guns, sight, against the
  import's file of the same ship, the `extends` parent or a chosen ship, with differences; a value a file leaves out shows "derived".
- "Show in 3D" feeds the P5 view from the project; each drag lands in the undo stack as its own step (`Project::do_step`), and the
  view follows undo and redo.
- Clicking a problem about a ship or weapon file switches to its tab, selects the ship or entry and brings the field into view.

Not verified here: all drawing and dialogs, the 3D view on a real ship, anything against a real import.

Engine requirements:

- The resolved values of a ship as the loader sees them (points, speed, mass, hit points, mounts after derivation from the model), so
  the compare table can show what the game uses instead of "derived".
- A schema marker for references (a gun's bullet, a mount's gun, an effect, a sound), so the form offers pickers without the editor
  knowing field names; the bullet picker finds its fields by the `BulletTypeName` prefix (PROVISIONAL).

## P6. Play-test and export

Works (headless):

- Play-test runs the real game: `--mod <absolute folder> --map <id> [--ship <id>]` (`PROCYON_GAME_BIN`, else `openprocyon` on the
  path), never blocking the editor; unsaved documents can be saved first. `<game> --version` is compared with `ENGINE_VERSION` and a
  mismatch is shown.
- Screenshot preview: `--shot <scratch>/shots/<map>-<ship>.png --shot-frame N [--dist --yaw --pitch]` into the editor's scratch
  folder, polled, shown in the panel; on failure the exit status and the last lines of the game's stderr. The game is stopped after
  180 s.
- Export: a zip of the mod folder under one top folder named after the mod's id (unzipped into `mods/` it gives `mods/<id>/mod.json`),
  sorted entries, fixed timestamps, so two exports are byte-identical; dot-files and `.git/` left out; `mod.json` required; a missing
  `LICENSE` warned. The export does not check the content (no comparison with the player's import, no file-format check): by
  maintainer decision users are responsible for what they share. New dependency: `zip` (approved), `deflate` only.

- Play-test and the preview also load every other enabled mod the game knows (the game has no flag to leave them out at the pinned
  engine), so a run does not test this mod alone. What the game reads: the player's `<user>/mods/` and `mods.json`, and the game's
  bundled `mods/` (its `"default": true` mods start on). The tab lists exactly that with the engine's own `modding::installed` and
  says to switch them off in the game; a first version passed the engine's `bundled_mods_dir()`, which looks at the editor's own
  binary, so it showed 3 mods where the game loaded 8. Now the bundled folder is looked up as the game does it, from the game binary
  the editor starts: `mods/` next to it, else the source checkout's (found from this process's working directory, which the game
  inherits, then from the binary). PROVISIONAL: that lookup restates the pinned engine's (`launch::bundled_mods_for`); the UI names
  the folder it used and says the list can differ if the game runs from elsewhere. The real fix is the engine's `--only-mod` flag
  (engine requirement 12, in the pin `f91542f`): the play-test passes it by default, and the list shows only when the box is unticked.
- Export: a `LICENSE` that is only the notice the editor wrote is not warned about (the check was removed by the maintainer's
  decision and can be re-added later). Preview status follows the job (`Preview::phase`), the picture is drawn last, at most 300 points high, so Export stays on screen.

Not verified here: the panel, the save dialog, a real game run (`--version`, the `--shot` file names for a list of frames).

Engine requirements:

- Identity with the import is by bytes at the same path only (PROVISIONAL): a converted-but-edited file, or a retail file under another
  path, is not found (the GLB of a new ship is checked against every `ships/*/model.glb`, P4). Requirement: a library "compare with the
  import" in `authoring` (what `tools/compare_assets.py` does, by meaning), returning the files that are game content.

## Seen running (Xvfb, software Vulkan, synthetic data)

The editor was run in a virtual display in the cloud container (Xvfb + Mesa lavapipe) on synthetic data of our own
(`tools/synthetic_mod.py`: a box hull with a sail and hardpoint nodes made in code, a ship.json, a gun, a bullet, and a mod that extends
the ship) and driven with xdotool. `tools/shot.sh <out.png> [--mod <dir>] [--tab <name>] [--ship <id>] [--frame N]` repeats the pictures
(the editor's own `--screenshot`, plus `--mod`, `--tab`, `--ship` flags for scripted runs, `src/startup.rs`).

Seen working: every tab draws; the Mod tab form; the problems panel with `check_mod`'s finding and its suggestion; a click on the
finding switches to the Ships tab and scrolls to the unknown-key row with Rename to / Remove; the 3D view composes with egui (the 3D
camera under the egui camera, panels intact); hull layers, hover highlight with the section note, every hardpoint kind, gun arcs, the
tow line; "Add crew place" refuses without a name, then places the node on the clicked face; dragging the z and the x handle moves the
point along that axis (one undo step each); Undo twice restores both positions in the 3D view; Save writes an `extends` file that keeps
the hand-written keys and restates the crew list whole (an array replaces the inherited one).

Found and fixed: (1) every 3D pick and hover was off by the side panel's width: Bevy 0.20's `viewport_to_world` takes window
coordinates and subtracts the viewport origin itself, and the view subtracted it too; (2) faces of a model with mixed winding were
lit dark from behind (materials are now double-sided); (3) the ship form offered `extends` and `set` as fields, which the save writes
itself (hidden from the form now); (4) `--ship` with the 3D tab did not open the ship's document first.

Still only on a real machine: real retail hulls and textures, a real game for play-test and preview, frame rate, file dialogs.

## B6. Retail stays intact

Works (headless, `tools/check.sh` GATE OK; no assets, no display):

- One write guard (`project::guard`): every file the editor writes or deletes (project save and delete, mod creation, the GLB copy, map
  and mission spike writers, the export zip, screenshots, the overlay scratch) is checked against the import (the project's, and the
  engine's `base_assets()`): paths are made absolute with symlinks resolved, a path that does not exist yet is judged by its nearest
  existing parent, `..` is applied. `tests/hygiene.rs` fails when non-test code in `src/` calls `std::fs` writers or `File::create`
  anywhere else. Tested: inside, nested new file, symlink into the import (also a dangling one), sibling and same-prefix folders allowed,
  a mod folder made inside the import refused.
  Opening is refused too (`guard::check_project_dir`, called by `Project::open`, `create` and `create_with`, so every route through the
  UI, "Open mod", "New mod" and the which-mod "Open mod folder", is covered): a folder inside the import (`<import>/data` used to open
  and list 13 retail files as "added" layers, only the save was refused), the import itself, or a folder that contains it is refused
  with the guard's message. Tested: subfolder, import, parent refused; a sibling allowed.
- Scratch folders: `<temp>/openprocyon-editor-<pid>/` (symlinks into the import, merged retail JSON, preview pictures) is removed at a
  normal quit (the projects drop, then the whole process folder) and the folders of editors that were killed are removed at the next
  start: those whose process is not running (Linux, `/proc/<pid>`); PROVISIONAL elsewhere, only folders untouched for a day. Removal
  goes through the guard and removes symlinks, never what they point to (tested: a symlinked folder and file outside survive). Seen in
  Xvfb: 38 stale folders gone after one start and the run's own folder gone after the quit.
- With no mod open the retail file is both the base and what is edited, so the ship form and the Weapons entry form show every field as
  "unchanged", with no Reset, and retail-only keys the schema lacks (`entity`, `response`, `skipped_guns`) read only without the
  unknown-key warning or Rename/Remove, exactly as inside a mod (they showed Reset everywhere and yellow unknown-key rows).
- "Which mod?" (`which_mod`): with no mod open, retail ships (Ships tab) and guns and bullets (Weapons tab) are editable; the first
  edit opens "Save this change into which mod?" with Open mod folder, New mod (folder, id, author, licence) and Cancel. The project opens
  and the same edit is applied through it (so it saves as `extends` or a merged diff, one undo step); Cancel drops it; a failure keeps it
  held. The state machine `which_mod::choose` is tested; the window is not (needs a display).
- A new mod is complete: `mod.json`, a `LICENSE` and the folders the first change needs (never a retail file; an existing `mod.json` or
  `LICENSE` is never overwritten). Licences: CC-BY-4.0 (default), CC-BY-SA-4.0, CC0-1.0, GPL-3.0-or-later, All rights reserved.
  PROVISIONAL: the file is a notice (SPDX id, holder, URL, "replace with the full text before sharing"), not the licence text; the
  editor ships no licence texts. `mod.json` gets no author key (the schema has none).
- Compare per field: unchanged / changed / added badges (`form::model::classify`), the base's value on hover, "Reset to parent" on
  overridden and added fields (sets the base's value back, or removes the key the base lacks). A reset key leaves the saved file: the
  diff drops a key the mod wrote that now equals the base (a key that always equalled it stays as its author wrote it), also nested keys,
  entries and hand-written `set` pointers.
- Revert per file: "Revert to original" (ship), "Revert all guns to original" (weapons table), "Revert file" (layer list) takes the whole document back to what is below it as one
  undo step; "Revert <entry> to original" does that for one gun or bullet. Saving then deletes the mod's file (and folders it leaves empty)
  when it was a retail ship's `extends`-itself file with only `extends` left, or a merged table with no entry left; a clone extending
  another ship goes back to its parent but stays; a ship new in the mod has nothing to revert to and offers nothing. Deletion goes through
  the guard and shows as "deleted: back to the original".
- A document is unsaved only when saving would change the file: undoing back, or resetting every field by hand, is clean again.
- Delete a ship only the mod has ("Delete ship..." in the ship's header and in the list's right-click menu; absent on one of your game's
  ships, which has "Revert to original"): a confirmation window (`delete::window`) names the ship, lists every file of `ships/<id>` in the
  mod, says Undo cannot bring them back, and lists what in the mod uses it (other ships of the mod based on it or naming it as `model` /
  `geometry`, missions of the mod placing it; PROVISIONAL: only those places are looked in). With dependants Cancel comes first and has
  the focus; they are never changed. Delete removes the folder through the guard (`Project::delete_own_folder`, refused for a folder
  the import has and for a link), drops the document and every undo and redo step of it (undo cannot bring it back), selects the next
  ship, lets the 3D view go of it, says what was removed and checks again. A ship never saved has no file: the same window says so.
- The Ships list tags a ship that extends another under an id the import does not have (a duplicate, "Based on") "added", not
  "changed", once saved too: the engine lists its file under `extends`, but only the mod has the ship (`ship_rows` takes the import's
  ship ids). Its header keeps "Based on ..." and "Revert to parent".
- The same for a map only the mod has ("Delete map..." beside Refresh under the Maps tab's list and in its right-click menu; never a map the import
  has or one with an original mission's id): the whole `maps/<id>` folder goes, the map's mission with it (they share the folder), and
  the campaign order loses the id in the same action (an undo step of `mod.json`). Deleting a mission while keeping its map is not
  offered (open question: which files are the mission's and which the map's).

Also: the weapons tab keeps its buttons in place (the file's "Revert all guns to original" above the list, the entry's next to the entry form,
both drawn disabled instead of disappearing); the 3D header counts shown layers ("10 layers (+2 damage variants)").

Not verified here: all windows, the badges' look, file dialogs, anything against a real import, typing with a real keyboard (the focus
fix is tested with synthetic egui input, not with xdotool), and the list heights and the left panel's fixed width on a real import
(seen only on the synthetic mod).

Not done: files that replace a retail file whole (`Replaced` kind, e.g. a hand-made `data/render/*.json`) have no revert, because the
base is retail content and reverting would mean writing a copy of it; delete the file instead. Maps and missions are not covered (B5).

Engine requirements: a reference to a retail entry (so a duplicate can be saved as a diff, not whole); required fields marked in the
schemas (done in v0.3.1 as `x-required-new`, which the form uses); `authoring` telling which fields are engine extensions (B2) so badges could say retail or extension.

## Engine requirements, all packages

For the engine's `authoring` API, in the order they block the editor most:

Requirements 1, 3 (merge rule and `extends` parent), 6, 7 and 9 are implemented on the engine branch `ccr-6c36e1b6-zoviru` (commit
`4a5b1a9`: `Finding.pointer`, `unknown_key_findings`, `merge_rule` / `extends_parent` / `MERGED`, `game_to_bevy` / `bevy_to_game` /
`mount_rotation` / `mount_rot`, crew nodes as `CrewNode` points of `derive::Facts`, `crew_kind` / `CREW_KINDS`). Requirement 1
(`Finding.pointer`, `unknown_key_findings`) is in the pinned engine and the editor uses it (`edit::dotted_to_pointer` is gone). Once
the rest is merged, the editor drops its other PROVISIONAL mirrors (`project::merge_kind`'s path list,
`ship_view::coords` inverse and `mount_rotation`, the crew kind list) and draws the model's crew nodes.

1. A JSON pointer in every `Finding` (the dotted `path` is ambiguous). (P2) Done.
2. The resolved ship as the loader sees it: hardpoints with their source (ship.json or model node), points, speed, mass, hit points,
   mounts after derivation. (P4, P5)
3. `authoring::merge_rule(rel)` and the merged-path list; the parent file of an `extends` file (in the report or `read_parent`). (P3)
4. A way for an extending file to remove an inherited key, or a statement that there is none. (P3) Done: `unset` (OpenProcyon#919); the editor writes it.
5. A way to move one derived engine or wake without restating the array; a `ship.json` key for boarding points. (P5)
6. Public `mount_rotation` and its inverse, and the inverse of `data::conv`. (P5)
7. Crew nodes of the model in `derive::Facts`; the crew node kinds as a public list. (P5)
8. A schema marker for references (bullet, gun, effect, sound) and typed schemas for `beam`, `blast`, `mine`, `travel_snd`. (P2, P4)
9. The nearest key from `unknown_keys`. (P2)
10. `defined_names` per field kind as a field accepts it (a `group` field takes players and placed ships too). (P1)
11. A library "compare with the import" by meaning. (P6)
12. (DONE in the pin f91542f) `--only-mod` (or `--no-installed-mods`): load just the `--mod` folders, not the player's enabled mods, so a play-test and a preview
    test one mod alone. (P6)
13. Reproducible screenshots: two runs of the same `--shot --shot-frame 300` differ (5.9% RMSE in a tester's run, the ship took another
    course). `--shot` should imply a fixed seed and the fixed step (the engine has `--fixed-step`), or accept `--seed`. (P6)
14. The damage-layer test (`is_damage_layer`) in `authoring`. (P5)
