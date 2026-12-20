# Notepad and a file that is too large for it

Panzer Commander's setup starts `NOTEPAD.EXE` with a readme of 1.4 MB
that holds Rich Text. The built-in Notepad showed its RTF code (#4401).

`notebig.c` starts Notepad with text files and Rich Text that it makes,
and logs the windows that Notepad and WordPad then have. Where a message
box asks, it answers Yes or No and logs them again. Then it looks for the
largest size that opens without a question, for lines of eleven lengths,
and for all but lines of 48 letters it logs the message box for a file of
a byte more. Last it starts Notepad maximized and minimized. `build.cmd`
builds it with Visual Studio 2019's compiler in an x86 developer command
prompt. Its log is `C:\PRB\NOTEBIG.TXT`.

- `results-win98se-86box.txt`: Windows 98 SE in 86Box 6.0 on the standard
  machine, with

      rust-dos-lock shared --name guest-probe-notebig -- \
          python tools/guest_probe.py --kind windows --image W98SE.IMG \
          --put 'notebig.exe=C:\PRB\NOTEBIG.EXE' \
          --run 'C:\PRB\NOTEBIG.EXE' --log 'C:\PRB\NOTEBIG.TXT' \
          --done done --settle 90 --timeout 3400 \
          --out results-win98se-86box.txt
- `results-win95-86box.txt`: Windows 95 OSR2.5 in the same way, with a
  Voodoo 3 (`--set Video.gfxcard=voodoo3_3k_pci`).
- `results-rust-dos.txt`: the built-in Windows, with `windows_version=98se`.

## What Windows does

Both do the same in these logs, but in WordPad: its text is in a RICHEDIT
on Windows 95 and in a RichEdit20A on 98 SE, and its font boxes give
Times New Roman at 12 on 95 and Times New Roman (Western) at 10 on 98 SE
for the Rich Text.

- The largest file that Notepad opens depends on its lines: 64,394 bytes
  in one line, 59,778 in lines of 48 letters and 22,626 in empty lines.
  Each end of a line takes between 1 and 6 bytes more.
- For a larger file a message box asks whether to open it in WordPad. Its
  title is "Error", its buttons are Yes and No with Yes as the default,
  and its icon is the question mark. Its owner is Notepad's window, which
  doesn't show.
- After No, Notepad ends with exit code 0 and no window.
- After Yes, WordPad opens the file and Notepad ends with 0. WordPad shows
  Rich Text's text without its RTF code, though the file is named `.TXT`.
- WordPad's window comes up at its normal size and in front, also where
  Notepad was to start maximized or minimized.
- The same goes for a name with a blank, in quotes or not, and for a name
  without `.TXT`.

The built-in Notepad does all of this, with the question in other words.
Its limit is the logged one for as many lines as the probe tried, on a
straight line between two of them elsewhere, and past the most lines on
the line of the last two, where Windows may differ by a few hundred
bytes. To a name typed without `.TXT` it adds `.TXT`, so a name typed in
small letters, which the probe didn't try, gets a title as typed.
The built-in WordPad shows the text without its formatting, in an edit
control that takes the first 64 KB of a text (#4453).
