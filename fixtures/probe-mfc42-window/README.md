# MFC42 window creation on Windows 98 SE

The guest helper supplies a command line and a show flag to AfxWinMain.
The InitInstance override checks which CWinApp fields hold those inputs
and the application instance. Offsets are bytes. It creates a top-level
popup with the rectangle form of CWnd::CreateEx and a child window with
the coordinate form. Each call checks ESP and the resulting window,
rectangle and ID. During WM_NCCREATE and WM_CREATE, the WindowProc
override checks its attachment, the creation parameter and the parent.
It handles a private message, calls Default to get the window title
length and forwards the remaining messages to the base class. The
helper destroys both windows and checks detachment. It also creates a
child from inside the parent's WM_CREATE handler. CenterWindow with
the parent object and with no argument both place the 60 by 40 child
at (90, 60) in the offset parent's 240 by 160 client area.

The helper calls virtual GetRuntimeClass at slot zero on the borrowed
DC and GDI object, the constructed CDC, CClientDC and CPaintDC. It
compares their class identities, sizes, schemas and factory presence.
On each DC it calls the exported SetBkMode and checks the result with
GDI. After Detach on a borrowed DC, FromHandle returns the same
wrapper with both handles restored. The helper also checks the cleared
handles before lookup, calls each available factory, and uses distinct
output and attribute DCs with opposite initial modes. Null and
duplicate attachments check the result and which wrapper wins. Both
objects retain their handles. Detaching the older DC removes the
lookup entry but leaves the newer DC's fields alone. The helper also
deletes the brush through its older wrapper.

A child rejecting WM_CREATE is detached and its object reused. A
framed parent distinguishes outer from client bounds. Before each
centering call the child moves away from center. A sibling and a
sibling beyond the parent test explicit centering and clamping. The
helper also centers an unowned popup. It observes style notifications
when adding and removing a bit and the positioning flags when a
frame change is requested.

At idle counts zero and one it looks up four temporary wrappers of
each type again in rotated order, comparing addresses without
dereferencing expired objects. It also checks the permanent parent.

The same probe compares permanent and temporary window wrappers,
a borrowed DC and DCs acquired with CClientDC and CPaintDC. These
constructors run on the popup and in WM_PAINT respectively. The
helper checks the two handles, the owner, the PAINTSTRUCT offset,
release and validation. Centering relative to the desktop checks
the screen and work area separately. A factory callback creates a
test object. A static child is subclassed, sent a private message,
shown and hidden. UnsubclassWindow restores its original window
procedure. The CWnd::Create overload creates another static child with
a null context, then ModifyStyleEx sets a bit and reports no change on
a second call. DestroyWindow detaches that child.

Use an x86 Visual Studio 2019 developer command prompt with PowerShell.
Set `$src` to this folder, `$build` to an empty private folder,
`$root` to the checkout, `$image` to the Windows 98 SE image, `$box` to
86Box and `$work` to a new run directory. The first run uses the
system's own ANSI runtime 6.00.8447.0. For the second, set `$mfc` to
the MFC42.DLL installed by the English CD of Sorry! (4.21.7160) and
set `$otherWork` to a different new run directory.

```powershell
Push-Location $build
rust-dos-lock shared --name mfc-startup-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
rust-dos-lock shared --name mfc-startup -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work $work --out "$build/results-win98se.txt"
rust-dos-lock shared --name mfc-startup -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --put "$mfc=C:\MFC42.DLL" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work $otherWork --out "$build/results-421.txt"
```

The stock 6.00 runtime gave `results-win98se.txt`. Version 4.21 gave
`results-421.txt`. Only the two borrowed wrappers differed. The
older DLL reported CDC instead of CTempDC and did not report
CTempGdiObject for the brush. The built-in targets 6.00.
