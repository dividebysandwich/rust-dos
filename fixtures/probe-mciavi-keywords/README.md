# Which digital video keywords MCIAVI takes, on Windows 98 SE

This probe was for Dark Seed II (Cyberdreams, 1995), which opens each of
its movies with `OPEN avivideo!FILE nostatic alias vfw` (#5332). The
built-in Windows didn't know `nostatic`, and no movie played.

`mcikey.c` sends command strings for `C:\PRB\T.AVI` with mciSendString and
logs each one's error code and the text it gives:

- opens with `nostatic` and other words;
- waveaudio, sequencer, cdaudio and MPEGVideo opened with those words, and
  opens with two errors, which show the one that comes first;
- the commands and keywords of the digital video command set, for the open
  AVI. Many have `test`, which asks only whether the device takes them.

Then it sets an 8-bit desktop and plays the AVI, whose palette has 256
colors of its own, without and with `nostatic`, in its window and with
`play fullscreen`. After the open, while it plays, after the stop and after
the close it logs GetSystemPaletteUse, how many of the 20 static colors
have left the system palette, how many of the file's own are there, and the
class of the foreground window.

It logs to `C:\PRB\MCIKEY.TXT`. `make_avi.py` writes `T.AVI`, two
uncompressed frames. `build.cmd` builds `MCIKEY.EXE` with Visual Studio
2019's compiler (14.29) for x86, without the C runtime.

## The runs

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), from an installed disk
image, by `tools/guest_probe.py`. Its log is `results-win98se-86box.txt`,
main's is `results-rust-dos-main.txt` (0054ded02) and that of the fix is
`results-rust-dos-branch.txt`. All have CRLF turned into LF.

- `nostatic` opens the AVI, before or after `alias`, with `type avivideo`
  and with `avivideo!`. With `style child` and no parent the open gives
  347.
- The palette is the same with it and without it, in the window and with
  `fullscreen`: GetSystemPaletteUse stays 1 (SYSPAL_STATIC), the 20 static
  colors stay. 237 of the file's 256 colors are there throughout, but also
  before the first open, so the log doesn't show the AVI bringing them.
- `16bit`, `32bit` and `static` give 259, an unrecognized keyword.
- MPEGVideo takes `nostatic`. waveaudio and sequencer give 259 for it and
  for `style child`, and waveaudio for `parent`, which sequencer wasn't
  asked.
- For such a word the device is looked for before anything else is said
  about the command: 263 without one, also for a file whose extension names
  none, and 259 also if a word after it is wrong too. A `new` without an
  alias gives 299 before the word's error. Whether 263 comes before 299
  wasn't asked.
- cdaudio gives 266 for every open, as the machine has no CD, also with
  `nostatic` and `style child`. With a CD it wasn't tried: rust-dos takes
  the words then.
- MPEGVideo opens with `style child` and no parent. On rust-dos it gives
  346 (#5339).
- Many other keywords and commands get another answer from Windows than
  from rust-dos, which gives 259 or 261 for most: #5339 lists them.
