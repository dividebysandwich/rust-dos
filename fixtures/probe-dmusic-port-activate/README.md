# What a DirectMusic port answers as its state changes

This probe was for #4085, Final Fantasy VIII's music. `dmact.c` makes
the Microsoft Synthesizer's port with IDirectMusic::CreatePort, as a
game does, and logs what these answer on a new port, after Activate
and after IDirectMusic::Activate:

- IDirectMusicPort::Activate, TRUE and FALSE, each twice;
- PlayBuffer of a buffer with one note on;
- IDirectMusicPort::SetDirectSound(NULL, NULL);
- CreatePort with 1000 channel groups asked for.

It gives DirectMusic its own DirectSound first, made with
DirectSoundCreate and DSSCL_PRIORITY, so that the port can be
activated. `build.sh` builds it.

## The run

`tools/guest_probe.py` ran it in 86Box on its standard Windows machine
(an SB16), on Windows 98 SE with DirectX 7 installed from No One Lives
Forever's second disc, as `C:\DMACT\DMACT.EXE` with its log
`C:\DMACT\DMACT.TXT`: `results-win98se-dx7-86box.txt`.

## Results

- **DirectSoundCreate failed** with DSERR_ALLOCATED (0x8878000A), as
  did every Activate(TRUE) of the port, as in
  `fixtures/probe-dmusic-port-kscontrol`. No port became active on this
  machine, so the probe doesn't show what an active port answers.
- **PlayBuffer on a port that isn't active** fails with
  DMUS_E_SYNTHINACTIVE (0x8878113D), on a new port and after
  Activate(FALSE).
- **Activate(FALSE) of a port that isn't active** gives S_FALSE.
- **SetDirectSound(NULL, NULL) on a port that isn't active** gives S_OK.
- **CreatePort with 1000 channel groups** gives S_OK and leaves the
  count at 1000: the synthesizer has 1000.
- **IDirectMusic::Activate** gives S_OK for TRUE and FALSE, here with
  no port that can be activated.

rust-dos answers the same for each of these. What an active port
answers to a second Activate(TRUE), to SetDirectSound and to
PlayBuffer waits for a machine whose sound card DirectSound can open.
