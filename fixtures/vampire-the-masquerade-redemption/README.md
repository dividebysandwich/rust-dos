# Vampire: The Masquerade - Redemption (CDs)

## Release and setup

The release of 2000 on two CDs, version 1.0, installed from them on the
built-in Windows 98 SE, then brought to version 1.1 with the publisher's
patch.

- `--arg installed=DIR` is C: after both setups: `C:\Program
  Files\Vampire The Masquerade - Redemption`, `REGISTRY.REG` and the
  `WINDOWS` folder. The game must not have been started in it:
  `files.json` checks that there is no `masquerade.ini`, the settings
  that the game reads at its start, and that the registry is as the
  setups left it.
- `--arg disc=FILE` is the CUE sheet of the second CD, which is D:. The
  image's own sheet names a BIN file that isn't there, so the name in its
  `FILE` line was changed to the BIN's. `files.json` has the changed
  sheet's hash. The game asks for this CD if the first one or none is in
  the drive.

## Scene: main-menu

    python fixtures/run.py \
        fixtures/vampire-the-masquerade-redemption/main-menu.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg installed=DIR --arg disc=FILE

- **What it runs:** the game's first start, the films, cut short with
  Escape, and the main menu. It ends at about 24 s, with the menu's box
  for the CD key.
- **Waits:** `films` for the mode of 640x480, and `menu` for the menu's
  picture. The box's text cursor blinks, about a second on and a second
  off, so that picture comes back until the wait has seen it.
- **Setup:** `voodoo3.conf`, the built-in Windows 98 SE, a Voodoo3 drawn
  in software (checked at every stop), `pentium_iii`, 128 MB. 300000
  cycles, from 2000-07-01 12:00:00.
- **What it reaches:** `GetPrivateProfileStructA` (#5237): the game reads
  its settings with it, and finds none at its first start. A build
  without the function ends the game there and never meets `films`. Also
  Bink films and Direct3D on the Voodoo3.
- **Limits:** the scene types no key, so it stops at the box.

### Results

Build: the branch of #5439 at 9aadc8376, whose dither the menu shows.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 1000 | 1000000000 | 274466207 | none | `faae4029bdf9fd5afadc6df16d2b8128` | 181 |
| films+12000 | 13010000000 | 3335186744 | `143aea6034ba9cf2710b8f97279a202e` | `259ba8e020fa054fd5bbdf11c3325935` | 6279 |
| films+18000 | 19010000000 | 5006221079 | none | `10b09dd07fb69b122df61573909191fb` | 17717 |
| menu+3000 | 23500000003 | 5504436254 | `0cfa8735721065248aac450246da349f` | `4d93d25002b215a15282c3906815bb3c` | 4718 |

| Wait | Event | Emulated time (ns) | Instructions | Waited (ms) |
|---|---|---|---|---|
| films | wait_mode | 1010000000 | 277100034 | 0 |
| menu | wait_frame | 20500000003 | 5447529911 | 1410 |
