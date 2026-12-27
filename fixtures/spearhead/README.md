# Spearhead (1998)

## Release and setup

Spearhead (Interactive Magic, developed by Zombie and MÄK), the
European CD (an ISO image of its data track; the CD's music tracks
aren't in it). `Spearhead.exe` is dated 1998-07-29. Installed on the
built-in Windows 98 SE with the disc's SETUP: the 3dfx choice, Normal,
the default folder `C:\I-Magic\Spearhead`, DirectX 5 offered and
accepted; Glide 2.4.3 and the readme unticked at the end, as the
built-in Windows has the Voodoo3's Glide. No later official patch is
known for this release.

- `--arg installed=DIR` is the folder the game is installed in: C: in
  the machine, with `I-Magic\Spearhead` in it. The run writes to an
  overlay, so the folder doesn't change.
- `--arg disc=FILE` is the disc's ISO image, which is D:.

`files.json` has the XXH3-128 of `Spearhead.exe`, of the mission editor
`MissionEditor\SphMissionEd.exe` and of the ISO. Nothing else in the
install is hashed, the registry that SETUP wrote included, so another
install can give other results.

## Scene: mission-editor

    python fixtures/run.py fixtures/spearhead/mission-editor.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

- **What it runs:** the mission editor, `SphMissionEd.exe`, from
  `[autoexec]`, with no input; stops at 10 and 20 s.
- **Setup:** `voodoo3.conf`, the `svga_voodoo3` machine with a Pentium
  II, 64 MB and the built-in Windows 98 SE, the installed folder as C:
  with an overlay and the ISO as a CD-ROM on D:. 150000 cycles, from
  1998-09-01 12:00:00. It saves the loudest sample since the stop
  before, and `program` from `/api/status`.
- **What it reaches:** OLE32's CoLockObjectExternal as the editor
  starts (#3857), then its two dialog bars, whose controls have no
  WS_TABSTOP, in its hidden frame, and its OnNewDocument, which uses
  the frame that GetActiveWindow returns (#3862).
- **Limits:** it doesn't open or edit a mission.

## Results

Main f4a989491 shows the prompt and rust-dos's message that the
built-in Windows lacks CoLockObjectExternal at both stops. A build of
#3859 alone shows a page fault at 00409912 instead (#3862). A build of
main ad9294e5f with #3859 (0189e1ccd) and #3864 (544d2c6a5) shows the
editor's window, "Untitled - SphMissionEd", with its toolbars, unit
palette and empty map, at both stops.
