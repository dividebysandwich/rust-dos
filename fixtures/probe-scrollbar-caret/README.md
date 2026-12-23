# The caret of a scroll bar control with the focus

`caret.c` (`CARET.EXE`) gives a SCROLLBAR control the focus and moves its
thumb with `SetScrollPos`, `SBM_SETPOS`, `SetScrollRange`,
`SetScrollInfo`, clicks, a drag and a key (#5000). After each step it logs
`GetCaretPos` and each picture of the control it sees in 1.3 seconds of
blinking: the pixels along the control, a letter each (`.` the face, `w`
white, `g` dark grey, `#` black), then 16 across it at the caret. It does
so for a vertical control, a horizontal one, and a horizontal one whose
window is a pixel further to the right.

Then it shows a caret made with `CreateCaret(window, 1, 6, 6)`, the grey
one, in a window at an even and an odd place, and takes controls 20
pixels wide through a page that changes the thumb's size, a drag that the
program answers with `SetScrollPos`, a bar without a thumb and resizes.
Last it logs what enables and disables a control.

    WATCOM=/path/to/openwatcom sh build.sh

    python tools/guest_probe.py --kind windows --image w98se.img \
        --put fixtures/probe-scrollbar-caret/caret.exe='C:\CARET.EXE' \
        --run 'C:\CARET.EXE' --log 'C:\CARET.LOG' --done done \
        --timeout 700 --out results-win98se.txt

`results-win98se.txt` is from Windows 98 SE (English) on 86Box 6.0.

## What it found

- The caret starts two pixels inside the thumb and is four pixels smaller
  than it each way.
- It inverts every second pixel, those that are white in the shaft's
  pattern. The pattern belongs to the window: it is the same with the
  window a pixel to the right. `CreateCaret` with the bitmap 1 makes the
  same caret in any window.
- `SetScrollPos`, `SBM_SETPOS`, `SetScrollRange` and `SetScrollInfo` with
  a redraw move the caret with the thumb, at every moment of its blink. A
  click or a key moves it only through the `SetScrollPos` with which the
  program answers its WM_VSCROLL or WM_HSCROLL.
- The caret keeps the size it got with the focus when the page changes the
  thumb's.
- `SetScrollPos` without a redraw leaves the caret where it is, and so
  does the WM_PAINT after it. The caret then blinks on the shaft.
- During a drag the caret is hidden. It stays at its place, or goes to
  that of the position which the program sets.
- Resizing the control moves the caret with the thumb. In one of 30
  pixels, which has no thumb, it is two pixels past the first arrow.
- With the range 0 to 0, the thumb and the caret are at the start.
- An arrow key's WM_KEYUP sends SB_ENDSCROLL.
- Nothing of the caret is left behind, neither where the thumb was nor
  after the control lost the focus. `GetCaretPos` still gives the caret's
  last place then.
- A drag sends each position once, however often the mouse moves within it.
- `SetScrollInfo` with `SIF_DISABLENOSCROLL` and a page as large as the
  range disables the control's window, which loses the focus. The next
  `SetScrollInfo` or `SetScrollRange` that gives the thumb room enables
  it, without giving the focus back. A later `SetScrollInfo` enables one
  that `EnableWindow` disabled, too.

The built-in Windows gives the same places and states. Run it with
`windows_color_depth=8`, since the program looks for the caret in the
colours of a 256-colour screen. Two things differ: nothing blinks its
caret, so each step has one picture, and the arrow buttons and a clicked
shaft look as #5010 says. Nor are the arrows of a bar of 30 pixels as
large: 13 pixels in place of 15, so the caret is at 15 there, not 17.
