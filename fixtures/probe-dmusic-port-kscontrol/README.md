# IKsControl on the synthesizer's DirectMusic port

`dmprb.c` is a Win32 program that makes the default DirectMusic port
as No One Lives Forever does (#3716): CoCreateInstance of DirectMusic,
SetDirectSound(NULL, NULL), CreatePort(GUID_NULL) with a
DMUS_PORTPARAMS of 0x24 bytes, GetCaps and Activate(TRUE). It then asks
the port for IKsControl twice, asks that interface for the port back,
and calls KsProperty with the property sets the game sets
(GUID_DMUS_PROP_Effects and GUID_DMUS_PROP_WavesReverb), every other
set of the port's in dmusicc.h, and a set of its own: BASICSUPPORT,
reads and writes, sizes too small and too large, id 1 and no flags
(the SynthSink sets, which take an interface, aren't written). It ends
with KsMethod and KsEvent and the releases.
It logs each result, what the call put in the bytes returned (`EE`
bytes where it put nothing) and the first 16 bytes of the data.

`build.sh` builds `DMPRB.EXE` with MinGW-w64's i686 compiler.
`tools/guest_probe.py` ran it in 86Box on Windows 98 SE with DirectX 7
installed from No One Lives Forever's second disc (its DirectX 7
setup of 2000-09-13), and on rust-dos, as `C:\DMPRB\DMPRB.EXE` with its
log `C:\DMPRB\DMPRB.TXT`: `results-win98se-dx7-86box.txt` is Windows
98 SE's log, `results-rust-dos-main.txt` main's (83c8abc2c) and
`results-rust-dos-branch.txt` the change's (1304f2369).

What Windows 98 SE with DirectX 7 does:

- **The synthesizer's port has IKsControl.** QueryInterface gives it,
  the same pointer each time, and its QueryInterface gives the port
  back. Its Release counts with the port's references.
- **The effects** (id 0, four bytes) are read and written
  (BASICSUPPORT gives 3). They read as 1, DMUS_EFFECT_REVERB, until a
  write, and after one as what was written. A read leaves 4 in the
  bytes returned; a write leaves them as they were.
- **The Waves reverb's parameters** (16 bytes) and **the volume** (4
  bytes) are only written (BASICSUPPORT gives 2). A read fails with
  DMUS_E_GET_UNSUPPORTED (0x88781124), whatever its size.
- **The sets that are only read** (BASICSUPPORT gives 1) read as:
  GM_Hardware, GS_Hardware, XG_Hardware, DLS2 and SynthSink_WAVE 0;
  GS_Capable, XG_Capable, DLS1, INSTRUMENT2 and SynthSink_DSOUND 1;
  MemorySize 0x7FFFFFFF; SamplePlaybackRate 22050. A write fails with
  DMUS_E_SET_UNSUPPORTED (0x88781123).
- **WritePeriod** reads as 20 and takes a write (BASICSUPPORT gives
  3). **WriteLatency** (BASICSUPPORT 3) fails a read and a write with
  DMUS_E_SYNTHNOTCONFIGURED (0x88781131), as the port wasn't active
  (below).
- **The wrong size fails with E_INVALIDARG**, for the effects, the
  reverb, the volume, the sample rate and the write latency. A read of
  the wrong size also leaves that size in the bytes returned. The other
  sets read into a buffer of any size: as much of the four bytes as
  fits, with that count in the bytes returned.
- **Id 1 of a set, LegacyCaps, a set the port doesn't know, KsMethod
  and KsEvent
  fail with DMUS_E_UNKNOWN_PROPERTY** (0x88781122); no flags fails
  with E_INVALIDARG.

Activate(TRUE) gave DSERR_ALLOCATED (0x8878000A) in 86Box: the port
there was inactive and couldn't open the sound card. A port that
CreatePort makes starts inactive (DirectX SDK,
IDirectMusic8::CreatePort, Remarks), and since #4085 rust-dos's does
too: its first Activate(TRUE) gives S_OK, where the two rust-dos logs
here, made before that, show S_FALSE. Final Fantasy VIII takes S_FALSE
from it as a failure and plays no music. The write latency fails as it
did here, since no probe has read it from an active port.
