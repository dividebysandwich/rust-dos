# WINMM's device ids

3-D Ultra Pinball's sound library (SOS9502.DLL) asks for the MIDI mapper
with the id FFFFh, as MIDI_MAPPER is in a 16-bit program. rust-dos called
that a bad id. Which ids does each function take?

`mapper.c` calls the functions that take a device's id with 0, 1, FFFFh,
FFFFFFFFh and ids with a high word, and writes what each returned to
`C:\PRB\MAPPER.TXT`, with the name or id it gave. `build.cmd` builds it with
the Visual Studio 2019 Build Tools. Run `mapper.exe`.

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`, with a Sound Blaster 16:
  `results-win98se-86box.txt`.
- **rust-dos**: `results-rust-dos-main.txt` before the change and
  `results-rust-dos-branch.txt` with it.

## What Windows 98 SE does

- FFFFh is the mapper, as FFFFFFFFh is, for every wave and MIDI out
  function. An aux function and midiInOpen have no mapper: 2
  (MMSYSERR_BADDEVICEID) for both.
- The functions that open a device, and the aux ones, go by the id's low
  word: 10000h opens device 0 and 1FFFFh the mapper.
- The functions that take an id or a handle (the caps, the volume) give 5
  (MMSYSERR_INVALHANDLE) for a number above FFFFh that is no handle, and 2
  for a small id with no device.
- waveOutGetID and midiOutGetID give FFFFFFFFh for a device opened as the
  mapper with any of these ids.

## What rust-dos does differently

- It has one MIDI out device and no wave or MIDI input, so id 1 is a bad
  one for MIDI out and every id for the inputs.
- waveOutGetID gives 0 for the mapper.
