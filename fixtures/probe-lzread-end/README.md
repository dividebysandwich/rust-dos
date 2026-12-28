# LZRead at the end of a compressed file

Comet Busters! 1.4 setup (#5580) expands its sound library using the
Win16 LZRead and _lwrite calls. On rust-dos, LZRead returned -3 at the
end of the valid file. Setup passed the low word to _lwrite as a count
and kept writing.

## The probe

`lzeof.c` makes an SZDD stream of five literal bytes and a control
stream whose header promises five bytes but contains three. It records
the return values, the cursor after a short read, and whether an EOF
read touched its buffer. It then seeks to the end and back to the
start, and checks handles outside and within the compressed slot
range. The log ends with `done`.

Run `build.sh` with Open Watcom to build the Win16 program. Run
`build.cmd` from the x86 MSVC developer command prompt to build the
Win32 version. Run the programs separately on the standard Windows 98
SE machine of `tools/guest_probe.py` in 86Box 6.0. Install the selected
program under `C:\PRB` with `--put`, run it with `--run`, and collect
`C:\PRB\LZEOF.TXT` with `--log` and `--done done`.

## Windows 98 SE results

- The Win16 LZEXPAND and Win32 LZ32 implementations read the short
  final block and give zero on subsequent reads at a valid end of
  file. The buffer remains untouched. Seeking to the end and reading
  gives the same result. Seeking back to the start makes data
  available again.
- Win16 returns -6 when an unused or closed handle lies within slots
  0400h through 040Fh. An invalid handle outside that range returns
  -1. Win32 gives -1 for each of those invalid handles.
- Both implementations return -3 when a read reaches missing
  compressed data before the size declared by the header. An explicit
  seek to the declared end then reads zero. The cursor and partial
  output on an early error are tracked in #5587.
