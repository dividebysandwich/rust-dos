# EXPLORER.EXE started by a program, Windows 98 SE

This probe is for Business Tycoon (2000), whose Wise setup ends by
starting Explorer on the Start menu folder it made: ShellExecuteExA
with SEE_MASK_NOCLOSEPROCESS, the file `EXPLORER.EXE` and the folder as
its parameters. On rust-dos the built-in Windows had no
`C:\WINDOWS\EXPLORER.EXE`, the call failed, and the setup ended on
"Could not execute the external program EXPLORER.EXE" (#4072). The
probe asks Windows 98 SE what a program gets from the same calls.

`explorer.c` logs to `C:\EXPLORPR\EXPLORPR.TXT` the attributes of
`C:\WINDOWS\EXPLORER.EXE`, then starts Explorer four times:
ShellExecuteExA as the setup does, on a folder that is there and on one
that isn't, and CreateProcessA with `EXPLORER.EXE C:\WINDOWS` and with
`C:\WINDOWS\EXPLORER.EXE` alone. For each it logs the call's result,
GetLastError, `hInstApp` and whether a process handle came back, then
waits up to 20 seconds for the process, logs whether it ended and its
exit code, and after 3 seconds logs the folder windows that are open
(classes `CabinetWClass` and `ExploreWClass`) and closes them.

`build.cmd` builds `EXPLORPR.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime.

## The run

Windows 98 SE ran in 86Box 6.0 on the standard machine of
[guest-probes.md](../../docs/guest-probes.md), from a copy of an
installed disk image, with Explorer as its shell. The program ran from
the `run=` line of `WIN.INI`. Its log is `results-win98se-86box.txt`,
and that of rust-dos main d9a4b5337 on the same files is
`results-rust-dos.txt`.

```
rust-dos-lock shared --name guest-probe-explorer -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-explorer-exe/explorpr.exe='C:\EXPLORPR\EXPLORPR.EXE' \
    --run 'C:\EXPLORPR\EXPLORPR.EXE' --log 'C:\EXPLORPR\EXPLORPR.TXT' --done done \
    --out fixtures/probe-explorer-exe/results-win98se-86box.txt \
    --rust-dos path/to/rust-dos.exe \
    --rust-dos-out fixtures/probe-explorer-exe/results-rust-dos.txt
```

## What it shows

On Windows 98 SE `C:\WINDOWS\EXPLORER.EXE` is there (attributes 20h,
archive). Each of the four starts succeeds and gives a process, which
ends within the wait with exit code 1, and a folder window opens: the
shell's Explorer shows it, and the process the program started only
hands the request over. For a folder that isn't there, Explorer opens
C:\ and no error comes back to the program.

On rust-dos main the file isn't there, ShellExecuteExA fails with error
2 (`hInstApp` 2, SE_ERR_FNF), and CreateProcessA fails with error 2.

The built-in Windows has no Explorer process that could keep a folder
window open once the Explorer a program started has ended: it destroys a
program's windows when the program ends. A folder that ShellExecute
opens gets no window there (`open_folder` in
`src/win32/shell32/exec.rs`), and the group windows that Program
Manager's DDE commands open (`src/win32/user32/ddeml.rs`) belong to the
program that sends them. So its EXPLORER.EXE is a program that ends with
exit code 1, which is what the calling program sees on Windows 98 SE,
and opens no folder window.
