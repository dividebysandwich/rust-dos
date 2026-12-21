# Conformance tests

Wine's conformance tests for the DLLs of the built-in Windows, which
`tests/win32/conformance_tests.rs` builds with MinGW and runs under it.
Each test checks what a Windows function returns against what Windows
returned when Wine's developers ran it, accepting the Windows 9x answers
where they differ from NT's.

## Where they come from

`wine/` holds files from Wine 1.2.3 (tag `wine-1.2.3`, commit
`9dc5af175a5537b1f98af34cdcbdc22639b36d53`), unchanged but for the
changes listed below:

- `include/wine/test.h`, the test framework;
- `kernel32/`: `alloc.c`, `codepage.c`, `directory.c`, `drive.c`,
  `environ.c`, `fiber.c`, `file.c`, `format_msg.c`, `heap.c`,
  `loader.c`, `locale.c`, `module.c`, `path.c`, `profile.c`, `sync.c`,
  `thread.c`, `time.c`, `timer.c`, `version.c`, `virtual.c` from
  `dlls/kernel32/tests/`;
- `advapi32/`: `registry.c` from `dlls/advapi32/tests/`;
- `user32/`: `class.c`, `dce.c`, `dialog.c`, `input.c`, `listbox.c`,
  `msg.c`, `resource.c`, `static.c`, `text.c`, `uitools.c`, `win.c`,
  `wsprintf.c`, and the resources they share, `resource.rc` with
  `test_mono.bmp`, from `dlls/user32/tests/`. `dcecache.c` is
  rust-dos's own, written with Wine's framework: it checks that a DC
  of USER's cache stays a DC of the display after ReleaseDC, with its
  attributes reset, that GetDC hands it out again, that one still out
  when its window goes stays a DC too, as Windows 9x's cache keeps its
  DCs, which Interstate '76 relies on, and that DeleteDC and
  DeleteObject leave a DC of the cache there, as on Windows 98 SE;
- `gdi32/`: `bitmap.c`, `brush.c`, `clipping.c`, `dc.c`, `gdiobj.c`,
  `mapping.c`, `palette.c`, `pen.c` from `dlls/gdi32/tests/`;
- `dinput/`: `device.c`, `joystick.c`, `keyboard.c`, `mouse.c` from
  `dlls/dinput/tests/`;
- `msvcrt/`: `data.c`, `dir.c`, `environ.c`, `file.c`, `heap.c`,
  `printf.c`, `scanf.c`, `signal.c`, `string.c`, `time.c` from
  `dlls/msvcrt/tests/`. `misc.c` is left out: it includes Wine's own
  `msvcrt.h`, which isn't among these files.
- `ddraw/`: `d3d.c`, `ddrawmodes.c`, `dsurface.c`, `overlay.c`,
  `refcount.c`, `visual.c` from `dlls/ddraw/tests/`. `d3d.c` and
  `visual.c` test Direct3D, and run with a Voodoo3 as the display
  adapter, whose HAL is Direct3D's device.
- `d3d8/`: `buffer.c`, `d3d8_main.c`, `device.c`, `stateblock.c`,
  `surface.c`, `texture.c`, `visual.c`, `volume.c` from
  `dlls/d3d8/tests/`. They run with a Voodoo3 as the display adapter
  too, whose HAL is D3D8.DLL's device.
- `dsound/`: `capture.c`, `ds3d.c`, `ds3d8.c`, `dsound.c`, `dsound8.c`,
  `propset.c` and the header they share, `dsound_test.h`, from
  `dlls/dsound/tests/`.
- `winmm/`: `capture.c`, `mci.c`, `midi.c`, `mixer.c`, `mmio.c`,
  `timer.c`, `wave.c` and the header they share, `winmm_test.h`, from
  `dlls/winmm/tests/`. `generated.c` is left out: it checks the
  structures' sizes and fields, and MinGW's headers have some of the
  MCI structures' WORD fields as UINTs, so it doesn't build.
- `lz32/`: `lzexpand_main.c` from `dlls/lz32/tests/`.
- `version/`: `info.c`, `install.c` and `version.rc`, the resource
  script `info.c`'s version resource is built from, from
  `dlls/version/tests/`.
- `ole32/`: `compobj.c`, `dragdrop.c`, `hglobalstream.c` and
  `propvariant.c` from `dlls/ole32/tests/`. `storage32.c` is left out,
  as OLE32 has no structured storage, and so is user32's `dde.c`: it
  tests DDE conversations between the test program and a child
  program, and the built-in DDEML talks only to the built-in Program
  Manager server. `dropreg.c` is rust-dos's own, written with Wine's
  framework: it checks what Windows 98 SE's RegisterDragDrop and
  RevokeDragDrop returned where `dragdrop.c` doesn't look, in the
  order of the checks, in threads and with another process's windows.
