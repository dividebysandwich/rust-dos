# MFC42 command arguments and controls on Windows 98 SE

The helper parses sample argument vectors in its own process. It saves
and restores its CRT's argument count and vector. No command is run.
Each row reports the four integer fields at offsets 4 through 16 and
the four strings at offsets 20 through 32 of a fresh CCommandLineInfo.
The helper matches virtual slot 5 to ordinal 5220 and records the
constructor defaults. A derived parser logs the argument text, flag,
last marker and object identity for the print-to case. It does not
forward to the default method. The fields retain their defaults.

A second override forwards each argument to the stock method.
Embedding and Automation take effect immediately. Print, print-to
and DDE successively replace the command while the file name stays
set after DDE. With an ordinary file and one extra argument, the file
name is set on the first call. The action changes from FileNew to
FileOpen only on the last call.

The system ANSI MFC42.DLL reports file version 6.0.8447.0. Before
constructing the application, the helper reads the handle at offset
32 and checks for a vtable in each z-order object. It starts above
a peer for Bottom, topmost for NotTopMost and below the peer for
Top and TopMost. It varies position and size, recording relative
order and WS_EX_TOPMOST before and after each call, then checks
that SWP_NOMOVE preserves position. Ordinal 6379 has no export
named CWnd_wndTop.

The dialog checks temporary and permanent GetDlgItem wrappers, a
missing ID, button text and both radio selections. MFC and USER32
return 8 when disabling or enabling an already disabled control.
The callback at slot 35 forwards to the default DoDataExchange.
The save flag is zero at initialization and one on OK. Cancel does
not cause a second exchange.

The stock map is the data object exported at ordinal 4234. Its
parent getter and two command entries for OK and Cancel are present
before application construction. Their methods differ from the
exported handlers and the virtual slots. See the dispatch checks in
`fixtures/probe-mfc42-dialog`. A derived handler receives two
checkbox clicks, then a parent entry receives a third. The derived
entry wins when both match. A double-click notification and an
unmatched radio click leave the counts unchanged. The third dialog
intercepts a Cancel click, restores the stock map and posts Cancel.

Neither of the two ancestor maps has a code-zero command or Close
entry. The last dialog distinguishes a derived Cancel binding from
virtual OnCancel. Double-click notifications for OK and Cancel invoke
neither handler. One posted custom command and three of the five
IDs around an inclusive range reach signature-12 handlers. A marker
before each ID distinguishes hits at 120, 121 and 122 from misses at
119 and 123. The marker posted after WM_CLOSE runs before the
derived Cancel binding. The binding calls stock OnCancel to end the
modal loop. The last line before completion counts calls whose
arguments did not balance.

For a missing checkbox, a range containing no radio controls, and
EnableWindow and SetWindowText on a detached CWnd, last error stays
at the input value 6789. The helper also checks that the original
control states and caption are unchanged.

Use an x86 Visual Studio 2019 developer shell. In PowerShell set
`$root` to the checkout, `$build` to an empty build folder, `$box`
to 86Box, `$image` to the standard Windows 98 SE image and `$work` to
a new private working directory. This uses the image's ANSI MFC42.DLL.

```powershell
$src = "$root/fixtures/probe-mfc42-controls"
Push-Location $build
rust-dos-lock shared --name controls-build -- cmd.exe /c "$src/build.cmd"
Pop-Location
rust-dos-lock shared --name controls-test -- python "$root/tools/guest_probe.py" --kind windows --image $image --86box $box --put "$build/prb.exe=C:\PRB.EXE" --run 'C:\PRB.EXE' --log 'C:\PRB.TXT' --done done --work $work --out "$build/results.txt"
```
