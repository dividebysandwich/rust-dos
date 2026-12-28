# LZRead at the end of a compressed file

Comet Busters! 1.4 setup (#5580) expands its sound library using the
Win16 LZRead and _lwrite calls. On rust-dos, LZRead returned -3 at the
end of the valid file. Setup passed the low word to _lwrite as a count
and kept writing.

## Reproduce the probes

`lzeof.c` makes an SZDD stream of five literal bytes and a control
stream whose header promises five bytes but contains three. It records
the return values, the cursor after a short read, and whether EOF
reads touched any byte of the buffer. It then seeks to the end and
back to the start, and checks handles within and beyond the compressed
slot range.

`lzwindow.c` makes truncated streams of literal bytes, repeated
references, and mixed tokens. It reads from several offsets and
repeats the read after either a successful prefix or a failed read.
For each read it records the return, current seek position, number
of bytes changed, and a sum of the changed bytes. The Win32 variant
includes requests spanning its 28 KiB read boundary.

Run `build.sh` with Open Watcom to build the Win16 program. Run
`build.cmd` from the x86 MSVC developer command prompt to build the
Win32 version. Passing `window` builds the second probe with either
command. Run each program separately on the standard Windows 98 SE
machine of `tools/guest_probe.py` in 86Box 6.0. Install the selected
program under `C:\PRB` with `--put`, run it with `--run`, and collect
`C:\PRB\LZEOF.TXT` with `--log` and `--done done`.

## Windows 98 SE results

- Win16 LZEXPAND and Win32 LZ32 return zero at a valid end of file.
  A short final read reports exactly the remaining bytes. Subsequent
  reads leave all eight sentinel bytes intact, including after a
  seek to EOF. Seeking to the start makes data available again.
- Win16 returns -6 when an unused or closed handle lies within slots
  0400h through 040Fh. An invalid handle outside that range returns
  -1. Win32 gives -1 for each of those invalid handles.
- Both APIs return -3 when a read reaches missing compressed data
  before the declared end. The call still advances by the bytes it
  delivered. With three literals in the stream and five declared,
  the initial crossing read copies just one byte and leaves offset
  1. An explicit seek to the declared end then reads zero.
- Output retained on an error depends on previous reads and which
  tokens complete a decode window. With 1008 literal bytes in the
  stream, the initial crossing read delivers one byte. With 1009
  literal bytes, it delivers all 1009. With 2160 bytes from 18-byte
  references, the initial crossing read delivers 18 bytes and a
  subsequent one-byte read at offset 18 succeeds. The longer Win32
  request retains the bytes delivered by its earlier successful
  sub-read.

Windows 98 SE exposes the native Win32 interface through LZ32, as
shown by the repository's Windows 98 SE export tables. The emulator's
KERNEL32 compatibility names dispatch to the same handlers as LZ32.
A legacy emulator save retains the original short-read behavior for
an already-open truncated stream. The earlier format saved only
the expanded bytes. Reopening the file uses the decoder rules above.
