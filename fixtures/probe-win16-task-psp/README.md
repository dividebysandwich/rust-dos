# Win16 task-exit cleanup for PDB-owned blocks and WinG 1.0 bitmaps

This probe measures what real Windows 98 SE does when a non-last Win16
child task exits without freeing its global allocations or deleting its
WinG 1.0 bitmaps, both while the parent task holds `WING.DLL` resident
across child exit (`chd_hbm`) and after the parent calls
`FreeLibrary(wing)` so `WING.DLL` unloads (`chd_hbm2`). It covers the
remaining task-exit case mentioned in #5263 (closed by #5261).

## The programs

- `tpspprb.c` (`TPSPPRB.EXE`): parent Win16 program. Loads
  `TOOLHELP.DLL` and `WING.DLL`, keeps `WING.DLL` resident across child
  exit, creates surviving parent negative controls (`neg_par_norm`,
  `neg_par_pdb_fix`, `neg_par_hbm`, `neg_par_hbm_nodc`), launches
  `C:\PRB\TPSPCHD.EXE` via `WinExec`, waits until `!IsTask(chd_task)`
  after the child sets window property `chd_done`, claims 16 dummy
  `GlobalAlloc(GMEM_FIXED, 32)` blocks to rule out LIFO selector reuse,
  and checks `GlobalSize`, `GlobalHandle`, `TOOLHELP.GlobalEntryHandle`,
  `GetObject`, `WinGGetDIBPointer`, sentinel bytes, and `DeleteObject`.
  It then runs a 3-stage check on `chd_hbm2` (`DE AD BE EF`):
  1. Pre-unload controls: live/freed `GlobalAlloc` selector self-test
     (`ctrl_live_gmem`, `ctrl_freed_gmem`) plus `GetObject`,
     `VERR`/`LSL`/`GetSelectorLimit`/`IsBadReadPtr`, and direct read of
     `chd_hbm2` while `WING.DLL` is still loaded.
  2. Post-`FreeLibrary(wing)` (`wing_loaded=0`): 16 dummy
     `GlobalAlloc(GMEM_FIXED, 32)` claims (`pad2_alloc_postwing`),
     `GetObject`, `GetDIBits` (`dib2_buf`),
     `VERR`/`LSL`/`GetSelectorLimit`/`IsBadReadPtr` guard checks, and
     guarded direct far-pointer read of `DE AD BE EF` from `chd_wsel2`.
  3. Post-`DeleteObject(chd_hbm2)`: `GetObject`, selector checks, and
     16 more dummy `GlobalAlloc(GMEM_FIXED, 32)` claims
     (`pad3_alloc_postdel`).
  Writes symbolic normalized results to `C:\PRB\TPSPPRB.TXT`, opening
  and closing on each line, and ends with `done`.
- `tpspchd.c` (`TPSPCHD.EXE`): child Win16 program. Allocates blocks of
  distinct sizes (`h_norm` 4096, `h_pdb_fix` 4608, `h_pdb_fix2` 4864,
  `h_pdb_mov` 5120, `h_task` 5632, `h_to_par` 6144, `h_dde` 6656), calls
  `KERNEL.FarSetOwner` (ordinal 403), writes sentinel bytes into
  `h_to_par` (`71 72`), `h_task` (`81 82`), and two WinG 1.0 8-bit DIB
  sections (`chd_hbm` 37x5 with `A5 5A 3C C3`, `chd_hbm2` 19x3 with
  `DE AD BE EF`), records pre-exit `GlobalEntryHandle` state and
  `GetObject` selector match in window properties on `"TpspPrbWnd"`,
  deletes its WinG DC, calls `FreeLibrary(wing)` (usage drops 2 to 1),
  and exits without freeing its blocks or deleting either bitmap.

`build.sh` and `build.cmd` build both programs with Open Watcom 2.0
(`2026-10-01-Build`, `wcl -q -bt=windows -l=windows -zW -ml`).

## Where it ran

- **Windows 98 SE (`4.10.2222`, English), booted inside rust-dos**
  (`results-win98se-booted.txt`, Run 5):
  - rust-dos build: unmodified base commit `8bed4d440` (local `quick`
    build, `builtin_windows=false` boot path).
  - Guest image: fresh disposable copy of a previously installed
    Windows 98 SE image (not a fresh reinstall for this probe; original
    left untouched), mounted with `C=<copy> -boot -inplace`.
  - WinG 1.0 runtime files (`WING.DLL`, `WING32.DLL`, `WINGDE.DLL`,
    `WINGDIB.DRV`, `WINGPAL.WND`, `DVA.386`, from a game installation,
    not committed) placed in `C:\WINDOWS\SYSTEM`; `WIN.INI` set to
    `run=C:\PRB\TPSPPRB.EXE`.
  - Configuration: `cpu=pentium_ii`, `machine=svga_voodoo3`,
    `memsize=128`, `builtin_windows=false`, `cycles=25000`,
    `game_fixes=false`, `version_check=false`.
  - Boot log lines proving real Windows answered:
    `[MAIN] Processing Command: BOOT -l C` and
    `[BOOT] Booting from drive C: (unit 80h)` (the log echoes
    `memsize=128`, `cpu=pentium_ii`, and `[3DFX]`;
    `builtin_windows=false`, `game_fixes=false`, and `cycles=25000`
    come from the config file).
  - Not run in 86Box for this probe (86Box and its ROM set were not
    installed on the investigation host).
