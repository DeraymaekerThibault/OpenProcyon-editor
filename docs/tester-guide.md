# Tester guide: a new ship and a new gun, without opening a JSON file

Not testing a release? Read the user guide, `docs/guide.md`, instead.

This is the script for the Phase 3 gate (`docs/roadmap.md`): a community tester builds a new ship and a new gun
without opening a JSON file, and the result passes `--check-mod`. Follow the steps in order and fill in the table at the end.
What each part of the editor does, and what is unverified, is in `docs/phase3.md`.

Labels below are copied from the editor. Anything marked PROVISIONAL is a guess: if it is wrong, say so in your report.

## 0. Before you start

- Build and run the editor: `cargo run` (Rust 1.97.1 or newer; on Linux the usual Bevy packages, see `AGENTS.md`).
- The editor reads your own import of the game, only at run time. It finds it through `PROCYON_ASSETS`, else the per-user folder
  (`~/.local/share/openprocyon/assets`, Windows `%APPDATA%\openprocyon\assets`). Without an import it starts, but the Ships & bases and
  Weapons tabs say "Your game is not imported yet" and you cannot go on.
- Play-test and preview run the game: press "Locate the game" on the Start screen or in the Play-test tab and pick the
  `openprocyon` binary, or set `PROCYON_GAME_BIN` to it, or have `openprocyon` next to the editor or on the path. The same binary
  gives you `--check-mod` in step 5.
- A model of your own: a binary glTF (`.glb`) made in Blender, with a hull and hardpoint nodes if you like. Never use a model
  from the game. The editor refuses a GLB that is byte-identical to a model of your import (it does not catch an edited copy: do
  not try).
- Pick a ship id (for example `Ship_Test`), a gun name (`Gun_Test`) and a bullet name (`Bullet_Test`). Ids are letters, digits,
  `_` and `-`.

## 1. Make a new mod

1. Click "Mod: No mod open" at the top left, then "New mod...". Next to "Keep it in", "Choose..." a folder outside your import and outside this
   repository (where you keep mods: the mod gets a new folder named after the Id inside it; "The mod will be made in ..." shows
   it), set the Id, Author and Licence (CC-BY-4.0 by default; CC-BY-SA-4.0, CC0-1.0, GPL-3.0-or-later, All rights reserved), then "Create mod".
2. The status line says "Made a new mod in <folder>/<id>." (that new folder has `mod.json` and `LICENSE`; nothing else is written
   in the folder you chose). An Id whose folder already holds files is refused with the reason under "Create mod"; "Open mod..."
   on a folder without `mod.json` says it "is not a mod" and writes nothing. The Mod tab shows the mod's
   details (`mod.json`) as a form ("Category" is a drop-down of suggested categories with "Custom..." for your own text, the same
   list as in the "New mod" window; a category of your own shows as "Custom..." with its text and is kept), and the mod is checked: the counts at the right of the mod bar give its errors and warnings.
   The problems drawer at the bottom opens by itself when a check finds problems and is closed while there are none; click the
   counts to open or close it.
3. The Start screen (the Mod tab with no mod open) and the read-only line on the Ships & bases and Weapons tabs have the same "New mod..."
   button. The `LICENSE` file is only a notice (PROVISIONAL): replace it with the full text before you share the mod.

## 2. New ship from your GLB

1. Open the Ships & bases tab. Open the collapsing section "New ship...".
2. Type the ship's Id and pick its "Race" (Navy, Pirate or Procyon; the button below stays greyed out until you do), then click
   "New ship from your own model (.glb)..." and pick your `.glb`.
3. The status line says "Copied the model into the mod; set the ship's values and save." The ship is selected and unsaved. The
   file is a minimal `ship.json` (`race` as picked, `points`, `skirmish`), plus every required field whose schema has a default (the
   five physics numbers), set to that default, and `core_hp` as the engine works it out from your model. Click "Check" now: the
   new ship has no errors.
