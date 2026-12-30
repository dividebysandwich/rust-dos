# MCI_OPEN with empty names and device names on Windows 98 SE

These probes are for #5680. JumpStart Typing opens MCI's sequencer with
the element "" on a screen that has no music, plays it with MCI_NOTIFY,
and plays it again at each MM_MCINOTIFY. rust-dos opened the device and
answered each play at once, so the game did nothing else.

- `mciempty.c` opens sequencer, waveaudio, avivideo, mpegvideo and
  cdaudio with mciSendCommand and the element "" (with MCI_WAIT as the
  game does, without it, and with MCI_NOTIFY), and with a space, a
  missing file, a folder, an empty file and no element. It logs each
  return code and wDeviceID afterwards (0x7777, 30583, before the call),
  and what each device that opens answers to MCI_STATUS, MCI_PLAY,
  MCI_SEEK, MCI_PAUSE, MCI_RESUME and MCI_STOP, with the MM_MCINOTIFY
  messages that come. Then it opens "", device names and files without a
  type, and sends opens through mciSendString.
- `mcinames.c` opens "device!file" and files with a "!" in their own
  name through both functions, types by number, "" while another device
  is open or has the name, and "" in other command strings. It also
  gives such names to MCIWNDM_OPENA, and "" to IGraphBuilder::RenderFile.
  It ran with an audio CD's image in the drive (`--cd`), the other two
  without a CD drive and then with it.
- `mciname6.c` is a 16-bit program that makes the main ones of these
  calls through MMSYSTEM.

`build.sh` builds them with Open Watcom (`WATCOM` set to its folder).

## The runs

`tools/guest_probe.py` ran each on Windows 98 SE (GetVersion C0000A04)
in 86Box, and on the built-in Windows 98 SE of rust-dos. For the first:

    python tools/guest_probe.py --kind windows --image W98SE.IMG \
        --put MCIEMPTY.EXE='C:\MCIEMPTY\MCIEMPTY.EXE' \
        --run 'C:\MCIEMPTY\MCIEMPTY.EXE' --log 'C:\MCIEMPTY\MCIEMPTY.TXT' \
        --done done --timeout 900 --work WORK --out empty-win98se-86box.txt \
        --rust-dos RUST-DOS --rust-dos-out empty-rust-dos-main.txt

`MCINAMES.EXE` and `MCINAME6.EXE` run from `C:\MCINAMES` and log to
`MCINAMES.TXT` and `MCINAME6.TXT` there. The 16-bit one needs the files
`TONE.WAV`, `TO!NE.WAV` and `TONE.XYZ` that the other writes: 400 samples
of silence, 8 bits, mono, 11025 Hz.

The `empty`, `names` and `name6` logs are theirs: `-win98se-86box.txt` is
Windows', `-rust-dos-main.txt` rust-dos's on main 81bf65ae3, and
`-rust-dos-branch.txt` rust-dos's with the fix. `empty-cd` and `name6-cd`
are the runs with a CD in the drive.

## Results

The element "" with a type, the same with MCI_WAIT, with MCI_NOTIFY and
with neither, and from a 16-bit program:

| Type | mciSendCommand and `open new` | wDeviceID | On main |
| --- | --- | --- | --- |
| sequencer | 304, MCIERR_FILENAME_REQUIRED | the next free ID | opens |
| avivideo | 274, MCIERR_UNSUPPORTED_FUNCTION | the next free ID | opens |
| mpegvideo | 277, MCIERR_INTERNAL | the next free ID | opens |
| waveaudio | opens, with a length of 0 | the next free ID | opens |
| cdaudio | 296, MCIERR_INVALID_FILE | the next free ID | opens |
| cdaudio without a drive | 266, MCIERR_CANNOT_LOAD_DRIVER | not written | 266 |

- **An open that fails posts no MM_MCINOTIFY.** When the device refuses
  its element, a missing or unreadable file included, wDeviceID gets the
  ID that the device would have had: 1, or 2 while another is open. It
  stays as it was when the driver doesn't load, when MCI finds no device
  and when the name is taken. Main never wrote it.
- **A "!" separates a device from a file** when no ":", "\" or "/" comes
  before it.
  mciSendString takes "waveaudio!TONE.WAV", and gives 263
  (MCIERR_INVALID_DEVICE_NAME) for "TO!NE.WAV" and "nodevice!TONE.WAV",
  whose device it doesn't know, and for "sequencer!", which has no file.
  "C:\MCINAMES\TO!NE.WAV" is a file for it and for mciSendCommand.
- **mciSendCommand without a type** takes only a file whose extension has
  a device. "", a device's name and every "device!file" give 281
  (MCIERR_EXTENSION_NOT_FOUND). Main opened those of a known device.
- **An empty name in a command string** gives 292
  (MCIERR_MISSING_DEVICE_NAME), for an `open` with and without a type
  and for `status`, `close`, `play`, `sysinfo` and `capability`.
  `sound ""` works. The fix gives 292 for the verbs that didn't run too.
- **A device opened with "" and no alias has the name "":** `close
  waveaudio` gives 263, mciGetDeviceID finds it by "", and while it is
  open sequencer, avivideo and cdaudio with "" give 265
  (MCIERR_DEVICE_OPEN) and write no ID. The fix gives it for mpegvideo
  too, which didn't run. A sequencer with "" gives its own 304 while
  another sequencer is open.
- **Without an element**, each type but cdaudio opens. That was so on
  main.
- **MCIWNDM_OPENA** gives 292 for "", and 275 (MCIERR_FILE_NOT_FOUND) for
  "sequencer!" and "nodevice". It opens "sequencer", "waveaudio!TONE.WAV"
  and "TO!NE.WAV". After "" the window keeps the device it had.
- **RenderFile with ""** gives 800700A1h.

MCI_PLAY of the empty waveaudio device gives 320
(MCIERR_WAVE_OUTPUTSINUSE), and so does the play of `TONE.WAV`, a good
file: the wave device of this Windows installation doesn't play. So the
log doesn't show what a play of the empty device gives.

A drive had an audio CD in it, so the logs don't show what cdaudio
answers to "" with an empty drive or a data disc. The fix gives 296
there too. Nor did an installable 16-bit driver get a file with a path
before the "!": the fix reads such a name as the built-in types do.

`open sequencer!TONE.WAV`, a WAV file, gave 296 in one run of
`mcinames.c` on Windows, without a CD drive, and 275 in the run whose log
is here. Why isn't known. rust-dos gives 296, with the fix as before.

The logs differ in more that the fix leaves alone, which #5682 has.
