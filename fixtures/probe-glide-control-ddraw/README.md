# What a Voodoo3's Glide 2 does to a program's own DirectDraw

`glctl.c` (GLCTL.EXE, built by `build.sh`) opens 3dfx's Glide 2 on a
full-screen window and also makes a DirectDraw object of its own, with
exclusive mode, 640x480 at 8 bits and a primary surface, as Apache
Longbow's 3dfx version does (#3765). It moves the display with
`grSstControl` and logs, at each step, the display's mode as GDI and
DirectDraw give it and what the primary's `IsLost` and `Restore` return.
It loads `glide2x.dll` and `ddraw.dll` itself.

- As GLCTL.EXE it opens Glide first, deactivates it, then makes the
  DirectDraw object: Apache Longbow's order. It writes
  `C:\GLCTL\OUT.TXT`.
- Copied as GLCTLB.EXE it makes the DirectDraw object first, then
  opens Glide: Test Drive 4's order. It writes `C:\GLCTL\OUTB.TXT`.

## Results

`results-win95-voodoo3-86box.txt` (GLCTL.EXE) and
`results-b-win95-voodoo3-86box.txt` (GLCTLB.EXE): Windows 95 OSR2.5 with
3dfx's Voodoo3 driver and its `glide2x.dll`, in 86Box on the standard
machine of `tools/guest_probe.py` with `Video.gfxcard=voodoo3_3k_pci`:

```sh
rust-dos-lock shared --name glctl -- python tools/guest_probe.py \
    --kind windows --image W95V3.IMG \
    --put 'GLCTL.EXE=C:\GLCTL\GLCTL.EXE' --run 'C:\GLCTL\GLCTL.EXE' \
    --log 'C:\GLCTL\OUT.TXT' --done done \
    --set 'Video.gfxcard=voodoo3_3k_pci' \
    --out results-win95-voodoo3-86box.txt
```

and the same with GLCTLB.EXE and OUTB.TXT. What they show:

- With Glide first, `grSstWinOpen` sets 640x480 at 16 bits through
  DirectDraw: the window gets WM_DISPLAYCHANGE, and GDI's screen has
  that size. The program's own `SetCooperativeLevel` with exclusive
  mode then fails with DDERR_EXCLUSIVEMODEALREADYSET (88760245), as
  Glide's own DirectDraw object has it on the same window.
  `SetDisplayMode` fails with DDERR_NOEXCLUSIVEMODE (887600E1) and the
  primary's `CreateSurface` with DDERR_NOCOOPERATIVELEVELSET
  (887600D4), as the program's object has no cooperative level.
- With DirectDraw first, the program's exclusive mode and 8-bit mode
  work, and `grSstWinOpen` fails (returns 0). The mode stays the
  program's, and its primary is never lost.
- `grSstControl` returns 1 for DEACTIVATE and ACTIVATE and changes
  nothing either way. In 3dfx's released source of this Glide
  (`glide2x/h3/glide/src/gsst.c`), the function's body is under
  `#if 0`.
- `grSstWinClose` gives the desktop's mode back.

So a program can't have Glide and an exclusive DirectDraw object of its
own on a Banshee or a Voodoo3 at the same time: whichever comes second
fails. rust-dos lets it have both, and moves the display between them
as `grSstControl` asks (`display::give_back` in
`src/win32/ddraw/display.rs` says why).

`results-rust-dos-*.txt` are both programs on rust-dos's built-in
Windows 98 SE with `machine=svga_voodoo3`, on main and on the branch
that changed `give_back`.
