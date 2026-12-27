# What a freed library leaves behind

What becomes of a library's windows, window classes and procedures when
FreeLibrary frees it, and when the program ends. Macromedia's MACROMIX.DLL,
which American Civil War's introduction loads, never destroys its hidden
window. In rust-dos the window stayed, and its next message ran code that
was gone: the introduction ended in a protection fault, and the film after
it was never shown.

## The program

`libwin.c` is a Win16 program. It runs itself once for each of 33 cases, so
that a fault in one ends only that one. Most cases make a window, a dialog
or a timer that needs a library, free the library, look at what is left and
send the window a message. Every procedure writes the messages it gets, in
hexadecimal: the message, wParam and, where it matters, the window. The
libraries' WEPs write what they see. The log is `C:\PRB\LIBWIN.TXT`.

`libw.c` is the library, built in four ways:

- LIBW.DLL, which most cases use.
- LIBX.DLL, which imports from LIBW.DLL (case 31).
- LIBV.DLL, which imports from MSVIDEO (case 32).
- LIBF.DLL, whose LibMain fails (case 33).

`libst.c` is a program that imports from LIBW.DLL (case 33).

`build.sh` builds them with Open Watcom 2.0 beta (the build of 2026-10-01).
All go into `C:\PRB`:

```sh
python tools/guest_probe.py --kind windows \
    --put 'libwin.exe=C:\PRB\LIBWIN.EXE' --put 'libw.dll=C:\PRB\LIBW.DLL' \
    --put 'libx.dll=C:\PRB\LIBX.DLL' --put 'libv.dll=C:\PRB\LIBV.DLL' \
    --put 'libf.dll=C:\PRB\LIBF.DLL' --put 'libst.exe=C:\PRB\LIBST.EXE' \
    --run 'C:\PRB\LIBWIN.EXE' --log 'C:\PRB\LIBWIN.TXT' --done done
```

With a file `C:\PRB\HANG.ON` the program runs case 34 alone, which hangs
Windows 98 SE.

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt`.
- **rust-dos**, main and this pull request's branch, through the same
  script: `results-rust-dos-main.txt` and `results-rust-dos-branch.txt`.

## What Windows 98 SE does

When the last FreeLibrary frees the library, in this order:

1. It counts the use of the library and of those it imports from down. Each
   that nobody uses any more then goes in turn, the imported one first
   (case 31). MSVIDEO closes a codec that is still open before the library
   that imports from it goes (case 32).
2. It calls the library's WEP with 0. GetModuleHandle still finds the
   library, GetModuleUsage gives 0, and the library's windows are there
   (cases 16 and 23 to 31).
3. It destroys every window of a class the library registered, local or
   global, whatever the window's instance (cases 1, 2 and 3) or the
   class's procedure (case 15). The library's procedure gets no message. A
   procedure of the program's does: that of a window the program subclassed
   (case 16), of a child (cases 10 and 26) and of an owned window
   (case 25). The parent gets WM_PARENTNOTIFY and the focus (case 23), and
   the owner is activated (case 24). GetModuleUsage gives 1 in these
   messages (case 26).
4. The library goes, though a message loaded it again (case 29).

What is left then:

- The library's classes are gone. It can register them again when it is
  loaded again (case 9).
- A window of another class whose procedure is in the library gets
  DefWindowProc when the class is the program's (cases 5 and 6) or EDIT
  (case 17). A list box, combo box, button, static control, scroll bar or
  dialog gets its class's own procedure back (cases 17 to 19). A class
  keeps its procedure (case 6).
- A dialog whose dialog procedure is in the library has none from then on:
  DWL_DLGPROC is 0 (case 7). So has a dialog whose window procedure is
  there, though its dialog procedure is the program's (case 19).
- A window that stays keeps the library's instance (cases 20 to 22).

A message that leaves through Throw, or ends the task, stops all this: the
library stays loaded with a use count of 1, and the windows stay (cases 27
and 28).

A program with a timer whose procedure is in the library ends while it waits
for messages after FreeLibrary: the log of case 8 has no "pumped". The log
doesn't show why. The next WM_TIMER running the freed code would explain it.

A FreeLibrary that isn't the last does none of this (case 11). A program
that ends with windows left sends them no messages (case 12).

A library whose LibMain fails gets its WEP called too, and so does one that
a program imports from, at the program's end, when its windows are gone
(case 33).

A CBT hook that refuses HCBT_DESTROYWND for the library's window hangs
Windows 98 SE: it asks the hook again without end (case 34, whose log isn't
here).

## Where the branch differs

- CreateWindow makes a window of the program's local class for the library's
  instance, where Windows 98 SE fails (case 4, #5501).
- LoadLibrary gives a handle though LibMain failed, and calls no WEP then.
  The WEP of a library that a program imports from isn't called at the
  program's end (case 33, #5500).
- After Throw or the task's end left the library loaded, the next last
  FreeLibrary calls its WEP again (cases 27 and 28). Windows 98 SE doesn't
  call it a second time.
- When a window goes with several children, the last child gets its
  WM_NCDESTROY first. On Windows 98 SE the first one does (cases 26 and
  29).
- WM_PARENTNOTIFY for a child's end goes on from the parent to the parent's
  own parent (case 23).
- The program of case 8 gets two more calls of the timer's procedure before
  FreeLibrary, and ends as on Windows 98 SE.
- The procedure of a dialog and of its class isn't the address
  GetProcAddress gives for DefDlgProc, with the library loaded or freed
  (cases 7, 19 and 21).
- Showing and activating a window sends other messages (cases 2, 23 and 24).
