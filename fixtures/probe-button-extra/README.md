# USER32 "Button" extra bytes at offset 0 on Windows 98 SE

This probe was written for #4393, Chessmaster 8000 (`Chessmaster.exe` /
`CustomGUI.dll`), which subclasses standard `"Button"` controls, intercepts
`BM_SETCHECK` and `BM_SETSTATE`, and reads/writes the button state word
directly via `GetWindowWord(hwnd, 0)` / `SetWindowWord(hwnd, 0, ...)` without
forwarding those messages to `ButtonWndProc`.

`btnextra.c` creates a `BS_CHECKBOX` and a `BS_PUSHBUTTON` child under a parent
window on Windows 98 SE and logs `GCL_CBWNDEXTRA`, `GetWindowWord(hwnd, 0)`,
`GetWindowLongA(hwnd, 0)`, `BM_GETCHECK`, `BM_GETSTATE`, and parent
`WM_COMMAND` counts across `BM_SETCHECK`, `SetWindowWord`, `BM_SETSTATE`,
`WM_SETFOCUS`/`WM_KILLFOCUS`, `WM_LBUTTONDOWN`/`WM_LBUTTONUP` (including with
bit `0x0080` pre-set), and a `CustomGUI.dll`-style subclass that intercepts
`BM_SETSTATE`.

`build.cmd` builds `btnextra.exe` with MSVC x86 without the C runtime and
patches its subsystem version to 4.0.

## The run

Windows 98 SE (`GetVersion = C0000A04`) ran in 86Box 6.0 on the standard
`tools/guest_probe.py` machine (`ax6bc`, Pentium II 350 MHz, 128 MB). The log
is `results-win98se-86box.txt` (CRLF normalized to LF).

```
rust-dos-lock shared --name guest-probe-btnextra -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-button-extra/btnextra.exe='C:\BTNEXTRA\BTNEXTRA.EXE' \
    --run 'C:\BTNEXTRA\BTNEXTRA.EXE' --log 'C:\BTNEXTRA\BTNEXTRA.TXT' --done done \
    --out fixtures/probe-button-extra/results-win98se-86box.txt
```

## Results

- `GCL_CBWNDEXTRA` for `"Button"` is `8`.
- `BM_SETCHECK(1)` sets `GetWindowWord(hwnd, 0)` to `0x0001`; `BM_SETCHECK(2)` on `BS_3STATE` sets `0x0002` (`BST_INDETERMINATE`); `SetWindowWord(hwnd, 0, 0)` and `SetWindowWord(hwnd, 0, 1)` are immediately reflected by `BM_GETCHECK` (`0` and `1`) and `BM_GETSTATE`.
- `SetWindowWord(hwnd, 0, 0x0085)` makes `BM_GETCHECK` return `1` (`0x85 & 3`) and `BM_GETSTATE` return the raw 16-bit word `0x0085` (unmasked). `SetWindowLongA(hwnd, 0, 0x12340005)` leaves `GetWindowWord(hwnd, 0)` and `BM_GETSTATE` at `0x0005` (16-bit state word).
- `BM_SETSTATE(1)` sets bit `0x0004` (`BST_PUSHED`) in offset 0; `BM_SETSTATE(0)` clears it.
- `WM_SETFOCUS` sets bit `0x0008` (`BST_FOCUS`) in offset 0; `WM_KILLFOCUS` clears it.
- `WM_KEYDOWN(VK_SPACE)` sets `0x0020` (`CAPTURED`) alongside `0x0004` (`0x0024`), and `WM_KEYUP(VK_SPACE)` clears both and fires `WM_COMMAND`.
- `WM_LBUTTONDOWN` sets `0x0060` (`0x0020 | 0x0040`, capture + mouse) in offset 0 before sending `BM_SETSTATE(1)`; `WM_LBUTTONUP` sends `BM_SETSTATE(0)` while `0x0060` is still set (`sub_seen: up_w0=0064`), then clears `0x0060`, preserves unrelated bits such as `0x0080` (`push_0080_up: w0=0080`), and sends `WM_COMMAND` (`BN_CLICKED`) to the parent.
- `ReleaseCapture()` while pressed with `0x0080` set (`push_cap_down: w0=00E4`) clears `0x0060` and `0x0004` while preserving `0x0080` (`push_cap_lost: w0=0080`).
- When a subclass intercepts `BM_SETSTATE` and updates bit `0x0004` via `GetWindowWord`/`SetWindowWord(hwnd, 0)` without calling `ButtonWndProc`, `WM_LBUTTONUP` sees `0x0004` in offset 0, sends `BM_SETSTATE(0)`, clears offset 0 back to `0x0000`, and fires `WM_COMMAND` (`cmds=1`).
