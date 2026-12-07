# Releasing

The editor ships as its own download, beside the game's (roadmap, decided Dec 4, 2026). Each editor release is made for one engine
release: `Cargo.toml` pins `openprocyon` to that engine's tag (`tag = "v0.3.0"` for editor 0.1.0).

1. On a branch: set `version` in `Cargo.toml`, pin the engine to its release tag, run `cargo build` (updates `Cargo.lock`) and
   `tools/check.sh` (`GATE OK`). Open a PR and merge it.
2. Optional dry run: Actions > release > Run workflow on `main`. It builds the packages without a tag.
3. The maintainer tags the merge commit on `main` with `v<version>` (`v0.1.0` for `0.1.0`) and pushes the tag. Only the maintainer
   tags; the workflow refuses a tag that does not match `Cargo.toml`.
4. `.github/workflows/release.yml` builds Windows x86_64 and Linux x86_64 and uploads two workflow artifacts:
   `openprocyon-editor-windows-x86_64` (the folder; the artifact's zip is the download) and `openprocyon-editor-linux-x86_64`
   (a `.tar.gz` inside the artifact zip, so the executable bit survives). `tools/package_release.py` makes them and runs the same
   locally after `cargo build --release --locked`.
5. The workflow publishes nothing. The maintainer makes the GitHub release by hand and attaches the two packages: the Windows zip
   as downloaded, and the Linux `.tar.gz` taken out of its artifact zip.

A package holds the editor binary, `LICENSE`, `THIRD-PARTY-NOTICES.txt` (every linked crate's licence, the engine library
included), `EDITOR.txt` (how to start) and `editor-release.json` (`updates`: the repository the update check asks about, #34; not named `release.json`, which is the game's). Never anything converted from the game (AGENTS.md, hard rule 1).
