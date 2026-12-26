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
  `C:\PRB\TPSPCHD.EXE` via `WinExec`, waits up to 20 seconds until
  `!IsTask(chd_task)` after the child sets window property `chd_done`
  (`exited=1` in the log), claims 16 dummy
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

- **Windows 98 SE** (`4.10.2222`, English) on 86Box 6.0, the standard
  machine of `tools/guest_probe.py`: `results-win98se-86box.txt`. WinG
  1.0's files (`WING.DLL`, `WING32.DLL`, `WINGDE.DLL`, `WINGDIB.DRV`,
  `WINGPAL.WND` and `DVA.386`, from a game's disc, not committed) were
  copied to `C:\WINDOWS\SYSTEM`:

  ```
  python tools/guest_probe.py --kind windows --image w98se.img \
      --put tpspprb.exe='C:\PRB\TPSPPRB.EXE' \
      --put tpspchd.exe='C:\PRB\TPSPCHD.EXE' \
      --put wing.dll='C:\WINDOWS\SYSTEM\WING.DLL' (and the other five) \
      --run 'C:\PRB\TPSPPRB.EXE' --log 'C:\PRB\TPSPPRB.TXT' \
      --done done --out results-win98se-86box.txt
  ```

- **rust-dos**, on its built-in Windows 98 SE at 256 colours:
  `results-rust-dos-main.txt` is main without this change, and
  `results-rust-dos-branch.txt` is with it. These aren't evidence of what
  Windows does.

## What Windows 98 SE does

- **Blocks reassigned with `FarSetOwner(h, GetCurrentPDB())` are freed
  on non-last child task exit:**
  - `h_norm` (4096 B, default owner): `found=1 gf_pdb=1
    owner=child_task` -> `gsize=0 entry=0`.
  - `h_pdb_fix` (4608 B, `GMEM_FIXED`): `found=1 gf_pdb=1
    owner=child_task` -> `gsize=0 entry=0`.
  - `h_pdb_fix2` (4864 B, `GMEM_FIXED`): the same.
  - `h_pdb_mov` (5120 B, `GMEM_MOVEABLE`): the same.
  - `h_to_par` (6144 B, `GMEM_MOVEABLE`, reassigned to `parent_pdb`):
    survived intact (`gsize=6144 gf_pdb=1 owner=parent_task px=7172`),
    proving cleanup is by owner PDB, not creator.
- **A block given to the child's task database stays:** `h_task`
  (5632 B, `FarSetOwner(h, GetCurrentTask())`) has `gf_pdb=0
  owner=child_task` before the exit. After it, with the task gone, it is
  still allocated with the same owner and bytes (`gsize=5632 gf_pdb=0
  owner=child_task px=8182`).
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

## Where rust-dos differs

1. WinG bitmap selectors: rust-dos keeps them as blocks of the global
   heap that nothing owns (`gsize=200 entry=1 owner=zero`), so TOOLHELP
   finds them. Windows 98 SE has them outside it (`gsize=0 entry=0`).
2. `chd_dibptr_postdel`: Windows 98 SE returns an earlier call's pointer
   after `DeleteObject(chd_hbm)` (`nonzero=1 bi_size=40`). rust-dos
   returns 0 (`fixtures/probe-win16-wing-palette`).
3. `pad3_alloc_postdel`: rust-dos gives the freed selector to one of the
   next 16 allocations (`hit_wsel2=1`), where Windows 98 SE doesn't.

The probe doesn't cover `GlobalFreeAll(0)`, or a task that ends after
INT 21h AH=50h switched it to another PDB.
