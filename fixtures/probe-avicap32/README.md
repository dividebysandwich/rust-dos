# AVICAP32.DLL without a capture card

`capprobe.c` (`CAPPROBE.EXE`) calls `capGetDriverDescriptionA` and
`capCreateCaptureWindowA`, and sends the window WM_CAP messages.

Build it with `build.sh`. `results-win98se-86box.txt` is its log on Windows
98 SE (English) on 86Box 6.0, run with `tools/guest_probe.py`:

```sh
python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'fixtures/probe-avicap32/capprobe.exe=C:\CAPPROBE.EXE' \
    --run 'C:\CAPPROBE.EXE' --log 'C:\CAPPROBE.LOG' --done done \
    --work WORK --out results-win98se-86box.txt
```

The DLL there (4.03.1998) exports `capCreateCaptureWindowA` as ordinal 2 and
`capGetDriverDescriptionA` as 3, and no Unicode versions. Its import table
names KERNEL32, USER32, GDI32, WINMM, MSVFW32 and MSVCRT20.

## Results

- No index has a driver. The function returns 0, empties both texts and
  leaves the last error.
- The window is made without a driver. Its class is `ClsCapWin`, with style
  500Bh, 20 extra bytes and brush 13, and its pixels are black. A child
  without a parent isn't made.
- Setting the callbacks for errors and for the status returns 1. Each of the
  other messages in the log returns 0 and leaves its buffer.
- The window calls the error callback with 0 and an empty text as some
  commands start, and with 418 when a driver doesn't connect.
