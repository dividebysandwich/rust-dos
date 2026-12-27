# What a freed library leaves behind

What becomes of a library's windows, window classes and procedures when
FreeLibrary frees it, and when the program ends. Macromedia's MACROMIX.DLL,
which American Civil War's introduction loads, still has its hidden window
at its last FreeLibrary. On main the window stays, and its next message ran
code that was gone: the introduction ended in a protection fault, and the
film after it was never shown.

## The program

`libwin.c` is a Win16 program. It runs itself once for each of 54 cases, so
that a fault in one ends only that one. Most cases make a window, a dialog
or a timer that needs a library, free the library, look at what is left and
send the window a message. Every procedure writes the messages it gets, in
hexadecimal: the message, wParam and, where it matters, the window. The
libraries' WEPs write what they see. The log is `C:\PRB\LIBWIN.TXT`.

`libw.c` is the library, built in five ways:

- LIBW.DLL, which most cases use.
- LIBX.DLL, which imports from LIBW.DLL (cases 31, 42, 47, 60 and 61).
- LIBV.DLL, which imports from MSVIDEO (cases 32, 49, 50 and 56).
- LIBY.DLL, which imports from LIBV.DLL and LIBW.DLL (cases 46 and 59).
- LIBF.DLL, whose LibMain fails (case 33).

`libst.c` is a program that imports from LIBW.DLL (case 33).

`build.sh` builds them with Open Watcom 2.0 beta (the build of 2026-10-01).
All go into `C:\PRB`:

```sh
python tools/guest_probe.py --kind windows \
    --put 'libwin.exe=C:\PRB\LIBWIN.EXE' --put 'libw.dll=C:\PRB\LIBW.DLL' \
    --put 'libx.dll=C:\PRB\LIBX.DLL' --put 'libv.dll=C:\PRB\LIBV.DLL' \
    --put 'libf.dll=C:\PRB\LIBF.DLL' --put 'libst.exe=C:\PRB\LIBST.EXE' \
    --put 'liby.dll=C:\PRB\LIBY.DLL' \
    --run 'C:\PRB\LIBWIN.EXE' --log 'C:\PRB\LIBWIN.TXT' --done done
```

