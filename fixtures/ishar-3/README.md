Ishar 3: The Seven Gates of Infinity (Silmarils, 1994), GOG `1.00 GOG v2`.

`installed` is the folder holding `ISHAR3/` (the DOS game files only, no
DOSBox). `START.STP` is the GOG default (`RBVVSBP1J0M1KQ`, Sound Blaster).

`dos.conf` uses `hard_disk_speed=medium` and `sbtype=sb16` at IRQ 5, DMA 1,
HDMA 5 (`gus=false`). On builds without `ishar3-disk-speed-div-zero`
(`hard_disk_speed=maximum` or `fast`), `START.EXE`'s `s.tst` read-speed
benchmark divides by zero and exits with code 1.

`start.plan.json` runs at 20,000 cycles:
- 14 s (`flags`): four-flag language screen; clicks UK flag (210, 275).
- 22 s (`logo`): Silmarils spinning logo.
- 29 s (`intro`): dragon FMV intro; clicks to skip (320, 200).
- 38 s (`intro2`): dragon FMV intro; clicks to skip (320, 200).
- 46 s (`menu`): title menu; clicks Start game (320, 332).
- 54 s (`game`): Koren-Bahni opening street.
