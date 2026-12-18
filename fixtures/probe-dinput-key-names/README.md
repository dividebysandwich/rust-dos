# The names DirectInput gives the keyboard's keys

This probe was for #4514. Heavy Gear II finds the keys of its bindings
file (`CONTROL "Numpad 8"`, `"Up Arrow"`, `"Escape"`, `"RIGHT CTRL"`)
by the names IDirectInputDevice::GetObjectInfo gives them. The built-in
DINPUT named every key as GetKeyNameText does ("Num 8", "Up", "Esc"),
so the game's keypad, arrows, Escape, Ctrl, Alt and Shift did nothing
in its missions.

`dinames.c` loads `DINPUT.DLL` by name and, for DirectInput versions 3
and 5 (DirectInputCreateA), creates the system keyboard and logs:

- GetCapabilities (flags, type, axes, buttons, POVs);
- each object EnumObjects gives: its instance, type, offset and name;
- after SetDataFormat with one button for each of the 256 offsets, as
  `c_dfDIKeyboard` has, what GetObjectInfo by offset returns for each
  offset: its result and the name.

Where `DINPUT8.DLL` is there, it then makes DirectInput 8's object with
DirectInput8Create and logs the keyboard's objects from EnumObjects and
DIPROP_KEYNAME of the keys at offsets 01h, 48h and CBh. It writes
`C:\DINAMES\DINAMES.TXT` and quits.

`build.cmd` builds `DINAMES.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime.

## The runs

`tools/guest_probe.py --kind windows` ran it on Windows 98 SE
(GetVersion C0000A04) in 86Box, on the script's standard machine, with
three images: Windows 98 SE as installed, with its own DirectX 6.1
(`results-win98se-86box.txt`), the same with DirectX 8.0a installed
(`results-win98se-dx8a-86box.txt`), and with DirectX 9.0c
(`results-win98se-dx9c-86box.txt`). The first run also ran it on
rust-dos's built-in Windows 98 SE at main 5a8e4794994b
(`results-rust-dos-main.txt`):

```
rust-dos-lock shared --name guest-probe-dinames -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-dinput-key-names/dinames.exe='C:\DINAMES\DINAMES.EXE' \
    --run 'C:\DINAMES\DINAMES.EXE' --log 'C:\DINAMES\DINAMES.TXT' --done done \
    --out fixtures/probe-dinput-key-names/results-win98se-86box.txt \
    --rust-dos path/to/rust-dos.exe \
    --rust-dos-out fixtures/probe-dinput-key-names/results-rust-dos-main.txt
```

The DirectX 8.0a and 9.0c runs give their image to `--image` and leave
out `--rust-dos`. The logs have CRLF turned into LF. Nothing in them
changes between runs. `results-rust-dos-branch.txt` is the probe on a
build of #4520's branch, with `--no-86box` and `--rust-dos`.

## Results

- DirectInput 3 and 5 name the keys alike, with DirectInput's own
  names, the same in DirectX 6.1, 8.0a and 9.0c: "Escape", "Left Ctrl",
  "Left Shift", "Left Alt", "CapsLock", "NumLock", "ScrollLock",
  "Numpad 0" to "Numpad 9", "Numpad .", "Numpad *", "Numpad -",
  "Numpad +", "Numpad /", "Numpad Enter", "Up Arrow", "Left Arrow",
  "PgUp", "PgDn", "SysRq", "Left Win", "AppMenu" and so on. Keys that
  type a character are named after it on the US keyboard ("Q", "[").
- DirectInput 8 names them as GetKeyNameText does ("Esc", "Ctrl",
  "Num 8", "Up", "Ins", "Left Windows"), and DIPROP_KEYNAME gives the
  same names. DIK 45h (NumLock) is "Num Lock" and C5h (Pause) "Pause",
  so the name is that of the key's own scan code. SysRq and the
  multimedia keys have DirectInput's names there too, and the Windows
  keys and the Application key names of DirectInput 8's own ("Left
  Windows", "Right Windows", "Application").
- DirectX 6.1's keyboard has 110 keys (GetCapabilities' dwButtons and
  EnumObjects alike): the 101-key keyboard's, DIK 56h ("OEM Key 102"),
  73h and 7Eh (the Brazilian keyboard's two) and DEh, DFh, E3h (Power,
  Sleep, Wake). DirectX 8.0a and 9.0c add 18 multimedia keys, 128 in
  all. DirectInput 8 of DirectX 9.0c enumerates 126, without 73h and
  7Eh; that of 8.0a enumerates 128.
- The built-in DINPUT at main gave 104 keys, and GetKeyNameText's
  names for every version. On #4520's branch its log matches DirectX
  9.0c's in every enumerated key, every GetObjectInfo by offset, the
  capabilities and DIPROP_KEYNAME.
