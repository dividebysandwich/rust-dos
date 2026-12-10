# GlobalDOSAlloc's block size on Windows 98 SE

This probe was for #3792. Battle Isle: The Andosia War's 16-bit thunk
DLL asks GlobalDOSAlloc for 13 bytes, a CD-ROM device request header,
and writes the request's fields up to offset 19h of the block. rust-dos
gave the block 16 bytes, a selector with the limit 0Fh, and the write
at 0Eh raised a general protection fault.

`gdosa.c` is a Windows 3.1 program. For each of 1, 0Dh, 10h, 11h, 18h,
1Ah, 1Fh, 20h, 21h, 64h, 800h and 1000h bytes it asks for a block from
GlobalDOSAlloc, from GlobalAlloc with GMEM_FIXED and from GlobalAlloc
with GMEM_MOVEABLE (locked), and logs each block's selector limit (LSL)
and GlobalSize. It writes `C:\PRB\PRB.TXT` and ends. `build.cmd` builds
`GDOSA.EXE` with Open Watcom.

## The runs

Windows 98 SE ran in 86Box 6.0 on the standard machine of
`tools/guest_probe.py`, and rust-dos's built-in Windows 98 SE ran the
same program beside it, through `guest_probe.py --kind windows` with
`GDOSA.EXE` put in `C:\PRB` and run there.
`results-win98se-86box.txt` is 86Box's log and
`results-rust-dos-before.txt` rust-dos's, from a build of #3796's first
commit, whose GlobalDOSAlloc is main's.

## Results

- Windows 98 SE gives GlobalDOSAlloc's blocks in whole 32-byte
  units, as GlobalAlloc's: 1, 0Dh and 10h bytes get the limit 1Fh and
  the GlobalSize 20h, 21h bytes 3Fh and 40h, 64h bytes 7Fh and 80h.
- rust-dos gave GlobalDOSAlloc's blocks 16-byte units: the limit 0Fh
  and GlobalSize 10h for 1 to 10h bytes, 2Fh and 30h for 21h, 6Fh and
  70h for 64h. Its GlobalAlloc's blocks already match Windows 98 SE's.
- GetVersion's high word, the DOS version, is 070Ah (7.10) on Windows
  98 SE and 0500h on rust-dos (#3795).
