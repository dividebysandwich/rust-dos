# `COMCTL32` `ILC_COLOR*` image list color tables on Windows 98 SE

This probe was written for #4645 (MechCommander Gold Mission Editor's **Map Features -> Terrains** thumbnails and top toolbar icons collapsing to the 20 static Windows system colors).

`ilc8.c` (compiled with MSVC x86 without the CRT, `/O1 /GS- /Oi-`, linked with `/NODEFAULTLIB /ENTRY:entry /SUBSYSTEM:WINDOWS,4.0` and PE OS/subsystem version patched to `4.0` for Windows 98 SE) logs:

1. `GetDIBits` on a 1x1 monochrome `CreateBitmap` for 4bpp and 8bpp.
2. `ImageList_Create` for `ILC_COLOR`, `ILC_COLOR4`, `ILC_COLOR8`, `ILC_COLOR16`, `ILC_COLOR24`, `ILC_COLOR32`, `ILC_COLORDDB`, and invalid `flags & 0xFE` values `0x02`, `0x06`, `0x0A`, `0x0E`, `0x12`, `0x16` (checking `GetObjectA` `DIBSECTION` fields and full 16/256-entry color tables via `GetDIBits`).
3. Tests A-E: adding custom-palette 8-bit DIB sections (`src8`, `src8b`) and a 24-bit DIB section (`src24`) via `ImageList_Add`, `ImageList_AddMasked`, `ImageList_Replace`, and `ILC_COLOR8 | ILC_PALETTE`, then checking color table survival across `expand`, `ImageList_Remove(1)`, `ImageList_SetImageCount(12)`, `ImageList_Duplicate`, `ImageList_Remove(-1)`, and `ImageList_SetIconSize`.
4. Test F: `ImageList_Draw` onto an 8-bit DIB section and screen DC with a realized custom 256-color palette.
5. Test G: `ImageList_Copy(..., ILCF_SWAP)` between two distinct `ILC_COLOR8 | ILC_MASK` lists.

## Runs

- `results-win98se.txt`: Windows 98 SE (`GetVersion=0xC0000A04`, `BITSPIXEL=8`) in 86Box via `tools/guest_probe.py`.
- `results-rust-dos.txt`: built-in Windows 98 SE (`BITSPIXEL=32`) with PR #4646 applied.

## Results (Windows 98 SE)

- `GETDIBITS_MONO_4` returns the 16 VGA colors (`7 = C0C0C0`, `8 = 808080`). `GETDIBITS_MONO_8` returns all zeros except index `FF = FFFFFF`.
- `ImageList_Create` returns `NULL` for `flags & 0xFE` in `{0x02, 0x06, 0x0A, 0x0E, 0x12, 0x16}`.
- `ILC_COLOR` creates a 4bpp DIB section (`bmBpp=4, biBpp=4`). `ILC_COLOR4` uses the 16 VGA colors (`7 = C0C0C0`, `8 = 808080`). `ILC_COLOR8` uses the exact 256-color halftone palette in `gdi32::palette::HALFTONE` (all 256 entries match byte-for-byte).
- When the first image added to an empty `ILC_COLOR8` list (`cur == 0`) is an 8-bit DIB section (via `ImageList_Add`, `ImageList_AddMasked`, or with `ILC_PALETTE`), Windows 98 SE adopts the source DIB section's 256-entry color table and preserves raw pixel indices. Later adds (`cur > 0`) and `ImageList_Replace` keep the existing table. Adding a 24-bit DIB first keeps the halftone palette.
- An adopted color table survives `expand`, `ImageList_Remove(1)`, `ImageList_SetImageCount(12)`, `ImageList_Duplicate`, and `ImageList_Remove(-1)`.
- Test F (`ImageList_Draw` onto an 8-bit DIB with a realized custom palette) yields `px0=3E7A6C idx0=C0` on both Windows 98 SE and rust-dos.
- Test G (`ImageList_Copy` with `ILCF_SWAP` between two distinct lists) leaves both lists unchanged on Windows 98 SE (tracked separately in #4652).
