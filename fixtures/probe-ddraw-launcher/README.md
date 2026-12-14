# A launcher and a hidden game window on Windows 98 SE

The launcher in `focus.c` waits for a new process. It either destroys its
foreground window before starting the process, as Bob the Builder does,
or leaves it up. The new process creates a hidden top-level window and
tries one of three ways to activate it. The two SetActiveWindow cases
differ only in WS_EX_TOPMOST, which the plain case omits.

In `results-win98se-86box.txt`, from Windows 98 SE with DirectX 8.0a in
86Box, SetActiveWindow and SetFocus both give the hidden window the
foreground, activation and focus. So does IDirectDraw7's exclusive
fullscreen SetCooperativeLevel, before SetDisplayMode shows the window.
This holds with and without the launcher's window. On rust-dos 1ad5abebc
the window gets activation and focus but never the foreground. This
matters when a game acquires the foreground mouse before showing the
window. The separate question of visibility after SetDisplayMode is
outside this USER32 comparison.

The three handle columns compare each result with the window of the
logging process. Only DirectDraw calls have an HRESULT. Other lines use
zero in that field.

Build from this directory in an x86 Visual Studio 2022 tools prompt:

```bat
cl /O1 /GS- /Zl focus.c /link /nodefaultlib /entry:start /subsystem:windows kernel32.lib user32.lib ddraw.lib dxguid.lib
python ../probe-kernel32-win98/subsys.py focus.exe
```

Run with `tools/guest_probe.py` as in `docs/guest-probes.md`. Put and
run the executable at `C:\PRB\FOCUS.EXE`, read `C:\PRB\FOCUS.TXT` and
wait for `done`. Use a fresh guest copy with no earlier log.