- **rust-dos built-in Windows, `main` baseline (`8bed4d440`)**:
  `results-rust-dos-main.txt` (`builtin_windows=true`,
  `windows_version=98se`, `windows_color_depth=8`, `game_fixes=false`).
  Not evidence of real Windows behaviour.
- **rust-dos built-in Windows, branch**: `results-rust-dos-branch.txt`
  (same settings as `main` baseline, built from this branch's `src/`
  diff, commit `74a108d8f`). Not evidence of real Windows behaviour.

## Justification under `docs/real-behaviour.md` ("Real systems booted in rust-dos")

Claims relied upon as OS evidence fall within the five allowed
categories for Windows' own code running on real Windows 98 SE booted
inside rust-dos:

- **Categories 1 & 2 (API return values and Windows' own tables):**
  `GlobalAlloc`, `GlobalFree`, `GlobalLock`/`GlobalUnlock`,
  `GlobalSize`, `GlobalHandle`, `KERNEL.FarSetOwner`, `GetCurrentTask`,
  `GetCurrentPDB`, `TOOLHELP` `GlobalEntryHandle`, `GetObject` on a
  DIB section, `DeleteObject`, `WING.DLL`'s `WinGCreateDC`,
  `WinGCreateBitmap`, and `WinGGetDIBPointer`, `LoadLibrary` /
  `FreeLibrary`, `GetModuleHandle`, `GetModuleUsage`, `WinExec`, and
  `IsTask`.
- **Category 3 (probe-driven window properties):** `SetProp`/`GetProp`
  and `PostMessage(hwnd, WM_USER + 1, 0, 0)` on `"TpspPrbWnd"`.
- **Category 4 (DIB section pixels read via the DIB's own pointer or
  `GetDIBits`):** sentinel bytes `A5 5A 3C C3` read from `chd_hbm` via
  `WinGGetDIBPointer` after child exit, and `DE AD BE EF` read from
  `chd_hbm2` via both `GetDIBits` and the DIB's own selector
  `chd_wsel2` before and after `FreeLibrary(wing)`.
- **Category 5 (probe output file on the booted image disk):**
  `C:\PRB\TPSPPRB.TXT`, read back offline with `tools/fat_image.py`,
  ending with `done`.

Diagnostic-only checks (excluded from formal real-CPU evidence under
`docs/real-behaviour.md`):

- `VERR`, `LSL`, `GetSelectorLimit`, and `IsBadReadPtr` are used as
  safety guards and diagnostics (`ctrl_live_gmem`, `ctrl_freed_gmem`,
  `chd_wsel2_prewing`, `chd_wsel2_postwing`, `chd_wsel2_postdel`).
  Under "Real systems booted in rust-dos", segment checks (`VERR`,
  `LSL`) depend on rust-dos's CPU implementation, so they do **not**
  serve as standalone proof of hardware fault/segment behaviour.
  Crucially, post-`FreeLibrary(wing)` pixel survival is settled
  independently by the unconditional `pad2_alloc_postwing: ok_count=16
  hit_wsel2=0`, `GetObject`, and `GetDIBits: lines=3 px=DEADBEEF`
  checks (none of which invoke `VERR`, `LSL`, or `IsBadReadPtr`),
  corroborated by the actual far-pointer dereference
  `chd_hbm2_postwing_read: ok=1 px=DEADBEEF` (which ran behind the
  diagnostic safety guard `v=1 && brd=0` to avoid faulting if freed).
  Post-`DeleteObject` selector freeing saw `pad3_alloc_postdel:
  hit_wsel2=0` on Windows 98 SE (so freeing on `DeleteObject` follows
  `#5261`, while `chd_wsel2_postdel` reporting `verr=0 lsl_ok=0
  bad_rd=1` is noted as diagnostic only).

Why none of the excluded areas decides the OS-evidence claims:

- **No timing / scheduling dependency:** child writes all properties
  before setting `chd_done` and exiting; parent inspects only after
  `chd_done` is set and `!IsTask(chd_task)` returns true (`mod_use=0`
  in Run 5).
- **No machine-size, device, display-compatible bitmap, BIOS, or DOS
  call dependency:** explicit 8bpp DIB sections only; no
  `CreateCompatibleBitmap`, `GlobalMemoryStatus`, `GetSystemInfo`, or
  mouse/keyboard injection.
- **No game fixes:** `game_fixes=false`.
- **Not code changed by this pull request:** the booted run used
  unmodified `8bed4d440` with `builtin_windows=false`.

## What Windows 98 SE does

- **Blocks reassigned with `FarSetOwner(h, GetCurrentPDB())` are freed
  on non-last child task exit:**
  - `h_norm` (4096 B, default owner): `found=1 gf_pdb=1
    owner=child_task` -> `gsize=0 entry=0`.
  - `h_pdb_fix` (4608 B, `GMEM_FIXED`): `found=1 gf_pdb=1
    owner=child_task` -> `gsize=0 entry=0`.
  - `h_pdb_fix2` (4864 B, `GMEM_FIXED`): `found=1 gf_pdb=1
    owner=child_task` -> reused as `gsize=96 owner=other gf_pdb=0`.
  - `h_pdb_mov` (5120 B, `GMEM_MOVEABLE`): `found=1 gf_pdb=1
    owner=child_task` -> reused as `gsize=128 owner=other gf_pdb=0`.
  - `h_to_par` (6144 B, `GMEM_MOVEABLE`, reassigned to `parent_pdb`):
    survived intact (`gsize=6144 gf_pdb=1 owner=parent_task px=7172`),
    proving cleanup is by owner PDB, not creator.
- **WinG 1.0 bitmap selectors are NOT in the KERNEL global arena and
  survive both child task exit and `FreeLibrary(wing)`:**
  - `before chd_wsel`, `after neg_par_wsel`, `after neg_par_wsel_nodc`,
    and `after chd_wsel` all report `gsize=0 ghandle_nz=0 entry=0`.
  - Post-child-exit (`chd_hbm`, `WING.DLL` still loaded):
    `pad_alloc: ok_count=16 hit_wsel1=0 hit_wsel2=0`; `GetObject`
    returns `getobj=14 chd_go1_same=1 bm_bits_nz=1 bm_bits_same_sel=1
    bm_bits_off=0`; `WinGGetDIBPointer` returns `nonzero=1 same_sel=1
    same_as_getobj=1 bi_size=40 w=37 h=5 px=A55A3CC3`; `DeleteObject`
    returns `ok=1` and subsequent `GetObject` returns `0`.
  - Pre-unload positive control (`chd_hbm2`, `wing_loaded=1`):
    `getobj=14 bm_bits_same_sel=1`, `chd_hbm2_prewing_read: ok=1
    px=DEADBEEF` (`sel_check`: `verr=1 lsl_ok=1 lsl_lim=59 gsel_lim=59
    bad_rd=0`).
  - Post-`FreeLibrary(wing)` (`wing_loaded=0`):
    `pad2_alloc_postwing: ok_count=16 hit_wsel2=0`; `GetObject` returns
    `getobj=14 bm_bits_nz=1 bm_bits_same_sel=1 bm_bits_off=0`;
    `GetDIBits` returns `lines=3 px=DEADBEEF`; direct read via
    `chd_wsel2` returns `ok=1 px=DEADBEEF` (diagnostic `sel_check`:
    `verr=1 lsl_ok=1 lsl_lim=59 gsel_lim=59 bad_rd=0`).
  - Post-`DeleteObject(chd_hbm2)`: `ok=1`, `GetObject` returns `0`
    (diagnostic `sel_check`: `verr=0 lsl_ok=0 lsl_lim=0 gsel_lim=0
    bad_rd=1`; `pad3_alloc_postdel: ok_count=16 hit_wsel2=0`).
- **Parent negative controls all survived:** `neg_par_norm` (7168 B),
  `neg_par_pdb_fix` (7680 B), `neg_par_hbm` (`getobj=14`),
  `neg_par_hbm_nodc` (`getobj=14`).

## Separate behaviours kept out of scope for this change

1. `h_task` (`FarSetOwner(h, GetCurrentTask())`, 5632 B): on Windows
   98 SE, `before h_task` reports `gf_pdb=0 owner=child_task`, and
   `after h_task` stays alive (`gsize=5632 gf_pdb=0 owner=child_task
   px=8182`). Built-in Windows assigns default `GlobalAlloc` ownership
   to `task.handle` (TDB) rather than `task.psp` (PDB) and sets
   `GF_PDB_OWNER` for both, so it frees `h_task` on task exit.
2. WinG bitmap selector arena visibility: built-in Windows backs WinG
   bitmaps with global arena entries (`gsize=200 entry=1`) rather than
   non-arena LDT selectors (`gsize=0 entry=0` on Windows 98 SE).
3. `chd_dibptr_postdel`: Windows 98 SE returns an earlier call's
   pointer after `DeleteObject(chd_hbm)` (`nonzero=1 bi_size=40`), as
   already noted in `fixtures/probe-win16-wing-palette`; built-in
   Windows intentionally returns `0`.
4. Post-`DeleteObject` LDT reuse order (`pad3_alloc_postdel`):
   built-in Windows reused `chd_wsel2` immediately (`hit_wsel2=1`);
   Windows 98 SE did not within 16 `GlobalAlloc(GMEM_FIXED, 32)` calls
   (`hit_wsel2=0`).
