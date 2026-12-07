"""Package an editor download: the release editor binary, LICENSE, THIRD-PARTY-NOTICES.txt, EDITOR.txt and editor-release.json
(the repository the update check asks about). No game content.
usage: python tools/package_release.py NAME   (after `cargo build --release --locked`; Python 3.11+, standard library only)
Writes dist/NAME/ (the folder people unpack) and, outside Windows, dist/NAME.tar.gz (keeps the executable bit).
Used by .github/workflows/release.yml; runs the same locally. Modelled on the engine's tools/package_release.py."""

import json
import shutil
import subprocess
import sys
import tarfile
import tomllib
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
SUFFIX = ".exe" if sys.platform == "win32" else ""
BIN = "procyon-editor"

# The one place that names the repositories (the text of EDITOR.txt).
REPO_URL = "https://github.com/DeraymaekerThibault/OpenProcyon-editor"
ENGINE_URL = "https://github.com/DeraymaekerThibault/OpenProcyon"
# Beside the editor: the repository the update check asks about (`updates`, the engine's `update::RELEASE_KEY`, #34). Not the
# game's release.json: a player may unpack the editor into the game's folder (`update_check::RELEASE_FILE`).
RELEASE_FILE = "editor-release.json"
UPDATES = REPO_URL.removeprefix("https://github.com/")
README = """OpenProcyon Editor {version}: the mod editor for OpenProcyon, an unofficial, open-source engine for
Treasure Planet: Battle at Procyon (2002). Made for OpenProcyon {engine}.
This download contains no game content: you need your own copy of the original game, imported once by OpenProcyon.

1. Get OpenProcyon {engine} ({engine_url}/releases) and start it once: its first run imports your copy of the game
   into {assets}. The editor reads that same folder; it never writes to it.
   (Imported elsewhere? Set PROCYON_ASSETS to that folder.)
2. Tell the editor where the game is, for play-tests: put {game} on your PATH, or set PROCYON_GAME_BIN to its full path.
   Both can also go in a file named .env in the folder you start the editor from, one KEY=VALUE per line.
3. Start {editor} (double-click it). Make a new mod or open one, edit, save, and press Play-test.

Updates: at start the editor asks GitHub once whether a newer release exists, and the status bar links to it when there is
one. The request carries no personal data: its User-Agent is just "OpenProcyon-editor" (GitHub sees your address, as for any
web request). To turn it off: untick "Check GitHub for a newer editor at start" on the Start screen or in the Mod menu (the
editor then asks nothing), or set PROCYON_UPDATE_CHECK=0.

The editor and the game must be the same release line: a game whose file formats are newer than the editor's is refused
with a message, not misread.

OpenProcyon Editor is free software under the GNU GPL v3.0 or later (LICENSE); source code:
{repo}
THIRD-PARTY-NOTICES.txt lists the licences of the libraries inside the editor.
Not affiliated with or endorsed by Disney or the original developers.
"""

LICENCE_NAMES = ("LICENSE", "LICENCE", "COPYING", "COPYRIGHT", "NOTICE")


def cargo(*args):
    return subprocess.run(["cargo", *args, "--locked"], cwd=REPO, capture_output=True, check=True, text=True).stdout


def licence_files(folder):
    return sorted(p for p in folder.iterdir() if p.is_file() and p.name.upper().startswith(LICENCE_NAMES))


def third_party_notices():
    """THIRD-PARTY-NOTICES.txt: the licence texts of every Rust crate the editor links on this platform (the engine library
    included). Identical texts are written once, under the list of crates that use them."""
    meta = json.loads(cargo("metadata", "--format-version=1"))
    # cargo tree resolves the dependencies for the host platform, i.e. the platform being packaged.
    tree = cargo("tree", "-e", "normal", "--prefix", "none", "--format", "{p}")
    linked = {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}
    packages = []  # (label, licence expression, licence files)
    for p in meta["packages"]:
        if (p["name"], f"v{p['version']}") not in linked or p["name"] == "openprocyon-editor":
            continue
        authors = ", ".join(p["authors"]) or p.get("repository") or "see the crate"
        packages.append((f"{p['name']} {p['version']} ({authors})", p["license"] or "", licence_files(Path(p["manifest_path"]).parent)))
    texts = {}  # text with whitespace collapsed -> (text, labels of the crates that ship it)
    lines = [
        "OpenProcyon Editor links the following software. Their licences follow, each text once, after the crates that ship it.",
        "",
    ]
    for label, expr, files in sorted(packages, key=lambda p: p[0].lower()):
        lines.append(f"{label}: {expr}")
        for f in files:
            text = f.read_text(encoding="utf-8", errors="replace").strip()
            texts.setdefault(" ".join(text.split()), (text, []))[1].append(label)
        if not files:
            # PROVISIONAL, as in the engine: crates without a licence file get only their SPDX expression.
            lines.append("  (no licence file in the package; licence by its SPDX expression above)")
    for text, labels in texts.values():
        lines += ["", "=" * 100, "Used by: " + "; ".join(labels), "-" * 100, text]
    return "\n".join(lines) + "\n"


def release_json():
    """editor-release.json's text: the repository the update check asks about."""
    return json.dumps({"updates": UPDATES}, indent=2) + "\n"


def versions():
    """The editor's version (Cargo.toml) and the engine release it is pinned to (Cargo.lock)."""
    with (REPO / "Cargo.toml").open("rb") as f:
        editor = tomllib.load(f)["package"]["version"]
    with (REPO / "Cargo.lock").open("rb") as f:
        engine = next(p["version"] for p in tomllib.load(f)["package"] if p["name"] == "openprocyon")
    return editor, engine


def main(argv):
    if len(argv) != 1:
        sys.exit(__doc__)
    name = argv[0]
    binary = REPO / "target/release" / f"{BIN}{SUFFIX}"
    if not binary.is_file():
        sys.exit(f"build the editor first (cargo build --release --locked): no {binary}")
    dist = REPO / "dist"
    out = dist / name
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir(parents=True)
    shutil.copy2(binary, out)
    shutil.copy2(REPO / "LICENSE", out)
    (out / "THIRD-PARTY-NOTICES.txt").write_text(third_party_notices(), encoding="utf-8")
    (out / RELEASE_FILE).write_text(release_json(), encoding="utf-8")
    windows = sys.platform == "win32"
    editor, engine = versions()
    (out / "EDITOR.txt").write_text(
        README.format(
            version=editor,
            engine=engine,
            repo=REPO_URL,
            engine_url=ENGINE_URL,
            editor=BIN if windows else f"./{BIN}",
            game="openprocyon.exe" if windows else "openprocyon",
            assets=r"%APPDATA%\openprocyon\assets" if windows else "~/.local/share/openprocyon/assets",
        ),
        newline="\r\n" if windows else "\n",
        encoding="utf-8",
    )
    if not windows:
        with tarfile.open(dist / f"{name}.tar.gz", "w:gz") as tar:
            tar.add(out, arcname=name)
    print(f"packaged {out}")


if __name__ == "__main__":
    main(sys.argv[1:])