Cases 34, 38, 39, 47, 52, 54 and 55 hang Windows 98 SE, leave the library
broken for the cases after them, or could. The program leaves them out. The
cases run with the error mode SEM_NOGPFAULTERRORBOX, but 54 and 55 with the
default one. With a file `C:\PRB\ONLY.TXT` that holds the number of a case
it runs that one alone.

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt`, and the cases that
  run alone in `results-win98se-86box-alone.txt`.
- **rust-dos**, main and this pull request's branch, through the same
  script: `results-rust-dos-main.txt` and `results-rust-dos-branch.txt`,
  with `-alone.txt` for those cases.

## What Windows 98 SE does

When the last FreeLibrary frees the library, in this order:

1. It counts the use of the library and of those it imports from down. Each
   that nobody uses any more then goes in turn, the imported one first (case
   31), and of two the one loaded last (cases 46 and 59). An imported
   library is gone when the WEP of the one that imports it runs: a call into
   it faults there (case 42). MSVIDEO closes the codecs that are still open,
   in the order they were opened, before the library that imports from it
   goes (cases 32 and 49) and is counted down (case 50).
2. It calls the library's WEP with 0. GetModuleHandle still finds the
   library, GetModuleUsage gives 0, and the library's windows are there
   (cases 16 and 23 to 31) and work: they get messages, and so does a window
   of the program's that the library subclassed (case 41). The WEP can
   destroy them and unregister the class (case 37).
3. It takes the library's procedures out of the windows that stay (cases 43
   and 44), as described below. Then it destroys every window of a class the
   library registered, local or global, whatever the window's instance
   (cases 1, 2 and 3) or the class's procedure (case 15). The library's
   procedure gets no message. A procedure of the program's does: that of a
   window the program subclassed (case 16), of a child (cases 10 and 26) and
   of an owned window (case 25). The parent gets WM_PARENTNOTIFY and the
   focus (case 23), and the owner is activated (case 24). GetModuleUsage
   gives 1 in these messages (case 26). The windows of the class registered
   last go first (cases 45 and 58), and of one class the topmost (case 57).
4. The library goes, though its WEP or a message loaded it again (cases 40
   and 29).

What is left then:

- The library's classes are gone. It can register them again when it is
  loaded again (case 9).
- A window of another class whose procedure is in the library gets
  DefWindowProc when the class is the program's (cases 5 and 6) or EDIT
  (case 17), or one of COMMCTRL's (case 48). A list box, combo box, its
  list, button, static control, scroll bar, MDI client or dialog gets its
  class's own procedure back (cases 17 to 19 and 48). A class keeps its
  procedure (case 6).
- A dialog whose dialog procedure is in the library has none from then on:
  DWL_DLGPROC is 0 (case 7). So has a dialog whose window procedure is
  there, though its dialog procedure is the program's (case 19).
- A window that stays keeps the library's instance (cases 20 to 22).

A message that leaves through Throw, or ends the task, stops all this: the
library stays loaded with a use count of 1, and the windows stay, with the
procedures of step 3 (cases 27, 28 and 44). The next last FreeLibrary frees
it without calling the WEP again. A window that was on its way out gets no
second WM_DESTROY then (case 53). A library that imports from it stays, and
another FreeLibrary doesn't free it (case 47).

FreeLibrary of a library whose count is 0 or less frees nothing. The count
falls further (cases 35, 38 and 39), but not that of the importer in case
47, which stays at -32768. So a FreeLibrary in the WEP does nothing (case
35). When the WEP leaves through Throw or ends the task, the library and its
windows stay, however often it is freed (cases 38 and 39). Loaded right
after a Throw and freed again, it goes, without the WEP then (case 52). A
load after the task ended, or after more calls of FreeLibrary, isn't
measured. A WEP that does both, a load and a FreeLibrary, takes the library
away under itself, and the program ends (case 51). When a WEP loads its
library again, that one still goes, and one that it imports from keeps a
count too many (case 60). A FreeLibrary in a message of the windows, where
the count is 1, frees the library there without a second WEP, and the
program doesn't come back from the first FreeLibrary (case 36). Nor does the
program when a codec frees the library that imports from MSVIDEO while
MSVIDEO closes the codec: that library still counts 1 then, and its WEP runs
in there (case 50).

A fault in a WEP ends the WEP alone, and FreeLibrary goes on (cases 42, 54
and 55). A WEP can free another library, with its WEP and windows (case 56).

A program with a timer whose procedure is in the library ends while it waits
for messages after FreeLibrary: the log of case 8 has no "pumped". The log
doesn't show why. The next WM_TIMER running the freed code would explain it.

A FreeLibrary that isn't the last does none of this (case 11). A program
that ends with windows left sends them no messages (case 12).

A library whose LibMain fails gets its WEP called too, and so does one that
a program imports from, at the program's end, when its windows are gone
(case 33).

A CBT hook that refuses HCBT_DESTROYWND for the library's window hangs
Windows 98 SE: it asks the hook again and again (case 34).

## Where the branch differs

- CreateWindow makes a window of the program's local class for the library's
  instance, where Windows 98 SE fails (case 4, #5501).
- LoadLibrary gives a handle though LibMain failed, and calls no WEP then.
  The WEP of a library that a program imports from isn't called at the
  program's end (case 33, #5500).
- When a window goes with several children, the last child gets its
  WM_NCDESTROY first. On Windows 98 SE the first one does (cases 26, 29
  and 53, #5520).
- WM_PARENTNOTIFY goes on from the parent to the parent's own parent, for a
  child that is made (cases 43 and 44) and one that goes (case 23, #5520).
- WM_INITDIALOG has a wParam of 0 for a dialog without controls (case 7,
  #5520).
- GetModuleUsage gives 0 for a count that Windows 98 SE shows as a large or
  a negative number (cases 35, 38, 39, 42 and 47).
- With a codec that frees the importer, the importer's WEP runs after the
  codecs are closed (case 50, #5522).
- The program goes on after a FreeLibrary inside another (cases 36, 50 and
  51), and after a hook refused HCBT_DESTROYWND (case 34).
- rust-dos has no COMMCTRL (case 48).
- The procedure of a dialog and of its class isn't the address
  GetProcAddress gives for DefDlgProc, with the library loaded or freed
  (cases 7, 19 and 21).
- Showing and activating a window sends other messages (cases 2, 23, 24 and
  34).
- The timer of case 8 runs once more before FreeLibrary. How often it runs on
  Windows 98 SE varies from run to run.