4. Change the fields you want. The form lists the fields that are set, the required ones and any with a problem, under the headings
   "Required", "Basics", "Combat", "Movement", "Look and sound" and "Advanced"; tick "Show all fields" at its top to list the optional
   fields that are not set too (a key the engine fills in when it is left out reads "not set, the engine fills it in (model)" or
   similar). A field a new ship must set is marked `*` and comes first, under "Required" (the "Physics *" section holds some of them and
   opens by itself); while one is empty its label is yellow and it reads "required, not set" (or "required: empty" for an empty
   race). Click "Check" at the right of the mod bar: the problems drawer at the bottom lists what the check asks for, and each
   message also shows under its field; click a problem to jump to its field. A misspelt field name the check knows the right name
   for has a "Fix" button on its row (its hover says what it does, for example "Rename sigth to sight"); one Undo takes it back. If a
   change brings an error, set values and read the errors again until the ship has none.
5. Type a name in "Name in game" (under the ship's id) and press Enter. One Undo takes it back, Redo puts it again. Save: the
   ship's `ship.json` has `display_name` (`MOD_<MOD ID>_<SHIP ID>_NAME`) and the mod's `menu/strings.json` has that id with your text;
   the check finds nothing about either. On one of your game's ships the box shows its current name first.
6. Save with "Save (Ctrl+S)". A save runs the check again.
7. Optional: right-click your ship in the list, click "Duplicate" and save. Then select the copy and click "Delete ship..." under its
   name. The window lists the files of `ships/<copy id>` in your mod; "Cancel" keeps them, "Delete" removes the folder and the copy
   leaves the list. Your own ship and your game's files stay as they were. Your game's ships have no "Delete ship...".

Place the points in 3D:

1. On the Ships & bases tab, with your ship selected, click "3D view" in the "Form | 3D view" switch at the top. The tab shows your hull.
2. Orbit with right or middle drag, zoom with the wheel. Hover a layer to see its section.
3. Choose a kind in the list beside "Add" ("gun", "engine", "wake", "flag", "tow (tower)", "tow (towee)", "homing", "boarding" or a
   crew kind) and click "Add" (no name to type first). The panel reads "Click the hull to place a gun mount (named Mount_1, rename it after). Esc stops." or similar; click on
   the hull (Esc, or "Add" again, stops). The point gets that free name. A crew kind ("crew walk"...) places a crew place named
   `Crew_<kind>_1` and so on. Select a point in the list (or click it): three
   thick arrows stand out of it, labelled "starboard" (red), "forward" (green) and "up" (blue) at their tips, and the panel's
   "Arrows:" line uses the same colours as the "Starboard", "Forward" and "Up" boxes. Hover an arrow (a hand cursor and "Drag to
   move it ..."), drag it: a label shows the distance. Drag "up" to lift the point above the hull and drop it: it stays there
   (nothing pulls it back to the hull). A gun mount has a yellow "turn" ring: drag around it and the mount and its arc turn
   ("Heading" follows).
4. Add at least two guns, an engine, a wake and a flag; the second gun is named `Mount_2`. With "gun" chosen, "Add" is greyed out (hover: "Pick
   the new mount's gun first ...") until a gun is chosen in the "Gun" list under "A new mount gets:". Before your own
   guns exist (section 3) that list has only your game's guns: pick one for now (section 4 swaps it for yours). The mount gets
   that gun, a position, a rotation and the "Firing arc (degrees)" from that box (it starts at the arc of the ship's last mount,
   else 90, a PROVISIONAL starting value); the problems drawer asks for nothing on it.
5. Undo and redo: the "Undo" and "Redo" buttons in the mod bar at the top, or Ctrl+Z and Ctrl+Shift+Z. One drag is one step. Undo
   twice, check the points went back, redo.
6. Save again.

Moving an engine, wake, flag or boarding point that only the model has writes the model's list of them into the ship's file, with
the moved one at its new place. "Add" with "boarding" adds one to the ship's `boarding` list.

The list of points is grouped by kind ("gun (2)", "engine (1)"...): fold a heading, or type in the box above the list. Untick a
kind in the boxes above it: its points leave the view and the list. Select a point, click "Only gun" (its kind): only that kind is
left; "Show all" brings the rest back. "Hide labels" removes the names drawn in the view (the arrows' and the hovered point's).

## 3. New bullet, then new gun

1. Open the Weapons tab, choose "Bullets" (the "Guns" and "Bullets" switch is at the top).
2. Type a name in the "Name" box, pick a bullet in "Based on" (the list has the game's bullets and your mod's) and click
   "New bullet". The entry opens in a form with the values of the bullet it is based on; each field reads unchanged, changed or
   added. Change a few values (damage, lifetime). Nothing is marked `*`: a new entry inherits every field it must have.
3. Switch to "Guns", type a name, pick a gun in "Based on", click "New gun". At the top of its form "Extends entry" shows the
   gun it is based on, and "Bullet" lists the bullet ids: pick yours. Change a few values.
4. Save. The mod's `data/weapons/guns.json` holds your gun as `"extends"` plus the values you changed, nothing else.
5. Optional: right-click your gun in the list, click "Duplicate", then click "Delete gun..." in the copy's form: it is deleted
   (Undo brings it back at its place in the list).

## 4. Mount the gun on the ship

1. Back on the Ships & bases tab, select your ship and click "3D view".
2. Click one of the gun mounts you placed (or its line in the list). Its details show under the list: "Name" with "Rename",
   "Gun" with the gun chosen when it was placed, "Firing arc (degrees)", "Weapon bank" ("not set, the engine fills it in (nearest free slot)"), "Starboard", "Forward", "Up",
   "Heading" and "Delete point".
3. Open the "Gun" list, type part of your gun's name in its box, click your gun (it reads "(added)"). Under it: "Mount type: ..."
   and "The Arms screen offers in its place: ..." (the guns the engine offers on this ship's race), or "Fixed: cannot be swapped on
   the Arms screen." for a Non-Selectable mount type. Type another arc in "Firing arc (degrees)".
   Above "Gun": "Bank N" in the colour the mount is drawn in, and "Same bank: ..." when other mounts share it. Give two mounts the
   same "Weapon bank" (`Bank02`): both read "bank 2" in the list and share a colour. With "Fit on: whole bank" (the default), a
   gun picked on one is fitted on both, as one Undo step "Fit <gun> on bank 2"; with "this mount", on that one only. Save: the
   problems drawer warns that bank 2 mixes guns (PROVISIONAL), and the mount's details show the same warning.
4. Rename the mount: type a new name in the "Name" box, click "Rename". Type the name of another mount instead: the panel says it
   is taken and "Rename" stays greyed out. A mount the original ship has, or one named after a point of the model, shows its
   name with the reason it cannot change. One Undo takes a rename back.
5. Type a number in "Up" and press Enter: the point moves up. "Heading" turns the mount (its arc turns in the view).
6. Under "A new mount gets:" choose your gun and an arc, click "Add" (with "gun" chosen), then click the hull. The new mount has its gun and arc
   at once ("Required" lines do not show). Then click "Delete point": it goes, one Undo brings it back.
7. The Form view's "Guns" (the key `guns`) shows the same values. It has no "Add" for mounts: in its place a line says to add gun
   mounts in the 3D ship view.
8. Save.
9. On the Weapons tab, select your gun and click "Delete gun...": the editor refuses and names your ship and its mount.

## 5. Check (this is the gate)

1. The counts at the right of the mod bar read 0 errors (the first number); with warnings the problems drawer reads "Problems: 0
   errors, N warnings" (each problem starts with the ship, gun or bullet it is about; hover it for the file and field). With no
   problem at all the drawer is closed; click the counts to see "Nothing to fix.". Click "Check" once more after saving. Read the
   warnings; a warning is allowed, but write down any you cannot explain.
2. In a terminal run:

   ```
   openprocyon --check-mod <your mod folder>
   ```

   (or `$PROCYON_GAME_BIN --check-mod <folder>`). It must report no errors. Copy its last lines into your report.
3. If the editor shows 0 errors and `--check-mod` shows errors, or the other way round, that is a bug in the editor: report it
   with the message.

## 6. Play-test and preview

1. Open the "Play-test" tab. If it warns that your OpenProcyon game has another version than the editor needs, note both.
2. "Leave out your other mods" is ticked by default (it runs the game with `--only-mod`): the game leaves your other enabled mods out, so the run tests your
   mod alone. If you untick it, the tab lists the other enabled mods the game will load too.
3. Pick a Map and your Ship: click the box next to each and choose from the list (typing part of a name shortens it). The
   lists hold the import's and the open mod's own, the mod's first with "(added)" or "(changed)". Typing an id that is not
   listed offers "Use "..." (not in the list)" and then warns that the game may not find it.
   Choose a map under "Skirmish maps: your ship is used". Check the line under the pickers: "A battle straight on <map>: <your
   ship> is your ship, ...". Then choose a map under "Missions": the line says "A mission: <your ship> replaces the class of the
   ship you command; ...". Tick "Play through the skirmish lobby": on a map under "Skirmish maps,
   open: your ship is used" the line says "<your ship> is your fleet"; on a map with its own fleets the Ship list greys out and
   the line says to untick the box or choose an open map. Untick it and choose the skirmish map again before step 4.
4. Keep "Save unsaved changes first" ticked. Click "Play-test": the game opens on your ship. Fire your gun.
5. Click "Preview screenshot" (frame 300 by default). A picture appears below. It differs between runs (known engine issue).
6. Do not post the picture or any game file if it shows retail art (see the end).

## 7. Export

1. On the Mod tab, under "Export", click "Export zip..." It shows the folder, how many files (and how large) go into `<id>/`
   in the zip, the top of the folder (folders with file counts, then files, "and N more" after twelve), how many hidden or backup
   items are left out (dot names, `~`, `.tmp`), and lists warnings. A mod made only of your own files should give no warning. Put
   a stray folder or file at the top of the mod (`Photos/`, `notes.pdf`): it is warned about ("... a mod does not normally hold"),
   and the export is still possible. Otherwise the export only warns when `LICENSE` is missing; it does not check whether it is the notice or
   the full text (maintainer decision, may return), so replace the notice yourself.
2. The export does not check what the files are (maintainer decision): you are responsible for what you share, so do not put
   game files in your mod.
3. Click "Choose where to save..." and pick a place.
4. Unzip the result into the game's `mods/` folder and check `mods/<id>/mod.json` exists.

## 8. A base (optional)

1. Ships & bases tab, "New base...": type `Fort` and check both buttons are greyed out with "not a base's name" on hover. Type
   `Base_Fort`, pick a race, click "New base from your own model (.glb)..." and pick a `.glb` you made. `Base_Fort` is selected.
2. "3D view": your model is drawn. Pick a gun, "Add" with "gun", click the model; "Add" with "boarding", click the model. Save.
3. Maps tab: a new map, one player ("Player" in the Add group). "Scenery...", click `Base_Fort`; click the plan without choosing
   "Belongs to" first ("nobody"): refused, nothing placed. Choose the player in "Belongs to", click the plan: placed, with an id.
   (A base with no guns may be placed for nobody: the problems list then shows the game's warning about it.)
4. Save and Check: no error, and no warning about `Base_Fort`.

## Report back

Copy this table into an issue and fill it in. Pass, fail or skipped, with a line of notes. Do not attach game files, converted
assets, or screenshots that show retail models or textures: the project cannot take them. Your own GLB and a screenshot of the
editor's panels are fine.

| Step | Result | Notes |
| --- | --- | --- |
| 0. Editor starts, import found | | OS, GPU, how the import was found |
| 1. New mod, LICENSE made | | licence chosen, how |
| 2. New ship from own GLB | | any refusal; GLB tool and size |
| 2. Fields filled from the problems panel | | which fields were hard to find; anything required that no message named |
| 2. Points placed in 3D (gun, engine, wake, flag, tow, homing) | | wrong picks or hover, black view, panels wiped, drag off |
| 2. Undo and redo | | |
| 2. Duplicate deleted again (optional) | | anything left behind in the mod folder |
| 3. New bullet based on another | | fields the problems panel named |
| 3. New gun based on another, bullet picked | | |
| 4. Gun mounted on the ship | | |
| 5. Problems panel: 0 errors | | |
| 5. `openprocyon --check-mod`: no errors | | **the gate**; paste the output |
| 6. Play-test starts, gun fires | | game version shown, other mods listed |
| 6. Preview screenshot | | |
| 7. Export zip, warnings | | which warnings |
| Did you open a JSON file? | | the gate requires no |

Things to watch, from `docs/phase3.md` ("Not verified here"): every window and dialog was only drawn headless or on synthetic
data, so report layout trouble. In particular: the 3D view against a real model (hover, pick radius and handle distance are
untuned; a black view or a view that covers the panels); the panels on a real import (slow overlay rebuild after a save); file
dialogs; the form's layout and focus scroll when you click a problem; "Compare" showing "derived" for values the engine
fills in; a play-test or preview that does not start (note the message and the game's version); the preview file name; and any
time the problems panel and the game disagree.
