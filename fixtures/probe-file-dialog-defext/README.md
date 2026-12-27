# The default extension in Windows 98 SE's and 95's file dialogs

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
extension of their own. Cases N then ask about the other parts of the
OK button's checks that the extension meets: names typed with an
extension, in quotes, in a folder that isn't there or with a dot in its
name, OFN_NOVALIDATE, OFN_CREATEPROMPT, file types with several
patterns or in upper case, a custom filter, no filter, CDM_SETDEFEXT,
what lpstrFile and nFileExtension hold after a failure, extensions
that Windows registers (`bmp`, `ini`, `wav`), and one name in quotes
where several may be chosen.

## The program

`defext.c` makes `C:\DEFEXT\D` with the files `savegame.wld`,
`other.wld`, `both`, `both.wld`, `bare`, `notes.txt`, `save.game` and
`sub.wld` and the folders `sub` and `save.wld`, and `C:\DEFEXT\MY.DIR`
with `bare` and `savegame.wld`. It then opens one dialog per case, with
the filters `*.wld`, `*.txt` and `*.*`, or for some N cases
`*.sav;*.wld`, `*.w?d`, `*`, `save*.wld`, `*.TXT` and `*.Wld`. A
thread timer (every 150 ms) sets the File name box's text and posts
IDOK, as Enter does. A message box that the dialog shows is logged and
closed, with Yes for a replace prompt and Cancel otherwise, and the
dialog is then cancelled. Windows 98's MB_OK box stays open after a
posted IDOK, and closes with IDCANCEL, as Esc sends it. For each case
the log `C:\DEFEXT\DEFEXT.TXT` has the boxes' captions and texts, what
the call returned, CommDlgExtendedError, `lpstrFile` up to its two 0
bytes (a 0 between names shown as `|`), nFileOffset, nFileExtension and
whether Flags has OFN_EXTENSIONDIFFERENT. A dialog that OK leaves open
with no message box is logged with its folder and File name text. In
the "filled" cases lpstrFile starts with 40 `X` and nFileOffset and
nFileExtension with 7777h, so the log shows what the dialog wrote.
Cases N78 to N86 also log lpstrFileTitle.

