# Deus Ex

## Release and setup

The scene starts the GOG release of Deus Ex: Game of the Year Edition
(version 1112fm), unwrapped from GOG's launcher, under the built-in
Windows 98 SE.

- `--arg game=DIR` is the game's folder, with `System\DeusEx.exe` in
  it. It is C: in the machine, with an overlay, so a run changes
  nothing in it.

`files.json` checks the program the scene starts.

The scene uses `voodoo3.conf`: the built-in Windows 98 SE at a 640x480
desktop (`windows_resolution`), the Voodoo3 card, `pentium_iii`, 128 MB.
150000 cycles, from 2000-06-23 12:00:00. The plan clicks the
first-time dialogs at the places they have on a 640x480 desktop, where
the scene was recorded; 98 SE's own 800x600 puts them elsewhere.

## Scene: menu

    python fixtures/run.py fixtures/deus-ex/menu.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `DeusEx.exe`, from `[autoexec]`, on a game folder
  that has never been started, so the game opens its First-Time
  Configuration first.
- **What it does:** it clicks Next on the page of 3D devices at 62 s
  and on the page of detail options at 92 s, and Run on the last page
  at 98 s. It presses Esc at 152 s, during the intro.
- **What it shows:** the configuration's pages with their banner
  (`devices`, `details`, `first-start`), the intro's turning logo
  drawn through Glide (`intro`), and the main menu (`menu`).
- **What it reaches:** the dialogs show the game's banner with a
  static control of style SS_BITMAP. The game's splash bitmap is an
  RLE8 resource whose header gives biSizeImage as 0 (#3893).

## Results

| Build | What the scene showed |
|---|---|
| main at b2c274677 | `DEUSEX.EXE` ends with a page fault before any window; the DOS prompt from 6 s on. |
| #4096 at f42014d48 | The configuration's three pages with the banner, the intro from 130 s and the main menu from 160 s. |
