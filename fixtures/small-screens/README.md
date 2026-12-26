# Small screens: the overlays' size (ui_scale)

Two scripts for #3034, both driven through the debug server.

`check.py` opens the settings window with the virtual gamepad over a
1024x768 VESA picture, set by our own probe (VESA.COM, whose bytes are
in the script), and saves the picture with the window in it. Run it
with `--set ui_scale=2` and without, and compare: at 2 the window's
panel fills the picture in cells twice their size.

    python fixtures/small-screens/check.py --exe RUST-DOS --work WORK
        [--set ui_scale=2]

The emulator's window can't be made smaller than the picture, so on a
desktop `auto` keeps the size. What `auto` picks for a handheld's
screen in fullscreen is tested by `the_zoom_keeps_the_font_readable`
in `src/config_ui/draw.rs`.

`same_at_zoom_1.py` checks that a build draws the settings window as
before where there is no zoom. It runs with `--deterministic`, at the
DOS prompt and, with `--game`, in DOOM's demo, opens the window with
Ctrl+F12 at a fixed emulated time and saves each page, with their
hashes in `hashes.json`. Run main's build and the branch's with the
same WORK path in turn (the window shows the configuration's path),
and compare the hashes page by page. The Stats page shows the host's
own measurements and differs between any two runs.

    python fixtures/small-screens/same_at_zoom_1.py --exe RUST-DOS --work WORK
        [--game DOOM-FOLDER]

Neither run is kept in the repository: the pictures stay in WORK.
