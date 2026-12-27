# What a freed library leaves behind

What becomes of a library's windows, window classes and procedures when
FreeLibrary frees it, and when the program ends. Macromedia's MACROMIX.DLL,
which American Civil War's introduction loads, never destroys its hidden
window. In rust-dos the window stayed, and its next message ran code that
was gone: the introduction ended in a protection fault, and the film after
it was never shown.

## The program

`libwin.c` is a Win16 program, and `libw.c` its library, LIBW.DLL. The
program runs itself once for each of 14 cases, so that a fault in one ends
only that one. Each case makes a window, a dialog or a timer that needs the
library, frees the library, looks at what is left and sends the window a
message. Every procedure writes the messages it gets, in hexadecimal. It
writes to `C:\PRB\LIBWIN.TXT`.

`build.sh` builds both with Open Watcom 2.0 beta (the build of 2026-10-01).
Both go into `C:\PRB`:

```sh
python tools/guest_probe.py --kind windows \
    --put 'libwin.exe=C:\PRB\LIBWIN.EXE' --put 'libw.dll=C:\PRB\LIBW.DLL' \
    --run 'C:\PRB\LIBWIN.EXE' --log 'C:\PRB\LIBWIN.TXT' --done done
```

## Where it ran

- **Windows 98 SE** (English) on 86Box 6.0, the standard machine of
  `tools/guest_probe.py`: `results-win98se-86box.txt`.
- **rust-dos**, main and this pull request's branch, through the same
  script: `results-rust-dos-main.txt` and `results-rust-dos-branch.txt`.

## What Windows 98 SE does

When the last FreeLibrary frees the library:

- It calls the library's WEP.
- It destroys every window of a class the library registered, local or
  global, whatever the window's instance (cases 1, 2, 3 and 13). The
  library's procedure gets no message. The focus of such a child goes to its
  parent. A child of the program's own class gets WM_DESTROY and
  WM_NCDESTROY (case 10).
- Those classes are gone, and the library can register them again when it is
  loaded again (case 9).
- A window of another class whose procedure is in the library gets
  DefWindowProc, whether the library subclassed it or its class has the
  library's procedure. The class keeps the procedure (cases 5 and 6).
- A dialog whose dialog procedure is in the library has none from then on:
  DWL_DLGPROC is 0 (case 7).

A program with a timer whose procedure is in the library ends while it waits
for messages after FreeLibrary: the log of case 8 has no "pumped". The log
doesn't show why. The next WM_TIMER running the freed code would explain it.

A FreeLibrary that isn't the last does none of this (case 11). A program
that ends with windows left sends them no messages (cases 12 to 14).

The branch leaves the same behind, with three differences. It calls no WEP.
CreateWindow makes a window of the program's local class for the library's
instance, where Windows 98 SE fails (case 4). And the procedure of a dialog
and of its class isn't the address GetProcAddress gives for DefDlgProc, with
the library loaded or freed (case 7). Some messages before FreeLibrary
differ too (cases 2, 7 and 8).
