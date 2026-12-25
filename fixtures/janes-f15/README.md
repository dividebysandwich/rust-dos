# Jane's F-15 Setup

The plan starts stock Setup from the v1.02F CD on built-in Windows
98 SE. It uses a Voodoo3, Pentium II, 128 MB and an 800×600 desktop.
It selects the default Casual and Express choices from a fresh
writable drive and captures the result of the copy phase.

Pass an empty directory as `blank` and the supplied CD's Alcohol
120% descriptor as `disc`, with its MDF file beside it. From the
repository root, use a release build and run:

```sh
python fixtures/run.py fixtures/janes-f15/express-copy.plan.json \
    --setup installer --exe RUST_DOS --work OUTPUT --name express \
    --arg blank=EMPTY_DIR --arg disc=F15_V102_F.mds
```

At c089430eab251d4586f99391cd877ff05a02ff43, the final screenshot
shows the file-copy error (XXH3-128
`e089bede52c5ac22c57937bf3a5510a4`). The Setup trace reaches
`VerFindFileA` and gets 0. No files are copied into the game directory.

At 55a78b5d741b5258259554f321eb769410057bad, Setup received 1 from
`VerFindFileA`, and `MoveFileA` succeeded. The final screenshot has
XXH3-128 `9a0fd7a3cd0a5b4102b7151d9ca41823` at 36200000050 emulated
nanoseconds. Setup had copied 2,035 files into the game directory and
was asking whether to add a desktop shortcut. The preceding stops,
input delivery and waits matched main at the same emulated times.

At 0dd64c1e0 two runs of the plan are identical. The last picture has
XXH3-128 `51fdb0883e8d8ef6328977ee8c53e916` at 35800000050 emulated
nanoseconds and shows the same question.

## The tooltip of Next

The wizard shows a tooltip for its buttons. The wait `install-type` is for
the second page without one, though the mouse is still on Next after the
click. Windows 98 SE shows none there either. What explains it: at the click
MFC sends the tooltip TTM_ACTIVATE with FALSE, as rust-dos's log of the
setup shows, and a tooltip that is turned off has no current tool until the
mouse moves on one after it is on again (`fixtures/probe-comctl32-subclass`).

`nexttip.c` shows it on this setup. It starts the setup from the CD, moves
the mouse to Next and clicks after 50 ms, and logs for some seconds when a
tooltip is shown. Then it moves the mouse by a pixel, away and back, and
clicks again. "another page" says that the wizard's page has another first
text than when it was last looked at. The one before the first click is the
page that the wizard starts with.

`nexttip-win98se-86box.txt` is its log from Windows 98 SE in 86Box (the
standard machine of `docs/guest-probes.md`), `nexttip-rust-dos.txt` the one
from rust-dos at 0dd64c1e0:

- After a click on Next, on either page, no tooltip shows for 6 seconds,
  and none after a move of one pixel.
- None shows when the mouse goes to the desktop and back.
- It shows once the mouse has been elsewhere in the wizard.
- rust-dos's tooltip is 19 pixels high, and Windows' 17 (#5379).

It is built with OpenWatcom and run with `tools/guest_probe.py`:

```sh
wcl386 -q -bt=nt -l=nt_win -fe=nexttip.exe nexttip.c user32.lib
python tools/guest_probe.py --kind windows --image W98SE.img \
    --put nexttip.exe='C:\PRB\NEXTTIP.EXE' --cd DISC.cue \
    --run 'C:\PRB\NEXTTIP.EXE' --log 'C:\PRB\NEXTTIP.TXT' --done done \
    --out nexttip-win98se-86box.txt
```

For rust-dos's log the command has `--no-86box --rust-dos RUST_DOS` and
`--rust-dos-out nexttip-rust-dos.txt` in place of `--image` and `--out`.
