# What a DirectMusic port answers as its state changes

This probe was for #4085, Final Fantasy VIII's music. `dmact.c` makes
the Microsoft Synthesizer's port with IDirectMusic::CreatePort, as a
game does, and logs what these answer on a new port, after Activate
and after IDirectMusic::Activate:

- IDirectMusicPort::Activate, TRUE twice and FALSE three times in a
  row, and after each IDirectMusic::Activate;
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

`guest_probe.py --no-86box --rust-dos` ran it on rust-dos's built-in
Windows, on a build of this change with #4047's (a0a1c1021 merged into
0e3fa60ad): `results-rust-dos.txt`. rust-dos answers the same for each
of these. Its DirectSoundCreate succeeds, so its port does become
active, and the rows after an Activate(TRUE) differ from Windows 98
SE's for that reason. rust-dos's active port answers PlayBuffer with
S_OK and SetDirectSound with DMUS_E_ALREADY_ACTIVATED (0x8878113A), as
the SDK's reference gives them, and a second Activate(TRUE) with
S_FALSE, which no source shows: the driver kit's
IDirectMusicSynth::Activate gives DMUS_E_SYNTHACTIVE for a synthesizer
that is already active. What a real active port answers waits for a
machine whose sound card DirectSound can open (#4091).
