# What opens documents on Windows 98 SE and 95

This probe is for #4048. Metal Gear Solid's setup opens its README.RTF
with `ShellExecuteExA` before its last page. The built-in Windows had
the key of `.rtf` without the type it names, `rtffile`, so the call
failed with SE_ERR_NOASSOC (31), and the setup crashed while it made
its error message (#4397). The probe asks Windows which types the
documents that setups open have, and what opens them.

`docclass.c` writes `C:\PRB\DOCCLASS.TXT` with:

- the keys under HKEY_CLASSES_ROOT of `.rtf`, `.doc`, `.wri`, `.txt`,
  `.ini`, `.inf`, `.log` and `.zzq` (one that no Windows has), and of
  the type each names, with all their subkeys and values;
- the App Paths key of WORDPAD.EXE, whether
  `C:\Program Files\Accessories\WORDPAD.EXE` is there, and its short
  path;
- for a file of each kind, what `FindExecutableA` finds and what
  `ShellExecuteExA` returns with no verb, or "open" for `read me.rtf`,
  then the class and the title of the window that opens, its program,
  and whether it shows the file's text. The files hold text of the
  probe: RTF in the WordPad ones, plain text in `plain.rtf` and the
  Notepad ones;
- the same for Notepad and `WRITE.EXE` started with files of other
  types, for `WORDPAD.EXE` by its name alone, and for the verb "print"
  of a `.txt` and an `.rtf` file, with no printer installed.

Build it with `build.cmd` in an x86 Visual Studio developer prompt; it
has no C runtime. It ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md):

```
rust-dos-lock shared --name guest-probe-docclass -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put docclass.exe='C:\PRB\DOCCLASS.EXE' \
    --run 'C:\PRB\DOCCLASS.EXE' --log 'C:\PRB\DOCCLASS.TXT' --done done \
    --out fixtures/probe-document-classes/results-win98se-86box.txt
```

and on Windows 95 OSR2.5 in the same way, with a Voodoo 3 (`--set
Video.gfxcard=voodoo3_3k_pci`), into `results-win95-86box.txt`.

## What they do

- `.rtf`, `.doc` and `.wri` files open in WordPad, through the commands
  of `rtffile`, `Wordpad.Document.1` and `wrifile`:
  `C:\Progra~1\Access~1\WORDPAD.EXE "%1"`. WordPad is in
  `C:\Program Files\Accessories`, whose DOS name is
  `C:\PROGRA~1\ACCESS~1`. `.txt`, `.ini` and `.inf` files open in
  `C:\WINDOWS\NOTEPAD.EXE`.
- `ShellExecuteExA` returns TRUE with hInstApp above 32 (the log has 33
  for any such value) and a process handle, and the window opens with
  the file's text.
- The titles of both programs have the document's name without its
  extension if HKEY_CLASSES_ROOT has that extension, whichever program
  it belongs to: `note.reg` is "note" in Notepad, and `writ.txt` is
  "writ" in WordPad, while `.log` and `.zzq` stay. README.RTF and
  README.TXT are "Readme". All the registered extensions here name a
  type.
- `WRITE.EXE` starts WordPad. `ShellExecuteA` finds `WORDPAD.EXE` by its
  name alone, and the App Paths key has it.
- "print" shows a message, with no printer installed, and the program
  ends once the probe cancels that.
- `.log` and `.zzq` have no key: FindExecutableA returns 31, and
  ShellExecuteExA returns FALSE with hInstApp 31 and the last error
  1155 (ERROR_NO_ASSOCIATION).
- Windows 95 has the same types. Only the icons of Notepad's types
  differ, with the full path of SHELL32.DLL.

`src/win32/document_types.reg` has the types, and `classes98.reg` and
`classes95.reg` those icons. The keys under `.doc` and `.txt` for a new
document and a document's summary (`ShellNew`, `ShellEx`, and the ones
of Word) aren't there, as the built-in Windows has no Explorer that
reads them. `documents_open_in_wordpad_and_notepad` and
`an_rtf_readme_opens_in_wordpad` in `tests/win32/win32_shell_tests.rs`
check what opens the files, and
`shell_execute_failures_set_the_last_error` the last error.
