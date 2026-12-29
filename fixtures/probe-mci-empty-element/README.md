# MCI_OPEN with an empty file name on Windows 98 SE

This probe is for #5680. JumpStart Typing opens MCI's sequencer with the
element "" on a screen that has no music, plays it with MCI_NOTIFY, and
plays it again at each MM_MCINOTIFY. rust-dos opened the device and
answered each play at once, so the game did nothing else.

`mciempty.c` opens sequencer, waveaudio, avivideo and mpegvideo with
mciSendCommand and the element "" (with MCI_WAIT as the game does,
without it, and with MCI_NOTIFY), and with a space, a missing file, a
folder, an empty file and no element. It logs each return code and
wDeviceID afterwards (0x7777, 30583, before the call), and what each
device that opens answers to MCI_STATUS, MCI_PLAY, MCI_SEEK, MCI_PAUSE,
MCI_RESUME and MCI_STOP, with the MM_MCINOTIFY messages that come. Then
it opens "" and device names without a type, and sends `open ""`,
`open new` and `open` with each type through mciSendString. The log is
`C:\MCIEMPTY\MCIEMPTY.TXT`. `build.sh` builds `MCIEMPTY.EXE` with Open
Watcom (`WATCOM` set to its folder).

## The runs

`tools/guest_probe.py` ran it on Windows 98 SE (GetVersion C0000A04) in
86Box, and on the built-in Windows 98 SE of rust-dos:

    python tools/guest_probe.py --kind windows --image W98SE.IMG \
        --put fixtures/probe-mci-empty-element/MCIEMPTY.EXE='C:\MCIEMPTY\MCIEMPTY.EXE' \
        --run 'C:\MCIEMPTY\MCIEMPTY.EXE' --log 'C:\MCIEMPTY\MCIEMPTY.TXT' \
        --done done --timeout 900 --work WORK \
        --out fixtures/probe-mci-empty-element/results-win98se-86box.txt \
        --rust-dos RUST-DOS \
        --rust-dos-out fixtures/probe-mci-empty-element/results-rust-dos-main.txt

`results-win98se-86box.txt` is Windows 98 SE's log and
`results-rust-dos-main.txt` rust-dos's on main 81bf65ae3.

## Results

The element "" with a type, the same with MCI_WAIT, with MCI_NOTIFY and
with neither. No MM_MCINOTIFY comes for a failed open, and wDeviceID
gets the ID that the device would have had:

| Type | mciSendCommand and `open new` | On main |
| --- | --- | --- |
| sequencer | 304, MCIERR_FILENAME_REQUIRED | opens |
| avivideo | 274, MCIERR_UNSUPPORTED_FUNCTION | opens |
| mpegvideo | 277, MCIERR_INTERNAL | opens |
| waveaudio | opens, with a length of 0 | opens |

- **The element "" without a type** gives 281
  (MCIERR_EXTENSION_NOT_FOUND) and leaves wDeviceID alone, as the
  element "sequencer!" does, which names a type and no file. Main gave
  273 for the first and opened the second.
- **`open ""` with a type through mciSendString** gives 292
  (MCIERR_MISSING_DEVICE_NAME) for each type. Main opened it.
- **Without an element**, each type opens. That was so on main.

MCI_PLAY of the empty waveaudio device gives 320
(MCIERR_WAVE_OUTPUTSINUSE), and so does the play of `TONE.WAV`, a good
file: the wave device of this Windows installation doesn't play. So the
log doesn't show what a play of the empty device gives.

The logs differ in more that this probe wasn't made for, which #5682
has: the commands to a device opened without an element, a device's name
as the element, files that can't be read, and the pause and the time
format of a song without notes.
