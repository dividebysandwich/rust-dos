# The default extension in Windows 98 SE's file dialogs

This probe is for #3951. Star Wars: Yoda Stories' Load World calls
`GetOpenFileNameA` with the Explorer-style dialog, `lpstrDefExt` "wld"
and `OFN_FILEMUSTEXIST` (Flags 00081826h, with a hook). With `savegame`
typed, the built-in Windows said "File not found" although
`savegame.wld` was there: it checked that the file existed before it
added the extension. The probe asks Windows 98 SE when its file dialogs
add `lpstrDefExt` to a name typed without an extension, and what they
give back then, in the cases the dialogs' code shares: Open and Save,
the Explorer-style and the old-style dialog, one name and several,
`lpstrDefExt` NULL, empty and "wld", and file types with and without an
extension of their own.

## The program

`defext.c` makes `C:\DEFEXT\D` with the files `savegame.wld`,
`other.wld`, `both`, `both.wld`, `bare` and `notes.txt`, then opens one
dialog per case there, with the filters `*.wld`, `*.txt` and `*.*`. A
thread timer (every 150 ms) sets the File name box's text and posts
IDOK, as Enter does. A message box that the dialog shows is logged and
closed, with Yes for a replace prompt and Cancel otherwise, and the
dialog is then cancelled. Windows 98's MB_OK box stays open after a
posted IDOK, and closes with IDCANCEL, as Esc sends it. For each case
the log `C:\DEFEXT\DEFEXT.TXT` has the boxes' captions and texts, what
the call returned, CommDlgExtendedError, `lpstrFile` up to its two 0
bytes (a 0 between names shown as `|`), nFileOffset, nFileExtension and
whether Flags has OFN_EXTENSIONDIFFERENT.

The cases are named by dialog: E for the Explorer-style Open dialog, S
for its Save dialog, O for the old-style dialog (a hook without
OFN_EXPLORER). E2 has Yoda Stories' flags and a hook that does nothing.
Every case has OFN_HIDEREADONLY, OFN_NOCHANGEDIR and OFN_PATHMUSTEXIST,
`lStructSize` 76 (`OPENFILENAME_SIZE_VERSION_400A`, as Windows 98 refuses
the larger size of newer headers with CDERR_STRUCTSIZE), and
`lpstrInitialDir` `C:\DEFEXT\D`.

`build.cmd` builds `DEFEXT.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime.

## The runs

Windows 98 SE (GetVersion C0000A04) in 86Box 6.0, on the standard
machine of [guest-probes.md](../../docs/guest-probes.md), from a copy of
an installed disk image, with `tools/guest_probe.py`. Its log is
`results-win98se-86box.txt`, with CRLF turned into LF. The same program
ran at the same time on rust-dos's built-in Windows 98 SE, as the script
sets it up: `results-rust-dos-main.txt` on main at aca3a546e,
`results-rust-dos-branch.txt` with #3951's change.

```
rust-dos-lock shared --name guest-probe-defext -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-file-dialog-defext/defext.exe='C:\DEFEXT\DEFEXT.EXE' \
    --run 'C:\DEFEXT\DEFEXT.EXE' --log 'C:\DEFEXT\DEFEXT.TXT' --done done \
    --out fixtures/probe-file-dialog-defext/results-win98se-86box.txt \
    --rust-dos path/to/rust-dos.exe \
    --rust-dos-out fixtures/probe-file-dialog-defext/results-rust-dos-branch.txt
```

Nothing in the log changes from run to run.

## What Windows 98 SE does

- **The extension goes on before the check.** In the Explorer-style
  Open dialog, `savegame` with "wld" opens `savegame.wld`, with or
  without OFN_FILEMUSTEXIST (E1, E2, E6). A name that is there neither
  way gets "File not found" naming it with the extension,
  `missing.wld` (E5), or is given back with it when the file needn't
  exist (E7). The old-style dialog does the same (O1, O4, O14).
- **The file type's extension comes first.** The Explorer-style dialogs
  add the first pattern's extension of the file type chosen, `txt` for
  `*.txt` (E14 to E16, S5), and `lpstrDefExt` only where that pattern
  has a wildcard, `*.*` (E22). The old-style dialog adds only
  `lpstrDefExt` (O8).
- **NULL adds nothing; an empty string isn't NULL.** With `lpstrDefExt`
  NULL no dialog adds an extension (E9 to E11, S3, S6, O5, O6, O10).
  With an empty string the Explorer-style dialogs add the file type's
  (E12, E13, S4, E24), and none where it has a wildcard (E23); the
  old-style dialog adds none (O7, O13, O16).
- **A name without an extension stays if only it is there.** `bare`
  opens `bare` when `bare.wld` isn't there, and `both` opens `both.wld`
  when both are (E3, E4, E8, O2, O3, O12). The Explorer-style Save
  dialog adds the extension all the same (S8, S9); the old-style Save
  dialog keeps `bare` (O15).
- **Several names.** Each name gets its extension in the same way (E17
  to E19, E24, E25). The "File not found" message names the file as
  typed, `missing` (E21). lpstrFile holds the folder and nFileOffset is
  set even when a name isn't there and the dialog ends with Cancel
  (E20, E21).
- **nFileExtension and OFN_EXTENSIONDIFFERENT.** For a file without an
  extension, the Explorer-style dialogs give nFileExtension 0, the
  old-style one the offset of the 0 after the name (O3, O6). The
  Explorer-style dialogs set OFN_EXTENSIONDIFFERENT only for a file with
  an extension other than `lpstrDefExt` when that isn't NULL (E4, E12,
  E15, E23); the old-style one also for a file without one (O3).
- **Save.** The Save dialogs check no OFN_FILEMUSTEXIST (S7), and the
  replace prompt names the full path with the extension (S1, O11).

## rust-dos

On main, 29 of the 50 cases differ from Windows 98 SE:

- The Explorer-style Open dialog checked OFN_FILEMUSTEXIST before it
  added an extension, so `savegame` and `notes` got "File not found"
  (E1, E2, E12, E15, E17, E24), and a missing file was named without
  the extension, or with the wrong one (E5, E14).
- It added an extension only to a file that was there (E7, E13, E22),
  took the file type's extension for a NULL `lpstrDefExt` (E10, S3,
  S6), and added none to several names (E18, E19, E25). Several names
  of which one wasn't there left lpstrFile empty (E20, E21).
- OFN_EXTENSIONDIFFERENT was set for a file without an extension (E4,
  E8, E22) and not with an empty `lpstrDefExt` (E13, S4).
- The old-style dialog added `lpstrDefExt` to `bare` when only `bare`
  was there (O3, O12, O15), and gave nFileExtension 0 for a file
  without an extension (O6, O10, O13, O16).

With #3951's change, `results-rust-dos-branch.txt` is the same as
`results-win98se-86box.txt`, line for line.
