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
of bytes changed, and whether the changed prefix matches the known
bytes and the entire suffix still holds its sentinel. The Win32
variant includes requests on either side of 28 KiB.

`lzedge.c` opens through LZInit and LZOpenFile. It checks a cold seek
to declared EOF, zero and negative read counts, seeks and retries
after a failed read, a missing second reference byte, and a header
with no payload declaring positive or zero length. It records the
whole eight-byte buffer. The Win32 probe also records the last error.

Run `build.sh` with Open Watcom to build the Win16 program. Run
`build.cmd` from the x86 MSVC developer command prompt to build the
Win32 version. Passing `window` builds the window probe and passing
`edge` builds the edge probe with either command. Run each program
separately on the standard Windows 98 SE machine of
`tools/guest_probe.py` in 86Box 6.0. Install the selected program
under `C:\PRB` with `--put`, run it with `--run`, and collect
`C:\PRB\LZEOF.TXT` or the edge probe's `C:\PRB\LZEDGE.TXT` with
`--log` and `--done done`.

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
  subsequent one-byte read at offset 18 succeeds. With 28,671
  available literals, a 28,672-byte Win32 request leaves offset
  28,253. With 28,672 available literals, a 28,673-byte request leaves
  offset 28,672. Both return -3.
- A zero-count call at the start of the truncated three-byte stream
  leaves the buffer intact. The following crossing read returns -3
  without delivering bytes. On a fresh handle, an invalid signed
  count returns -7 and a following crossing read delivers one byte
  before returning -3. Seeking backward to zero after that failure
  lets a one-byte read start again. Seeking forward and within the
  previous output returns the corresponding bytes. A zero-count call
  after rewinding from a crossing failure leaves the cursor and
  buffer alone. The following crossing read once again writes one
  byte and returns -3. The two rewind logs show these three
  consecutive calls from the edge probe.
- LZCopy and CopyLZFile use a separate output contract in the edge
  probe. They write all three present decoded bytes, report -3, and
  preserve the caller's LZ seek position. Their results are kept in
  the logs as controls alongside the LZRead observations.

Windows 98 SE exposes the native Win32 interface through LZ32, as
shown by the repository's Windows 98 SE export tables. The emulator's
KERNEL32 compatibility names dispatch to the same handlers as LZ32.
A legacy emulator save retains the original short-read behavior for
an already-open truncated stream. The earlier format saved only
the expanded bytes. Reopening the file uses the decoder rules above.

## Signed counts and prior decoder activity

Build with `counts` for the extra calls made inside the full edge
sequence, or `cold` for an isolated pair of reads. Each program writes
LZEDGE.TXT. Run each on a clean Windows 98 SE image and use the logs
named results-counts and results-cold. The counts logs select only
the additional cases. The Win32 log represents one byte as hex.

Win16 returns -7 for a negative count on a valid raw DOS handle
and -1 for an invalid handle outside the compressed slot range.
On Win32, a count of -65535 follows the low word 1 and reads one
byte. A count of -65536 has low word zero and returns zero without
moving or writing. With a fresh Win32 decoder, the next crossing
read returns -3 without changing the cursor or the buffer. With a
fresh Win16 decoder, a zero-byte read at offset 1 likewise leaves
the next failed read at offset 1 with the buffer intact.

Earlier opens and reads affect the observed Windows result on the
same truncated input. In the full sequence both APIs return -3
after writing abc from offset 1 and leaving the cursor at 4. In the
Win32 low-word-zero case Windows also returns -3 and leaves offset
4 after writing FF followed by abc. The probe does not establish
where Windows obtained those bytes. The emulator handles each
open file independently and gives the isolated results above
in both sequences. This difference is limited to the malformed
controls.

## Play through setup and start Level 1

Use the original Comet Busters! 1.4 installer files. Put them into an
otherwise empty DOS drive directory, in its CD subdirectory.
`files.json` identifies the tested installer and game executable.
Run this from the repository root with the build and directory paths:

```sh
python -I fixtures/run.py fixtures/probe-lzread-end/installer-gameplay.plan.json \
  --exe PATH_TO_RUST_DOS --arg game=PATH_TO_INPUT_DRIVE --setup comet \
  --work PATH_TO_RUN --name installed-play --limit 105 --no-state-cache
```

Setup should report success and write a 27,136-byte WAVMIX16.DLL.
The plan dismisses the final setup prompts, launches the installed
game, starts Level 1, steers and fires, then returns to DOS. On the
unfixed build setup keeps writing after the valid compressed stream
ends. Stop that run once the log shows the unexpected -3.