- `oleaut32/`: `safearray.c` from `dlls/oleaut32/tests/`. It finds
  the functions OLEAUT32 2.40 adds (SafeArrayAllocDescriptorEx,
  SafeArrayCreateEx, SafeArrayCopyData, SafeArrayGetIID and SetIID,
  SafeArrayGetVartype) with GetProcAddress and tests them when they are
  there, as on Windows 98 SE, whose OLEAUT32 is 2.40.
- `shell32/`: `progman_dde.c`, `shelllink.c`, `shellpath.c`,
  `shlexec.c`, `shlfileop.c`, `string.c` and the header they share,
  `shell32_test.h`, from `dlls/shell32/tests/`.
- `dmloader/`: `loader.c` from `dlls/dmloader/tests/`; `dmime/`:
  `performance.c` from `dlls/dmime/tests/` of Wine 1.4.1 (tag
  `wine-1.4.1`); `dmusic/`: `dmusic.c` from `dlls/dmusic/tests/` of
  Wine 1.6.2 (tag `wine-1.6.2`). 1.2.3 has only DirectMusic's
  `loader.c`, so the other two come from the first release that has
  them.
- `comctl32/`: `dpa.c`, `header.c`, `imagelist.c`, `listview.c`,
  `misc.c`, `mru.c`, `progress.c`, `propsheet.c`, `status.c`,
  `subclass.c`, `tab.c`, `toolbar.c`, `tooltips.c`, `trackbar.c`,
  `treeview.c`, `updown.c`, the headers they share (`msg.h`,
  `resources.h`, `v6util.h`) and their
  resources, `rsrc.rc` with `bmp128x15.bmp` and `bmp80x15.bmp`, from
  `dlls/comctl32/tests/`. `comboex.c`, `datetime.c`, `ipaddress.c`,
  `monthcal.c` and `rebar.c` are left out: the built-in COMCTL32 has
  no such controls yet.
- `comdlg32/`: `filedlg.c` and its resources, `rsrc.rc`, from
  `dlls/comdlg32/tests/`. `fontdlg.c` and `printdlg.c` are left out:
  they test the font and print dialogs, which stay cancelled.
- `msimg32/`: `bitmap.c` is `test_GdiAlphaBlend`, `test_GdiGradientFill`
  and `test_32bit_ddb` of `dlls/gdi32/tests/bitmap.c` of Wine 1.4.1
  (tag `wine-1.4.1`, commit `c6f036f73dd0a652d23bd1a15e4c8519b6903c7c`),
  the first release whose tests check pixels that AlphaBlend draws
  (in `test_32bit_ddb`, which runs on a 32-bit desktop). The rest of
  that file tests GDI32 alone. `pixels.c` is rust-dos's own, written
  with Wine's framework: Wine's tests check few of the pixels the three
  functions draw, so it checks what Windows 98 SE drew and returned
  for AlphaBlend with constant and per-pixel alpha into 32, 24 and
  16-bit DIBs, stretched too, TransparentBlt from 32, 24, 16 and 8-bit
  DIBs, stretched too, and GradientFill's rectangles and triangles,
  dithered at 16 bits, and its failures. Wine's `dib.c` is left out: it
  compares hashes of what is drawn into formats Windows 98 doesn't
  have.
- `quartz/`: the eight files of `dlls/quartz/tests/`, on DirectShow's
  graph, mappers, allocator, clock, renderers and AVI splitter. They are
  built with `runtime/quartz.h` pre-included: it keeps MinGW's
  `strsafe.h` from renaming lstrcpyA and its kin, and declares
  CLSID_NullRenderer, DirectX 8's, which Wine's `uuids.h` declares and
  MinGW's headers don't. The programs link MinGW's `libstrmiids` for
  DirectShow's GUIDs, that one included. `filtergraph.c` and
  `avisplitter.c` play `test.avi` from the current folder, which Wine
  leaves to whoever runs them: the test makes its own (`test_avi` in
  `conformance_tests.rs`), 10 frames of 32x24 uncompressed video and
  just under a second of 8-bit PCM.
- `d3dxof/`: `d3dxof.c` from `dlls/d3dxof/tests/`, which reads DirectX
  files from memory, text ones and ones compressed with MSZIP, and
  checks which file types RegisterTemplates and CreateEnumObject take.
  Its `test_dump` needs `templates.txt` and `objects.txt`, which aren't
  there, so it does nothing.
- `msacm32/`: `msacm.c` from `dlls/msacm32/tests/`, which asks each ACM
  driver for its details, formats and format tags.
