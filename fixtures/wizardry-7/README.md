# Wizardry VII: Crusaders of the Dark Savant (1992)

## Release and setup

The DOS version, the "Wizardry 7 DOS (PC, English)" extra of GOG's
Wizardry Gold (`setup_wizardry7dos_2.0.0.11.exe`), installed, without
GOG's DOSBox and launcher. `files.json` has the XXH3-128 of
`DSAVANT\DS.EXE`, `DSAVANT\MASTER.HDR` and `DSAVANT\DISK.HDR`.

- `--arg game=DIR` is the folder that holds `DSAVANT`. It is C:, a copy
  the run writes to, as GOG's DOSBox mounts the install folder.

## Scene: menu

    python fixtures/run.py fixtures/wizardry-7/menu.plan.json \
        --setup vga --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR

- **What it runs:** `C:\DSAVANT\DS.EXE` from power-on, with no input
  through the intro. The title holds on its copyright screen until the
  intro's music ends, about 77 s (#4038: Esc during the intro skips
  it); the main menu is up at 82 s. A click on Add Character at 82.5 s
  opens its dialog with the ready-made party by 85 s.
- **Setup:** `vga.conf`, VGA, 16 MB, a Sound Blaster 16 at 220, IRQ 5,
  DMA 1 and 5, as GOG's DOSBox setup has it. 10000 cycles, from
  1995-04-11 12:34:56.
- **What it reaches:** the intro with its music, the title, the main
  menu and the built-in mouse driver's click. The game doesn't halt:
  #4018's branch, which changes HLT, ran the same instructions.
- **Limits:** the input is at fixed times, with no waits.

### Results

Build: #5427's branch at 24485b926. #4018's branch at db9110ed7 and main
at d9a4b5337 and 3caac5d42 gave the same at every stop, except for the
named answers: `/api/status` had only `mouse.steering` of the mouse's
fields there. One run each, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 42000 | 42000000050 | 383581810 | `2f756f2e9c300dff9bdae2c30d8afc5a` | `89d831a8bf76df261c7b2f1ec58ec048` | 3664 |
| 70000 | 70000000050 | 656152775 | `a9b9e9fa857c0c31a5f9d9a9d197560b` | `89d831a8bf76df261c7b2f1ec58ec048` | 3628 |
| 82000 | 82000000050 | 748913596 | `8d1d7632cec587efab6314dcdc9a4d31` | `87005422533483ef32aa2335ccf86351` | 4390 |
| 82500 | 82500000050 | 753913526 | `8d1d7632cec587efab6314dcdc9a4d31` | `87005422533483ef32aa2335ccf86351` | 2 |
| 85000 | 85000000050 | 778694982 | `66f94ea8910608b887011f9672d10257` | `e60502a466ac47b57b06708c0d3746ad` | 0 |
