# WINMM's device ids

3-D Ultra Pinball's sound library (SOS9502.DLL) asks for the MIDI mapper
with the id FFFFh, as MIDI_MAPPER is in a 16-bit program. rust-dos called
that a bad id. Which ids does each function take?

`mapper.c` calls the functions that take a device's id with 0, 1, 1234h,
FFFFh, FFFFFFFFh, ids with a high word and the handles of a wave and a MIDI
device that were closed again. Then it calls them with the handles of open
devices, opens MIDI streams, sends the drivers' volume messages, gives no
place for an answer, and sets one volume to read another. Last it opens a
wave, MIDI and stream output, a mixer, and a wave and MIDI input, one at a
time, and calls the caps, volume, id and message functions of every kind
with each handle. It writes what each returned to `C:\PRB\MAPPER.TXT`, with
the name or id it gave.
`build.cmd` builds it with the Visual Studio 2019 Build Tools. Run
`mapper.exe`.

`mapper16.c` asks MMSYSTEM the same for a 16-bit program, with 0, 1, 1234h,
FFFFh and the handles of closed and open devices, and writes to
`C:\PRB\MAPPER16.TXT`. `build.sh` builds it with Open Watcom. It leaves
midiInGetDevCaps out: an earlier version didn't come back from it on Windows
98 SE. That run's log isn't kept.

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`, with a Sound Blaster 16:
  `results-win98se-86box.txt`.
- **rust-dos**: `results-rust-dos-main.txt` before FFFFh was the mapper
  there, from a build of the probe without the last part (the lines "an
  open ... handle"), and `results-rust-dos-branch.txt` since.
- The 16-bit program in the same three places: `results16-*.txt`.

## What Windows 98 SE does

- FFFFh is the mapper, as FFFFFFFFh is, for each wave and MIDI out
  function called here. The aux functions, midiInOpen and
  midiInGetDevCapsA have no mapper: 2 (MMSYSERR_BADDEVICEID) for both.
- The functions that open a device, and the aux ones, go by the id's low
  word: 10000h opens device 0 and 1FFFFh the mapper.
- The functions that take an id or a handle (the caps, the volume) give 5
  (MMSYSERR_INVALHANDLE) for a number above FFFFh that is no handle and
  for a handle that was closed, and 2 for a small id with no device.
- waveOutMessage, midiOutMessage and auxOutMessage give 11
  (MMSYSERR_INVALPARAM) for the mapper and for small ids, with a device or
  without, and 5 for the rest: for an unknown message and for the one that
  gets the volume. With an open device's handle an unknown message gives 8
  (MMSYSERR_NOTSUPPORTED).
- With no place for the answer, the caps and volume functions give 11
  before they look whether a small id has a device. A number above FFFFh
  that is no handle gives 5 still, but for the aux functions, which give 11
  for every id.
- waveOutGetID and midiOutGetID give FFFFFFFFh for a device opened as the
  mapper with any of these ids, and waveOutGetID for device 0 opened with
  WAVE_MAPPED. The caps of such a handle are the mapper's.
- midiStreamOpen takes the ids that midiOutOpen takes.
- Setting the wave mapper's volume with FFFFh sets device 0's, and
  auxSetVolume of 10000h sets aux device 0's.
- An open device's handle is above FFFFh.
- With the handle of an open device of another kind, a wave or MIDI caps
  function gives 2, and 11 with no place for the answer. The wave and MIDI
  volume and id functions and the message functions give 5 for it. The aux
  functions go by the low word, which was no device's here: 2.
- With a MIDI stream's handle the MIDI volume functions and midiOutMessage
  give what they give for a MIDI out device's, but midiOutGetDevCaps gives
  2 and midiOutGetID 5.

For a 16-bit program MMSYSTEM has rules of its own:

- The caps and volume functions called here give 11 for a null pointer,
  whatever the id. Else they give 2 for each id or handle that names no
  device, a closed handle too. FFFFh is the mapper, but not for the aux
  functions.
- waveOutGetID and midiOutGetID give 5 for anything but an open device's
  handle, and only then 11 for a null pointer. A device opened as the
  mapper has the id FFFFh.
- waveOutMessage and midiOutMessage give 11 for the id of a device and for
  the mapper, 5 for other numbers, and 8 for an unknown message to an open
  device's handle.
- A handle is given again: the wave device that opened next got that of the
  closed MIDI device ("closed MIDI=0" in the wave functions' lines).

## What rust-dos does differently

- It has one MIDI out device and no wave or MIDI input, so id 1 is a bad
  one for MIDI out and every id for the inputs, which waveInOpen and
  midiInOpen give 2 for.
- Its MIDI out device has a volume. The Sound Blaster's MIDI port, device
  0 on Windows, has none: 8 (MMSYSERR_NOTSUPPORTED). Setting the mapper's
  gives 8 there too by id, but 0 by an open mapper's handle, and rust-dos
  gives 0 for both.
- Handles are small numbers. One that was closed still gives 5, and so
  does an id that is a multiple of 4 from 1000h up to the last handle.
- For the message that gets the volume, sent to an open device's handle,
  Windows gives 11. midiOutMessage gets the volume, and waveOutMessage
  gives 8.
- The mapper opens with WAVE_FORMAT_DIRECT, where Windows gives 10
  (MMSYSERR_INVALFLAG).
- mixerGetID takes FFFFh and ids with a high word for bad ids (2), finds
  the mapper (FFFFFFFFh) on mixer 0, and has the MIDI device on that mixer.
  Windows gives 6 (MMSYSERR_NODRIVER) for the wave and MIDI mapper, 2 for
  an aux one and 5 for a high word. The id each writes with an error
  differs too (#5336).
- A closed handle isn't given again at once, so in the 16-bit program's
  log the closed MIDI handle is none, where Windows had the open wave
  device behind it.
- A 16-bit midiInGetDevCaps gives 2 for a null pointer too, which isn't
  probed, and waveInGetDevCapsW gives 2 for everything, unprobed as well.
- MMSYSTEM has no waveOutMessage and midiOutMessage on rust-dos (9999 in
  the log).
