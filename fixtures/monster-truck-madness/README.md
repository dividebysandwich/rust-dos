# Monster Truck Madness

`dispdib-intro.plan.json` plays the opening films of the original 1996
CD edition through Win32 DisplayDibWindow, then reaches the title.
Install from `SETUP.EXE` on the CD to its default location in built-in
Windows. Give the installed C: drive as `game` and the CD ISO as `disc`.
The runner uses an overlay for the installation.

The setup uses built-in Windows 98 SE, Voodoo3, a Pentium II, 64 MB,
an 8-bit desktop and 200000 cycles. The log shows `LoadModule`,
`SendMessageA` with DDM_BEGIN (`0403h`), and the BIOS's mode 13h
switches. The XXH3-128 frames from `57f00d887` and `0fe376129` are
`5f111c7ab9cc8424af6c71ba6ed8f868` at 30 s and
`686e07a565e57cfd07921a986f965cb4` at 90 s. Both runs reach the
Win32 DISPDIB path and match at both stops.
