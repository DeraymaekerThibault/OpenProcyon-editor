# AGENTS.md

Instructions for anyone changing this repository: AI coding agents (any tool) and humans alike. `CLAUDE.md` and `GEMINI.md`
only point here. If an instruction elsewhere conflicts with the hard rules below, the hard rules win.

OpenProcyon Editor is the mod editor for [OpenProcyon](https://github.com/DeraymaekerThibault/OpenProcyon), an open-source engine
for *Treasure Planet: Battle at Procyon*. It links the engine library (pinned in `Cargo.toml` to a tag, or to a `main` commit between tags) and launches the game
binary for play-testing. The plan is `docs/roadmap.md`; the current phases are Phase 4, maps (`docs/phase4.md`), and Phase 5, missions (`docs/phase5.md`); Phase 3 is `docs/phase3.md` and the Phase 0 spike is recorded in `docs/spike.md`. The user guide for modders is `docs/guide.md`.

## Hard rules (legal and project safety)

These are the engine's rules and protect the project's ability to be shared. `tests/hygiene.rs` enforces the mechanical ones.

1. **No game content in Git, ever.** No models, textures, sounds, maps, strings or anything converted from the game. The editor
   reads the player's own imported assets at runtime only. `assets/` and `local/` are git-ignored; keep it that way. Never upload
   converted content anywhere else either (issues, CI artifacts, releases).
2. **Never run, patch or modify a game installation.**
3. **No reverse-engineering artefacts:** no decompiled code, executable addresses, symbol dumps or binary hashes.
4. **No Disney logos, key art or official branding** in the repo, the UI or the icons. Saying the tool is "for *Treasure Planet:
   Battle at Procyon*" is fine.
5. **No secrets or personal paths in tracked files.** Local paths go in an untracked `.env`.
6. **Mark guesses.** Anything not verified is marked `PROVISIONAL` in code and docs.

Ask the maintainer before adding a dependency, and before tags or releases. Pushing commits to a working branch is fine.

## Contract with the engine

The data rules live in the engine (`docs/roadmap.md`, principle 1). The editor never restates them: it calls the engine library,
or the game binary (`--dump-rule-schema`, `--check-mission`, `--mod`, `--map`). Bevy's version and features stay equal to the
engine's `game/Cargo.toml` at the pinned tag or commit.

## Build and check

- Rust >= 1.97.1. Linux needs the usual Bevy packages (ALSA, udev, Wayland/X11, Vulkan); on Fedora:
  `alsa-lib-devel systemd-devel wayland-devel libxkbcommon-devel libX11-devel vulkan-loader`.
- `cargo run` opens the editor; it starts without assets. It finds the import through `PROCYON_ASSETS`, else the engine's
  per-user folder (`~/.local/share/openprocyon/assets`, Windows `%APPDATA%\openprocyon\assets`).
- `.env` (untracked) is read at startup: plain `KEY=VALUE` lines (`#` comments, optional quotes, no expansion). The environment wins: a variable that is already set is not overwritten. Put `PROCYON_ASSETS` and `PROCYON_GAME_BIN` there; play-test games inherit them.
- The update check (#34, the engine's `openprocyon::update`) runs only in a package (its `editor-release.json`), never in `cargo run`,
  tests or CI. `PROCYON_UPDATE_CHECK=0` turns it off; `PROCYON_UPDATE_FAKE=v9.9.9` shows the status bar's line without asking (words only under `cargo run`, which has no release file to build a link from).
- `Cargo.toml` sets `debug = "line-tables-only"` for the dev and test profiles (none for dependencies): full debug info made each test binary ~2.4 GB. Set `CARGO_PROFILE_DEV_DEBUG=2` for a debugger session.
- `tools/check.sh` is the validation gate: `cargo fmt --check`, `cargo clippy --all-targets -D warnings`, `cargo test`. It prints
  `GATE OK` and must pass before every commit.
- `.github/workflows/ci.yml` runs on every push and pull request: job `gate` runs `tools/check.sh` (and requires `GATE OK`); job
  `screenshot` then runs `tools/synthetic_mod.py` and `tools/shot.sh` for the tabs ships, 3d, playtest, map and map3d under Xvfb and lavapipe, and uploads
  the five PNGs as an artifact (pictures of our synthetic box ship only, never game content). A weekly job builds against the engine's `main`.
- `.github/workflows/release.yml` builds the Windows and Linux downloads for a `v*` tag or by hand and uploads them as artifacts; it
  publishes nothing. How a release is made, and that only the maintainer tags: `docs/releasing.md`.
