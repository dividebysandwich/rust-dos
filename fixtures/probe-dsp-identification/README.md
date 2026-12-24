# When the Sound Blaster's E2h answers start over

DSP command E2h (DMA identification) takes one byte and has the card
write one byte to memory by DMA. Each answer depends on the E2h calls
before it. `dspid.c` shows when that sequence starts over. It sends 76h
and 27h, and A5h and 5Ah, after a reset of the DSP (port 226h) and
without one, and 76h and 27h after a reset of the mixer alone (register
0). It makes no reset while a high-speed transfer runs.

## Creative's driver

Creative's CT_VOICE.DRV, as Whale's Voyage (1993) has it on its CD
(5,368 bytes), shows what its card has to do:

- Its start function resets the DSP, checks the card with E0h and its
  version with E1h, and then sends E2h 76h and E2h 27h. The card's two
  answers replace the entry of its own function table that plays a
  sample. No other code in it sends E2h.
- It takes every DSP from version 1.03 on, so all of rust-dos's cards.
- It keeps the entry's own bytes, and puts them back before it sends E2h
  when it is started again. So each start expects the same two answers.
- 76h and 27h are that entry's bytes in the file, 2776h, which is past
  the driver's end.
- The answers a card gives right after its reset, 8Ah and 0Ch, make the
  entry 0C8Ah, where the driver's play routine starts.
- Two more calls without a reset between give 2Bh and A8h, so A82Bh, past
  the driver's end again.

Only the first pair after a power-on or a reset gives the play routine's
address. A third pair without a reset gives 88h and 0Ah, so 0A88h, which
is in the driver, but in the middle of another routine. So a card whose
reset didn't start the sequence over would play samples only for the
first start of the driver after the PC was switched on.

This shows what a card that the driver works on does after the driver's
own reset, with no transfer running.

## The DSP's firmware

Two public collections have the firmware read out of real cards:
github.com/schlae/sb-firmware (DSP 2.02) and
github.com/SaxxonPike/sb-dsp-firmware (3.02, 4.05 and 4.13). In all four
versions the DSP makes each answer from two values that it keeps, and an
ordinary reset gives both their start values again, as a power-on does.
There is none of 2.01 and 3.00, which rust-dos's `sb2` and `sbpro1` give.

The ordinary reset also gives the block size its start value, 2,048
bytes, in all four versions. 2.02 and 3.02 set the time constant to 9Ch
(10,000 Hz) too. What 4.05 and 4.13 do to the rate wasn't worked out.
rust-dos's SB16 keeps the last time constant's rate at an ordinary reset,
and drops one set with command 41h or 42h.

Some resets aren't ordinary: the firmware then leaves the two values, the
block size and the time constant alone, so the sequence goes on. In all
four versions that is a reset that ends a high-speed transfer (90h, 91h,
98h or 99h), and one that ends the DSP's MIDI UART mode (34h to 37h).
rust-dos does this for high-speed transfers. It doesn't have commands 34h
to 37h.

## Results

`results-86box-sb2.0.txt`, `results-86box-sbprov2.txt` and
`results-86box-sb16.txt` are the logs from MS-DOS 6.22 in 86Box, with a
Sound Blaster 2.0 (DSP 2.01), a Sound Blaster Pro 2 (DSP 3.02) and a
Sound Blaster 16 (DSP 4.05). 86Box's cards are models too, so they agree
with the driver and the firmware and don't prove either. A reset of the
DSP starts the answers over on all three, and one of the mixer doesn't on
the Pro 2 and the 16. A Sound Blaster 2.0 has no such mixer, so that line
in its log says nothing about one.

rust-dos kept the sequence through every reset. Whale's Voyage's WV.EXE
starts WVT.EXE and then WVD.EXE, which runs on a planet. Both load the
driver, and WVD.EXE got A82Bh and crashed at the first sample. Programs
started one after the other from the prompt of rust-dos's own DOS each
got the first answers, since the card goes back to its power-on state
there when a program ends.

## Running it

Build it with OpenWatcom, `wcl -ml -bt=dos -fe=dspid.exe dspid.c`, and
from the repository's root, with `sb2.0`, `sbprov2` or `sb16` for the
card:

```
python tools/guest_probe.py --kind dos --image dos622boot.img \
    --set Sound.sndcard=sbprov2 \
    --put fixtures/probe-dsp-identification/dspid.exe='A:\DSPID.EXE' \
    --run 'A:\DSPID.EXE' --log 'A:\DSPID.TXT' --done done \
    --out fixtures/probe-dsp-identification/results-86box-sbprov2.txt
```
