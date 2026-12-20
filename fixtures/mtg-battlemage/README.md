# Magic: The Gathering - BattleMage

## Release and setup

The US CD of 1997, for Windows, as a cue sheet with 40 bin files: the
data track and the CD audio tracks of the music and the narration.
`MAGIC.EXE`'s version is unknown, and no patch was installed. The game
was installed with the disc's InstallShield setup on the built-in
Windows 98 SE, to the default folder
`C:\Program Files\Acclaim\MtG BattleMage`. The setup copies the Duck
video codec DLL `DUKDLL95.DLL` and the Miles Sound System's `MSS32.DLL`
to `WINDOWS\SYSTEM`, and writes the game's registry keys, which the
built-in Windows keeps in `REGISTRY.REG` at the root of C:.

- `--arg game=DIR` is that install: the folder that was C: in the
  machine, with `Program Files`, `WINDOWS\SYSTEM` and `REGISTRY.REG`.
  It is C: with an overlay, so a run changes nothing in it.
- `--arg disc=FILE` is the disc's cue sheet, with its bin files next to
  it. It is D:, a CD drive. The films and the music are on the disc.

`files.json` gives the XXH3-128 of `MAGIC.EXE`, `GAME.RFS`,
`DUKDLL95.DLL`, `MSS32.DLL` and `REGISTRY.REG`, and of the disc's cue
sheet and each of its bin files.

## Scene: intro

    python fixtures/run.py fixtures/mtg-battlemage/intro.plan.json --setup toadforce --exe RUST-DOS --work WORK --name NAME --arg game=DIR --arg disc=FILE

- **What it runs:** `MAGIC.EXE` from power-on, with no input. The
  Acclaim logo and the opening films play, decoded by `DUKDLL95.DLL`,
  and the main menu (Archive, Duel, Campaign, Options, Credits, Exit)
  is on the screen at 175 s.
- **Setup:** `toadforce.conf`: the built-in Windows 98 SE,
  `pentium_ii`, 64 MB, the ToadForce (checked at every stop). 150000
  cycles, from 1997-12-01 12:00:00. The named answers are
  `activity.flips`, `instructions` and `idle_skip.skipped`; each stop
  also saves the sound's peak.
- **What it reaches:**
  - `MSVCRT20.DLL`'s iostream classes, which `DUKDLL95.DLL` imports
    and which the built-in `MSVCRT.DLL` has since #3014: one
    `ostrstream` made over the DLL's own array, and 174 calls of
    `ostream`'s inserters and `endl` by 175 s (5e211026), counted from
    the `[W32]` lines with the default `windows_call_log=collapsed`.
  - MCI's CD audio: `mciSendCommandA` opens `cdaudio`, plays a track,
    stops and polls its status (235 calls by 175 s).
  - DirectDraw at 640 by 480 in 8 bits, with a palette, `Blt`,
    `BltFast` and `Flip`.
- **Limits:** the scene stops at the menu. The duels, the campaign and
  the archive aren't in it; the campaign scene below goes on into the
  campaign.

Results with main at 5e211026:

| Stop (ms) | Instructions | Picture | Audio peak |
|---|---|---|---|
| 10000 | 938056628 | `f6dbebca1c4b5c6d12cbdf7c6f0efb67` | 32768 |
| 25000 | 2607644676 | `3d1fb8eafaa5a425b8547f28154333eb` | 32223 |
| 40000 | 4804538100 | `0c0c7710497a5521d97944a769d2bff7` | 19321 |
| 55000 | 7001431524 | `68803a6de7d826583d8ef62f9d4c9dea` | 20061 |
| 70000 | 9198324948 | `37ab528b3776f3a9f53785f5b73dbbfd` | 28574 |
| 85000 | 11395218372 | `53b50b8d0f6e5d160856673a37efb98e` | 27755 |
| 100000 | 13592111796 | `90ef6f69284f208c163cb77c6169fdff` | 24990 |
| 115000 | 15789005220 | `05ab44780cc689ef54ab1bc83c3cd705` | 23746 |
| 130000 | 17985898644 | `f4ceefff99ea9aeed7f9fafd5a6ecea9` | 32512 |
| 145000 | 20182792068 | `3f723b35d81087b818cfe400bf9c2398` | 26147 |
| 160000 | 22379685380 | `8e2def692ff2c25539d116f4c932c535` | 32266 |
| 175000 | 24395617206 | `27774a6fb183e141c88ea9056725e9cb` | 24915 |

## Scene: campaign

    python fixtures/run.py fixtures/mtg-battlemage/campaign.plan.json --setup toadforce --exe RUST-DOS --work WORK --name NAME --arg game=DIR --arg disc=FILE

- **What it runs:** the intro scene's start to the main menu at 175 s,
  then a click on Campaign at 176 s. The campaign's opening film plays,
  and the wizard selection is on the screen from about 290 s. At 301 s
  a click on the top left portrait picks Jared Carthalion, whose
  portrait and text fill the middle by 306 s.
- **Setup:** as the intro scene's. The plan sets `"click_settle_ms":
  50`: each click moves the pointer, lets it rest 50 ms, then presses
  (#3035). The game picks the portrait under the pointer as it last
  saw it. With `click_settle_ms` 0 the press comes in the frame of
  the move, and the game shows the portrait the pointer was over
  before (the top right one, where Campaign was) beside Jared's text.
- **Limits:** the input is at fixed times, with no waits. A change to
  the CPU's speed, the disc or the pacing of `cycles` can move the
  film's end, and the second click then lands elsewhere.

Results with main at 9a9a608a0 and this runner:

| Stop (ms) | Instructions | Picture | Audio peak |
|---|---|---|---|
| 175000 | 24395617278 | `27774a6fb183e141c88ea9056725e9cb` | 32768 |
| 176000 | 24397896824 | none | 9197 |
| 300000 | 39535004566 | `a0acb5b00bf7b21712d70ce7163c1f45` | 32185 |
| 301000 | 39539148917 | none | 7740 |
| 303000 | 39546442666 | `b6a9760612efb9553722162e5936b54f` | 8020 |
| 306000 | 39556975137 | `fb50710ed9d2ada895a78f40bbc49232` | 9869 |
| 312000 | 39578038772 | `c8e6e521bf1fac5c72691d46619b09a4` | 9151 |
