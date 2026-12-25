# WINMM's device ids

3-D Ultra Pinball's sound library (SOS9502.DLL) asks for the MIDI mapper
with the id FFFFh, as MIDI_MAPPER is in a 16-bit program. rust-dos called
that a bad id. Which ids does each function take?

`mapper.c` calls the functions that take a device's id with 0, 1, 1234h,
FFFFh, FFFFFFFFh, ids with a high word and the handles of a wave and a MIDI
device that were closed again. It writes what each returned to
`C:\PRB\MAPPER.TXT`, with the name or id it gave. `build.cmd` builds it with
the Visual Studio 2019 Build Tools. Run `mapper.exe`.

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`, with a Sound Blaster 16:
  `results-win98se-86box.txt`.
- **rust-dos**: `results-rust-dos-main.txt` before the change and
  `results-rust-dos-branch.txt` with it.

## What Windows 98 SE does

- FFFFh is the mapper, as FFFFFFFFh is, for each wave and MIDI out
  function called here. The aux functions, midiInOpen and
  midiInGetDevCapsA have no mapper: 2 (MMSYSERR_BADDEVICEID) for both.
- The functions that open a device, and the aux ones, go by the id's low
  word: 10000h opens device 0 and 1FFFFh the mapper.
- The functions that take an id or a handle (the caps, the volume) give 5
  (MMSYSERR_INVALHANDLE) for a number above FFFFh that is no handle and
  for a handle that was closed, and 2 for a small id with no device.
- waveOutMessage, midiOutMessage and auxOutMessage with an unknown message
  give 11 (MMSYSERR_INVALPARAM) for the mapper and for small ids, with a
  device or without, and 5 for the rest.
- waveOutGetID and midiOutGetID give FFFFFFFFh for a device opened as the
  mapper with any of these ids.

## What rust-dos does differently

- It has one MIDI out device and no wave or MIDI input, so id 1 is a bad
  one for MIDI out and every id for the inputs.
- Its MIDI out device has a volume. The Sound Blaster's MIDI port, device
  0 on Windows, has none: 8 (MMSYSERR_NOTSUPPORTED), and 8 for setting
  the mapper's.
- waveOutMessage and auxOutMessage give 8 where Windows gives 11, and
  midiOutMessage 5: their drivers have no messages of their own here.
- mixerGetID takes FFFFh and ids with a high word for bad ids (2), finds
  the mapper (FFFFFFFFh) on mixer 0, and has the MIDI device on that mixer.
  Windows gives 6 (MMSYSERR_NODRIVER) for the mapper and 5 for a high word.
  For an input that isn't there, a function gives 2 for every id.
