# Probe: what INT 10h leaves in the VGA's registers

`vgaregs.asm` asks the BIOS what its text, scroll and pixel calls leave
in the VGA's sequencer and graphics controller, mainly in the planar
modes, and which page they use when BH names one that isn't on the
screen, or that the mode doesn't have (#3517). The file's comments list
the tests and the bytes each one stores.

Run it with `tools/bios_probe.py`, which boots it on five vendors' VGA
BIOSes in 86Box and on rust-dos (`docs/real-behaviour.md`, "BIOS
probes"):

```
python tools/bios_probe.py fixtures/probe-vga-int10-registers/vgaregs.asm \
    --rust-dos RUST_DOS --record 9
```

`results.txt` is its output with 86Box 6.0 (build 9001, ROM set v6.0)
and rust-dos on #3517's branch. What it shows of the real BIOSes:

- After AH=09h, 0Ah, 0Eh and 13h, every BIOS leaves the Map Mask at 0Fh
  and Data Rotate at 00h, and the Bit Mask and the Mode register as the
  program set them, after an XORed character too. A carriage return
  changes nothing.
- After the scroll (AH=06h and 07h), every BIOS leaves the Map Mask at
  0Fh and Data Rotate and the Bit Mask as the program set them. One that
  moves rows leaves the Mode register at 00h (write mode 0) on every
  BIOS. One that only fills the window (by 0 rows, or by the window's
  height) does too on the Tseng, Cirrus Logic and Trident cards, and
  leaves the Mode register as the program set it on the IBM and Paradise
  cards.
- After AH=08h every BIOS leaves the Mode register at 00h. After AH=0Dh
  the Read Map Select is 03h on the IBM and Paradise cards and 00h on
  the others.
- Set/Reset and Enable Set/Reset differ by vendor: the Cirrus Logic and
  Trident BIOSes clear them after the calls that draw, with the
  exception of one test on the Cirrus Logic card (21, the line feed that
  scrolls), and the IBM, Tseng and Paradise BIOSes leave them.
- After AH=0Ch every BIOS leaves the Bit Mask at FFh. The Map Mask
  differs: 0Fh on the Tseng and Cirrus Logic cards, FFh on the IBM and
  Paradise cards (which enables the same four planes), and as the
  program set it on the Trident card.
- AH=08h, 09h, 0Ah, 0Ch, 0Dh and 13h use the page in BH on every BIOS.
  It starts at BH times the page size (BDA 044Ch), in 16 bits, whether
  the mode has that page or not: in mode 12h, page 1 is at A000h and
  page 7 at 6000h, and in mode 10h, page 2 is at 0000h. A page's rows
  that pass 64 KB wrap to the start. AH=0Eh draws on the page shown.
  AH=13h uses BH's page in mode 03h too, but past the bottom row it
  scrolls the page shown, except on the Tseng card.
- In mode 13h, no BIOS's character or scroll changes the Map Mask or the
  graphics controller's registers.

rust-dos leaves and draws what IBM's BIOS does in every test but 5,
where its Map Mask is 0Fh, as on the Tseng card.