Before the cases, the log lists each extension that HKEY_CLASSES_ROOT
has a key for, with the key's default value (`class` lines): 189 on
the Windows 98 SE image, a plain installation made as
[guest-probes.md](../../docs/guest-probes.md) says, with no program
installed after it. `src/win32/classes98.reg` gives the built-in
Windows 98 and 98 SE these keys, and `src/win32/classes95.reg` gives
the built-in Windows 95 the 149 of a fresh Windows 95 OSR2.5 (see "The
runs"). Neither has the types the keys name (#4048), and Windows 98's
first edition has no list of its own yet (#4049).

The cases are named by dialog: E for the Explorer-style Open dialog, S
for its Save dialog, O for the old-style dialog (a hook without
OFN_EXPLORER), N for the rest. E2 has Yoda Stories' flags and a hook that does nothing.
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

Windows 95 OSR2.5 (GetVersion C0000004) ran it the same way, with
`--windows-version 95` for rust-dos's side, from an installed image of
the same machine with a Voodoo 3 (`--set
Video.gfxcard=voodoo3_3k_pci`): `results-win95-86box.txt`, and
`results-rust-dos-main-win95.txt` and `results-rust-dos-branch-win95.txt`
for rust-dos. The image had programs installed after Windows, but its
registry has the same 149 extension keys as the copy that setup saved
at the end of its first boot (SYSTEM.1ST), so none of them added one.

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
  replace prompt names the full path with the extension (S1, O11, N44).
- **A typed extension.** The Explorer-style dialogs keep an extension
  that is `lpstrDefExt`, in any case, or has a key under
  HKEY_CLASSES_ROOT (`txt`, `bmp`, `ini`, `wav`), and add one to any
  other: `new.game` becomes `new.game.wld` in Open and Save, but
  `save.game`, which is there, stays (N1 to N7, N61 to N64, N68 to N72,
  N74 to N77). The old-style dialog keeps any typed
  extension (N8 to N10, N65 to N67). The file type's extension keeps
  the case it has in the filter, `notes.TXT` (N26 to N28).
- **Which name the boxes give.** The Explorer-style dialog checks the
  folder first, and "Path does not exist. Please verify the correct
  path was given." names the full path as typed (N11, N73). The "File
  not found" and "This file does not exist. Create the file?" boxes
  name the file as typed with the extension added (E5, N13, N62),
  except a name with a registered extension or in quotes, which they
  name by its full path (N49, N60). The old-style dialog names it as
  typed with the extension in all three (N12, N15, N66).
- **OFN_NOVALIDATE.** The Explorer-style dialog adds no extension (N16,
  N17). The old-style one gives back the text as typed, without the
  folder, and sets no OFN_EXTENSIONDIFFERENT (N18, N19).
- **Folders.** A typed name that is a folder opens it, and so does one
  that is a folder once the extension is on: `save` opens the folder
  `save.wld` (N20, N21, N54, N55). nFileExtension for a file without
  an extension is the same in a folder with a dot in its name (N45 to
  N48).
- **Quotes.** The Explorer-style dialog takes a name in quotes as it
  is, with no extension (N49, N50). The old-style dialog says "The
  above file name is invalid." (N52, N53).
- **Quotes where several names may be chosen.** With
  OFN_ALLOWMULTISELECT the Explorer-style dialog takes one quoted name
  as a list of one, as it takes several (N51, N78 to N86): lpstrFile
  gets the folder and the name, which gets the extension, nFileExtension
  is 0, lpstrFileTitle stays empty and no OFN_EXTENSIONDIFFERENT is set
  (`notes.txt` with "wld", N82). A folder (`sub`, beside `sub.wld`) or a
  pattern (`*.txt`) is taken as a file name (N79, N80). A missing folder
  gets "Path does not exist", naming it as typed (N81). OFN_CREATEPROMPT
  asks nothing: a missing file gets "File not found", as with
  OFN_FILEMUSTEXIST (N78). In Save, OFN_OVERWRITEPROMPT asks about the
  file by its full path (N83). Under OFN_NOVALIDATE each name still
  gets the extension (N85, N86).
- **Patterns.** The file type's first pattern gives the extension
  (`*.sav;*.wld`: `sav`, N22), also with a name before the wildcard
  (`save*.wld`, N25); `*.w?d` and `*` give `lpstrDefExt` (N23, N24).
  A custom filter is a file type as any other (N29); with no filter
  `lpstrDefExt` is added (N30, N31).
- **CDM_SETDEFEXT** with NULL stops the extension, "" and "txt" change
  it (N37 to N41). OFN_EXTENSIONDIFFERENT is still worked out from the
  program's `lpstrDefExt` (N40, N41).
- **After a failure.** With one name, lpstrFile, nFileOffset and
  nFileExtension stay as the program left them (N33, N35, N36). With
  several, the folder, nFileOffset, an nFileExtension of 0 and each
  name that passed its check are written before the one that fails
  (N32). Cancel writes nothing (N34, N36).
- **An lpstrDefExt with a period**, ".wld", is added as it is,
  `missing..wld` (N56, N58), and not where the file type gives the
  extension (N57).

## rust-dos

On main, 82 of the 136 cases differ from Windows 98 SE, and the
registry has keys for two extensions, `.txt` and `.hlp`:

- The Explorer-style Open dialog checked OFN_FILEMUSTEXIST before it
  added an extension, so `savegame` and `notes` got "File not found"
  (E1, E2, E12, E15, E17, E24), and a missing file was named without
  the extension, or with the wrong one (E5, E14).
- It added an extension only to a file that was there (E7, E13, E22),
  took the file type's extension for a NULL `lpstrDefExt` (E10, S3,
  S6), and added none to several names (E18, E19, E25) or to one with
  an unregistered extension (N5, N62, N64, N71). Several names of which
  one wasn't there left lpstrFile empty (E20, E21, N32).
- OFN_EXTENSIONDIFFERENT was set for a file without an extension (E4,
  E8, E22) and not with an empty `lpstrDefExt` (E13, S4).
- The old-style dialog added `lpstrDefExt` to `bare` when only `bare`
  was there (O3, O12, O15), and gave nFileExtension 0 for a file
  without an extension (O6, O10, O13, O16).
- The boxes' texts and the names in them, OFN_NOVALIDATE, quotes,
  folders named with the extension, the filter's case, CDM_SETDEFEXT
  and one quoted name where several may be chosen differ as the N cases
  listed above show.

With #3951's change, `results-rust-dos-branch.txt` is the same as
`results-win98se-86box.txt`, line for line.

## Windows 95

82 of the 136 cases give the same on Windows 95 OSR2.5 as on Windows 98
SE, the typed extensions with a registered type among them (N74 to
N77). In the other 54, Windows 95 has other message texts, gives
nFileExtension the offset of the 0 after a name without an extension
in the Explorer-style dialogs too, cuts ".wld" to `..wl` (N56, N58),
answers the old-style `nofolder\missing` with "Drive n: does not exist"
(N12), and lowercases lpstrFile after some failures (N32 to N36).

The built-in COMDLG32 behaves as 98 SE's for every version (#4055).
Its built-in Windows 95 has the 149 extension keys of Windows 95
(`src/win32/classes95.reg`, the same `class` lines in the same order).
On main 101 cases differ from Windows 95, and with #3951's change the
54 where Windows 95 differs from 98 SE.
