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
  `GlobalAlloc(GMEM_FIXED, 32)` blocks (difference 2 below),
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

- `tpsepar.c` (`TPSEPAR.EXE`): the cases the two above leave out. Built
  under three names, it is the parent, `TPSECHD.EXE`, the child, which
  expects Windows 3.0 as Open Watcom's linker marks it, and
  `TPSEC40.EXE`, the same child, which `mark40.py` marks for Windows 4.0.
  The parent never loads `WING.DLL`. Its tests:
  - what stays after a child that unloads `WING.DLL` as its last user,
    after one that leaves it loaded, and after the 4.0 child: blocks of
    each kind of owner, a WinG bitmap, one that is still selected in a
    WinG DC, one of 640 by 480, which takes five selectors, and a bitmap
    of `CreateCompatibleBitmap` whose pointer `WinGGetDIBPointer` gave;
  - the calls that take a block's handle, with a WinG bitmap's selector,
    one from `AllocSelector` and a freed one;
  - `GlobalFree` and `FreeSelector` of a WinG bitmap's selector;
  - blocks given to a free selector that the PDB or the module of a later
    task then gets. `given7` has the selector's low bits set in its owner
    and `given6` has bit 0 clear. The digits add 1 for a block that is
    there, 2 for `GF_PDB_OWNER` and 4 for the owner asked about;
  - `GlobalFreeAll` (KERNEL ordinal 26) of an ended task's handle, and in
    each child of 0 and of its PDB, with what the child then has.

`build.sh` and `build.cmd` build the programs with Open Watcom 2.0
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

  `TPSEPAR.EXE` ran in the same way with its two children:
  `results-ends-win98se-86box.txt`.
- **rust-dos**, on its built-in Windows 98 SE at 256 colours:
  `results-rust-dos-main.txt` and `results-ends-rust-dos-main.txt` are
  main without this change, and the `-branch` files are with it. These
  aren't evidence of what Windows does.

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
- **A block's owner is the word `FarSetOwner` wrote, or the PDB of the
  task that allocated it,** or the module for a `GMEM_DDESHARE` one
  (`h_dde`). In `results-ends-win98se-86box.txt`:
  - `GlobalFreeAll(0)` and `GlobalFreeAll(GetCurrentPDB())` free the
    caller's plain blocks and those given to its PDB, and keep the one
    given to its task database. The task database stays: it is its own
    owner. An open file can still be read and closed. The PDB's own
    selector is freed, and `GetCurrentPDB` gives another one.
  - `GlobalFreeAll` of an ended task's handle frees the blocks that were
    given to its database.
  - A block given to a selector goes with the task whose PDB has that
    selector later, and with a module that has it. TOOLHELP gives that
    task as the owner while it runs, for `given6` too, and `given6` stays
    after the end.
- **What a child leaves is the same when it was `WING.DLL`'s last user and
  unloaded it, and for a child marked for Windows 4.0,** with one
  exception: Windows deletes the 4.0 child's `CreateCompatibleBitmap`
  bitmap (`TPSEC40 compatible: getobj=0`), and one of the next allocations
  gets its selector. WinG's own bitmaps stay for both.
- **A WinG bitmap's selector is no block's, as one from `AllocSelector`:**
  `GlobalFree` refuses it, `GlobalSize`, `GlobalHandle`, `GlobalWire`,
  `GlobalFlags`, `LockSegment` and `GlobalPageLock` give 0, and
  `GlobalLock` gives the selector with offset 0. After
  `FreeSelector` the bitmap still has the same pointer, and
  `DeleteObject` frees the selector again, also when `AllocSelector` gave
  it out since.
- **Parent negative controls all survived:** `neg_par_norm` (7168 B),
  `neg_par_pdb_fix` (7680 B), `neg_par_hbm` (`getobj=14`),
  `neg_par_hbm_nodc` (`getobj=14`).

## Where rust-dos differs

1. `chd_dibptr_postdel`: Windows 98 SE returns a pointer after
   `DeleteObject(chd_hbm)` (`nonzero=1 bi_size=40`). rust-dos returns 0,
   a choice of its own (`fixtures/probe-win16-wing-palette`).
2. `pad3_alloc_postdel`: `hit_wsel2` says whether the handle of one of the
   next 16 allocations is the freed selector. On Windows 98 SE a fixed
   block's handle is its selector less one
   (`fixtures/probe-win16-globalunwire`), so the `hit_wsel` fields can't
   be 1 there and say nothing. `selectors_reused` in the second log
   compares the selectors themselves.
3. `TPSEC40 compatible`: rust-dos keeps the GDI objects of a 16-bit
   program marked for Windows 4.0 (#5414).
4. After `GlobalFreeAll(0)` or of its PDB a task keeps its PDB here, and
   what else it runs on that is a block of the heap here: its
   environment, its stack and its view of GDI's heap.
   A choice of its own (#5419).

`GlobalFreeAll(GetCurrentTask())` isn't in the probes, since a program
that called it didn't come back from it in a trial on Windows 98 SE.
rust-dos keeps the task's database. What the probes don't cover either: a
task that switched its PDB with INT 21h AH=50h, one that ends by a fault,
and the end of a Win32 process that called 16-bit code (#5415), and the
neighbouring cases in #5419.