- `avifil32/`: `api.c` from `dlls/avifil32/tests/`, which reads the
  stream headers of AVI files it writes, some of them corrupt;
  `msvfw32/`: `msvfw.c` from `dlls/msvfw32/tests/`, which opens a codec
  by its FOURCCs in upper and lower case.

`dinput/mouse.c` accepts DIERR_INPUTLOST through `broken()` where
GetDeviceState reads a non-exclusive mouse whose window is no longer
the foreground one, as Windows 98 SE's DirectInput gives it there
(`fixtures/probe-dinput-focus-lost`); the test wants NT's
DIERR_NOTACQUIRED.

`heap.c` has the values of the `FLG_HEAP_*` and `FLG_POOL_ENABLE_TAGGING`
flags defined after its includes, from Wine's `winternl.h`, as MinGW's
lacks them.

`msimg32/bitmap.c` has these changes:

- its START_TEST finds AlphaBlend and GradientFill in MSIMG32.DLL when
  GDI32 has no GdiAlphaBlend and GdiGradientFill, as Windows 98's
  hasn't;
- the GradientFill calls with NULL vertices, a NULL mesh or a NULL DC
  skip on Windows 9x (`win_skip`): Windows 98 SE's reads through the
  NULL pointers and the program dies;
- what Windows 98 SE returned where it differs from NT is accepted
  through `broken()`: AlphaBlend and GradientFill fail without setting
  an error where NT sets ERROR_INVALID_PARAMETER; AlphaBlend blends a
  source and destination that overlap in one bitmap, succeeds with a
  source rectangle mirrored back past the bitmap's corner, and fails
  into a destination mirrored by the DC's mapping; GradientFill
  succeeds with an empty mesh and with a mesh index past the vertices,
  which it reads past the array; GDI32 makes no DIB section with
  BI_BITFIELDS masks in blue, green, red order.

`shlexec.c` doesn't call `test_dde` and `test_dde_default_app`. They
patch the import table of SHELL32, which the built-in DLL doesn't have,
to hook WaitForInputIdle, and then need the child program to be a DDE
server the shell talks to; the built-in DDEML reaches only the
built-in Program Manager server.

