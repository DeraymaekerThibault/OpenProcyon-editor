# OpenProcyon Editor: user guide

This guide is for players of *Treasure Planet: Battle at Procyon* who want to make a ship, a map or a mission for
[OpenProcyon](https://github.com/DeraymaekerThibault/OpenProcyon). You do not need to be a programmer, and you never have to open a
data file by hand: the editor shows everything as forms, lists and plans.

Button and field names are written in quotes, exactly as the editor shows them. Each chapter can be read on its own. Anything
marked PROVISIONAL is not verified yet; if you find it wrong, please say so (chapter 9).

The guide has no pictures.

## Contents

1. [Before you start](#1-before-you-start)
2. [How the editor thinks](#2-how-the-editor-thinks)
3. [Your first mod in ten minutes](#3-your-first-mod-in-ten-minutes)
4. [A new ship from your own model](#4-a-new-ship-from-your-own-model)
5. [A new gun and bullet](#5-a-new-gun-and-bullet)
6. [A skirmish map](#6-a-skirmish-map)
7. [A mission](#7-a-mission)
8. [Play-test and share](#8-play-test-and-share)
9. [When something goes wrong](#9-when-something-goes-wrong)
10. [Keyboard and mouse](#10-keyboard-and-mouse)
11. [Glossary](#11-glossary)
12. [For the curious](#12-for-the-curious)

## 1. Before you start

You need three things:

- **Your own copy of the game, imported by OpenProcyon.** Download OpenProcyon of the same release line as the editor (the
  editor's download page says which), unpack it and start it once. Its first run finds your copy of the game and converts it.
  The editor reads that converted copy; it calls it "your game".
- **The OpenProcyon game**, to play-test what you make. It is the same OpenProcyon you just started.
- **The editor.** Unpack it anywhere and start `procyon-editor`.

What the editor never does:

- It never changes your game. Everything you make is saved in a folder of its own, your mod. If something would write into your
  game's files, the editor refuses.
- It contains no game content. It shows your own copy of the game while it runs, and nothing else.

### The Start screen

When the editor opens, the "Mod" tab shows the Start screen. Under "Setup" are two lines. A tick means the line is ready; a flag
means there is something to do.

**The first line is about your game.**

- "Your game is imported." Ready.
- "Your game is not imported yet. Install OpenProcyon ... and start it once: its first run imports your own copy of the game."
  Do what it says, then click "Check again". The "Download OpenProcyon" link opens the page that explains the download.
- "Your game was imported by ...; this editor needs an import by OpenProcyon .... Start OpenProcyon ... once: it offers to import
  your game again." Your import was made by another version. Start the version the line names; it offers to import again. Then
  click "Check again".

**The second line is about the OpenProcyon game, for play-testing.**

- "The OpenProcyon game ... is found: play-testing works." Ready.
- "The OpenProcyon game was not found, so you cannot play-test yet. Show the editor where it is." Click "Locate the game..." and
  pick `openprocyon.exe` (on Linux, `openprocyon`) in the folder you unpacked OpenProcyon into. The editor remembers it.
- "Your OpenProcyon game is version ...; this editor needs .... Locate the matching game." Click "Locate the game..." and pick the
  OpenProcyon of the version it names.

You can make and edit a mod while a line still has a flag. Without an imported game, though, the Ships & bases and Weapons tabs have
nothing to show, and without the game you cannot play-test.

The Start screen also has "Check GitHub for a newer editor at start". A downloaded editor then asks GitHub once at start whether
a newer release exists, and a blue "vX.Y.Z available" badge at the bottom right of the window opens its page. Untick it and the editor asks nothing.

## 2. How the editor thinks

**A mod is a folder.** "New mod..." makes one, "Open mod..." opens one. The name of the open mod is at the top left
("Mod: ..."); click it for "Open mod...", "New mod..." and "Close mod". Everything you change is saved in that folder.
A folder is a mod when it has a `mod.json`: "Open mod..." refuses any other folder ("... is not a mod") and writes nothing there.

**Original, changed, added.** Lists of ships, guns, bullets, maps and missions tag each entry:

- "original": as in your game; your mod does not touch it.
- "changed": an original that your mod changes.
- "added": made by your mod.
- "replaced": your mod has a whole new file in place of the original (you only see this in mods made by hand).

**A change to an original saves only the change.** If you change one number on an original ship, your mod holds that one
number, not a copy of the ship. In a form, each field of a changed original says "unchanged", "changed" or "added". A changed
field has "Reset to parent" to put the original value back. "Revert to original" takes every change of the ship back at once.
On the Weapons tab the same buttons are "Revert ... to original" for one gun or bullet and "Revert all guns to original" (or
bullets) for the whole table. On the Mod tab, "Files of the mod" lists every file of your mod and what it does to your game,
with "Revert file" to take one file's changes back.

**Save, Undo, Redo.** These buttons are at the top left, next to the mod's name. Nothing is written to your mod until you click
"Save" (or press Ctrl+S). While something is unsaved, the top bar says "⏺ N unsaved", the tab that has it shows "⏺", and the
window's title ends with `*`. Hover "Undo" or "Redo" to see which step they take back. When a step deleted something, the line at
the bottom of the window says so and offers its own "Undo". If you close the window with unsaved changes, the editor asks:
"Save and quit", "Quit without saving" or "Cancel".

**Mods and editor versions.** The Mod tab's "Engine version" (`game_version` in `mod.json`) is the oldest OpenProcyon the mod
was made for. When you save, the editor raises it to its own version if it is missing or older, and the Mod tab says so once
("game_version raised to ..."); it is never lowered, and opening a mod alone changes nothing. Opening a mod made with a newer
OpenProcyon shows "⚑ Made with a newer OpenProcyon" in the top bar and the reason on the Mod tab: update the editor before
editing, as saving may lose what this version doesn't know. If the mod's "Format" is higher than this editor reads, "Save" is
off (hover it for why).

**The Problems list.** The editor checks your mod the way the game does: after you open it, after every save, and when you click
"Check" (top right). The two counts next to "Check" are errors (⊗) and warnings (⚑). The Problems drawer at the bottom of the
window opens by itself when a check finds problems, and closes when there are none; click the counts to open or close it by hand.

- An error means the game will not load that part of your mod. A warning means it loads, but something is probably not what
  you meant.
- Each problem starts with what it is about ("Ship Ship_Test: ...", "Gun Gun_Test: ...", "Map ...", "Mission ..."). Click it to go
  to that field: the editor opens the right tab and outlines the field.
- A problem the editor can fix itself has a "Fix" button, for example a misspelt field name. Its hover says what it will do
  ("Rename sigth to sight"). One "Undo" takes it back.
- "N warnings from your game's own files (not this mod)" is folded away at the end: those come from your game, not from you.

**Required fields.** A new ship, gun or bullet must have some fields set before the game loads it. They are marked `*`, come first
under "Required", and read "required, not set" in yellow while they are empty.

**"Show all fields".** The ship, gun and bullet forms normally show the fields that have a value, the required ones and the ones
with a problem. Tick "Show all fields" at the top of the form to see every field you could set. Other forms, such as the Mod tab's,
show every field.

**Hover for the technical name.** Labels are written in plain words. If you want the name the game's files use, hover the label:
where the two differ, the hover text includes "Key: ...". Hovering a problem shows the file and the field it is in.

## 3. Your first mod in ten minutes

This makes a mod that changes one number on an original ship, then plays it.

1. On the Start screen, click "New mod...". A "New mod" window opens.
2. Next to "Keep it in", click "Choose..." and choose the folder where you keep your mods (Documents, say; not inside your game).
   This is not the mod itself: the mod gets a new folder of its own inside it. Type an "Id" (letters, digits, `-`, `_` and `.`,
   no spaces): it names that new folder, and the window shows it ("The mod will be made in ..."). "Create mod" stays greyed out,
   with the reason under it, while the id is missing or not allowed, a folder of that name already holds files, or the place is
   inside your game's import or cannot be written to. The next "New mod..." starts in the same place (until you quit).
3. Type your name in "Author", pick a "Category" (where the game's Mods screen lists the mod: Ships, Weapons, Maps, Missions,
   Campaign, Gameplay, Visuals, Sound or Other; "Custom..." takes your own word) and choose a "Licence" (CC-BY-4.0 is the
   default). The Mod tab's "Category" field offers the same list later.
4. Click "Create mod". The bottom line says "Made a new mod in ...", and the top left now reads "Mod: ..." with your mod.
5. Click the "Ships & bases" tab. The list on the left shows the ships of your game, each tagged "[original]". Above it, "Ships",
   "Bases", "Islands", "Asteroids" and "Wrecks" (with how many of each) switch the list between the ships and the classes of your
   game's scenery objects: a base, an island, an asteroid or a wreck has a ship class too (its guns, hit points and points), but a
   map places it through the scenery browser, not as a ship. A class of your mod with no hull model of its own, drawn with a scenery
   model, is listed under "Other scenery" (shown only when there is one); the ship pickers of maps, missions and Play-test do not
   offer any of these classes. The engine decides which kind a class is: its `kind` key (`takes_owner` and `armed` likewise), else
   the class it is based on, else (PROVISIONAL) the start of its name; a class of kind "other" is scenery when it is drawn with a
   scenery model.
6. Click a ship you know well. Its form opens on the right, under "Basics", "Combat", "Movement" and so on.
7. Change one number whose effect you can see, for example "Core hit points". The field now says "changed", the
   ship has "⏺" before its name and the tag "[changed]" (it goes back to "[original]" if you undo every change), and the top bar
   says "⏺ 1 unsaved".
8. Click "Save". The bottom line says "Saved 1 file.", and the "⏺" goes. The mod is checked again; the
   counts at the top right should read 0 errors.
9. Click the "Play-test" tab.
10. Next to "Map", click "(choose a map)" and choose a map under "Skirmish maps: your ship is used"; type part of its name to
    shorten the list. Next to "Ship", click "(no ship chosen)" and choose the ship you changed (it reads "(changed)"). The line
    under them says "A battle straight on ...: ... is your ship, against the game's default enemy ships."
11. Click "Play-test". The editor checks the mod, then the game opens on that map with your ship. Close the game when you are done.
12. To take your change back: on the Ships & bases tab, select the ship and click "Revert to original", then "Save". Or press Ctrl+Z
    ("Undo") before you save.

You have made a mod. Chapter 8 explains how to share it.

## 4. A new ship from your own model

You need a 3D model you made yourself, saved as a binary glTF (`.glb`), for example exported from Blender. Never use a model
taken from the game: the editor refuses a file identical to one of your game's models, and sharing a game model is not allowed
even if you changed it.

### Make the ship

1. Open or make a mod (chapter 3, steps 1 to 4).
2. Click the "Ships & bases" tab, then open "New ship..." under the list.
3. Type the new ship's id in "Id", for example `Ship_Test`.
4. Pick the ship's "Race": Navy, Pirate or Procyon. It picks the crew's faces and voices, outfits, sails and trails. The next
   button stays greyed out until you pick one.
5. Click "New ship from your own model (.glb)..." and pick your model. The bottom line says "Copied the model into the mod; set
   the ship's values and save." The new ship is selected and tagged "[added]". It passes the check as it is: every field marked
   `*` under "Required" starts filled in, the core's hit points with the value the game works out from your model and the physics
   with the engine's default numbers.
6. Change the values you want. Hover a label to read what it is.
7. Click "Check" at the top right. The Problems drawer lists anything still wrong; each message also shows under its field.
8. Click "Save".

**Its name in game.** Type the name the game's menus show in "Name in game", under the ship's id, and press Enter or click
elsewhere. The box shows the ship's current name, also for one of your game's ships (with none, it says what
the menus show then: the id made readable). The editor writes two files of your mod,
as one undo step: the ship's `display_name` (an id such as `MOD_MY_MOD_SHIP_TEST_NAME`, or the id your mod already gave it) and
that id's text in `menu/strings.json`. One of your game's ships gets an id of its own, so the game's text, which other screens
may use, stays as it was.

To make a ship from an existing one instead, open "New ship...", type the "Id", choose the ship under "Based on" and click
"Create". The new ship starts with all the values of the one it is based on, and your mod saves only what you change. You can
also right-click a class in the list (a ship, a base, an asteroid or other scenery) and click "Duplicate": it opens the section
under the list as "Copy of Ship_A", with that class fixed under "Based on" and a free name such as `Ship_A_copy` in the "Id" box.
Change the name if you like, then click "Create"; nothing is made before that. Close the section to give up the copy. Under the box, the editor says at once why a name cannot be used: characters other than
letters, digits, `_` and `-`, or a name already taken (by a class, a folder under `ships/`, or an entry of a per-type table such as
the collision or the dock points). The new class is tagged "[added]", before and after you save it (only
your mod has it); its "Revert to parent" takes your changes back to the ship it is based on. A duplicate of a base, an island or an
armed asteroid is what the original is in the game, whatever its name, and shares the original's collision, dock points and other
per-type entries until you give it its own.

**Removing what a ship inherits.** In a ship your mod changes or bases on another, a gun mount (or another entry) the parent has
can be removed too: open it and click "Remove" (on a one-line entry, under "..."). Your mod's file then lists it under `unset`,
and the game leaves it out of the ship. Adding an entry of that name back takes it out of that list.
The same works for a gun or bullet based on another (chapter 5). Only an original entry of `guns.json` or `bullets.json` your mod
changes in place cannot lose a key: saving says so, and the key stays.

### Delete a ship of your mod

A ship only your mod has (tagged "[added]", for example a duplicate you no longer want) can be deleted from the editor:

1. Select it in the Ships & bases tab and click "Delete ship..." under its name, or right-click it in the list and click "Delete ship...".
2. A window lists the folder that goes (`ships/<id>` in your mod) and every file in it, and says that deleted files cannot be brought
   back with Undo. If other ships of your mod are based on it or use its model, or a mission of your mod places it, the window
   lists them too: they are not changed, and the check shows what no longer works. "Cancel" is then the default button.
3. Click "Delete" to remove the folder, or "Cancel" to keep everything. The bottom line says what was removed; the next ship in the
   list is selected.

A ship you started and never saved has no files: the same window says so, and deleting drops it. One of your game's ships has no
"Delete ship...": "Revert to original" takes your mod's changes to it back instead.

### Place its points in 3D

Guns, engines, wakes, flags and the other points sit on the hull. You place them in the 3D view.

1. With your ship selected, click "3D view" at the top of the Ships & bases tab ("Form" goes back). The hull appears, with the controls
   on the right. Each hit layer the game builds the ship from has its own colour; a part of the model that is no hit layer is grey.
2. Turn the view with the right or middle mouse button held down; zoom with the wheel.
3. For a gun mount, first choose its gun in the box "A new mount gets:" above "Add": the "Gun" (the same list
   as in a mount's details) and the "Firing arc (degrees)" (it starts at the arc of the ship's last mount, else 90, a PROVISIONAL
   starting value). With "gun" chosen beside it, "Add" stays greyed out until a gun is chosen, because the game refuses a mount
   without one: every mount is placed complete.
   Then click "Add". The list beside it says what it places: "gun" (the default), "engine", "wake", "flag" and the others. No name
   is needed first. The panel says what a click does, for
   example "Click the hull to place a gun mount with Gun_X (named Mount_1, rename it after). Esc stops." Esc, or "Add" again,
   stops placing; another kind chosen in the list while placing places that kind instead.
4. Click on the hull where the point goes. It appears in the list of points on the right, selected, with the name the panel
   said. The name follows the ship's own naming when its points are numbered (after `Gun_Port_2` comes `Gun_Port_3`), else
   `Mount_1`, `Mount_2`, and so on.
5. To move a point, click it (or its line in the list). Three arrows stand out of it, named at their tips in the view and in the
   panel's "Arrows:" line: red "starboard", green "forward", blue "up". Drag one to move the point along that line only (the
   pointer turns into a hand over an arrow, and a label shows how far it went). A click on the hull puts a point on its surface;
   the blue "up" arrow then lifts it above the hull or sinks it into it, and it stays where you drop it. Seen from straight
   above, the up arrow points at you: turn the view to the side first. A gun mount also has a yellow ring, "turn": drag around it
   to turn the mount (its arc follows). One drag is one step for "Undo".
   Moving or turning a mount that only the ship's model has (the ship's file has no entry with its place yet) writes a whole
   mount into the ship's file: the gun and the firing arc it does not give already come from the box "A new mount gets:", as for
   placing a gun. Without a gun chosen there the move or turn is refused, the status line says why, and nothing is written.
6. "tow (tower)", "tow (towee)", "homing" and "boarding" work the same way (those points have no name; boarding points are listed
   as "point 1", "point 2"... under "boarding"). For crew, choose its kind ("crew walk", "crew gun"...): the place is named
   `Crew_<kind>_1` and so on.
7. Add at least two guns, an engine, a wake and a flag, then click "Save".

The list of points groups them by kind, each heading with its count; click a heading to fold it, and type in the box above it to
find a point by name or kind. A gun mount reads its weapon bank beside its name ("bank 2"). Above the list, a box per kind of
point the ship has shows or hides that kind, in the view and in the list; "Only gun" (the selected point's kind) hides the others,
"Show all" brings them back, and "Hide labels" draws no names in the view.

Gun mounts are drawn in the colour of their weapon bank, as the game gives it (the bank the mount names, else the weapon-panel
slot the game picks): mounts of one bank share a colour.

### The selected point's details

Under the list of points, the selected point shows its details. Each change is one step for "Undo", and the Form view shows it
too.

- "Name": type a new name and click "Rename" (or press Enter). A name another point of the same kind has is refused, and the
  reason shows under the box. Some names cannot change, and the panel says why under the name instead: a point only the model
  has, a gun mount (or engine) named after one of the model's own points (renaming it would detach it from that point), and a
  mount the original ship already has (a mod cannot take a mount away, so it cannot rename it).
- For a gun mount: "Gun" (a list of every gun, your game's and your mod's, grouped by mount type; type in its box to filter; your
  mod's guns read "(added)" or "(changed)"), "Firing arc (degrees)" and "Weapon bank" (not set: the game uses the nearest free
  slot). Above the gun, the bank as the game reads it ("Bank 2", in the bank's colour) and the other mounts of that bank. The Arms
  screen swaps a whole bank's gun at once, so a gun chosen here is fitted on every mount of the bank ("Fit on: whole bank", the
  default); choose "this mount" to change one mount only. After a check of the mod (Save, or "Check"), its warnings about the
  mount show here too, such as a bank whose mounts carry different guns. Under the gun, its mount type ("Mount type: Medium Mount") and what the Arms screen offers in its place on
  a ship of this race ("The Arms screen offers in its place: Gun_A, Gun_B."), or "Fixed: cannot be swapped on the Arms screen."
  The list is the skirmish Arms screen's: the campaign's offers only those with a Victory Point Cost that the run has
  unlocked. A mount has no size of its own: light, medium or heavy is the fitted gun's mount type.
- "Starboard", "Forward" and "Up": the position, in the colours of the arrows in the view. Drag a box or click it and type.
  "Heading" (gun mounts): degrees from facing forward, the same as dragging the ring.
- "Delete point". It is greyed out, with the reason on hover, for a point the ship's file cannot take away (one of the model's
  own gun mounts, or a mount the original ship has).

Limits:

- Boarding points (where the boarding fight plays; a base is boarded only near one) are the ship file's `boarding` list, in the
  ship's own frame like every other point. The list replaces the model's own boarding points, so the first one you add, move or
  delete writes the model's points into the file with the change. A ship or base your game's boarding table
  (`data/boarding.json`) lists keeps the table's points and the game ignores the list (the mod check warns, and the 3D view's status
  line says so when it opens one); the list is for the mod's own ships and bases.
- An add button that is greyed out says why when you hover it.

## 5. A new gun and bullet

A gun fires a bullet, so make the bullet first. A new gun or bullet is always based on one that exists (an original one of your
game, or one of your mod): it starts with all of that entry's values, and your mod saves only what you change. So the game never
gets a half-filled entry, and your mod carries only the fields you change (a list you change, such as a damage row, is saved
whole).

### The bullet

1. Click the "Weapons" tab, then "Bullets" at the top ("Guns" switches back).
2. Under the list, type a name in the "Name" box, for example `Bullet_Test`.
3. In "Based on", pick the bullet to start from, then click "New bullet". The bullet opens in a form on the right with the values
   of the one it is based on. Each field shows whether it is unchanged, changed or added, and "Reset to parent" takes a change back.
4. Change what should differ.
5. Click "Save".

Right-click an entry and click "Duplicate" to fill these boxes for a copy of it: "Based on" is that entry and "Name" a free name
such as `Bullet_Test_copy`. Change the name if you like, then click "New bullet"; nothing is made before that. Under the box, the
editor says at once why a name cannot be used (starting with `$`, or the name of an entry the table has). "Duplicate
selected" makes a copy of the selected entry under the name typed. A copy is based on its original, so a later change of that entry
reaches the copy too. At the top of the form of an entry only your mod has, "Extends entry" picks another entry to
base it on; it lists only entries that would not make a circle.

### The gun

1. Click "Guns" at the top of the Weapons tab.
2. Type a name in the "Name" box, for example `Gun_Test`, pick a gun in "Based on" and click "New gun".
3. At the top of the gun's form, "Bullet" is a list of the bullets: choose yours.
4. Change what should differ. Gun fields have plain names (for example "Muzzle speed" for `MuzzleSpeed`); hover them for what they
   mean where the game's description has it.
5. Click "Save".

Some fields are OpenProcyon's own, not the original game's (hover a field: it says so): a gun's "Icon", "Name", "Lob cursor" and
"Lob marker", a beam; a bullet's "Cluster", "Detonate on click", "Gravity well" and "Repair". Left out, the game fills some in: a
gun's icon and name come from its name, its lob cursor and marker from its bullet. The form shows the value the game will use, for
example `WeaponBar_GunIcon_Cannon_Heavy (filled in from the gun name)`; "Set" writes it so you can change it. A gun based on another
takes that gun's icon whatever its own name, and keeps its own name on the Arms screen.

### A model of your own

The model fields of a gun ("Base mesh" and "Barrel mesh" under "Turret model", and "Lob marker") and of a bullet ("Model") list
every model of your game and your mod, under the folder each is in, with `weapons` first. Any model works, a whole island included.
To use one you made, click "Import..." beside the field and pick a binary glTF (`.glb`): the editor copies it to your mod's
`models/weapons/` and the field names it. The game finds a model by its file name, so the editor refuses a name your game or your
mod already has in another folder; importing a file of the same name again replaces your earlier copy. A `.glb` you put under your
mod's `models/` yourself is listed too.

### A shell that splits (cluster)

A bullet's "Cluster" list makes its shell split in flight, one item per split. In the bullet's form, click "Show all fields", open
"Cluster" and click "Add item". In the new item set "Child bullet" (the bullet it splits into), then the others you need:
"Children" (how many), "Spread shape" and "Spread angle", and "When": `apex` (the top of the arc), "Time" (seconds of flight) or
"Distance" (from the aim point), picked in its list. The engine's `mods/canister-shot` is an example: a bullet based on the heavy
cannonball that bursts after one second into a level fan of seven light ones, and a gun based on the heavy cannon that fires it.
A bullet's "Used by" (under its name) lists the bullets that split into it, a Nova mortar's own split included.

### Delete a gun or bullet

A gun or bullet only your mod has (tagged "[added]") has "Delete gun..." (or "Delete bullet...") at the top of its form, and in the
list's right-click menu. While anything still uses it, the editor does not delete it and lists what does (the game's own list, with
your unsaved changes, new ships and maps not saved yet included): the ships whose mounts fit the gun, the missions that offer it on the Arms screen, the computer captains' gun
list (`data/ai/weapons.json`), the guns that fire the bullet (also through the gun they are based on), the maps that lay the bullet
as a mine, the missions and skirmish scripts that lay it with a "Place Mines" action or whose dragons breathe it, the bullets that
split into it, and the entries based on it. The same list is under the entry's name ("Used by"). Change those first. A
delete is one step: Undo brings the entry back. Original guns and bullets cannot be deleted; "Revert ... to original" takes your
change of them back.

### Mount it on the ship

1. Click the "Ships & bases" tab, select your ship and click "3D view".
2. Click a gun mount you placed (or its line in the list). In its details, choose your gun in "Gun" (type part of its name in the
   list's box to find it) and set "Firing arc (degrees)". For mounts still to place, choose the gun under "A new mount gets:"
   before you click "Add" (with "gun" chosen beside it).
3. Click "Save". Each gun shows its facing and arc in the view.

The Form view has the same fields under "Guns" ("Gun", "Arc deg"), but no "Add" there: a new mount is placed in the 3D view,
complete with its gun and arc. The form says so where its "Add" would be.

A ship's guns whose mount type is "Non-Selectable" are part of the ship. They are listed under "Fixed guns" and left out of
"Guns"; tick "Edit fixed guns" to change them like any other. The 3D view has the same "Fixed guns" list and switch: there they
are drawn, and picked but not dragged until it is ticked.

## 6. A skirmish map

The "Maps" tab has the list of maps on the left, the plan in the middle and the map's settings on the right. The toolbar above the
plan has labelled groups: "View", "Snap", "Add" and "Selection". The line under the toolbar always says what a click on the plan
does now; the line under it shows the last message, or in red why something was refused.

### Make the map

1. Open or make a mod, then click the "Maps" tab.
2. Under the list, type an id in "new map id", for example `my_skirmish`, and click "New map". The plan opens on a map that plays at once:
   it is no campaign map (so the skirmish lobby lists it), "Open map" is ticked, and it has two playable players ("Player 1" and "Player 2") on two teams ("Team 1",
   Navy, and "Team 2", Pirate), their starts on either side of the centre, facing each other (PROVISIONAL: halfway to the edge, a
   plain starting value). You can play-test it straight away, then change what you like.
3. On the right, open "Map settings". Set the "Name" (the lobby shows it), a "Description" and a "Sky".

You can also click an original map and change it; your mod then saves only what you change. To find your way on the plan, click
"Legend" at its top right.

### Place scenery

1. In the "Add" group, click "Scenery...". The "Scenery" window opens over the plan and stays open while you work. Its list is
   in groups: "Your mod's models" first, then "Bases", "Islands", "Asteroids", "Wrecks" and "Other" (the group is the type's kind,
   as the game reads it). Type in "search" to find a type. Next to each name: how many of your maps use it, whether it has dock points,
   and "no collision" when ships would sail through it.
2. Click a name. For a base, also choose whom it belongs to in "Belongs to" under its picture (an armed base needs an owner; see "Make a base"). The window shows the model from above at true size (lighter is higher), with its size in units; the cross is the
   point that lands where you click.
3. Move the pointer over the plan: the type's outline follows it, at true size, where a click would put it. Click to place it.
   Hold Shift while clicking to place more than one; Esc stops. Click the name again to place another.
   Placed scenery is drawn at its true size from above, under its dot, in the colour of its kind (bases, islands, asteroids,
   wrecks, other: see "Legend"), so you can see what overlaps. The outline is the model's outer edge, filled in; scenery too small
   to see at the current zoom, or whose model is still being read or is missing, shows only its dot.
4. Click a thing to select it (click its dot, not its outline), or drag a box around several (Shift adds to the selection, Ctrl adds or removes one).
5. Drag a selected thing to move it. Drag the orange handle above it to turn it, or use "Turn" with the number of degrees next to
   it. "Duplicate" copies the selection a little to the side; "Delete" (or the Delete key) removes it.
6. In "Snap", untick "Grid", "Angle" or "Objects" to stop moved things landing on the grid, on round angles or on each other.

To use a model you made as scenery, click "Import scenery model (.glb)..." in the "Scenery" window and pick a `.glb` file. It
becomes a type of your mod named after the file (so name the file as you want the type to be called: letters, digits, `_` and
`-`), is copied to your mod's `models/scenery` folder and is shown in the window under "Your mod's models", ready to place. In the
same step the editor has the engine make its collision from the model (its entry in `data/collision.json`, as "Generate collision"
does: every mesh but damaged stand-ins, or only the meshes named `Collision...` when the model has any), so ships and shells hit
it; the collision is written with your next Save. The window refuses, and says why, a file it cannot read as a model, a model with
no triangles, a model the engine makes no collision of, a copy of one of your game's models, and a name your game or your mod
already uses for scenery (the new type would take that one's collision and dock points); nothing is copied then. Undo takes back
the collision only, not the copy: delete the file from the folder to remove the model, and, once saved, its entry from
`data/collision.json` too (until then the name stays taken). Under the picture, the window says what the new type still lacks: "No dock points yet",
with where to add them (see "The 3D view of a map"), and "No collision yet" if you undid it.

"Selected" at the top of the right column says what is selected. With one thing selected it has number boxes: "x", "y" and
"Height" for where it is, and "Heading" (degrees clockwise from the top of the plan) for which way it faces; mines have no
heading. Drag a box or type a number: a typed number is used as it is, not snapped to the grid, and one drag of a box is one Undo.
A tilted object keeps its tilt when its heading changes. With one base or armed asteroid selected (a type the game gives an
owner) it has "Belongs to": choose the player whose side the base fights for, or "nobody" (a base of
nobody never fires). The list is the map's players; on a mission's map it is the mission's players. The plan writes the owner
after the base's name. A player who owns a base cannot be deleted, here or in the Missions tab, until the base is given to
someone else. (PROVISIONAL: which types take an owner, and what the game does with it, are read in the engine's source, not
yet played.)

### Make a base

A base (a tower or camp that fires for its owner and can be boarded) is a scenery type with a ship class of the same name. The class has no hull model of its own: the game draws the base with its scenery model and takes its hull parts and
points from it.

1. On the Ships & bases tab, open "New base...". Type the name (any name of your own; your game's bases are named `Base_...`) and
   choose the race. A name that does not start with `Base_` gets the keys that make it a base (`kind`, `takes_owner`, `armed`) its name does not
   already give.
2. Pick the model: "New base from your own model (.glb)..." copies a `.glb` you made into the mod as the base's scenery model
   (`models/scenery/<name>.glb`, with its collision, as "Import scenery model" does), or, when you imported a model of that name
   already in the Scenery window, "Use the mod's model <name>" uses it. The editor writes `ships/<name>/ship.json` with the
   scenery model (`scene`), the race and what the game needs to load it (its core hit points as the game works them out from the
   model); it is saved with your next Save. A copy of one of your game's models is refused, as for scenery.
3. With the base selected (under "Bases" in the list), click "3D view": the base's scenery model is drawn. Your game's bases,
   islands and asteroids show theirs too; their points are all in their `ship.json`, none come from the model. Their hit layers
   (the coloured parts the mouse picks out, and the "N layers" count) are those of their `geometry.json`, as the game takes them;
   the parts of the scenery model that are no hit layer (cranes and the like) are drawn grey behind. Choose a gun in "A new mount gets:" and use "Add
   gun" for its guns, and "Add boarding point" for where boarders cross (see "Place its points in 3D"). A base with no gun stays
   plain scenery: it never fires and cannot be boarded.
4. Dock points: in the Maps tab's 3D view, tick "Scenery points", select a placed base and click "Add dock point" (see "The 3D view
   of a map").
5. Save, then place it on a map (below).

To place a base, pick it in the Scenery window as any scenery, then choose "Belongs to" under its picture: the player whose side
it fights for, or "nobody". A base whose ship class has guns is not placed for nobody (it would never fire): the click says why
and nothing is added. A base with no ship class, or one with no guns, is plain scenery to the game (some of your game's own maps
have such bases): it is placed, for nobody if you like, and the problems list then shows the game's warning about it. A placed
base gets an id, so script rules and end conditions can name it. (PROVISIONAL: which names make a base is the
engine's reading of the original's type names.)

### Players and starts

A new map already has two playable players on two teams. To add another:

1. In the "Add" group, click "Player", then click the plan where that player's start goes. The new player is playable and on a
   team of its own, made in the same step (one undo takes both back). On an original map you change, whose teams cannot be added
   to, it goes on the first team instead (on a map with no team, on none, and not playable).
2. On the right, open "Players and teams". Select a player in the list to change its "Team", "Playable" and the rest.
3. For each team, choose a race in its "race: ..." list. The game's own check reports a team without a race as an error.
4. "Set start on plan" moves the selected player's start; you can also drag a start on the plan.

"Formation preview" draws roughly where a player's ships will stand (PROVISIONAL: which ships a slot gets is the lobby's).

### A nebula and mines

1. In the "Add" group, click "New nebula". Click its corners on the plan, then the first corner again to close it (or click "Close
   nebula").
2. On the right, under "Nebulae", choose it in "Pick a nebula...". Tick what it does ("Cloud", "Drains", "Hides ships", "Storm",
   "Lightning", "Winds", "Meteors"), rename it, or "Delete nebula". Drag its corners on the plan; click an edge to add a corner;
   click "Done" when finished.
3. For mines, click "Mine..." and choose a type, then click the plan. Shift keeps placing; Esc stops.

### Set fleets: ships on the map

A map that is not open (the "Open map" box under "Skirmish" is off) gives each player a fixed fleet: the ships placed for that
player on the map.

1. In the "Add" group, choose whose ship it is in the "owner..." list and its type in the type list next to it (the ships of your
   game and of your mod; bases, islands and asteroids are placed with "Scenery..." instead). The "Ship" button stays greyed until both are chosen; hover over it to see what is missing.
2. Click "Ship", then click the plan where the ship goes. Shift keeps placing; Esc stops.
3. The plan labels each ship with its owner, for example `Ship_A #3 (Alpha)`. Select, drag, "Duplicate" and "Delete" work as for
   scenery.

A set fleet faces its player's start direction, so a placed ship has no heading of its own: the plan and the 3D view draw it
facing that way, and the turn buttons and handle are not offered for it. To turn a fleet, turn its player's start.

The checklist under "Skirmish" says which playable players still have no ships. A map that has a mission does not take ships
here: a mission's ships are in the Missions tab.

### End rules and the lobby

1. On the right, open "Skirmish".
2. "Campaign map" is unticked on a new map: the lobby lists every map that is not a campaign map and has no mission. A new
   mission's map is ticked. "Open map (the players assemble their fleets)" is ticked on a new map. Leave "Open map" ticked to let the players pick their fleets in the lobby, or untick it for set
   fleets: then each playable player gets the ships you place for it (see "Set fleets" above).
3. Read the checklist under them. A red `[ ]` line must be fixed before the map can be played in the lobby; a yellow one should
   be. Each says what to do. The red lines are the game's own lobby check (the same one the game runs when it lists the map and
   starts it): no players, no playable player, no opponent, a set-fleet player without ships, a team without a race on an open
   map. The yellow lines (a player without a start, a map without a name) are the editor's advice.
4. "How the game ends": the map's script decides, with its rules. A map without a script ends when no enemy ships are left. To
   choose the end, click "Make a script and edit it in the Missions tab" under "Script rules" and add a rule there: an end
   condition (such as "Skirmish Game Complete" or "No Human Controlled Ships Remain"), then actions that name the winners ("Team X
   Wins" or "Remaining Team Wins") and end the game ("End Game", with the winners' and losers' messages and "Show Stats Screen").
   Original maps keep end rules in `map.json` under `victory`: the game no longer reads them, and the section says so.
5. Under "Play", set "Computers", "Points" and "Fleet limit", then click "Save" at the top left.
6. Click "Play in lobby". The editor switches to the Play-test tab and plays the map through the lobby with those settings (the
   lobby screen itself is skipped).

"Script rules" makes a skirmish script for the map ("Make a script and edit it in the Missions tab"); chapter 7 explains the rule
editor. "Words" holds the texts and speech a script uses.

### The 3D view of a map

"3D view" in the "View" group shows the map with its models. There you can select things and drag the blue arrow to change a
selected thing's height; "Duplicate", "Delete" and the turn buttons work as on the plan. To move things sideways or place new ones,
switch back to "2D plan": in the 3D view the "Add" group is greyed out. The one thing the 3D view adds is "Scenery points": with one scenery object of your own mod selected, it places dock points and crew places on its
model, and "Generate collision" makes collision for it.

### Delete a map of your mod

A map only your mod has (tagged "[added]") can be deleted: select it and click "Delete map..." next to "Refresh" under the list, or right-click it
in the list and click "Delete map...". A map and its mission share one folder, so this deletes the mission of that id too. The
window lists every file of `maps/<id>` in your mod (map, mission, words, pictures, sounds) and says that deleted files cannot be
brought back with Undo. If the campaign order lists the mission, the id is taken out of the list in the same step (save to keep
that). Maps of your mod based on it are listed, not changed. "Delete" removes the folder and shows the next map; "Cancel" keeps
everything. Your game's maps have no "Delete map...".

## 7. A mission

The "Missions" tab has the list of missions at the top, then five pages: "Rules and plan", "Ships and players", "Tasks and the
end", "Speech and messages" and "Campaign", with "Play-test this mission" at the end of the row.

A mission happens on a map of the same id. If your mod already has a map with that id (made on the Maps tab), the mission uses it;
otherwise the editor makes a bare one. To give a mission scenery, make the map first.

### Start a mission

1. Open or make a mod, then click the "Missions" tab.
2. Type an id next to "New mission", for example `my_mission`. More boxes appear below it:
   - "On map": the map the mission is played on. "a new blank map" (the default) starts an empty map of the mission's own. Or
     pick an existing map from the list the Maps tab shows, for example one of your game's: the mission's own map then builds on
     it (it `extends` it), so the map you picked is not changed. Save a map you made or changed before you pick it: Create
     stays greyed out until it is saved. When the mod already has a map with the mission's id, the box shows "its map" and the
     mission is played on that map. The mission's map is marked a campaign map ("Campaign map" under "Skirmish" in the Maps tab),
     so the skirmish lobby does not list it, even if the mission is deleted later.
   - "Your player": the name of the side you fly, for example `Navy`. It becomes the mission's first player and the human's
     start.
   - "Ending": how the mission ends, one of the game's ending templates that a mission without areas or points yet can use:
     "Sink a group to win" or "Survive a time to win" (lost when your group is sunk first). Fill in the boxes it shows; those
     marked `*` are needed. A box that asks for a group takes a player's name: a name that is not your player becomes a second player (an enemy, until "Alliances" says otherwise).
3. Click "Create". It is greyed out, with the reason under it and in its tooltip, until the id, your player and the ending are
   given. The mission opens on "Rules and plan" with its players, the ending's rules and task, and its map. Endings that need an
   area or a point ("Reach a point", "Escort to a gate") are added later with "+ Template" once the mission has them.

### Ships, players and groups

1. Click "Ships and players".
2. Under "Players" are your player and any other the ending named; click "Add player" for more. Rename them in their boxes if
   you like. Under "Alliances", a pair that is not ticked are enemies.
3. Under "The human's start", "Player" is the player you fly as (your player from "New mission"); change it here.
4. Under "Ships", click "Add ship". Choose its "Type" (a ship of your game or your mod; not a base's or an island's class) and its "Owner" (a player), and give it a
   "Name". Add a ship for the other player too.
5. Under "Groups", click "Add group". Open it, rename it, and add your ship with "Add member...". Rules and templates talk about
   groups, not single ships.
6. The line under the ships says which ship the human flies.

### The plan: areas and points

1. Click "Rules and plan". The plan is on the right of the rule list.
2. Drag the ships to where they start.
3. Click "Add volume", then click the plan: a three-cornered area appears. Drag its corners to shape it; "Add vertex" adds one.
   Type a name in "New name" before you click the plan, or one is chosen for you.
4. "Add point" places a single point the same way. Paths, point sets and map text work alike.

### Rules from a template

1. On "Rules and plan", click "New rule from template".
2. Choose a template, for example "Reach a point". Its fields appear; those marked `*` must be filled in.
3. For "Reach a point", choose your group in "Group that must arrive", your volume in "Area to reach" and your point in "Objective
   point shown". Keep or change "Task name" and "Task text".
4. Click "Expand". The rules and the task are added to the mission as one step: one "Undo" takes them all back.

The other templates are "Ambush on arrival", "Cutscene", "Dialogue", "Escort to a gate", "Failsafe", "Sink a group to win" and
"Survive a time to win". Hover one to read what it does. What a template adds is ordinary rules and tasks: change them freely afterwards.

### Rules by hand

1. Click "New rule". Name it in the box next to "Rule ...".
2. Click "Add condition" and choose when it fires; "Add action" and choose what it does. Type in the search box to find one.
3. "Run once" and "Active" are switches on each rule in the list. "Has problems" shows only the rules with problems.
4. A click on a thing on the plan shows only the rules that use it; the chip "Uses ... ⊗" shows them all again.

### Tasks and the end

On "Tasks and the end", each task has a "Name", a "Text" the player reads, "Active" (shown from the start), "Required", and the
conditions under "Complete when" and "Fail when". Tick "The required tasks end the mission" for the usual
ending: every required task done wins, a required task failed loses.

### Speech and messages

On "Speech and messages", type a name and click "Add" under "Speech". Open the line and type its "Text". For a spoken line, tick
"spoken" next to "Duration", click "Choose..." next to "Copy in" and pick your own `.ogg` file (or type its path in the box and
click "Copy to the mod"), then "Read from the .ogg" sets the length. "Face" chooses who speaks. "Messages (end texts)" and "Ship names" work the same way. The "Dialogue"
template plays three speech lines one after another.

### Play-test the mission

1. Click "Save".
2. Click "Play-test this mission". The editor switches to the Play-test tab and starts the mission.
3. When the game ends, the tab shows how it ended ("Victory", "Defeat" or "Left before the rules ended it") and a table of the
   rules: whether each "Fired", how many "Runs", the "First" and "Last" time it ran, and whether it is still "Active". A rule that
   never fired is marked "never" in yellow.

### Delete a mission of your mod

A mission only your mod has (tagged "[added]") can be deleted: right-click it in the list of missions and click "Delete
mission...". The window lists the files that go (`mission.json` and `media.json`) and says what stays: the map (`map.json`) and the
folder's other files (speech, pictures), so the map can be used again; delete it on the Maps tab if you want it gone too. If the
campaign order lists the mission, the id is taken out of the list in the same step (save to keep that). Deleted files cannot be
brought back with Undo. Your game's missions have no "Delete mission...".

### Campaign order

The "Campaign" page (also shown when no mission is open) lists the order your mod's missions are played in. A new mission is
added to the end. Use "Up", "Down" and "Remove"; missions under "Not listed" follow the listed ones by id, and "Add to the
campaign" lists one.

An original mission can be opened and changed like an original ship: your mod saves only the changes. A folded note at the top of
the tab says what is saved and what cannot be changed that way.

## 8. Play-test and share

### The Play-test tab

- The first line names the game it runs ("Game: OpenProcyon ...") with "Change..." to pick another and "Check again".
- "Map" and "Ship": click the box and choose from the list; type part of a name to shorten it. The lists hold your game's maps
  and ships and your mod's own, which come first and read "(added)" or "(changed)". An id the list does not have can still be
  used: type it and click "Use "..." (not in the list)" (or press Enter); a warning then says the game may not find it. The tab
  keeps the map and ship of each mod you open until you close the editor.
- The Map list is grouped by what the game does with the map (PROVISIONAL: read in the engine's source, not yet played):
  "Skirmish maps: your ship is used", "Other maps: your ship is used" (campaign maps without a mission, which the skirmish lobby does not list), and "Missions:
  your ship replaces the one you command" (a map whose folder has a `mission.json`). The mod's own maps come first in each group. Beside the chosen map its kind is named: "Skirmish map, open: players bring their fleets", "Skirmish map with
  its own fleets", "Not a skirmish map" or "Mission".
- A line under the pickers says what will happen (PROVISIONAL, as above). On a skirmish or other map: "A battle straight on <map>: <ship> is your ship,
  against the game's default enemy ships." With no ship chosen the game uses its default ship (the line names it). On a mission
  the mission places every ship, yours included; a ship chosen here replaces the class of the ship you command (it keeps its name,
  place and the rules that name it; the game refuses a lifeboat class): "A mission: <ship> replaces the class of the ship you
  command; the mission places every other ship." With no ship chosen: "A mission: it places every ship, yours included."
- "Play through the skirmish lobby": plays a skirmish map with "Computers", "Points" and "Fleet limit" instead of dropping your
  ship on the map. The Map list then puts the open maps first, under "Skirmish maps, open: your ship is used", and the other
  maps under "Other maps, not in the skirmish lobby: played straight, your ship is used". On an open map
  your chosen ship is your fleet: "Through the skirmish lobby: <ship> is your fleet; the computers assemble theirs." (with no
  ship, the lobby's Auto Assign builds one). The game takes the ship as it is: Points and Fleet limit are the computers' budget,
  not yours (PROVISIONAL: read in the engine's source, not yet played). A map with its own fleets gives every player the fleet it places, so the "Ship" is greyed out there and the line
  names the way out: untick the box, or choose an open map. Choosing a mission or another map unticks the box and greys it
  out: "Only a skirmish map can be played through the skirmish lobby." Through the lobby, a map or ship id with ";", "=" or ","
  cannot be sent: choose them from the lists.
- "Leave out your other mods" (ticked by default): the game loads this mod alone, without the other mods you have enabled in it.
  Untick it to test this mod together with them; the tab then lists which.
- "Save unsaved changes first" (ticked by default): the game reads your saved files, so this saves before starting.
- "Play-test" checks the mod with the game, then starts it. If the check finds errors, the game does not start: the tab lists
  them, with "Launch anyway" and "Cancel". "Stop" ends a game started from the editor.
- "Preview screenshot" starts the game on the map, takes one picture after the number of frames in "Preview at frame" (300 by
  default), closes it, and shows the picture in the tab. The picture is not put into your mod.

There is no multiplayer play-test: the editor starts one game on your computer.

### Export and the licence

1. On the "Mod" tab, under "Export", click "Export zip...". Unsaved changes are saved first.
2. Read what it says: the folder the zip is made from, how many files go into it and their size, what is at the top of the
   folder (each folder with its number of files, then the files; "and N more" after twelve), and any warning. Hidden files and
   folders (names starting with a dot, such as `.git`) and backups (ending in `~` or `.tmp`) are left out; a line says how many.
3. Click "Choose where to save..." and pick where the zip goes. With a warning, tick "I have read the warnings and want to export
   anyway" first.

Under "Export", a line says what the last mod check found ("Last check: 2 errors, 0 warnings."), or "Not checked since the
last change." after an edit, "Checking the mod..." while a check runs, or "Not checked yet."; its "Check the mod" button checks
the mod again. It is there to read before you share: errors do not stop the export. The problems list at the bottom of the window says what each one is.

The zip unzips into the game's mods folder, which sits next to the imported game in your OpenProcyon folder (PROVISIONAL: how
the game lists and turns on mods is the game's own; check its mod menu).

The `LICENSE` file that "New mod..." writes is a short notice, not the full licence text (PROVISIONAL). Replace it with the full
text of the licence you chose before you share the mod. The export warns only when there is no licence file at all.

### What you may share

- Share only what you made: your values, your models, your sounds, your maps and missions.
- Never share game files, files converted from the game, or copies of the game's data (a new or duplicated gun or bullet is based on
  the original by name and saves only the fields you change; a list you change is saved whole).
- Never share screenshots or videos that show the game's art (its models and textures), including the preview picture when it
  shows them.
- The export does not check what is in your mod folder. You are responsible for what you share.

## 9. When something goes wrong

The line at the bottom of the window shows the last message, cut short when long: hover it to read all of it.

| What you see | What to do |
| --- | --- |
| "Your game is not imported yet ..." (Start screen), "⚑ Your game is not imported" (top bar) | Install OpenProcyon and start it once; then "Check again" on the Start screen. |
| "Your game was imported by ...; this editor needs an import by OpenProcyon ..." | Start the OpenProcyon version it names; it offers to import again. Then "Check again". |
| "The OpenProcyon game was not found ..." or "Play-testing needs the OpenProcyon game, and it was not found." | "Locate the game..." (Start screen) or "Locate the game (...)..." (Play-test tab), and pick `openprocyon.exe` (`openprocyon` on Linux). |
| "... is not the OpenProcyon game. Pick ..." | You picked another program. Pick the OpenProcyon game itself. |
| "Your OpenProcyon game is version ...; this editor needs ..." | Locate the OpenProcyon of the version the editor needs. With another version, mod files may not mean the same. |
| "A setting names this game, so a game picked here is not used." | A setting outside the editor chooses the game (see chapter 12). |
| A label in yellow with `*`, "required, not set" | Set that field. It is one a new ship, gun or bullet must have. |
| "Unknown field: ..." | The field name is not one the game knows, often a typing mistake. Use "Fix" in the Problems drawer, or "Rename to" or "Remove" next to the field. |
| "⚑ N changed on disk" (top bar) | A file of your mod was changed by another program while you had unsaved edits to it. Click it: the Mod tab offers "Reload from disk" (take the other program's version) or "Keep my edits". |
| "... changed on disk: reloaded" (Mod tab) | Another program changed a file you had not edited; the editor took in the new version. Nothing to do. |
| "Save the unsaved files first (or undo them): opening another mod closes this one" | Save or undo, then open the other mod. |
| "The game was not started because the check found errors." | Fix the errors it lists, or "Launch anyway". |
| "Not started: the save did not write everything, and the game reads the files on disk." | Read the save's error before it on the bottom line, fix it, and try again. |
| "...: identical to the game's own model of ...; use your own model, or extend ... instead" | That model is the game's. Use your own, or base a new ship on that one ("Based on"). |
| "...: refused, it is inside the game import ..." | Your mod folder is inside your game's import. Make the mod in another folder. |
| "no LICENSE file: say under which licence others may use the mod" (export) | Add a licence file to the mod folder. |
| "folders a mod does not normally hold: ..." or "files a mod does not normally hold at its top: ..." (export) | The folder holds things that are not laid out like your game's files (photos, documents...). Check it is the right folder; move what is not the mod out of it. The export is still possible. |

Some things the editor cannot do yet:

- The Maps tab cannot place ships on a map; missions place ships on "Ships and players".

### Where the editor keeps its settings

The editor remembers the game you located, the list of recent mods (under "Recent mods" on the Start screen, with "Forget" for a
folder that has gone) and the GitHub update option. These are small files in an `editor` folder inside your OpenProcyon folder,
next to the imported game. Deleting that folder resets them; your mods and your game are not touched.

### Reporting a bug

Open an issue on the editor's [issue page](https://github.com/DeraymaekerThibault/OpenProcyon-editor/issues). Say:

- what you did, step by step, and what you expected;
- the exact message (hover the bottom line to read it whole);
- your system, the editor's version and the game's version (the "Game: OpenProcyon ..." line of the Play-test tab).

Never attach game files, files converted from the game, or screenshots that show the game's art: the project cannot take them.
A screenshot of the editor's panels, your own model, or a mod made only of your own work is fine.

## 10. Keyboard and mouse

| Keys | What they do |
| --- | --- |
| Ctrl+S | Save. Works while you are typing in a box. |
| Ctrl+Z | Undo. While a text box has the keyboard, it undoes your typing in that box instead. |
| Ctrl+Shift+Z or Ctrl+Y | Redo (not while typing in a box). |
| Ctrl+1 to Ctrl+6 | Show the Mod, Ships, Weapons, Maps, Missions or Play-test tab (not while typing in a box). |
| Delete | Maps tab, with the mouse over the plan or the 3D view: delete the selection. While editing a nebula: delete the picked corner. |
| Esc | Stop placing (Maps plan, 3D ship view, mission plan), stop drawing a nebula, or cancel a drag in progress. |
| Shift + click | Add to the selection. While placing scenery or mines: keep placing. |
| Ctrl + click | Add a thing to the selection, or take it out. |
| Enter | In a box with a button next to it ("new map id", "New mission", a new task or entry name): the same as the button. |

| Mouse | Plan (Maps, Missions) | 3D ship view | 3D map view |
| --- | --- | --- | --- |
| Wheel | Zoom | Zoom | Zoom |
| Right drag | Move the view | Turn the view | Turn the view |
| Middle drag | Move the view | Turn the view | Move the view |
| Left click | Select | Select a point, or place one | Select |
| Left drag | Move the selection, or draw a selection box | Drag a point's arrow (starboard, forward, up), or a gun mount's ring to turn it | Drag the blue arrow: height |

## 11. Glossary

- **Your game**: your own copy of *Treasure Planet: Battle at Procyon*, as OpenProcyon imported it. The editor only reads it.
- **Mod**: a folder of your own that changes or adds to the game. OpenProcyon loads it over your game.
- **Original**: a ship, weapon, map or mission as it is in your game.
- **Changed**: an original that your mod changes; the mod keeps only the changes.
- **Added**: something only your mod has.
- **Parent**: what a changed or derived entry is built on: the original, or the ship it is "Based on".
- **Required field** (`*`): a field a new entry must set before the game loads it.
- **Error / warning**: the game will not load that part / it loads, but something looks wrong.
- **Mount** (gun point): a named place on a ship's hull where a gun sits.
- **Volume**: an area drawn on a mission plan; rules ask whether ships are inside it.
- **Group**: a named set of ships and objects that rules talk about.
- **Rule**: "when these conditions hold, do these actions", in a mission or skirmish script.
- **Task**: an objective the player sees; "Required" tasks decide victory when the mission ends that way.
- **Template**: a ready-made set of rules and tasks you fill in ("Reach a point" and others).

## 12. For the curious

A mod is a folder of plain text files (JSON) and your own models and sounds. You never need to open them, but you can: the editor
notices when another program changes them. Each field's hover text gives its key in those files, and each problem's hover gives
the file and the field.

Two settings, read from the environment or from a `.env` file in the folder the editor starts from, override where the editor
looks: `PROCYON_ASSETS` names the imported game's folder, and `PROCYON_GAME_BIN` names the OpenProcyon game for play-testing (it
wins over "Locate the game"). The README has the details.
