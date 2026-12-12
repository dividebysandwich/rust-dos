# An empty menu bar on Windows 98 SE

`tests/conformance/wine/user32/menubar.c` is rust-dos's own test,
written with Wine's test framework, of the room a top-level window's
menu bar takes. Demise's Visual Basic 6 main window sets a menu that
has no items. This probe runs that file on Windows 98 SE.

`build.sh` builds `MENUBAR.EXE` as `tests/win32/conformance_tests.rs`
builds the test. Run it from the repository's root:

```sh
CC=i686-w64-mingw32-gcc-win32 sh fixtures/probe-empty-menu-bar/build.sh
python tools/guest_probe.py --kind windows --image w98se.img \
    --put 'fixtures/probe-empty-menu-bar/MENUBAR.EXE=C:\PRB\MENUBAR.EXE' \
    --put 'fixtures/probe-empty-menu-bar/RUN.BAT=C:\PRB\RUN.BAT' \
    --run 'C:\PRB\RUN.BAT' --log 'C:\PRB\MB.TXT' --done done \
    --work WORK --out results-win98se-86box.txt
```

## Results

`results-win98se-86box.txt`: 20 tests, no failures. A WS_POPUP window
given an empty menu with SetMenu keeps its whole client height, also
after SetWindowPos with SWP_FRAMECHANGED, and WM_NCHITTEST at its top is
HTCLIENT. AppendMenuA and DrawMenuBar make the client area SM_CYMENU
(19) pixels shorter, with HTMENU at the top; DeleteMenu of the item and
DrawMenuBar give the room back. Without DrawMenuBar the frame stays as
it was: an item appended to the empty menu leaves the client area whole
and its top HTCLIENT, and with the last item deleted the client area
stays short and its top HTMENU. A WS_OVERLAPPEDWINDOW with the empty
menu has its frame and caption and no menu bar.
