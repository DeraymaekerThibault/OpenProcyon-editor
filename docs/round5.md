# Round 5 of the local test

For the local agent on the maintainer's machine (real assets, a display, the game binary). Report PASS, FAIL, PARTIAL or SKIPPED per
step, with what you saw. Labels are the editor's own; a label that differs from the screen is a finding, say so. Round 4 is
`docs/round4.md`; its results and backlog are in `docs/roadmap.md` ("Where things stand").

What this round is for: confirm the round-4 fixes and the round-4 backlog in a real run, and run the Phase 4 gate again, because
the engine now places scenery differently (OpenProcyon#794, section C), then build an open skirmish map with an island of the mod's
own, give it collision, and play it against the computer and over the network (section D). A last round on the frozen formats
follows before the release.

> **Before the first step**, confirm four things, and stop and report if one is wrong.
> 1. The editor checkout you build is `main` with `rev = "8a2b0ff"` for `openprocyon` in `Cargo.toml` (editor PR #24 merged).
> 2. That checkout contains the round-4 backlog (commit `df6fd46`), the skirmish scripts in the Missions tab (`627ce7b`) and
>    "Generate collision" (`fbf3a13`): `git log --oneline -30` shows all three.
> 3. The game binary in `PROCYON_GAME_BIN` is built from OpenProcyon main at `981a8ae` (OpenProcyon#825 merged) or newer
>    (`git log -1` in the engine checkout it was built from). The version string alone cannot tell builds apart; for section D's
>    network match, both machines run the same build (`--version` and `git rev-parse HEAD` agree).
> 4. `PROCYON_ASSETS` and `PROCYON_GAME_BIN` are set in `.env`.
>
> Also write down the platform you run on (Windows desktop, or Linux under Xvfb with software Vulkan) and the GPU or renderer.
> Round 4 ran under Xvfb only; anything that behaves differently on a real display is worth a line.

**What a test already covers** (`tools/check.sh` runs them on every commit; a round does not repeat them): everything listed in
`docs/round4.md` under "What a test covers now", plus, since round 4, in `tests/tabs.rs`: the point x and y boxes, the Names list
selecting a point or map text, the "Place scenery" filter taking the focus, the placing hint and the selected-name panel not moving
the plan; in `tests/mission_gate.rs` and `tests/mission_ships.rs`: the defaults written into a new mission file. The tests draw
the editor's panels over synthetic mods; this round checks the same things on the real screen with real assets.

Rules for the run: never save into the import folder; use a fresh empty mod folder outside this repository; do not upload any
converted game content (screenshots of the editor with game models are fine to describe, not to attach). Anything you guess is
PROVISIONAL.

## A. Round-4 steps that were fixed, again

1. **(round 4 step 2) Sun direction boxes.** Maps tab, open a map with `lighting` (a retail map as a diff, or the gate map from
   section C). Click into each sun-direction box and out again without typing, then Save. Expect no change to `map.json` (same
   bytes; in particular `lighting.roof_direction` is not rewritten). Then type a new value in one box: only that value changes.
2. **(round 4 step 9) A `--lobby` win and loss.** Use the gate map from section C (or any skirmish map built in the editor). "Play
   in lobby", start the battle, open the console and type `win`. Expect the Game Summary screen, and the editor's Play-test panel
   showing the run ended with the outcome victory. Repeat with `lose`: outcome defeat. Round 4 saw no outcome at all.
3. **(round 4 step 10) A 3D height drag.** Maps tab, 3D view: drag a placed object's height handle up and down. Expect the object
   to move in the 3D view and the height number to follow WHILE you drag (round 4: it moved only on release). Then play-test with
   `--map` and say whether the object sits at that height in game, by eye (the console's `ships` and `where` give x and y only).
4. **(round 4 step 14) Template pickers.** Missions tab, a mission with the players `Hero` and `Raiders` and the group
   `RaiderShips` (the Phase 5 gate mission, `docs/phase5.md`, does). "New rule from template", then each template that asks for a group:
   "Reach a point", "Ambush on arrival", "Escort to a gate", "Sink a group to win", the dialogue and cutscene blocks. Expect a
   visible scroll bar when the list is longer than its box, and `Hero`, `Raiders`, `RaiderShips` and `Player0 Group` reachable in
   every group picker. Round 4 did not open Reach a point, Escort or Cutscene: open them this time.
5. **(round 4 step 13) The ship id box.** Missions tab, select a ship, click once into its id box. Expect the whole id selected,
   so typing replaces it.

## B. The round-4 backlog in a real run

6. **Point x and y boxes.** Missions tab, mission plan: select a point. Expect x and y boxes under the plan, as a volume vertex
   has. Type a value and press Enter: the point moves on the plan; Undo once puts it back.
7. **A point under a ship.** Place a point exactly under a ship (or pick one that is). A click on the plan selects the ship, by
   design. Then click the point's name in the plan's "Names" list: expect the point selected and its x and y boxes shown. The
   same for a map text.
8. **"Place scenery" filter focus.** Maps tab, open the "Place scenery" list and type at once, without clicking the filter:
   expect the letters in the filter. Close and reopen: the focus is back in the filter.
9. **No layout jumps.** On the Maps tab, copy a backdrop picture ("Copied to maps/..." line) and watch the Skirmish header: it must
   not move. On the Missions tab, start placing a point and a volume (the placing hint) and select a name (the selected-name
   panel): the mission plan must not move down. Known and not a finding: the template form ("New rule from template") pushes the rule
   editor down while it is open.
10. **Defaults in a new mission file.** New mod, new map, then the Missions tab: create the mission and choose the human's player.
    Save and open `mission.json` only to read it. Expect `player_start.start` `[0, 0, 0]` and `forward` `[0, 1, 0]` written. Add one
    rule with the condition "Is Group In Volume" and save: expect `"Entire Group": "FALSE"` written. A field with no default stays
    out of the file.

## C. The Phase 4 gate, again, after the scenery placement change

What the pin move from `5e6ad33` to `afffef7` brings (read from the engine's history, not run here; the editor's `authoring` calls
and the map, mission, script and media formats are unchanged):

- **Scenery placed by its scene's origin** (OpenProcyon#794). A map object is placed by its type's `scene_origin` in
  `data/scenery.json` (the scene's root node offset), no longer by its first dock's height. The editor's 3D view uses the same
  rule; editing a dock point never moves the object. This is the reason for this section.
- **Nebulae in skirmish** (#786): they block sight, give crew callouts, move with storms, and the nebula trap and fade-out work.
- **Tow in every battle** (#779), island hover and focus (#780), `--check-mod` naming files relative to the mod on Windows (#796).
- **Multiplayer work** (#746 to #791): network lobby, game list, launch. The editor does not use it, but a `--lobby` play-test
  runs through the lobby code it changed.
- **Since round 5 was written** the pin moved again, to `8a2b0ff` (engine main up to OpenProcyon#825): the classic HUD is now drawn
  from data layouts (HUD stage 3; report anything in battle that looks different from round 4), the crew place kind `Race`, and
  collision made from a model (section D).

11. **The gate from an empty folder.** Follow `docs/phase4.md`, "Phase 4 gate, and how it is checked", steps 1 to 6, with no JSON
    file opened. Use retail scenery types, and at least one of each kind you can find: an island, an asteroid, a dockable piece (a
    station or a fort, if the import has one). Report per gate step.
12. **Scenery where the plan shows it.** In the battle from step 11, compare each placed object with the editor's 2D plan and 3D
    view: position, heading and height. A dockable piece is the one most likely to differ (it used to be placed by its dock).
    Sail into an island: it must collide.
13. **A retail skirmish map as a diff, after #794.** Open a retail skirmish map from the import as a diff, move one dockable piece
    and one island, save, play it through the lobby. Expect both where the editor showed them, and every untouched object where it
    is in the retail map.
14. **Nebula in skirmish.** If the gate map has a nebula: sail a ship into it and expect it hidden from the other side, as in a
    mission. Report what you see. In a skirmish the editor writes the nebula's map entry only; whether hiding also needs a
    mission-side record is PROVISIONAL (`docs/phase4.md` P6), so a nebula that draws but hides nothing is a finding to report,
    with whether the map has a `script.json`.
15. **Problems panel against the game.** Run `<game> --check-mod <gate mod> --json` and compare with the editor's problems panel
    for the same mod: the same errors and warnings, same wording, same count, file names relative to the mod (round 4 could not
    compare the gate mods).

## D. An open skirmish map with an island of the mod's own, and a network match

What this checks that no test can: a model of the mod's own placed, given collision with "Generate collision" and hit in a real
battle, an open map (players assemble their fleets) played to its end, and the same map over the network. Use the mod of section C
or a new one; call the map `r5_open` here. The model must be our own: never copy or rename a model converted from the game.

16. **A model of the mod's own.** In this repository run `python tools/synthetic_mod.py local/synth` (it writes invented models,
    made in code), and copy `local/synth/assets/models/scenery/Test_Island.glb` into the mod as `models/scenery/R5_Isle.glb`.
    Reopen the mod in the editor. Maps tab, "Place scenery": expect `R5_Isle` in the list (say under what name and type it shows).
    Place two of them on `r5_open`.
17. **Generate collision.** 3D view, tick "Scenery points", select one `R5_Isle`. Expect "a type of this mod", the line "It has no
    collision entry: ships and shells pass through it (it is only a picture).", and a "Generate collision" button. Click it: the
    line becomes "It has a collision entry." and the button "Generate collision again". Undo once: back to no entry; Redo. Save.
    Expect the mod's `data/collision.json` to have one key, the type's name (open it only to read the key; do not paste it).
    Also select a retail island: no button (read-only).
18. **An open map.** On `r5_open`: two players, Playable ticked, on two teams, each team with a race, a start for each. In the
    Skirmish section tick "Skirmish map" and "Open map", and leave the end rules empty. Expect every checklist line ticked.
    `--check-mod <mod> --json` (or the problems panel): no errors.
19. **Against the computer, fleets assembled by hand.** Start the game yourself with the mod
    (`<game> --mod <absolute mod folder> --only-mod`), open Skirmish, pick `r5_open`, assemble your fleet within the points on the
    fleet screen (say which ships the race offered), and launch with one computer opponent. Expect the map in the list with its
    name and 2 players, both islands where the plan shows them, and, with no end rules, the battle ending when one side has no
    ships afloat (use the console's `kill` on the last enemy if the fight drags): the Game Summary shows Victory. Then "Play in
    lobby" from the editor once: expect the same map, fleets filled by Auto Assign, and the outcome line in the Play-test panel.
20. **The island collides.** In the battle of step 19, sail into an `R5_Isle`: expect your ship stopped or pushed off, not passing
    through. Fire at a target on the far side of it: expect the shots to hit the island. Do the same at an island type without a
    collision entry if the map has one (the second `R5_Isle` before step 17 was saved, or skip): ships pass through it.
21. **A network match on the map.** Two machines, or SKIPPED if there is only one (PROVISIONAL: two game windows on one machine,
    with `127.0.0.1`, may work; say so if you try it). Follow the engine's `docs/multiplayer-test.md`, "The LAN match", with the
    same build on both machines and these changes: copy the whole mod folder to the second machine (a new map makes it a gameplay
    mod, which must be the same on both), add `--mod <absolute mod folder> --only-mod` to both commands, and use
    `$lobby = "map=r5_open;points=1000;limit=10;slots=human,human"`. Expect M2 to join and the match to launch, both islands
    on both screens, a ship stopped by an `R5_Isle` on both, no `desync at tick` in either log, and the Game Summary on both when
    one side is sunk. Then once with the mod missing on M2: expect the join refused with the difference named (the map), not a
    crash or a desync.
22. **By hand in the network screens.** If step 21 ran: on M1 open the game's network screens with the mod (`--mod ... --only-mod`,
    or switched on in the Mods screen), create a network game on `r5_open`, join it from M2's game list, assemble both fleets by
    hand, and play a minute. Expect the mod in the lobby's gameplay mods line. Report anything the screens refuse or do not offer.

## E. Not in this round

- Round 4 steps 11 (mission03's ship-kill rule) and 12 (sinking your own ship) need a hit credited to the player. The console's
  `kill` destroys through a rule action, not a hit, so it does not test this. Do them only if you can play by hand on a real
  display and sink the ship with your own guns; otherwise SKIPPED, as in round 4.
- Round 4 step 6 (the play-test's last error line) was PARTIAL for want of a `map.json` the game refuses; not repeated.
- A box tree for generated collision: the engine writes only the triangles of a mod's own model, and ships are pushed by those
  (the retail islands also have a box tree). A ship that slides along an own island differently from a retail one is worth a line,
  not a FAIL.

## Report

For each step: number, PASS / FAIL / PARTIAL / SKIPPED, one line of what you saw. For a FAIL, add the exact text of any message and
what you did just before. Start the report with the four checks above and the platform (for step 21, both machines'). Do not paste file contents that came from
the game.
