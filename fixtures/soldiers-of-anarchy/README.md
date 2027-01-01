# Soldiers of Anarchy (2002)

## Release and setup

The English CD release with the publisher's patches 1.1.2.177 and
1.1.2.178, as the main menu shows. `files.json` has the XXH3-128 of the
program, its libraries, its archives and the disc image.

- `--arg game=DIR` is the C: drive of the built-in Windows 98 SE, under
  an overlay, with the game installed by its own setup in
  `C:\Program Files\Silver Style Entertainment\Soldiers of Anarchy`,
  patched, started once and its key entered. Nobody has made a player in
  it yet.
- `--arg disc=FILE` is the disc's Alcohol 120% descriptor, D:.

## Scene: first-mission

    python fixtures/run.py \
        fixtures/soldiers-of-anarchy/first-mission.plan.json \
        --setup toadforce --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE --limit 5000

- **What it runs:** `SOA.EXE` from `[autoexec]`. Escape ends the opening
  film at 60 s. The plan clicks Start, types the name of a new player,
  makes it with New ID, and starts New Campaign on Easy at 125 s. At
  225 s a right click sends the selected man ahead.
- **Setup:** `toadforce.conf`, the built-in Windows 98 SE, a ToadForce
  drawn in software (checked at every stop), `pentium_iii`, 256 MB.
  400000 cycles, from 2002-12-01 12:00:00.
- **What it reaches:** the game's texts, which it converts from UTF-8 and
  draws in letters it makes with GetCharacterPlacementA and
  GetGlyphOutlineA (the player's name and every label from 95 s on); its
  MP3 music and speech, which it plays through IGraphBuilder::Render
  (`audio_peak`); and the first mission in 3D, with its spoken dialogue at
  180 and 195 s.
- **Limits:** the game asks for its key again at a start on a build
  without the exact FYL2X and F2XM1 (#5788), so the scene needs them.
  With an S3, drawn in software, the film and the menus are slow.
- **What it showed for #5790**, both sides with #5788's change, sound
  peaks out of 32768:

| At | Main | Branch |
|---|---|---|
| 40 and 60 s, the film | plays, 32768 | the same picture and peak |
| 85 s, the main menu | no version number, 0 | `1.1.2.178`, 3311 |
| 95 to 115 s, the players | empty labels, a name can't be entered, 0 from 100 s | labels, `Player` typed and made, 3311 to 16191 |
| 125 s, the difficulty | not reached, 0 | its four buttons, 16418 |
| 150 s, loading | not reached, 0 | the briefing's text, 15758 |
| 180 and 195 s, the dialogue | not reached, 0 | its text, 8018 and 21607 |
| 210 to 235 s, the mission | not reached, 0 | the man walks after the click at 225 s, 2582 to 3334 |
