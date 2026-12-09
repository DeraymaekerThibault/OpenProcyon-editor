# OpenProcyon Editor

The mod editor for [OpenProcyon](https://github.com/DeraymaekerThibault/OpenProcyon), the open-source engine for
*Treasure Planet: Battle at Procyon*: ships, weapons, maps and missions, edited with forms and saved as ordinary mod files.
Version 0.1.0 is made for OpenProcyon 0.3.0, whose map, mission and mod file formats are frozen as format 1: a mod made now keeps
loading in later engines. The plan is `docs/roadmap.md`.

## Download

The editor is a download of its own, beside the game's: on the
[releases page](https://github.com/DeraymaekerThibault/OpenProcyon-editor/releases) there is a Windows zip and a Linux tarball
(x86_64). Each holds the editor, its licence, the licences of the libraries inside it, `EDITOR.txt` and `editor-release.json`; no game content.

1. Install OpenProcyon of the same release line (0.3.x for editor 0.1.x) and start it once. Its first run imports your own copy
   of the game into the per-user folder, `%APPDATA%\openprocyon\assets` on Windows and `~/.local/share/openprocyon/assets` on
   Linux. The editor reads that same folder (it never writes to it); set `PROCYON_ASSETS` if you imported somewhere else.
2. For play-tests the editor starts the game. It finds `openprocyon` next to the editor or on your `PATH`; otherwise press
   **Locate the game** on the Start screen or in the Play-test tab and pick `openprocyon.exe` (`openprocyon` on Linux). The editor
   keeps that path in its per-user folder (`%APPDATA%\openprocyon\editor\game.json`). `PROCYON_GAME_BIN`, from the environment or
   a `.env` file in the folder you start the editor from, still wins over all of these.
3. Start `procyon-editor`.

A downloaded editor asks GitHub once at start whether a newer release exists; the status bar then links to it. The request
carries no personal data: its User-Agent is just `OpenProcyon-editor` (GitHub sees your address, as for any web request). Untick
"Check GitHub for a newer editor at start" on the Start screen or in the Mod menu, or set `PROCYON_UPDATE_CHECK=0`, and it asks
nothing. A build from source (`cargo run`) never asks: it has no `editor-release.json`.

## What it does

New to the editor? The [user guide](docs/guide.md) walks you through your first mod, then ships, weapons, maps and missions.

Open a mod folder, or make a new one, then use the tabs:

- **Mod:** new mod, open mod, the problems panel (the game's own `--check-mod`, shown by file), undo and redo, revert a file.
- **Ships & bases:** ship stats (and the classes of bases, islands, asteroids and wrecks) as a form or in 3D (the "Form | 3D view" switch), a new ship from a retail one or from a GLB model of your own, the ship in 3D with
  its mount points.
- **Weapons:** guns and bullets as tables.
- **Maps:** a 2D plan and a 3D view of a map. Place, move and turn scenery (retail types, or models of your own under
  `models/scenery/`), players and their starts, teams, nebulae, skies and lighting. Edit dock points, and give your own scenery
  collision made from its model. Make a skirmish map, including an open map where players assemble their fleets, with end rules
  and a skirmish script. Play it straight away in the game's lobby.
- **Missions:** rules with low-code forms and templates (reach a point, ambush, escort, sink a group, dialogue, cutscene), groups,
  ships, paths, volumes and the mission plan. Play-test a mission and see which rules fired.
- **Play-test:** start the game on the mod (`--mod`, `--map`), take a preview screenshot and check the mod. The Mod tab exports it
  as a zip to share.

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
so the editor can start the game for play-tests (it wins over the game picked in the Play-test tab). Both can go in an untracked `.env` next to `Cargo.toml` (plain `KEY=VALUE` lines;
the environment wins).
