# The caret of a scroll bar control with the focus

`caret.c` (`CARET.EXE`) gives a SCROLLBAR control the focus and moves its
thumb with `SetScrollPos`, `SBM_SETPOS`, `SetScrollRange`,
`SetScrollInfo`, clicks, a drag and a key (#5000). After each step it logs
`GetCaretPos` and each picture of the control it sees in 1.3 seconds of
blinking: the pixels along the control, a letter each (`.` the face, `w`
white, `g` dark grey, `#` black), then 16 across it at the caret. It does
so for a vertical control, a horizontal one, and a horizontal one whose
window is a pixel further to the right.

    WATCOM=/path/to/openwatcom sh build.sh

    python tools/guest_probe.py --kind windows --image w98se.img \
        --put fixtures/probe-scrollbar-caret/caret.exe='C:\CARET.EXE' \
        --run 'C:\CARET.EXE' --log 'C:\CARET.LOG' --done done \
        --timeout 330 --out results-win98se.txt

`results-win98se.txt` is from Windows 98 SE (English) on 86Box 6.0.

## What it found

- The caret starts two pixels inside the thumb and is four pixels smaller
  than it each way.
- It inverts every second pixel, those that are white in the shaft's
  pattern. The pattern belongs to the window: it is the same with the
  window a pixel to the right.
- Each call that draws the bar again moves the caret with the thumb, at
  every moment of its blink. So do a click and a key, whose WM_VSCROLL or
  WM_HSCROLL the program answers with `SetScrollPos`.
- The caret keeps its size when the page makes the thumb larger.
- `SetScrollPos` without a redraw leaves the caret where it is, and so
  does the WM_PAINT after it. The caret then blinks on the shaft.
- A drag of the thumb leaves it where it is too.
- With the range 0 to 0, the thumb and the caret are at the start.
- Nothing of the caret is left behind, neither where the thumb was nor
  after the control lost the focus. Disabling the control takes the focus
  away.
