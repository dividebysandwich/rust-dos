# Are You Afraid of the Dark? The Tale of Orpheo's Curse

The English DOS CD says `AFRAID - Ver 1.0 (1994)` at startup. No
publisher update appeared on the disc, in its readme, in searches for
later releases, or in the R2 patches bucket under the title or Orpheo.
`AFRAID.EXE` is 573,163 bytes (SHA-256
`8041d1764e6dad654e6d48e97290601f9c8917ab68063890baed81167701eb4f`).

Run the disc's installer to create `C:\VNM\AFRAID\AFRAID.BAT`. The
batch file starts the executable on the CD. Give the runner the
resulting drive C folder as `game` and the original disc image as
`disc`. The plan waits for the game's first 640×480 mode and captures
two frames in banked VESA mode 101h.

```sh
python fixtures/run.py fixtures/orpheos-curse/intro.plan.json \
    --setup voodoo3 --exe "$exe" --work "$work" --name intro \
    --arg "game=$game" --arg "disc=$disc" --no-state-cache
python fixtures/compare.py --table "$work/intro"
```

Both frames should render as single images. The VESA pitch should be
1024 bytes at both stops. Main at 81eb340bd uses a 640-byte pitch with
the Voodoo3 and shows five columns of streaks. The plain Super VGA
setup also draws with a 1024-byte pitch.

To compare with a build from before this fix, use a temporary copy of
this fixture with the `game_fixes` line removed from both configurations
and run both builds against that copy. Older builds cannot select a fix
by a name they do not have.

## Voodoo3 reference

The Voodoo3 3000 BIOS in 86Box 6.0 with MS-DOS 6.22 scanned out five
sets of streaks after `voodoo3-pitch.c` wrote CRTC Offset 80h. The 64
128-pixel green runs began at screen columns 0, 128, 256, 384, and
512 (13, 13, 12, 13, and 13 rows). The VESA display thus retained
its 640-byte pitch after the write.

Build the probe with Open Watcom
(`wcl -bcl=dos -ms -fe=PITCH.EXE voodoo3-pitch.c`). Run it with
`tools/guest_probe.py --kind dos` from a private bootable DOS floppy
under the shared run lock. Select `Video.gfxcard=voodoo3_3k_pci`,
put and run `A:\PITCH.EXE`, and capture the window after
`A:\PITCH.TXT` says `ready`. Build a second time with
`-dUSE_VBE_SCANLINE` and repeat to try the BIOS call. It shows one
128×64 green rectangle in the upper left.

The existing `tests/video/data/vesa-offset-register.c` probe reported
CRTC Offset 50h when setting mode 101h. VBE 4F06h set a 1024-byte
pitch while leaving CRTC Offset at 50h. Writing 64h directly to CRTC
Offset afterward left the VBE-reported pitch at 1024 bytes.
