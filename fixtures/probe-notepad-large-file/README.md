# Notepad and a file that is too large for it

Panzer Commander's setup starts `NOTEPAD.EXE` with a readme of 1.4 MB
that holds Rich Text. The built-in Notepad showed its RTF code (#4401).

`notebig.c` starts Notepad with text files and Rich Text that it makes,
and logs the windows that Notepad and WordPad then have. Where a message
box asks, it answers Yes or No and logs them again. Then it looks for the
largest size that opens without a question. `build.cmd` builds it with
Visual Studio 2019's compiler in an x86 developer command prompt. Its log
is `C:\PRB\NOTEBIG.TXT`.

- `results-win98se-86box.txt`: Windows 98 SE in 86Box 6.0 on the standard
  machine, with

      rust-dos-lock shared --name guest-probe-notebig -- \
          python tools/guest_probe.py --kind windows --image W98SE.IMG \
          --put 'notebig.exe=C:\PRB\NOTEBIG.EXE' \
          --run 'C:\PRB\NOTEBIG.EXE' --log 'C:\PRB\NOTEBIG.TXT' \
          --done done --settle 90 --timeout 600 \
          --out results-win98se-86box.txt
- `results-win95-86box.txt`: Windows 95 OSR2.5 in the same way, with a
  Voodoo 3 (`--set Video.gfxcard=voodoo3_3k_pci`).
- `results-rust-dos.txt`: the built-in Windows, with `win32_version=98se`.

## What Windows does

Both do the same, but that Windows 95's WordPad has another class of edit
control, which the probe doesn't log.

- Notepad opens a file of 59,778 bytes and not one of 59,779. All the
  files for this were lines of 48 letters, so another text may have
  another limit.
- For a larger file a message box asks whether to open it in WordPad. Its
  title is "Error", its buttons are Yes and No with Yes as the default,
  and its icon is the question mark. Its owner is Notepad's window, which
  doesn't show.
- After No, Notepad ends with exit code 0 and no window.
- After Yes, WordPad opens the file and Notepad ends with 0. WordPad shows
  Rich Text as text with its formatting, though the file is named `.TXT`.
- The same goes for a name with a blank, in quotes or not, and for a name
  without `.TXT`.

The built-in Notepad does all of this, with the question in other words.
The built-in WordPad shows the text without its formatting, in an edit
control that takes the first 64 KB of a text (#4453). It titles a file
named without `.TXT` as it was typed, where Windows has the file's own
name.
