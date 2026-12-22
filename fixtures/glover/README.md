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

## Scene: title

    python fixtures/run.py fixtures/glover/title.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `GLOVER.EXE` from power-on: the opening film with
  Hasbro's logo (10 and 20 s), the flight through the hub world behind
  the title (30 to 60 s), the main menu (70 s) and Start's save slots.
- **Arguments:** `game` is a folder with a `Glover` folder in it that
  holds the whole installed game. It is C:, with an overlay. `disc` is the
  ISO image of the CD, which is D:. `title.files.json` has the XXH3-128 of
  `glover.exe` and of the image.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE on a Voodoo3
  drawn in software, a Pentium II and 64 MB. 150000 cycles, from
  1998-11-01 12:00:00.
- **What it reaches:** a flip chain that the game makes itself. It
  creates a primary surface and a separate back buffer of 640x480, and
  attaches the one to the other with `AddAttachedSurface`, then a Z
  buffer to the back buffer. It shows every frame with `Flip`.
- **Limits:** no level is played.

### Results

Builds: main at 8a1fed406 and #4402 at b55c04542, both `cargo build
--release` on Windows. Instructions and named answers are the same on
both at every stop. The hashes are the XXH3-128 of each picture's RGB
bytes.

The pictures are the same on both too.

| Stop (ms) | Instructions | Picture |
|---|---|---|
| 10000 | 1161079057 | `84f99b3fa9d84b5665adad8f35d34f36` |
| 20000 | 2315043211 | `265efb816a48b52b03b2fd6134542755` |
| 30000 | 3516251661 | `149908dc7706810bf75f0b27570f2eb0` |
| 40000 | 4577837468 | `20a0992d3fc1a3cdf86da0723735d152` |
| 50000 | 5500824212 | `e2a0222feba8ef5662c6d913857615da` |
| 60000 | 6412218821 | `e32b6c6456b83799ff23ec3d84a614de` |
| 62000 | 6605200058 | none taken |
| 64000 | 6736268280 | `296dafb9087d8d8f7ba3b600300d10e1` |
| 70000 | 7055493448 | `83747a5335da88e952c84a59994d93f7` |
| 76000 | 7181080227 | `7677bef3533f60bcf5fef291e782c724` |
| 84000 | 7321302207 | `0667ae4acbfed53273c04de63359afae` |
| 92000 | 7462055254 | `4edceae83645d03cb11558c648fc9f91` |
| 100000 | 7602424972 | `bfd60ecbaf01db8906a641a2c038ff12` |
