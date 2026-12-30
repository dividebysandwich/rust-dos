# Qrustyquake 0.90 (2026), for DOS

A port of Quake whose DOS version draws through SDL's VESA driver, on a
surface of 32 bits a pixel. `files.json` has the XXH3-128 of the program
and of the Quake files it needs.

- `--arg game=DIR` is an installed Quake for DOS with `Id1` and
  `CWSDPMI.EXE` at its top, mounted as C: with an overlay.
- `--arg port=DIR` is the folder with `qrusty.exe`, mounted as D: with an
  overlay.

## Scene: e1m1

    python fixtures/run.py fixtures/qrustyquake/e1m1.plan.json \
        --setup vesa-1920x1080 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg port=DIR

- **What it runs:** the first level at 1920x1080 with 32 bits a pixel.
  `-width` and `-height` go up to 1280x1024 only, so the scene sets
  640x360 and has `r_renderscale 3` in the overlay's `CONFIG.CFG`. The
  plan has no input. Stops at 20, 30 and 40 s.
- **Setup:** `vesa-1920x1080.conf`, a Pentium with 128 MB on `machine=svga`,
  at 400000 cycles from 1999-06-01 12:00:00. The program first opens a
  window of its default 640x480 at the same scale, so `extra_vesa_modes` has
  1920x1440 beside 1920x1080. Without it the program ends with "Couldn't
  create renderer".
- **What it reaches:** an added mode of 32 bits, whose picture takes 8 MB
  of the video memory, more than the card has by default. The program
  draws in 4:3 and leaves black bars at both sides.
