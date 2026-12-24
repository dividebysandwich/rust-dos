# When the Sound Blaster's E2h answers start over

DSP command E2h (DMA identification) takes one byte and has the card
write one byte to memory by DMA. Each answer depends on the E2h calls
before it. `dspid.c` shows when that sequence starts over. It sends 76h
and 27h, and A5h and 5Ah, after a reset of the DSP (port 226h), without
one, and after a reset of the mixer alone (register 0).

## Creative's driver

Creative's CT_VOICE.DRV, as Whale's Voyage (1993) has it on its CD
(5,368 bytes), shows what its card has to do:

- Its start function resets the DSP, checks the card with E0h, and then
  sends E2h 76h and E2h 27h. The card's two answers replace the entry of
  its own function table that plays a sample. No other code in it sends
  E2h.
- 76h and 27h are that entry's bytes in the file, 2776h, which is past
  the driver's end.
- The answers a card gives right after its reset, 8Ah and 0Ch, make the
  entry 0C8Ah, where the driver's play routine starts.
- Two more calls without a reset between give 2Bh and A8h, so A82Bh, past
  the driver's end again.

The driver runs this each time a program loads it, and only the first
answers after a power-on or a reset give an address in it. So a card
whose reset didn't start the sequence over would play samples for the
first program after the PC was switched on, and crash each later one.

## Results

`results-86box-sbprov2.txt` and `results-86box-sb16.txt` are the logs
from MS-DOS 6.22 in 86Box, with a Sound Blaster Pro 2 (DSP 3.02) and a
Sound Blaster 16 (DSP 4.05). 86Box's cards are models too, so they agree
with the driver and don't prove it. A reset of the DSP starts the answers
over on both, and one of the mixer doesn't.

rust-dos kept the sequence through a reset. Whale's Voyage loads the
driver in more than one of its programs, and the one that runs on a
planet got A82Bh. It crashed there at the first sample.

## Running it

Build it with OpenWatcom, `wcl -ml -bt=dos -fe=dspid.exe dspid.c`, and
from the repository's root:

```
python tools/guest_probe.py --kind dos --image dos622boot.img \
    --set Sound.sndcard=sbprov2 \
    --put fixtures/probe-dsp-identification/dspid.exe='A:\DSPID.EXE' \
    --run 'A:\DSPID.EXE' --log 'A:\DSPID.TXT' --done done \
    --out fixtures/probe-dsp-identification/results-86box-sbprov2.txt
```
