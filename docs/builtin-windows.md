# The built-in Windows

Rust-DOS runs Windows 95 and 98 games, and Windows 3.1 programs, without
a copy of Windows. Its KERNEL32, USER32, GDI32, DirectX and the other
system DLLs are written into the emulator, as its DOS is, and a game
starts from the DOS prompt like a DOS game. No Windows files are needed.

It is the recommended way to run Windows games and programs. A
program that calls a function the built-in DLLs don't have stops with a
message naming it. A game that needs a real Windows driver, or a part
of Windows the built-in one doesn't have, runs on a Windows 95 or 98
image booted in the emulator instead
([win9x-howto.md](win9x-howto.md)).

This page is about using it. The games known to run, and what each
needs, are in
[compatibility.md](compatibility.md#windows-games-on-the-built-in-windows).
How it is built is in
[builtin-windows-architecture.md](builtin-windows-architecture.md).

## Turning it on

- **At the prompt:** type the program's name, as for a DOS program. With
  [`builtin_windows=auto`](../CONFIGURATION.md#emulator), the default, the
  built-in Windows starts for it, with a notice, and the machine is plain
  DOS again when it ends. `builtin_windows=true` ("on" for "Built-in
  Windows" on the settings window's Emulator page) has it there from the
  start. The program runs in protected mode and comes back to the prompt
  when it ends. With `builtin_windows=false`, the program's DOS stub runs
  instead and says it needs Windows.
- **From a game profile:** `windows=builtin` in the profile's `[game]` sets
  `builtin_windows=true` while the game plays, unless the profile has its
  own `builtin_windows=false` (the settings window writes one when the
  switch is turned off and saved while the game plays); the profile then
  gets a warning. [Windows games](../CONFIGURATION.md#windows-games) in
  CONFIGURATION.md has a profile to start from and the settings a Windows
  game needs: the machine (a Voodoo3 for 3D games), the processor, the
  memory, `windows_version` and `windows_color_depth`. A GOG install whose
  launcher starts a Windows program gets such a profile when it is imported.

The built-in Windows is Windows 95 unless `windows_version` says `98` or
`98se`. Under Windows 95 a program that imports a function Windows 98 added
doesn't start, and its message names the setting. Most games and setups were
tested with `windows_version=98se`. The desktop is 800x600 under every
version unless [`windows_resolution`](../CONFIGURATION.md#emulator) sets
another size. It is the US English edition unless
[`windows_locale`](../CONFIGURATION.md#emulator) names another language. The
settings window's *Windows version*, *Windows language* and *Windows desktop
size* rows set all three.

When a game doesn't run, the [log file](../REFERENCE.md#log-file) says what
the built-in Windows did last: its `[W32]` lines name each call, and the
last ones name a missing function or DLL.
[When a game doesn't run](../CONFIGURATION.md#when-a-game-doesnt-run)
goes through the usual causes.

## Installing games

A digital release, such as GOG's, is installed already. A game on CD
gets onto the hard disk in one of three ways, which
[Getting the game installed](../CONFIGURATION.md#getting-the-game-installed)
describes:

- **Run its setup** the first time the game starts, from a
  [`[launch]`](../CONFIGURATION.md#launch) section: `installer=` is the
  setup and `game=` the program it installs, by the long names the setup
  shows. InstallShield 5, InstallShield 3 with `_INST32I.EX_` beside
  `SETUP.EXE`, and Wise setups run. InstallShield's `SETUP.EXE` is a
  16-bit launcher that only starts the 32-bit engine; the built-in Windows
  unpacks that engine into `TEMP` and starts it itself, with the command
  line Windows 98 SE's launcher gives it. The launcher's clean-up program
  is 16-bit and isn't run, so the engine's files stay in `TEMP`.
- **Unpack the installer** with an
  [`[install]`](../CONFIGURATION.md#unpacking-the-installer) section,
  without running the setup: InstallShield 5 and 6 cabinets and
  InstallShield 3 archives. The registry keys come from a `.reg` file
  beside the profile. On the host, `rust-dos unpack` lists or extracts
  the same archives
  ([Unpacking installer archives](../CONFIGURATION.md#unpacking-installer-archives)).
- **Copy an installed game** from Windows 98, with its registry keys in
  a `.reg` file. This works whatever the installer.

The registry is the file `C:\REGISTRY.REG`, REGEDIT4 text that can be
read and edited by hand. It is made the first time a program uses the
registry.

### Runtimes a setup offers

Many setups offer to install runtimes from the CD after the game:
DirectX, QuickTime, a media player, codecs, a browser. Whatever they
copy, the built-in Windows keeps its own DLLs. A DLL it has, loaded by
its name or from the system folder, is the built-in one, and COM makes
its built-in classes before any server the registry names for them,
apart from MSXML's (below). For 16-bit programs, a copy of DISPDIB.DLL
or OLESVR.DLL is used in place of the built-in one, whether it is in the
program's folder or an installer left it in the system folder. The
installer's other copies stay on drive C:, where a program that opens
the file or asks for its version sees them, but they don't run. A DLL
the built-in Windows doesn't have runs from the copy its installer
leaves, so a runtime is worth installing when it brings what the
built-in Windows lacks:

- **DirectX and DirectX Media:** skip them. The built-in Windows has
  DirectX 8.0a, or 9.0c with `windows_version=98` or `98se`, and DirectX
  6.1's DirectShow, and the registry gives that version at every start.
  The setup of an older DirectX that checks the version, as the DirectX
  6.1 on Prince of Persia 3D's CD does, ends at once and copies nothing.
  DirectX Media's DirectAnimation isn't built in, and Media Player
  6.4's package (below) doesn't bring it. A DirectX Media package that
  installs its INF files through SETUPAPI.DLL, as the runtime patch
  `DXM6PTCH.EXE` does, finds the built-in one under `98` and `98se`
  and copies its files. It registers them, but for `datime.dll`, which
  needs a function (`FindMimeFromData`) of a newer URLMON.DLL than the one
  an earlier DirectX Media setup leaves, and that the built-in one lacks
  (#4556). Where a file would be missing or a copy fails, Windows'
  SETUPAPI asks what to do; the built-in one skips the file and says so in
  the log.
- **MPEG Layer-3 Decoder:** the default build includes this DirectShow
  filter. Programs such as Kar2ouche In2Arts Opera can connect their own
  source and renderer to it for 16-bit PCM playback. A decoder registered
  by the game's installer takes precedence. The filter requires the
  `cdaudio` feature and is separate from the ACM driver list. DirectShow
  plays MP3 files with it, also from a program's own source filter
  (`IGraphBuilder::Render`), as Soldiers of Anarchy's music and speech.
- **QuickTime:** install it when the game has QuickTime movies (`.mov`
  files). It isn't part of Windows, and Prince of Persia 3D, for one,
  skips its movies without it. QuickTime 4's and 5's installers run.
  QuickTime 5's shows its licence in Dutch at first (#1478): pick
  English in the language list at its bottom left.
- **Windows Media Player 6.4 (`MPFULL.EXE`):** it installs. Its setup
  copies the player into `C:\Program Files\Windows Media Player` and
  its codecs into the system folder, and registers them. Movies a game
  plays through DirectShow or Video for Windows don't need it.
- **Internet Explorer 4 or 5:** skip it. Under `windows_version=98` and
  `98se` the built-in Windows has its own `WININET.DLL`, which tells
  programs there is no connection to the Internet, and a `URLMON.DLL`
  that reads local files, which the Shockwave Flash control needs, and
  that other programs import without using it. A `URLMON.DLL` that a
  setup copied is used in its place. Under `95` there is neither, and a
  game that loads WININET while it runs, as Myth III does, goes on
  without it (#1491).
- **Indeo codecs and Video for Windows 1.1e:** skip them for a 32-bit
  game. The built-in Video for Windows (MSVFW32 and AVIFIL32), which
  DirectShow plays through too, decodes Indeo 3, 4 and 5, Cinepak and
  Microsoft Video 1 itself, whatever SYSTEM.INI lists, and never loads
  a codec's DLL: a codec installed for any other format isn't used
  either. A setup that installs and registers a codec, as Leadfoot's
  runs `regsvr32 /s ir50_32.dll`, still works. A 16-bit game, made for
  Windows 3.1 or, as Civilization II, for Windows 3.1 and 95, that
  imports MSVIDEO.DLL or AVIFILE.DLL gets the built-in 16-bit ones,
  which hand its films to the same 32-bit decoders. Let its setup
  install Video for Windows 1.1e if it offers to. A setup that compares
  versions finds the built-in files newer and keeps them, and a copy
  that replaces them isn't loaded either, so the 16-bit Indeo codecs it
  brings aren't used (#2306). A Win16 program can register its own
  callback with MSVIDEO.ICInstall, look it up, open it and send it
  messages. Registering a driver by file name makes the name visible
  to ICInfo but does not load a driver DLL.
- **MSXML 3 (`msxml3.dll`):** let the setup install it. Under
  `windows_version=98` and `98se` the built-in Windows has the MSXML.DLL
  of Windows 98 SE's Internet Explorer 5, whose XML DOM document
  `Microsoft.XMLDOM` makes, as Etherlords uses it. A setup that
  registers MSXML 3, as Etherlords II's does, makes its MSXML3.DLL the
  server of that class, and COM then makes the class from it, as
  Windows does, along with the classes only MSXML 3 has, such as
  `Msxml2.DOMDocument`.
- **Visual Basic runtimes:** install one when a program says it needs
  `MSVBVM50.DLL` or `MSVBVM60.DLL`, which the built-in Windows doesn't
  have. If the package's setup doesn't run, open it with 7-Zip and copy
  that DLL into the program's folder.
- **InstallShield's engine and Windows Installer:** let the setup
  install them. The setup itself runs on them: Windows Installer
  (`INSTMSIA.EXE`) and InstallShield's scripting runtime
  (`isscript.msi`) install, and the setup goes on.
- **Acrobat Reader:** skip it. It only shows the manual; open the PDF
  file from the CD on your own computer instead.

## What differs from Windows 98

### How an install differs

Setups of InstallShield 5, InstallShield 3's 32-bit engine and Wise were
compared with the same setup run on Windows 98 SE, file by file with
hashes, registry key by key and shortcut by shortcut. The files they
install and the registry keys they write are the same, apart from these:

- The setup's own logs differ: InstallShield's uninstall log (`.isu`) is
  a few dozen bytes larger, with the names of the engine's dialog
  variables in it, and Wise's `INSTALL.LOG` differs in the time, the
  CD's letter and the case of names.
- A file the setup writes the CD's letter into has the letter of the
  emulator's drive.
- InstallShield 3's engine also makes an empty `HKLM\SharedDLLs`: it
  creates SharedDLLs under the wrong key when it doesn't find it, which
  Windows 98, where it is always there, never shows.
- Names on a drive that is a host folder are in capitals, as DOS made
  them: the Start menu's folder is `START MENU`.
- Shortcuts are smaller: they have no relative path and no file times.
  Their targets, working folders and icons are the same.

### Disk space on a host folder

A hard disk that is a host folder has no size of its own, so its free
space is made up: between 2.75 and 3.75 GB through
`GetDiskFreeSpaceExA`, and at most just under 2 GB through
`GetDiskFreeSpaceA`, as Windows 95 and 98 give a real disk's space. It
drops as files are written. A setup that checks for up to 2.75 GB
finds enough, whatever the folder holds. DOS's own answer for such a
drive is 512 MB to 1 GB.

### The system folder

The built-in DLLs show as files in `C:\WINDOWS\SYSTEM`, to Windows
programs and DOS programs alike, as on Windows 98. A game that looks for
a DLL there before it loads it finds the ones the built-in Windows has.
`GLIDE2X.DLL` and `GLIDE3X.DLL` are among them only with a 3dfx card
(`voodoo=true`, or `machine=svga_voodoo3` or `svga_banshee`), so a game
that checks for Glide by its file sees none without one.

A file of the same name that a game copies to C: takes the shown file's
place, as a copy over Windows' own file does: setups that copy their own
`COMMDLG.DLL` or `VER.DLL` there succeed. So does a file moved to that
name, as InstallShield 6 puts its `MSVCRT.DLL` in place: it deletes the
old file and moves its own copy there. Deleting a shown file, or changing
its attributes, changes nothing.

`WING32.DLL`, WinG, is among them too. Games of 1995 that draw through
WinG installed it from their CDs; on the built-in Windows they find it
there without that, and a WinG that a game brings in its own folder
isn't loaded in its place. WinG's halftone brushes are solid brushes of
their colour, without WinG's dithering.

`CRTDLL.DLL`, `MSVCRT20.DLL` and `MSVCRT40.DLL`, the older C runtimes
that Windows 95 and 98 have beside `MSVCRT.DLL`, are there too, for
programs and DLLs built against them. Their functions are
`MSVCRT.DLL`'s, so the four share one heap and one set of open files,
where Windows' own keep one each. `MSVCRT20.DLL` has Visual C++ 2's
iostream classes too (`ostream`, `ostrstream`, the file streams and
`stdiobuf`); `MSVCRT40.DLL` lacks Visual C++ 4.0's.

A setup that installs an INF file through SETUPX copies its files with
Windows 98's version check: a file in place with a newer version stays.
The shown files have the versions of the built-in Windows' own, so a
package that brings an older `MSVCRT.DLL`, as the Windows Media Audio
runtime does, leaves the built-in one in place.

The 16-bit system modules are there too, as on Windows 95 and 98:
`KRNL386.EXE`, `USER.EXE`, `GDI.EXE`, `MMSYSTEM.DLL`, `COMMDLG.DLL` and
the others the built-in Windows has for Windows 3.1 programs. Each is an
NE file with the module's name, its exports and a version resource, so
a program that looks for `MMSYSTEM.DLL` by its file, as the Autodesk
Animator player `AAPLAY.DLL` does, finds it. Loading one by its name,
by its path in the system folder or as a copy of the file under another
name gives the built-in module.

`C:\WINDOWS\FONTS` is there too. Setups copy their fonts into it, as
Age of Empires II's does, and the folder is made on the drive when the
first file or folder is made in it. Once a program starts, it has the
files of Arial, Times New Roman and Courier New that Windows 98 has
there, in each style (`ARIAL.TTF`, `ARIALBD.TTF` and so on), for the
programs that draw their text from them with a rasterizer of their own,
as Civilization: Call to Power does. Each is the file the built-in
Windows draws that font from (`windows_fonts` in CONFIGURATION.md): the
computer's own file, or for a font drawn from Liberation, a copy of the
Liberation font without its hinting instructions, named Rust DOS Sans,
Serif or Mono, which the rasterizers of the 1990s read. It also shows
minimal NE stubs for Windows 98's standard 96-DPI `.FON` files
(`VGASYS.FON`, `VGAFIX.FON`, `VGAOEM.FON`, `SSERIFE.FON`, `SERIFE.FON`,
`COURE.FON`, `SMALLE.FON`, `SYMBOLE.FON` and `MODERN.FON`) so
`AddFontResource` succeeds on them. A file of that name that the drive
has takes its place.

`C:\WINDOWS\INF` is there as well, empty, and made on the drive in the
same way. Setups copy their INF files into it, as DirectX's do, and
SETUPAPI looks for INF files there.

### A blank desktop after setup

The DOS prompt waits for the last Windows program to end. A setup can
leave a background program running, as QuickTime 5 does when installed
with Kar2ouche In2Arts Opera. When only a windowless helper remains on
the desktop, waiting on an event for at least another minute, Rust-DOS
shows its name and a key to end it. Leave it alone to keep it running,
or press **Ctrl+Shift+Backspace** to stop it and return to DOS. This
ends the helper immediately, so any unsaved work in it is lost.

If a hotkey already uses that combination, the message offers
**Ctrl+Shift+Delete** instead. If both are bound, neither is taken
away from its usual action and the message stays off.

### DOS programs started from Windows

A Windows program can start a DOS program, as setups do to run a DOS
installer. On Windows 98 the DOS program runs in a DOS box, full screen
or in a window, while the Windows programs go on. Here a 32-bit Windows
program goes on until it waits for something or ends, or for a second.
Then the DOS program runs full screen, on the same drives, taking turns
with the Windows programs, as on Windows 98; when it ends the desktop
comes back.

The DOS program or batch file can start Windows programs too. A batch file
waits for a console program and gets its exit code as ERRORLEVEL. A
program with windows starts beside it, and its windows show when the DOS
program ends or waits for a key. The `START` command isn't there: start the
program by its name.

Starting a PIF, as a Start menu icon of a DOS game does, runs the
program the PIF names, in its working folder (or the icon's) and with
its parameters. Its other settings (memory, window, close on exit)
aren't used yet.

### Its programs with `builtin_windows=auto`

With `builtin_windows=auto`, the built-in programs below, Explorer, Notepad,
`C:\WINDOWS\WRITE.EXE`, WinHelp, RegEdit, RunDLL32 and
`C:\WINDOWS\SYSTEM\REGSVR32.EXE`, aren't in a directory listing until the
built-in Windows starts, but the DOS prompt, a batch file and DOS's EXEC
find them by their paths, and starting one starts the built-in Windows.
`C:\Program Files\Accessories\WORDPAD.EXE` and
`C:\Program Files\Internet Explorer\IEXPLORE.EXE` are there only once
it has started.

### Explorer

`C:\WINDOWS\EXPLORER.EXE` is there, as on Windows 98 SE, for setups
that start it as they end, on the Start menu folder they made, as
Business Tycoon's does. It ends with exit code 1 without opening a
window, so the setup ends without an error. On Windows 98 SE the
Explorer a program starts also ends with exit code 1, and a window for
the folder stays open after it.

Setups that send Program Manager commands instead open a group
window. It shows the shortcuts in the group as large icons. Double-click
a shortcut to open it. The group window closes when the setup exits.

### Internet Explorer

Under `windows_version=98` and `98se`,
`C:\Program Files\Internet Explorer\IEXPLORE.EXE` is there with Windows
98 SE's version, 5.00.2614.3500, with its `PLUGINS` folder beside it,
and the registry's App Paths key for `IEXPLORE.EXE` names it, as on
Windows 98 SE. Setups that look for the browser there find it: the Intel
Indeo 5.11 setup on F1 World Grand Prix's CD then installs its browser
plugin and its DirectShow filter. Started, it ends at once with exit
code 0 and opens no window. On Windows 98 SE, Internet Explorer opens a
window and ends with exit code 0 once it is closed. Under `95` neither
the file nor the key is there.

### Notepad

`C:\WINDOWS\NOTEPAD.EXE` is there, as on Windows 98, and the registry
opens `.txt`, `.ini` and `.inf` files with it. A setup that offers to
show its readme when it ends starts it, by its name or by opening the
file, and the readme opens in a window titled with its name
(`readme - Notepad`), which stays open after the setup ends. The DOS
prompt comes back once it is closed too (Alt+F4 or its close button).
The text, in the system's fixed font, scrolls and can be selected and
copied. Notepad's menus aren't there, so nothing can be saved, and a
file that isn't there opens an empty window instead of asking whether to
make it.

A file of more than 64,394 bytes is too large for Notepad, as on Windows
95 and 98 SE, and the more lines a file has, the smaller is the largest
one that opens: 59,778 bytes in lines of 48 letters. A message box asks
whether to open a larger one in WordPad. Panzer Commander's setup gives
Notepad a large readme in Rich Text, which WordPad shows as text.

### WordPad

`C:\Program Files\Accessories\WORDPAD.EXE` is there, as on Windows 95
and 98, and the registry opens `.rtf`, `.doc` and `.wri` files with it.
`C:\WINDOWS\WRITE.EXE` is the same program. A setup that opens an RTF
readme shows its text in a window titled with the file's name
(`Readme - WordPad`), without its fonts and pictures, in the same way
as Notepad. Documents in Word's and Write's own formats aren't decoded.

### Help files

`C:\WINDOWS\WINHELP.EXE` and `WINHLP32.EXE` are there, as on Windows
98, and open a Windows 3.1 help file (`.HLP`) in the same viewer a
game's Help menu opens: `C:\WINDOWS\WINHELP C:\GAME\README.HLP` at the
DOS prompt, a shortcut a setup made for it, or a launcher that opens
the file, as the registry opens help files with `WINHLP32.EXE`. The
DOS prompt comes back once the viewer is closed. The command line's
options (`-k`, `-n` and the others) aren't read, and WINHELP without a
file ends at once instead of showing an empty window.

### Registry Editor

`C:\WINDOWS\REGEDIT.EXE` is there too, for setups that import a
registration file with it, as Video for Windows 1.1's setup runs
`regedit.exe /s C:\WINDOWS\mplayer.reg`. Its command line works as on
Windows 98:

- `regedit file.reg` puts the file's keys into the registry and saves
  it at once. The file is in Windows 95's format (`REGEDIT4`, then
  `[key]` and `"name"="value"` lines) or in Windows 3.1's (`REGEDIT`,
  then `HKEY_CLASSES_ROOT\key = value` lines); any other file isn't
  imported. A message box then says that the file was imported, or why
  it wasn't. With `/s` there is no message box.
- `regedit /e file.reg` writes the whole registry to the file, in
  Windows 95's format, and `regedit /e file.reg HKEY_CLASSES_ROOT\key`
  that key with its subkeys. Nothing is written for a key that isn't
  there.

The editor's window isn't there: REGEDIT started without a file ends at
once. `/c` (replace the registry with a file) and `/d` (delete a key)
do nothing, and `/l:` and `/r:` are ignored.

### Registering a DLL

`C:\WINDOWS\SYSTEM\REGSVR32.EXE` registers a DLL, as Leadfoot's setup
runs `regsvr32.exe /s ir50_32.dll` for the Indeo 5 codec. Its command
line works as on Windows 98:

- `regsvr32 file.dll` loads the DLL and calls its DllRegisterServer,
  and `/u` its DllUnregisterServer. The DLL's code runs in REGSVR32's
  process, as on Windows.
- `/i` calls its DllInstall too, after the registration (or before the
  unregistration with `/u`), with the text after `/i:`; `/n` with `/i`
  calls DllInstall alone.
- A message box says whether it worked, and with `/s` there is none.
  The exit code is 0 when it worked, 3 when the DLL doesn't load, 4
  when the function isn't there and 5 when it fails.

### Calling a DLL's function

`C:\WINDOWS\RUNDLL32.EXE` is there, as on Windows 95 and 98, for
shortcuts that call a function of a DLL, as The Tone Rebellion's "View
History" shortcut runs
`RunDll32.exe amovie.ocx,RunDll D:\thing2\intro.avi`.
`rundll32 file.dll,Function text` loads the DLL and calls the function
with a hidden window, the DLL's instance, the text after the function's
name and the show state the program was started with. The DLL's code
runs in RUNDLL32's process, as on Windows. A message box says so when
the DLL doesn't load or has no such function.

Of the Control Panel, `rundll32 shell32.dll,Control_RunDLL desk.cpl` opens
Display Properties, as Shadow of the Horned Rat does when the desktop hasn't
256 colours. It shows the Settings page alone: the colours in a list (256
Colors, High Color, and the adapter's True Color) and the screen's size. OK
or Apply changes the desktop's depth at once, as Windows 98 does, for the
programs that run and for those started later, as the `windows_color_depth`
setting, which the settings window shows as *Windows color depth* and can
save. It lasts for the rest of the run, until the depth is set again: in the
window, with the libretro core's *Windows color depth* option, with
`CONFIG -SET`, or by a game's profile or the almanac's settings with a
`windows_color_depth` line. The other applets aren't there: their names go
to the log.

### Text and dialogs

When a standard dialog template specifies a font, Windows 3.x programs
get it in bold. Programs made for Windows 4.0 or later get normal
weight. With an extended template, Windows 3.x programs get the
requested weight and later programs get normal weight. The dialog
manager uses the stock GUI font for 8-point MS Sans Serif in later
programs and falls back to the system font for a missing face. It
scales the dialog and its controls with the selected font.

MS Sans Serif 8, the font of menus, dialogs and buttons, has glyphs drawn in
its style, with one-pixel strokes. Its larger sizes are drawn from the
outlines of Liberation Sans, and MS Serif's of Liberation Serif. Small Fonts
and MS Serif up to 8 points have glyphs drawn for the letters, digits and
common signs; their other signs, such as ©, the few letters whose width has
no room for their strokes, and the other raster fonts are the VGA's ROM
glyphs, scaled. Each character of the dialog fonts, MS Serif and Small Fonts
is as wide as in Windows 98's. Text still looks different, so some lines
wrap or are cut where Windows 98's aren't, and characters the built-in fonts
lack show as `?`.
Raster fonts a program adds from its own .FON or .FNT files with
`AddFontResource` are drawn with their own glyphs; its TrueType fonts get a
built-in face.

A name that no font has gets the font that Windows 98 takes for it: a raster
font where one has just the size asked for, else a TrueType one. Arial is
drawn for Windows' Tahoma, Verdana, Arial Black, Comic Sans MS and Impact,
and Courier New for Lucida Console (`fixtures/probe-japanese-faces`). The
log names each such font once.

### Painting

Window painting matches Windows 98 SE's message for message in what
probes compared: shrinking, window regions, validating, frames,
BeginPaint and DefWindowProc. A program that counts paint messages can
see these differences:

- A child that grows invalidates its parent and siblings where it grew on
  Windows, as a child that is shown does. The built-in Windows
  invalidates only the child (`fixtures/probe-shown-child-erase`).
- SetWindowPos with a redraw sends WM_NCPAINT and WM_ERASEBKGND at once
  on Windows and leaves a shrunk window nothing to paint. The built-in
  Windows invalidates the whole window and paints it later.
- A CS_PARENTDC child of a parent with a pending invalidate reports the
  parent's WM_PAINT through a filtered PeekMessage, and gets its
  WM_NCPAINT and WM_ERASEBKGND at another time than on Windows.
- A child with a border gets its frame later, with one more WM_PAINT
  and WM_NCPAINT after UpdateWindow.
- PeekMessage filtered on a child finds the child's WM_PAINT while its
  parent's is still to come, where Windows gives none until the parent
  has painted (`fixtures/probe-child-invalidate`).
- WM_NCPAINT's wParam is 1, where Windows passes a region when only part
  of the window is invalid.

### Direct3D's devices

Direct3D lists the devices Windows 98 SE's DirectX 6.1 lists: the
software devices first, Ramp (through IDirect3D and IDirect3D2) and RGB,
then the HAL device where the card has one (a Banshee, a Voodoo3 or a
ToadForce as the display adapter, or a Voodoo Graphics or Voodoo2
add-on card in full screen), and Direct3D 7's T&L HAL device on a card
that transforms and lights. IDirect3D3 doesn't list or make the Ramp
device, but lists its depth formats (the 16-bit one), as DirectX 7
does: The Sims asks it for them. The software devices draw on the
processor into render targets and depth buffers in system or video
memory, with any card. Their targets are 16, 24 or 32-bit RGB, or
8-bit palettized, as DirectX 6.1's (Autobahn Raser draws its races at
320x200 in 8 bits). An 8-bit target is drawn through its palette, or
the primary surface's when it has none. A color is drawn as the first
entry that has it, so a texture with the target's palette keeps its
indices, and any other color as the entry nearest to the middle of
its color at 5 bits a channel. How Windows' devices pick an entry for
a color the palette hasn't got isn't known here. They differ from Windows 98's in a few ways:

- The Ramp device reports its mono color model but lights, shades,
  blends and takes textures as the RGB device does, and its description
  says so. Windows' Ramp device lights in shades of one color through
  each material's ramp, and in an 8-bit target writes its ramps into
  the palette's entries flagged D3DPAL_FREE. This one leaves the
  palette as the program set it.
- There is no MMX device.
- They draw with one texture stage, don't dither, and have no stencil
  buffer.

### Screen savers

A screen saver starts after WIN.INI's `[windows]` `ScreenSaveTimeOut`
seconds with no key or mouse input, when `ScreenSaveActive=1`. The saver
is SYSTEM.INI's `[boot] SCRNSAVE.EXE`, run with `/s`. Programs can read
and change both settings through SystemParametersInfo. A `.SCR` can also
be run from the prompt by its name, for example `saver.scr /s`.

### Network play

DirectPlay games find each other through the instance's LAN room, over
both the IPX and the TCP/IP connection
([DirectPlay games on the built-in Windows](../CONFIGURATION.md#directplay-games-on-the-built-in-windows)).
DirectPlay's protocol here is rust-dos's own, so a game on a Windows 95
or 98 image in another instance doesn't see these sessions. Lobby
programs, such as the Zone's, aren't there.

Built-in Winsock (`WSOCK32` and `WS2_32`) has IPv4 datagram sockets
on a virtual LAN room, and works as Windows 98 SE's does: blocking and
nonblocking calls, `select`, `WSAAsyncSelect`, connected datagram
sockets, broadcasts, datagrams up to 65,507 bytes, and the loopback
address. Host or join a room before starting the game's network
session. Local sockets can open without a room. Space Empires IV Gold
can also open unconnected IPv4 stream sockets and register for window
notifications at startup, so it can reach its single-player menu.

There is no host network bridge, Internet route, DNS resolver, or TCP
transport. The virtual interface assigns its own private address in
10.0.0.0/8. In repeatable two-instance runs, give each a different last
three bytes in `[network] macaddr`, with a last byte between 1 and 254.
Sockets are part of the machine: a saved state keeps them with their
queued datagrams, and they stay open when the room changes. A state
made before the sockets were saved has none, so restart the program
after loading one.

`WSAIoctl` of WS2_32 takes the requests that Windows 98 SE takes of a
datagram socket, such as the list of the interfaces and the notice of a
change of address, which waits in an overlapped call.

Both Windows 98 settings offer a fallback IPHLPAPI.DLL with only
GetAdaptersInfo (ordinal 17). A program can supply its own DLL by path, on
the DLL search path or through `windows_dll_folder`. The fallback reports
the single disconnected dial-up adapter seen on our Windows 98 SE reference
installation with Dial-Up Networking. It doesn't list host interfaces or the
virtual LAN room.

DirectPlay 8 (DPNET.DLL), which DirectX 8 games use, has no network:
none of its connections can start, so such a game finds no connection
for network play and plays alone. TAPI32 is there as on a machine with
no modem installed: lineInitialize fails with LINEERR_NODEVICE, so a
game that imports it starts, and its modem play says no modem is there.
RASAPI32 is there as with Dial-Up Networking installed and nothing set up
in it: no connection is open, the phone book is empty and there is no
device to dial with. A game that asks whether an Internet connection is
open, such as Dominant Species, starts and finds none.
NETAPI32's Netbios answers as on a machine with no network installed:
every command ends with NRC_OPENERR, so a game that links a NetBIOS
transport, such as Enemy Nations, starts. IMM32 is there as Windows 95
and 98 have it outside their Chinese, Japanese and Korean editions, with
no input methods: every function returns 0, but
ImmGetCompositionString, which returns -1, and ImmGetVirtualKey, which
returns VK_PROCESSKEY, so a game that turns the IME off for its window,
such as Age of Empires, starts.

### Copy protection

A copy protection runs as it is and reads the disc image as it would
read the disc on Windows 98, through WNASPI32 and the CD-ROM drive. An
image that doesn't keep what the protection checks fails it as it would
on Windows 98: an ISO fails SafeDisc's check, and an image without DPM
data fails SecuROM 4.8's. [copy-protection.md](copy-protection.md) says
which image each protection needs and how to make it.

### What isn't there

- **DirectMusic's composer.** Segments, MIDI files, DLS instruments,
  bands, styles and their motifs play. The composer makes no segments,
  and a note's random ranges of time, duration and velocity play at
  their middle.
- **DirectInput's window for a user's action map**, and device images
  (#378). Action maps themselves work: a game such as Need for Speed
  Underground 2 that reads the keys by what they do gets them.
- **GLU's quadrics, NURBS and tessellator.** GLU32.DLL scales images,
  builds mipmaps, sets up matrices and gives its texts. gluSphere,
  gluNurbsCurve, gluTessVertex and the other drawing functions do
  nothing, and gluNewQuadric, gluNewNurbsRenderer and gluNewTess return
  NULL (#741).
- **OLE's dialogs, fonts and pictures.** OLEDLG.DLL and OLEPRO32.DLL
  are there, so a program linked with MFC's OLE support starts, but of
  their functions only OleTranslateColor, DllCanUnloadNow,
  DllRegisterServer and DllUnregisterServer are written. Calling another
  ends the program with a message naming it.
- **OLE 1 servers.** OLESVR32.DLL and the 16-bit OLESVR.DLL register a
  program's servers and documents, block and unblock the servers, and
  revoke both, but no client can reach them yet: the DDE conversation
  is #2643. OleRevokeObject isn't written.
- **SETUPX's device installer.** The 16-bit SETUPX.DLL carries out an
  INF file's install section for the IExpress packages of Internet
  Explorer's time, such as the Windows Media Audio runtime: its files,
  registry values and INI lines. Its device installer and GenInstallEx,
  which DirectX's own setups call, aren't there.
- **Functions not written yet.** A program that calls one stops with a
  message naming it. Please
  [open an issue](https://github.com/dividebysandwich/rust-dos/issues)
  that names the game.
