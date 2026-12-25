# Infestation display selector

The English CD installation includes SelDisp.exe 1.0.0.1. No patch was
applied. These scenes exercise the display selector alone. They start
with an empty directory for C: containing just the indicated files.
Use copies you have, starting with the installed executable under
`Program Files/Infestation`. No CD, registry or setup program is needed.

- `display` has only the selector. It needs the built-in MFC42 fallback.
  On main before that change the shell reports the missing DLL and the
  selector exits with code 1.
- `missing` observes that failure on main without sending input. Use
  the same single-file drive as for `display`. Check the emulator log
  for the missing MFC42 message and code 1.
- `local` adds the ANSI MFC42.DLL version 6.00.8447.0 beside the program.
- `system` adds that DLL in `WINDOWS/SYSTEM` instead.

Set `$drive` to the prepared folder, `$scene` to one of the names above,
`$exe` to the emulator and `$runs` to an existing work folder. Use a new
run name each time. From the repository root in PowerShell, run

```powershell
rust-dos-lock shared --name display -- python fixtures/run.py "fixtures/infestation/$scene.plan.json" --setup voodoo3 --arg "portable=$drive" --exe $exe --work $runs --name $scene --no-state-cache
```

All three interactive plans use the same clicks on the built-in Windows
98 SE desktop at 800 by 600, Voodoo3, 30000 cycles. They wait for the
centered dialog, select the primary display and wait for the highlighted
row before confirming. The selector should close with code 0 and save
the current display to the registry in the overlay. At both dialog
stops, check MFC42's `builtin` flag in the saved `/api/win32` answers.
It should be true only in `display`.

All three placements should match these frame hashes measured with
`fixtures/compare.py --table`. The two open frames use the explicit
small icon measured in `fixtures/probe-caption-icon`. Only the icon
changed from the earlier scene.

| Stop (ms) | Picture |
|---|---|
| opened+300 | `9d91d54e498c46aab8d7ef1324ad59c1` |
| chosen+300 | `526d77356fa3eb5f254c8a3e1aa7fb70` |
| chosen+1300 | `5bcb34faf009e0f4d84ea9d15103d925` |
