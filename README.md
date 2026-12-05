# OpenProcyon Editor

The mod editor for [OpenProcyon](https://github.com/DeraymaekerThibault/OpenProcyon), the open-source engine for
*Treasure Planet: Battle at Procyon*: ships, weapons, maps and missions, edited with forms and saved as ordinary mod files.
It is in development: the editing below works and is tested, but the file formats are not frozen yet, so a mod made now may need
a change for a later engine version. The plan is `docs/roadmap.md`.

## What it does

Open a mod folder, or make a new one, then use the tabs:

- **Mod:** new mod, open mod, the problems panel (the game's own `--check-mod`, shown by file), undo and redo, revert a file.
- **Ships** and **3D ship:** ship stats as forms, a new ship from a retail one or from a GLB model of your own, the ship in 3D with
  its mount points.
- **Weapons:** guns and bullets as tables.
- **Maps:** a 2D plan and a 3D view of a map. Place, move and turn scenery (retail types, or models of your own under
  `models/scenery/`), players and their starts, teams, nebulae, skies and lighting. Edit dock points, and give your own scenery
  collision made from its model. Make a skirmish map, including an open map where players assemble their fleets, with end rules
  and a skirmish script. Play it straight away in the game's lobby.
- **Missions:** rules with low-code forms and templates (reach a point, ambush, escort, sink a group, dialogue, cutscene), groups,
  ships, paths, volumes and the mission plan. Play-test a mission and see which rules fired.
- **Play-test & export:** start the game on the mod (`--mod`, `--map`), take a preview screenshot, check the mod, and export it as
  a zip to share.

A retail map or file is edited as a diff: the mod keeps only what you changed, and the import is never written to.

**It contains no game content.** It reads only the assets you imported from your own copy of the game with the engine's
importer ([instructions](https://github.com/DeraymaekerThibault/OpenProcyon#getting-started-from-source)). Without them it still
starts and says where it looked.

Licence: GPL-3.0-or-later (`LICENSE`), because it links the GPL engine library. Mods you make with it are your own.

## Build

Requirements: Rust 1.97.1 or newer and, on Linux, the usual Bevy system packages (ALSA, udev, Wayland/X11, Vulkan).

```sh
cargo run              # open the editor
tools/check.sh         # format, lints and tests
```

Set `PROCYON_ASSETS=/path/to/assets` if your import is not in the engine's default folder, and `PROCYON_GAME_BIN=/path/to/openprocyon`
so the editor can start the game for play-tests. Both can go in an untracked `.env` next to `Cargo.toml` (plain `KEY=VALUE` lines;
the environment wins).
