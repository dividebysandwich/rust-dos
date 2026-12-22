# What SubtractRect does in USER and in USER32

`rect.c`, built for Win16 (`RECT16.EXE`) and for Win32 (`RECT32.EXE`),
calls SubtractRect for 23 pairs of rectangles, each with a third
rectangle, the first source and the second source as the destination
(#4987).

    WATCOM=/path/to/openwatcom sh build.sh

    python tools/guest_probe.py --kind windows --image w98se.img \
        --put fixtures/probe-win16-subtractrect/rect16.exe='C:\RECT16.EXE' \
        --put fixtures/probe-win16-subtractrect/rect32.exe='C:\RECT32.EXE' \
        --run 'C:\RECT16.EXE' --log 'C:\RECT.LOG' --done done \
        --out results-win98se.txt

`results-win98se.txt` is from Windows 98 SE (English) on 86Box 6.0.

- Both cut the first rectangle short where the second covers a whole side
  of it, and leave it as it is where the second covers a corner, a part of
  a side or a band across it.
- Where the second covers all of the first, the result is 0 and the
  destination is empty.
- Where the first is empty, the result is 0 and the destination is the
  first, not cleared.
- They differ where the destination is the second source. USER32 gives
  what it does elsewhere. USER copies the first rectangle there before it
  reads the second, so nothing is left: the result is 0 and the
  destination is empty, or the first rectangle where that is empty.

The unit test `subtract_rect_does_what_windows_98_does` replays the log.
