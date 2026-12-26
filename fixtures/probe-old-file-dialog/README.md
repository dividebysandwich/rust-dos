# The old-style file dialog on Windows 3.1 and Windows 98

This probe is for COMMDLG's old-style (Windows 3.1) file dialog in
`src/win32/comdlg32/old.rs` (#3782). The Vampire's Coffin offers its
save as `vampire\intro\vampire1.vc` on its CD. On Windows for
Workgroups 3.11, picking drive C: leaves `vampire1.vc` in the File name
box, and OK saves on C:. rust-dos kept the path, and the save failed.
The probe asks which change of the dialog leaves only the name, in
which case, and what a program gets back, on Windows 3.1 and on Windows
98, for a Win16 and a Win32 program.

## The program

`dlg.c`, one source for Win32 and Win16, calls GetSaveFileName with a
hook and the file name `C:\PRB\Report.DOC` in C:\PRB\SUB. Its comment
lists the steps the hook takes, one each 300 ms, with synthetic
WM_COMMAND messages: LBN_SELCHANGE, LBN_DBLCLK, CBN_SELCHANGE of the
drive box, and IDOK while the folder list has the focus (as Enter there
sends it), with and without an LBN_SELCHANGE before it. Dialogs 5 to 7
start in the first drive besides C: that holds a disk (A: with a floppy,
or a CD) and pick drive c:, reading the dialog then and a step later;
dialog 7 is GetOpenFileName's. Dialog 8 offers a pattern with a path,
`C:\PRB\*.DOC`; dialog 9 offers one on the other drive and picks c: as
dialog 6 does; dialog 10 offers `*.DOC`. After each step it writes the
File name box, the folder shown and the folder list's selection. It also
writes C:'s current folder before dialog 5, the colours across the
selected folder's row with the focus on and off the list, and what each
dialog returns. With the command line `keys` it waits 2 minutes for keys
pressed by hand and writes each WM_COMMAND the hook gets.

Built with Open Watcom C 2.0 beta (December 2026):

    wcl386 -bt=nt -l=nt_win dlg.c comdlg32.lib -fe=dlg32.exe
    wcl -bt=windows -l=windows -zW dlg.c commdlg.lib -fe=dlg16.exe

## Where it ran

- **Windows for Workgroups 3.11** (German) on 86Box 6.0, a Lucky Star
  LS-486E with a 486DX2-66 and a Diamond Stealth64, enhanced mode,
  `dlg16.exe` started from a floppy's GO.BAT, so A: is the other drive:
  `results-dlg16-wfw311-86box.txt`. With `keys`, and Down then Enter
  pressed in the folder list: `results-dlg16-keys-wfw311-86box.txt`
  (from a build before the highlight and title were written).
- **Windows 98 SE** on 86Box (`tools/guest_probe.py`, a clean install,
  with the Windows 98 SE CD in D:), `dlg16.exe`:
  `results-dlg16-win98se-86box.txt`; `dlg32.exe`:
  `results-dlg32-win98se-86box.txt`.
- **rust-dos** with this change, built-in Windows (`builtin_windows=true`,
  `windows_version=98se`), `dlg32.exe`: `results-dlg32-rust-dos-branch.txt`.
  Its D: is a folder, and its drive box has no A:, so c: is item 0.
  Otherwise it gives Windows 98's lines, apart from the folder list's
  row width and the folder icon's colours in the highlight samples.
  rust-dos leaves out the hook of a Win16 program's dialog, so
  `dlg16.exe` can't run there; tests/win16/win16_file_dialog_tests.rs
  checks those cases.

The folders on C: differ between the machines (`cdrom`, `my documents`,
`prb`), so the folder that step 5 opens has another name on each.

## What it found

| | WfW 3.11, Win16 | Win98, Win16 | Win98, Win32 |
|---|---|---|---|
| File name box as it opens | in lower case | as given | as given |
| LBN_SELCHANGE in the folder list | only the name | only the name | only the name |
| LBN_DBLCLK alone | opens, path kept | opens, path kept | opens, path kept |
| Change of drive | only the name | only the name, a step later | only the name |
| Folder shown after it | the drive's current one | the drive's current one | the drive's root |
| Open dialog (dialog 7) | as the save dialog | as the save dialog | as the save dialog |
| Pattern, with or without a path, as it opens | in lower case | in lower case | as given |
| Pattern with a path, LBN_SELCHANGE or change of drive | only the pattern | only the pattern | only the pattern |
| IDOK, focus in the list, after LBN_SELCHANGE | opens the folder | opens the folder | opens the folder |
| IDOK, focus in the list, no LBN_SELCHANGE | OK | OK | OK |
| Selected folder's highlight | with the focus only | with the focus only | with the focus only |
| File and title returned | upper case | upper case | as typed |
| lpstrFile after Cancel | in lower case | upper case | as given |

The name left keeps its case (`Report.DOC`), except that Windows 3.1
lowered the whole text as the dialog opened. After a folder is shown,
the folder list selects it. Enter pressed by hand sends the same IDOK
(BN_CLICKED, the OK button's handle) as the probe's.

After Cancel, a 16-bit program finds its lpstrFile in lower case on
Windows for Workgroups 3.11, which lowered it as the dialog opened
(dialog 6, and the `keys` run), and in upper case on Windows 98 (dialog
6). rust-dos gives Windows 98's, and the `Win31FileDialog` shim Windows
3.1's.

Windows 98's dialog for a Win16 program changes the drive after the
CBN_SELCHANGE returns: the probe's read right after it still shows d:\
and the whole name, the read a step later c:\prb\sub and the name
alone. C:'s current folder was `C:\PRB\SUB` on all three; Windows 98's
Win32 dialog shows the drive's root even so. rust-dos leaves only the
name for every program at once (#3871), so The Vampire's Coffin saves
on the drive picked, and shows the folders as these do. The
`Win31FileDialog` shim (`windows_shims=win31`) gives a Win16 task Windows
3.1's lower case, in the File name box and in its lpstrFile.

