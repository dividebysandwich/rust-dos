# Which digital video keywords MCIAVI takes, on Windows 98 SE

This probe was for Dark Seed II (Cyberdreams, 1995), which opens each of
its movies with `OPEN avivideo!FILE nostatic alias vfw` (#5332). The
built-in Windows didn't know `nostatic`, and no movie played.

`mcikey.c` sends command strings for `C:\PRB\T.AVI` with mciSendString and
logs each one's error code and the text it gives:

- opens with `nostatic` and other words;
- a waveaudio device opened with `nostatic` and with `style child`;
- the commands and keywords of the digital video command set, for the open
  AVI. Many have `test`, which asks only whether the device takes them.

Then it sets an 8-bit desktop and plays the AVI, whose palette has 256
colors of its own, without and with `nostatic`. After the open, while it
plays, after the stop and after the close it logs GetSystemPaletteUse, and
how many of the 20 static colors have left the system palette.

It logs to `C:\PRB\MCIKEY.TXT`. `make_avi.py` writes `T.AVI`, two
uncompressed frames. `build.cmd` builds `MCIKEY.EXE` with Visual Studio
2019's compiler (14.29) for x86, without the C runtime.

## The runs

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), from an installed disk
image, by `tools/guest_probe.py`. Its log is `results-win98se-86box.txt`,
main's is `results-rust-dos-main.txt` (0054ded02) and the one of the fix
is `results-rust-dos-branch.txt`. All have CRLF turned into LF.

- `nostatic` opens the AVI, before or after `alias`, with `type avivideo`
  and with `avivideo!`. With `style child` and no parent the open gives
  347, on rust-dos 346.
- It changes nothing here: GetSystemPaletteUse stays 1 (SYSPAL_STATIC),
  and the 20 static colors stay in the system palette while the AVI plays.
- `16bit`, `32bit` and `static` give 259, an unrecognized keyword.
- waveaudio gives 259 for `nostatic`, and for `style child` too, which
  rust-dos takes.
- Many other keywords and commands get another answer from Windows than
  from rust-dos, which gives 259 or 261 for most: #5339 lists them.