`dragdrop.c` doesn't call `test_DoDragDrop`: the built-in OLE32 has no
DoDragDrop yet (#1510).

`avifil32/api.c` doesn't call `test_AVISaveOptions`: it makes editable
streams with CreateEditableStream, which the built-in AVIFIL32 doesn't
have yet (#3973).

Of the 1.x releases compared (1.0.1, 1.2.3, 1.4.1, 1.6.2, 1.8.7), 1.2.3's
kernel32 tests mention Windows 9x the most: later releases took many of
the 9x answers out once Wine stopped testing on 9x. Any change made to a
file is listed here.

They are under the LGPL, version 2.1 or later (`wine/COPYING.LIB`), with
their copyright notices. rust-dos is GPL-2.0-or-later, which LGPL code
may be used under.

`runtime/compat.h` is rust-dos's own: the few names the tests take from
Wine's headers that MinGW's lack (`__ms_va_list` and its macros,
`LOCALE_RETURN_GENITIVE_NAMES`, `LPMIDIEVENT`, the flags of Windows
Vista's common controls that comctl32's `header.c` and `listview.c`
test, which MinGW's `commctrl.h` has only for Vista on, `GUID_NULL` and
`IObjContext` as an IUnknown). Each test file is built with it included
first, so the files stay unchanged.

`runtime/shell32.h` is included before each of shell32's tests. Wine
builds them into one program that imports SHELL32; `shellpath.c` and
`string.c` take its functions with GetProcAddress from the module
GetModuleHandleA finds, so the header makes each program import a
function of SHELL32 too. `runtime/shlfileop.h` is included before
`shlfileop.c`, which declares Shell_MergeMenus as returning an HRESULT
where MinGW's `shlobj.h` has a UINT: its calls go through a function of
the test's own type. `shlexec.c` makes its shortcuts with
`shelllink.c`'s `create_lnk`, so the two are built into one program,
as dsound's are. `compobj.c` and `shellpath.c` define GUIDs that
libuuid has too, so they are linked with `--allow-multiple-definition`,
and `compobj.c` is built with `IID_IContextCallback` defined as
`IID_IUnknown`, which MinGW's headers lack and only its tests of
Windows 2000's object contexts use.

`runtime/runtime.c` is rust-dos's own: the C runtime the kernel32,
advapi32, user32, gdi32, dinput and winmm tests link in place of
MSVCRT.DLL, so that they test the DLLs alone. It has the startup code
and the parts of the C library that the framework and the tests use,
written on KERNEL32 alone. It also has `dump_region`, which `win.c`
calls and Wine has in `msg.c`: `win.c` is built with
`-Ddump_region=conformance_dump_region` to call that one. And it has
`sqrt`, which winmm's `timer.c` takes, and `sin` and `fabs`, for the
tones the dsound and winmm tests make. `getenv` is there for
`shlexec.c`, and `toupper` is exported as an import too, as `shlexec.c`
calls it through the pointer `ctype.h` declares.

`runtime/winmm.c` is rust-dos's own too: `mmsys_error`, the names of
the multimedia errors, which winmm's tests other than `wave.c` and
`capture.c` take from `wave.c`, as Wine builds them into one program.
Each of those is linked with it.

The user32 and gdi32 tests link the built-in USER32.DLL and GDI32.DLL.
Each program of a DLL whose folder has a resource script (user32's
`resource.rc`) is linked with it, compiled with MinGW's
`i686-w64-mingw32-windres`, or the one `CONFORMANCE_WINDRES` names.

The comctl32 and comdlg32 tests link the built-in COMCTL32.DLL and
COMDLG32.DLL, and each program with its DLL's `rsrc.rc`. Wine builds
comctl32's tests into one program, which imports COMCTL32.DLL; here
each is a program of its own, and `mru.c`, `subclass.c` and `dpa.c`
only find COMCTL32's functions with GetProcAddress, so they are linked
with `-Wl,-u,_InitCommonControls@0` to import it all the same.

The dinput tests link the built-in DINPUT.DLL. They run with the mouse
as a joystick on the game port, so that `joystick.c`, which tests each
joystick DirectInput finds, has one to test.

The dsound tests call each other's helpers (`dsound.c` plays its
buffers with `ds3d.c`'s `test_buffer`), and winmm's `capture.c` calls
`wave.c`'s, so each of those DLLs' files is built into one program,
named after the DLL, as Wine builds them; it runs once for each file,
with the file's name as its argument. The winmm program is built with
`STATIC_KSDATAFORMAT_SUBTYPE_PCM` and `_IEEE_FLOAT` defined, as
`capture.c` declares those GUIDs of `mmreg.h` again. The dsound
programs link MinGW's `libksuser` for the GUIDs of `ksmedia.h`.

`wave.c` plays about 64 seconds of sound, in the formats WinMM takes,
and makes each buffer before it plays it: it runs for 1.3 billion
instructions, about 10 seconds of the suite, two thirds of the batches
a program may run for.

The msvcrt tests test the built-in MSVCRT.DLL, so they are linked as
MinGW links any program: its startup code (`crt2.o`) and `-lmsvcrt`,
without `runtime.c`. They are built with two more options:

- `-fno-printf-return-value`, so that GCC calls sprintf for what it
  returns instead of counting it by C99's rules, which MSVCRT's
  formats (`%I64d`, `%lld`) don't follow;
- `-D__NO_ISOCEXT`, so that MinGW's headers keep MSVCRT's strtod
  instead of putting MinGW's own in its place.

`crt2.o` uses CMOVcc, so these programs run on a Pentium Pro; the
others on a 486.

All of them run as Windows 98 SE (`windows_version = 98se`), so the
tests find the functions Windows 98 adds (SendInput, TrackMouseEvent,
GetAncestor, the monitors, GetLongPathNameA); under Windows 95 they
skip what needs them.

## Running them

They need MinGW's 32-bit compiler, `i686-w64-mingw32-gcc`, or the one
`CONFORMANCE_CC` names. `expected.txt` was made with Ubuntu 22.04's
(`gcc-mingw-w64-i686-win32`: GCC 10.3, mingw-w64 8.0), as CI runs them,
since another version can build them into code that gives other
results.

```sh
CONFORMANCE_CC=i686-w64-mingw32-gcc-win32 cargo test --release --test win32 conformance_tests::
```

Without a compiler the test says so and passes, so `cargo test` works
without MinGW. CI's `Conformance` workflow sets `CONFORMANCE_REQUIRED`,
which makes a missing compiler a failure.

On Windows, a WSL Ubuntu 22.04's compiler works through a wrapper such
as `mingw-gcc.cmd`, named by `CONFORMANCE_CC`. Its paths are relative,
so they are the same in WSL:

```bat
@wsl.exe -d Ubuntu -- i686-w64-mingw32-gcc-win32 %*
```

Each test file becomes `target/conformance/<dll>/<NAME>.EXE`, its output
`<file>.log` beside it.

A debug build runs them many times slower than a release build, which
CI uses. To work on some of them, `CONFORMANCE_ONLY` names those to run
(a DLL, or `user32/static`, or a comma-separated list), and prints
their results without comparing them. `CONFORMANCE_LOG=1` writes the
emulator's log, with every call a program makes, to
`target/conformance/<dll>/<file>.trace`.

```sh
CONFORMANCE_ONLY=user32/dce cargo test --release --test win32 conformance_tests:: -- --nocapture
```

## The results

`expected.txt` has each test file's results: its summary line, the
places (file and line) of the checks that failed and of the tests
skipped, or the message the program ended with before its summary,
such as a call of a function the built-in DLL doesn't have. The test
fails when the results differ, better or worse, so the change shows in
the file's diff. When it is right, write the results anew:

```sh
CONFORMANCE_BLESS=1 cargo test --release --test win32 conformance_tests::
```

The results that aren't clean, and why:

- kernel32 `file.c:350`: FindFirstFileA gives "testfile.xxx" back as
  "TESTFILE.XXX": without long file names, which the built-in Windows
  doesn't have yet, DOS keeps names in upper case.
- kernel32 `module.c:259`, `270`, `282`: LoadLibraryExA of an empty
  file that another handle has open for writing fails with
  ERROR_BAD_FORMAT; Windows 9x's loader can't open it, and says
  ERROR_FILE_NOT_FOUND. `374`: a second FreeLibrary of COMCTL32.DLL
  succeeds, as the built-in DLLs are never unloaded.
- kernel32 `locale.c:562`: GetDateFormatA of the Russian locale with
  "ddMMMM" should give the month's genitive form ("ноября" after a day),
  as Windows XP writes it. The built-in Windows has the nominative
  names only; whether a Russian Windows 98 wrote the genitive isn't
  known (#1024). Without the Russian locale the test skipped at `553`.
- msvcrt `environ.c:51`: `system` can't start a command interpreter,
  which is a DOS program. `system(NULL)` still returns 1, as Windows
  95's does, since there is one there.
- msvcrt `file.c:1339`: `_pipe` fails with EMFILE, as KERNEL32 has no
  anonymous pipes yet.
- gdi32 `bitmap.c:2527`, a StretchBlt with both rectangles given
  backwards, and `2755`, a StretchDIBits that shrinks, give other
  pixels than Windows did. Wine marks both `todo_wine`.
- gdi32 `pen.c`: its 213 failures are checks of Windows NT's pens. On
  Windows 98 SE every pen is a `LOGPEN` (`fixtures/probe-enh-metafile`,
  "Handles"): `GetObjectType` gives `OBJ_PEN` for an `ExtCreatePen`
  pen, `GetObject` gives its 16 bytes into a larger buffer, an
  `EXTLOGPEN`'s too, a cosmetic pen is 0 wide, `ExtCreatePen` refuses
  `PS_USERSTYLE`, `PS_ALTERNATE` and brushes that aren't solid without
  an error, `CreatePenIndirect` keeps `lopnWidth.y`, and a `PS_NULL`
  pen is a new one. The skips at `98`, `485` and `534` are the test's
  own for Windows 9x.
- msimg32 `bitmap.c:460`: a 32-bit DIB pattern brush draws its
  color without the alpha byte, which the test wants kept. Windows 98
  SE skipped this check, as its desktop had 256 colors.
- msimg32: `pixels.c` checks Windows 98 SE's results where the built-in
  MSIMG32 gives the same ones. Where Windows 98 SE draws past what a
  program asked for, the built-in one keeps to it: TransparentBlt
  ignores the clip region there, a destination partly outside the
  bitmap is drawn moved inside it, stretching and shrinking write
  pixels past the destination rectangle, and GradientFill dithers into
  8-bit DIBs in a way that isn't known. A 5-5-5 BI_RGB DIB and the
  first draw into a 16-bit DIB on a 256-color desktop come out through
  the system palette there. Palette entries equally near a color can
  be picked differently, and a TransparentBlt without a source and
  with a negative source x fails with ERROR_INVALID_PARAMETER here and
  without an error there.
- gdi32 `dc.c:453`: DeleteDC of a class DC leaves it there, as on
  Windows 9x, which the test allows only through `broken()`.
- user32 `msg.c` and `win.c` compare the messages a window gets with
  what Windows 2000 and XP sent, and many of their sequences fail: the
  built-in USER32 doesn't match every message of those yet. Some of the
  differences are Windows 95's own: it has no WM_UNINITMENUPOPUP,
  WM_MENUCOMMAND or TrackMouseEvent, and keeps a BS_USERBUTTON a user
  button where XP makes it a push button.
- user32 `msg.c:9028`: a SendMessageTimeoutA that times out leaves the
  last error as it was, as Windows 98 SE does
  (`fixtures/probe-send-message-timeout`). The test wants ERROR_TIMEOUT,
  or 0 through `broken()` for Windows 9x.
- user32 `msg.c:4597`, `4626`, `4635`, `4641`, `4654` and `4659`,
  comctl32 `listview.c:1485`, and the Win16 `user/msg.c:484`, `494` and
  `500`: a child window shown, or made visible, gets WM_NCPAINT and
  WM_ERASEBKGND before its WM_WINDOWPOSCHANGED, as Windows 98 SE sends
  them (`fixtures/probe-setredraw-children`). The sequences are NT's,
  which leaves them for the child's WM_PAINT, so the list view's
  WM_NCPAINT that the test wants there came earlier.
- user32 `win.c:4252` and `4264`: the clip box of a CS_PARENTDC
  window's DC, which Wine marks `todo_wine` too.
- dsound `dsound.c:1087`: DSOUND.DLL is still loaded after the last
  object goes, as the built-in DLLs never unload.
- dsound `propset.c:215`: OLE32's class factory gives E_POINTER for a
  CreateInstance without a place to put the object, where the test
  wants DSERR_INVALIDPARAM, as DirectSound's own factory gives.
- ddraw `dsurface.c:1725`, `2199`, `3344`: tests of surfaces the
  display has no hardware for skip, as on a card of Windows 95's time:
  cube maps, DXT textures in video memory, and the R3G3B2, L8 and A8L8
  formats.
- ddraw `overlay.c:60` and `220`: there are no overlays, so the test
  skips all of it.
- ddraw `d3d.c:377`: the Voodoo3 has no hardware transform and
  lighting, and says so as 3dfx's driver did (dwMaxActiveLights of
  -1), so the light tests skip. `d3d.c:2078`: it has no cube maps.
  `d3d.c:891` fails and `d3d.c:3532` skips: there is no RGB device, the
  software rasterizer, which the Direct3D 1 tests need and the test
  expects among the devices.
- ddraw `visual.c` draws in a 32-bit mode with a 24-bit depth buffer
  and reads the pixels back as 32-bit ones. The Voodoo3's 3D engine
  draws 16-bit 565 pixels and 16-bit depth only, so the HAL draws into
  16-bit shadows of the surfaces and widens what it drew into them when
  the program can see them; a Clear writes its exact color. Its 15
  failures are checks of drawn pixels that want more than 16 bits:
  `922`, `936`, `1376`, `1388`, `1509`, `1515`, `1625`, `1631`, `1637`,
  `1757` and `1895` blend or modulate to a value 5 or 6 bits can't come
  within the test's tolerance of (0x84 where it wants 0x80 to 0x82;
  `1376` and `1388` also take the texture's 8-bit alpha as 4-bit), and
  `2911` to `2915` want colors within 1 of 0x002B7F and 0xF9E814.
  `943` wants destination alpha, which a 565 shadow doesn't have.
  `2680` skips: there are no cube maps.
- d3d8: the device does its vertex processing in software only, as
  3dfx's DirectX 8 driver for the Voodoo3 had it, so the tests that
  create a device with D3DCREATE_HARDWARE_VERTEXPROCESSING skip:
  `buffer.c:65`, `device.c:1271`, `1359` and `1869`. `device.c:1418`
  skips as there is no stencil buffer (D3DFMT_D24S8), `532` and `541`
  as there are no cube and volume textures, `1136` and `visual.c:1631`
  as there are no pixel shaders, and `volume.c:146` as there are no
  volume textures. `texture.c:116`: a cube texture in the scratch pool
  should be made without D3DPTEXTURECAPS_CUBEMAP, and none are.
- d3d8 `device.c:1612`, `1749` and `1764`: the focus is USER32's one
  for all threads, where Windows keeps one for each thread's input,
  so a window another thread activates takes it from the test's
  thread. `1629`: a full-screen device's focus window doesn't get
  WM_SETFOCUS, as DirectDraw's exclusive mode doesn't set the focus.
  The test then does not end: the thread that made the dummy window
  destroys it, USER32 activates the test's window with a message sent
  to the main thread, and that thread is waiting for the other to
  end. Its summary is missing for that reason; its checks before
  the end are in the results.
- d3d8 `visual.c`: as with ddraw's, the 3D engine draws 16-bit color.
  `888` and `896` blend to 0xBD4100 where the test wants 0xBF4000
  within 1, and `1411` to `1415` want colors within 1 of 0x002B7F and
  0xF9E814. `892` wants destination alpha, which a 565 shadow doesn't
  have. `1279`: BLENDTEXTUREALPHA with the texture factor as an
  argument comes to 0x10AE10 where the test wants 0x14AD14 within 3.
  `949` skips as there are no P8 textures, and `1262` skips the
  texture operations the card's combine units don't do.

- quartz: the built-in DirectShow lacks parts that Windows 98 SE's has,
  where these checks pass (`fixtures/probe-wine-tests-win98se`).
  `filtergraph.c:65`: the graph gives no IMediaFilter (#3976), and the
  test then faults on the NULL pointer, so its later tests don't run.
  `filtermapper.c:140`, `152`, `166`, `179` and `268`:
  IFilterMapper2::EnumMatchingFilters returns E_NOTIMPL (#3979); `334`:
  the graph gives no IFilterGraph2 (#3976). `misc.c:72`, `78` and `79`,
  and the skips at `83`, for each of the 19 pairs: quartz objects can't
  be aggregated (#3978), and in the 4 pairs whose inner object is the
  video renderer, CoCreateInstance can't make it at all (#3977).
  `videorenderer.c` and `dsoundrender.c` run no checks, and
  `avisplitter.c:466` skips, as CoCreateInstance can't make the video
  renderer, the sound renderer or the AVI splitter (#3977).

- d3dxof `d3dxof.c:251`, `254`, `277`, `283`, `324` and `329`: the
  built-in D3DXOF doesn't read files compressed with MSZIP (`tzip`
  and `bzip`), which Windows 98 SE's does
  (`fixtures/probe-wine-tests-win98se`; #3993). After `329` the test
  uses the enumerator it didn't get and faults, so its later tests
  don't run.

- avifil32 `api.c:407` and `441`: AVIStreamInfo of a PCM stream with
  no chunks gives the header's dwSampleSize, where Windows 98 SE gives
  the format's nBlockAlign (`fixtures/probe-wine-tests-win98se`,
  #4000).

- winmm `mci.c:438` skips its recording tests, as there is no wave
  input device, and `515`, `634` and `870` skip the plays of the file
  those tests would have saved.
- winmm `mmio.c:77`, `244` and `497` skip: they read `msrle.avi`, a
  file of Wine's tests built from a resource, which isn't among these
  files.
- lz32 `lzexpand_main.c:775` and version `info.c:335` skip their
  Unicode halves: LZOpenFileW and GetModuleFileNameW fail with
  ERROR_CALL_NOT_IMPLEMENTED, as on Windows 95.
- ole32 `propvariant.c:167` and `174` skip the types Windows 95's OLE32,
  that of NT 4, doesn't take in a PROPVARIANT (VT_DECIMAL, VT_I1,
  VT_INT, VT_UINT, VT_DISPATCH, VT_UNKNOWN, VT_RECORD, a VT_VARIANT
  alone, arrays and references), which the test allows for versions
  before Windows 2000.
- ole32 `compobj.c:1018`: CoGetClassObject from another thread of a
  class object registered for CLSCTX_LOCAL_SERVER gives the object
  itself, which doesn't answer for IMultiQI; Windows gives a proxy,
  and OLE32 has no proxies. `278`, `356` and `1073` skip: Internet
  Explorer's classes aren't installed, as on a Windows 95 without it
  (Windows 98 SE comes with Internet Explorer 5's).
  `1117`, `1270` and `1328` skip CoGetObjectContext,
  CoSwitchCallContext and CoGetContextToken, which came with Windows
  2000.
- oleaut32 `safearray.c:757`, `765`, `862` and `868`: the test wants
  arrays of VT_R8 and VT_DECIMAL refused when OLEAUT32 has no
  VarR8FromI1 or VarDecAdd, which it reads as an older OLEAUT32.
  Windows 98 SE's has both functions and makes such arrays: the file
  passes there with no failures (`fixtures/probe-safearray-win98`).
  The built-in one makes them too, but doesn't have the two functions
  yet (#3964).
- shell32 `shlfileop.c:336`: SHGetFileInfoA with SHGFI_SYSICONINDEX
  should give the system image list, and there is none (COMCTL32's
  image lists aren't SHELL32's), so it gives 0. `220`, `348` and
  `2247` skip SHGetFileInfoW and SHFileOperationW, `2046` and `2071`
  SHCreateDirectoryExA and SHPathPrepareForWriteA, which the built-in
  SHELL32 doesn't have, as Windows 95's didn't.
- shell32 `shelllink.c:172` and `789` skip what needs IShellLinkW,
  which Windows 9x's shell links don't have, and `854`
  SHDefExtractIconA. `shellpath.c:849` skips SHGetFolderLocation and
  `progman_dde.c:119` ReadCabinetState, which the built-in SHELL32
  doesn't have, as Windows 95's didn't.
- shell32 `shelllink.c:702`: the test links to `rundll32.exe` and
  expects the path SearchPathA finds for it. There is no RUNDLL32.EXE
  without Windows' own files, so SearchPathA finds nothing and the test
  compares the link's path with the one its check before left.
- shell32 `string.c` runs no checks: on Windows 9x it runs
  `test_StrRetToStringNA`, which is empty in Wine 1.2.3 (a FIXME).
- comctl32 tests that need a later COMCTL32 than 4.70, Windows 95's,
  skip, as the functions or messages aren't there: `dpa.c:365`
  (DPA_Merge), `558` and `677` (DPA_LoadStream and DPA_SaveStream),
  `mru.c:467` (EnumMRUListW), `subclass.c:301` (SetWindowSubclass, all
  of the file), `treeview.c:1104` (TVM_GETLINECOLOR), `header.c:1011`
  and `1017` (the filter messages), `listview.c:4330` (LVFI_SUBSTRING),
  and `listview.c:2482` and `2520`, which skip changing LVS_OWNERDATA
  on a list view before 5.80. `imagelist.c`, `header.c` and
  `listview.c` skip their version 6 tests at `v6util.h:96`, as there
  are no activation contexts.
- comctl32 `listview.c:3769` skips the notify format tests that Windows
  9x can't run, as GetModuleHandleW fails there.
- comctl32 `tooltips.c:392` and `549` skip: USER32 has no
  CreateWindowExW.
- comctl32 `status.c:110` and the widths checked at `191` to `224`, 8
  of the 9 failures at `toolbar.c:888`, and `header.c:1467`: the tests
  make a top-level window 672 or 680 pixels wide, which USER32 keeps
  within the 640x480 screen's largest tracking size, as Windows does at
  that resolution. The client area is 644 pixels wide, a header across
  it 642, and the toolbar's row of buttons wraps one button sooner.
- comctl32 `listview.c:1485`: the header in a report view gets no
  WM_NCPAINT with its WM_PAINT, as USER32's BeginPaint sends none to a
  window without a border.
- comctl32 `listview.c:1856`: three items at the default spacing don't
  fit an icon view in the test's 100x100 parent, so the list view shows
  a scroll bar, and the message sequence has a WM_WINDOWPOSCHANGING
  that Windows' doesn't.
- comctl32 `listview.c:2126` and `2137`: LVM_GETSUBITEMRECT of item -1
  gives a top of 0 where Windows gives 3. `3284`: the LVIR_LABEL
  rectangle of an item in a report view without columns ends at 0
  where Windows' ends at 96. `4120`: LVM_GETCOLUMNWIDTH of an empty
  LVS_LIST view gives 96 where Windows gives 8.
- comctl32 `status.c:191`, `198`, `204`, `209` and `219`: the height of
  a status bar with a 32-pixel Tahoma is 41 where the test wants 42.
  The height is computed as Wine computes it, from the font's metrics,
  and Wine's own comment there says Windows gives that font an odd
  internal leading.
- comctl32 `toolbar.c:888` (one), `895`, `899` and `917`: sizes that
  Wine marks `todo_wine`, as Wine's toolbar, which the built-in one
  follows, doesn't give them.
- comctl32 `toolbar.c:1037` (two) and `1066` (three): widths of buttons
  with text that still differ from the machine the results come from,
  after the System font and MS Sans Serif got Windows 98's character
  widths.
- comctl32 `trackbar.c:518` and `1000`, and `tab.c:918` and `919`:
  message sequences Wine marks `todo_wine`. In `trackbar.c` USER32
  activates a top-level window that SetWindowPos moves, and doesn't
  send WM_WINDOWPOSCHANGING before WM_NCACTIVATE when one is shown; in
  `tab.c` it sends no WM_WINDOWPOSCHANGING for a SetWindowPos that only
  makes the tooltip topmost.
- comctl32 `treeview.c:527`: editing a label, the tree view doesn't get
  EN_UPDATE and EN_CHANGE for the text the edit control is made with,
  as USER32's edit control, like Wine's, sends none for it.
- comdlg32 `filedlg.c:141` and `153` skip: there are no wide file
  dialogs. `184` skips: the dialog's view is a list box, and its shell
  view has no IShellView2. `353` skips the resizing tests, as the
  dialogs don't take OFN_ENABLESIZING, which Windows 98's do.

- dmloader `loader.c`, dmime `performance.c`, dmusic `dmusic.c`: all
  skip, as on Windows 98 SE. The first two ask for DirectX 8's
  IDirectMusicLoader8 and IDirectMusicPerformance8, which DirectX 6.1
  doesn't have; `dmusic.c` makes DirectMusic from the multithreaded
  apartment, where Windows 98 SE gives its apartment-threaded classes
  only as IUnknown (REGDB_E_IIDNOTREG for IDirectMusic).

## Adding tests

Copy a test file from the same Wine tree (`dlls/<dll>/tests/<file>.c`)
into `wine/<dll>/` once the built-in DLL has the functions it calls
directly: a call of one it lacks ends the program there. Functions it
finds with GetProcAddress may be missing, as on Windows 95; the tests
skip what needs them. Then write the results anew and read the diff of
`expected.txt`: every check that fails there is a difference from
Windows to fix or to explain.
