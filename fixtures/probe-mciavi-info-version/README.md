# MCI's "info" for the AVI video device on Windows 98 SE

This probe was for The Magic School Bus Explores Inside the Earth
(Microsoft, 1996). Its `MSBEARTH.EXE` sends `info avivideo version`
with mciSendStringA and stops with "Internal error #416: Use Video for
Windows 1.1 or greater, not" when the command fails. The built-in
Windows didn't know the keyword `version` and gave error 259
(MCIERR_UNRECOGNIZED_KEYWORD).

`avinfo.c` sends these strings with mciSendStringA, with a 128-byte
return buffer and no window, and logs to `C:\AVI\AVI.TXT` each one's
error, the text it returned and mciGetErrorStringA's text:

- `info avivideo version` and `product` before the device is open,
  which opens it for the command;
- `open avivideo`, then `info avivideo` with `version`, `product`,
  `file`, `window text`, `usage`, `upc` and `identity`, and
  `close avivideo`;
- `open avivideo alias v`, `info v version`, `close v`;
- `info ... version` for `digitalvideo`, `waveaudio`, `sequencer` and
  `cdaudio`, and `info ... product` for `waveaudio` and `cdaudio`.

`build.cmd` builds `AVINFO.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime.

## The run

`tools/guest_probe.py` ran it on the standard Windows machine of
[guest-probes.md](../../docs/guest-probes.md) (Windows 98 SE, 86Box 6.0)
and on rust-dos's built-in Windows 98 SE at the same time:

```
rust-dos-lock shared --name guest-probe-avinfo -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-mciavi-info-version/avinfo.exe='C:\AVI\AVINFO.EXE' \
    --run 'C:\AVI\AVINFO.EXE' --log 'C:\AVI\AVI.TXT' --done done \
    --rust-dos path/to/rust-dos.exe
```

`results-win98se-86box.txt` is Windows 98 SE's log and
`results-rust-dos-main.txt` main's (00eb0d56d). The 86Box machine has
no CD-ROM drive, so its `cdaudio` lines show only that the device
couldn't load.

## Results

- **MCIAVI answers `version` with "4.03.1998"**, opened or not, by its
  name or an alias, and `product` with "Video for Windows". Main gave
  error 259 for `version` and "Built-in Windows AVI video".
- **With no file open, `file`, `window text` and `usage` give 274**
  (MCIERR_UNSUPPORTED_FUNCTION). Main gave "" for `file` and 259 for the
  other two.
- **`upc` and `identity` give 290** (MCIERR_BAD_CONSTANT) on MCIAVI.
  Main gave 273 (MCIERR_MISSING_PARAMETER).
- **`version` is MCIAVI's:** `waveaudio` and `sequencer` give 259 for
  it, as main does. `digitalvideo` isn't a device name on Windows 98 SE
  (263); main gave 259, as it rejected the keyword before it looked
  for the device.
- `info waveaudio product` gives the driver's name, "Sound" on this
  machine; main's is "Built-in Windows sound". The change doesn't touch
  it.
