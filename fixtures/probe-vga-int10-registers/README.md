# Probe: what INT 10h leaves in the VGA's registers

`vgaregs.asm` asks the BIOS what its text, scroll and pixel calls leave
in the VGA's sequencer and graphics controller in the planar modes, and
which page AH=09h draws on when BH names a page that isn't on the
screen (#3517). The file's comment lists the tests and the bytes each
one stores.

Run it with `tools/bios_probe.py`, which boots it on five vendors' VGA
BIOSes in 86Box and on rust-dos (`docs/real-behaviour.md`, "BIOS
probes"):

```
python tools/bios_probe.py fixtures/probe-vga-int10-registers/vgaregs.asm \
    --rust-dos RUST_DOS --record 9
```

`results.txt` is its output with 86Box 6.0 (build 9001, ROM set v6.0)
and rust-dos with this change, its block re-recorded against those
columns with `--no-86box`. What it shows:

- After AH=09h, 0Ah and 0Eh, every BIOS leaves the Map Mask at 0Fh and
  Data Rotate at 00h, and the Bit Mask and the Mode register as the
  program set them.
- After the scroll (AH=06h and 07h), every BIOS leaves the Map Mask at
  0Fh and the Mode register at 00h (write mode 0), and Data Rotate and
  the Bit Mask as the program set them.
- Set/Reset and Enable Set/Reset differ by vendor: the Cirrus Logic and
  Trident BIOSes clear them after these calls, and the IBM, Tseng and
  Paradise BIOSes leave them.
- After AH=0Ch every BIOS leaves the Bit Mask at FFh. The Map Mask
  differs: 0Fh on the Tseng and Cirrus Logic cards, FFh on the IBM and
  Paradise cards (which enables the same four planes), and as the
  program set it on the Trident card.
- AH=09h with BH=1 in mode 0Dh draws on page 1 on every BIOS.
- rust-dos with this change leaves the same registers as IBM's BIOS
  after AH=09h, 0Ah, 0Eh, 06h and 07h (tests 0-4 and 6), and draws the
  character on the page BH names (test 7). Test 5 (AH=0Ch) still differs
  from every BIOS, by design: [#3534](https://github.com/dividebysandwich/rust-dos/issues/3534).
