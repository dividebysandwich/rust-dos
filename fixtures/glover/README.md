# Glover

## Release and setup

The scene runs Glover's setup program, `config.exe`, from the game's
folder, with no setup run before it. The game's version is unknown. It
takes one argument:

- `--arg installed=DIR` is a folder with a `Glover` folder in it, which
  holds `config.exe`, `Glover.cfg` and `setup.lan` from an installed
  copy of the game, and a `REGISTRY.REG` file beside it. It is C: in the
  machine, with an overlay, so a run changes nothing in it.
  `files.json` has the XXH3-128 of each of the four files. The other
  files of the game aren't needed.

`config.exe` stops with an error unless the registry gives it the game's
folder, so `REGISTRY.REG` holds that and nothing else. The built-in
Windows 98 SE reads it as it starts. Its lines, with CRLF line ends:

    REGEDIT4

    [HKEY_LOCAL_MACHINE\Software\Interactive Studios Ltd\Glover]
    "whereami"="C:\\Glover\\"

## Scene: config

    python fixtures/run.py fixtures/glover/config.plan.json \
        --setup svga --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR

- **What it runs:** `C:\GLOVER\CONFIG.EXE` from power-on. It shows its
  window with three tabs. At 8 s the plan clicks the Controller tab,
  whose page is a dialog of buttons, labels and four etched frames
  (SS_ETCHEDFRAME) that come after the buttons and labels in the
  dialog's template. The page is there at 12 and 16 s.
- **Setup:** `svga.conf`, the built-in Windows 98 SE on `svga_s3`
  (checked at every stop) and a Pentium II. 100000 cycles, from
  1998-11-01 12:00:00.
- **What it reaches:** the Static class's WM_ERASEBKGND of an etched
  frame. Before #2683 was fixed, the frames' erase covered the labels
  ("Left", "Home" and the other keys) and the four buttons in the lower
  left frame. With the fix they show.
- **Limits:** the plan changes no setting and saves nothing. The other
  two tabs aren't opened.

### Results

Builds: main at a228473d, and the fix of #2683 at dfd9dc57, with the
runner at c49f8b10. `cargo -v`'s output for each build shows that cargo
compiled rust-dos from a checkout of that commit, with no `Fresh` line,
and that it compiled `src/lib.rs` and `src/main.rs`. The stop at 8 s,
before the click, is the same on both:

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 8000 | 8000000010 | 205949 | `365c664ea59af8ff06f5567e6dbecd8a` | `bd4391e9dfff05fb05e40f821a288e1f` |

At 12 and 16 s the machines' results are the same, and the pictures
differ in 2860 pixels, which are the labels and the four buttons:

| Build | Picture at 12000 and 16000 ms |
|---|---|
| main a228473d | `997f36954800a7a41c8aa0f11db2bb0b` |
| dfd9dc57 | `416172b574f157d9229781efcc83960e` |
