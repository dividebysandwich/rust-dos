# `COMCTL32` `ILC_COLOR*` image list color tables on Windows 98 SE

This probe was written for #4645 (MechCommander Gold Mission Editor's **Map Features -> Terrains** thumbnails and top toolbar icons collapsing to the 20 static Windows system colors).

`ilc8.c` (compiled with MSVC x86 without the CRT, `/O1 /GS- /Oi-`, linked with `/NODEFAULTLIB /ENTRY:entry /SUBSYSTEM:WINDOWS,4.0`, and PE OS/subsystem version patched to `4.0` for Windows 98 SE) logs:

1. `GetDIBits` on a 1x1 monochrome `CreateBitmap` for 4bpp and 8bpp.
2. All 128 even `flags & 0xFE` values (`0x00, 0x02, ..., 0xFE`) passed to `ImageList_Create`, printing every non-`NULL` result with `GetObjectA(DIBSECTION)` `obj`, `bmBitsPixel`, and `biBitCount`.
3. Full initial color tables of `ILC_COLOR` (16 entries), `ILC_COLOR4` (16 entries), and `ILC_COLOR8` (256 entries) via `GetDIBits`.
4. Tests A-E: adding custom-palette 8-bit DIB sections (`src8`, `src8b`) and a 24-bit DIB section (`src24`) via `ImageList_Add`, `ImageList_AddMasked`, `ImageList_Replace`, and `ILC_COLOR8 | ILC_PALETTE`, plus survival across `expand`, `ImageList_Remove(1)`, `ImageList_SetImageCount(12)`, `ImageList_Duplicate`, and `ImageList_Remove(-1)`.
5. Test F: `ImageList_Draw` onto an 8-bit DIB section and an 8-bit screen DC with a realized custom 256-color palette.
6. Test G: `ImageList_Copy(..., ILCF_SWAP)` between two distinct `ILC_COLOR8 | ILC_MASK` lists.
7. Test H: `ImageList_SetIconSize(8, 8)` followed by adding an 8x8 24-bit or 8-bit DIB section.
8. Test I: re-adoption behavior when `cur` returns to `0` via `Remove(-1)`, `Remove(0)`, or `SetImageCount(0)` (both after adopting `src8` and after adding only `src24`).
9. Test J: partial/narrower source DIBs (`biClrUsed=16`, 4-bit, 1-bit) added to `ILC_COLOR8`, and custom 4-bit DIB adoption/expansion in `ILC_COLOR4` and `ILC_COLOR`.
10. Test K: `ImageList_BeginDrag` color table survival (via `ImageList_GetDragImage`).
11. Test L: adding an 8-bit (`src8`, 256 colors) or 1-bit (`src1`, 2 colors) DIB section to an empty `ILC_COLOR4` list.
12. Test M: adding a DIB section whose color table matches the default palette (4-bit VGA into `ILC_COLOR4`, 8-bit halftone into `ILC_COLOR8`), emptying via `Remove(0)` or `Remove(-1)`, and then adding a custom-palette DIB section.

## Runs

- `results-win98se.txt`: Windows 98 SE (`GetVersion=0xC0000A04`, `BITSPIXEL=8`) in 86Box via `tools/guest_probe.py`.
- `results-rust-dos.txt`: built-in Windows 98 SE (`windows_color_depth=8`,
  `BITSPIXEL=8`) with PR #4646 (`pr4646-r4`, exe XXH3-128
  `74b75099a19b017ba3c12c2a5746bc92`).

## Results (Windows 98 SE)

- **Even flags `0x00..0xFE`:** only `0x00`, `0x04`, `0x08`, `0x10`, `0x18`, `0x20`, and `0xFE` succeed; all other 121 even values return `NULL`.
- **`GetDIBits` on 1x1 mono:** 4bpp returns the 16 VGA colors (`7 = C0C0C0`, `8 = 808080`); 8bpp returns all zeros except index `FF = FFFFFF`.
- **Initial tables:** `ILC_COLOR` and `ILC_COLOR4` start with the 16 VGA colors (`7 = C0C0C0`, `8 = 808080`); `ILC_COLOR8` starts with the exact 256-color halftone palette in `gdi32::palette::HALFTONE`.
- **Adoption and one-shot retention (Tests A-E, H-J, L-M):** when adding to an empty `ILC_COLOR`, `ILC_COLOR4`, or `ILC_COLOR8` list before its one-shot adoption flag is set, Windows 98 SE copies the source DIB section's leading color table entries (all 256, or `biClrUsed` / 16 / 2, clamped to the destination table length, leaving any remaining entries unchanged) via `ImageList_Add`, `ImageList_AddMasked`, or with `ILC_PALETTE`. Test L confirms `ILC_COLOR4` copies `src8`'s leading 16 entries and `src1`'s 2 entries. Test M confirms the flag is a true one-shot flag: even when the first DIB's color table matches the default palette, emptying via `Remove(0)` or `Remove(-1)` does not let a later custom-palette DIB replace it. Once set, the adopted table survives `expand`, `Remove(i)`, `Remove(-1)`, `SetImageCount`, `SetIconSize`, and `Duplicate`. If no DIB color table has been adopted yet (e.g. only 24-bit DIBs were added, `I4`/`I5`), emptying the list lets a later DIB adopt its table.
- **Test F (`BITSPIXEL=8`):** `F.draw_on_dib8_with_pal` returns `px0=3E7A6C idx0=C0` and `F.draw_on_screen` returns `px0=339966` (matching `hpal` entry 10).
- **Test K (`BeginDrag`):** the drag image list uses the default halftone palette, not the source list's adopted table.

## Remaining unrelated differences in `results-rust-dos.txt`

- `GETDIBITS_MONO_4` has indices 7 and 8 swapped (`808080 C0C0C0` vs Windows 98 SE `C0C0C0 808080`).
- `GETDIBITS_MONO_8` returns `gdi32`'s halftone default table instead of zeros + `FF = FFFFFF`.
- `FLAG 0xFE` (`ILC_COLORDDB`) returns `GetObjectA(hbmImage, 84, &ds) == 24` (`sizeof(BITMAP)`) instead of `84`.
- Test G (`ImageList_Copy` with `ILCF_SWAP` across two distinct lists) differs (tracked separately in #4652).
- Tests `I1`/`I5`/`I6`/`I7`/`M2`/`M4` show `h=8` vs `h=4` (internal `il.max` sizing after `Remove(-1)` / `SetImageCount(0)`).
