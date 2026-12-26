# The hot key control on Windows 98 SE

This probe was for #3768. Command & Conquer: Tiberian Sun's Keyboard
options dialog has a hot key control (msctls_hotkey32) for a command's
new shortcut, and its Assign button reads it with HKM_GETHOTKEY. The
built-in COMCTL32 had the class only as a placeholder that drew its
background. The probe asks Windows 98 SE's COMCTL32 what the control
does with keys and its messages, what it tells its parent and what it
draws.

`hkprb.c` makes a top-level window of its own class, whose window
procedure logs every WM_COMMAND, WM_NOTIFY, WM_CTLCOLOR* and
WM_PARENTNOTIFY that comes from the control, and in it a button and a
hot key control (WS_CHILD | WS_VISIBLE | WS_TABSTOP, id 101, 200 by 24,
made with the window name "text"). It logs:

- the control's styles, its class's style, extra bytes, background and
  cursor, its window and client sizes, its window text before and after
  WM_SETTEXT, WM_GETFONT, WM_GETDLGCODE and an unknown WM_USER message;
- focus by SetFocus and by WM_LBUTTONDOWN;
- WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_CHAR and
  WM_SYSCHAR sent to the control, with what each returned and the hot
  key after it: letters, the modifiers, extended and other keys, Enter,
  Tab, Space, Delete, Esc and Backspace;
- a key sent while SetKeyboardState holds Ctrl down and no Ctrl message
  was sent, which tells whether the modifiers come from the key state
  or from the modifier keys' messages;
- HKM_SETHOTKEY with several words, and HKM_SETRULES with several rules
  and the keys after them;
- the same keys while the control is disabled, and HKM_SETHOTKEY then;
- WM_SETFONT with a bold Arial, DEFAULT_GUI_FONT and 0;
- HKM_SETHOTKEY on a control without the focus;
- keys typed with keybd_event, read back through the message loop;
- GetKeyNameTextA for scan codes 1 to 58h, with and without the
  extended bit (bit 24).

What the control draws is read back from the screen (GetDC and BitBlt)
and compared with text the probe draws itself, at offsets 0 to 3, in the
control's font and the colours found: the log names the text that
matches and where, and logs the colours by the system colour they are.
The capture is taken twice, with the caret and with it hidden, and the
pixels that differ give the caret's place and size.

`build.cmd` builds `HKPRB.EXE` with Visual Studio 2019's compiler (14.29)
in an x86 developer command prompt, without the C runtime.

## The run

`tools/guest_probe.py` ran it on the standard Windows 98 SE machine of
[guest-probes.md](../../docs/guest-probes.md) (86Box 6.0), and on a
rust-dos build of the pull request's branch with its built-in Windows
98 SE:

```
rust-dos-lock shared --name guest-probe-hkprb -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-hotkey-control/hkprb.exe='C:\HKPRB\HKPRB.EXE' \
    --run 'C:\HKPRB\HKPRB.EXE' --log 'C:\HKPRB\HKPRB.TXT' --done done \
    --out fixtures/probe-hotkey-control/results-win98se-86box.txt \
    --rust-dos path/to/rust-dos.exe \
    --rust-dos-out fixtures/probe-hotkey-control/results-rust-dos-branch.txt
```

`results-win98se-86box.txt` is Windows 98 SE's log and
`results-rust-dos-branch.txt` the branch's. The return value of
WM_SETFONT changes from run to run on Windows 98 SE: the control
returns no value of its own there. In the first lines of the "Focus"
part the probe's window wasn't the foreground window yet (Windows had
just started), so SetFocus didn't give the control the focus; the
click that follows did.

## Results

- **The class.** CS_GLOBALCLASS only, 24 extra bytes, no background and
  no cursor. The control gets WS_EX_CLIENTEDGE, so its client area is
  196 by 20. It doesn't keep the window name it was made with (its text
  is empty), but WM_SETTEXT sets one. It starts with SYSTEM_FONT.
  WM_GETDLGCODE gives 81h (DLGC_WANTCHARS | DLGC_WANTARROWS), whatever
  the message.
- **The modifiers come from the key state.** A key going down makes the
  hot key its virtual key code with the HOTKEYF_ flags of the Shift,
  Ctrl and Alt keys that GetKeyState says are down: with SetKeyboardState
  holding Ctrl, J gave 024Ah, while WM_KEYDOWN of VK_CONTROL sent with
  no Ctrl down cleared the hot key to 0. Shift, Ctrl or Alt going down
  makes the hot key the modifiers held, with no key (0200h for Ctrl).
  VK_LCONTROL is an ordinary key (00A2h).
- **A key going up changes nothing**, modifiers included: Ctrl + Shift +
  K stays when Shift and Ctrl go up.
- **An extended key** (bit 24 of the message) gets HOTKEYF_EXT: Insert
  is 082Dh, the keypad's 0 with Num Lock off 002Dh.
- **Enter, Tab, Space, Delete, Esc and Backspace clear the hot key** to
  0, with Shift held too, and the focus stays.
- **WM_CHAR and WM_SYSCHAR do nothing.**
- **The rules.** After HKM_SETRULES(HKCOMB_NONE | HKCOMB_S, HOTKEYF_CONTROL
  | HOTKEYF_ALT), K alone and Shift + K became 064Bh, and Shift alone
  0600h. HKM_SETRULES and HKM_SETHOTKEY return 0. HKM_SETHOTKEY keeps
  the word as given, rules or not, FF4Bh included.
- **EN_CHANGE.** Whenever a key changes the hot key, the parent gets
  WM_COMMAND with EN_CHANGE (300h) and the control's id in wParam and
  its handle in lParam. A key that leaves it as it was sends nothing,
  and HKM_SETHOTKEY sends nothing. No WM_NOTIFY, WM_CTLCOLOR* or
  WM_PARENTNOTIFY comes from the control.
- **Disabled,** it still takes the key messages it is sent, and notifies.
  It doesn't take the focus from a click.
- **Drawing.** The name is drawn at 1,1 in the control's font, in
  COLOR_WINDOWTEXT on COLOR_WINDOW, or COLOR_GRAYTEXT on COLOR_BTNFACE
  when disabled: the modifiers in the order Ctrl, Shift, Alt, each
  followed by " + ", then the key's name, as GetKeyNameTextA names the
  scan code MapVirtualKey gives, with bit 24 from HOTKEYF_EXT ("Ins" for
  082Dh, "Num 0" for 002Dh). "None" when the hot key is 0, and "Ctrl +
  Shift + " for 0300h. HKM_SETHOTKEY repaints it, with or without the
  focus, enabled or not. With WM_SETFONT 0 it draws in the DC's font,
  the system font.
- **The caret** is a line one pixel wide, as tall as the font (16 for
  the system font, 13 for DEFAULT_GUI_FONT), at the end of the text
  drawn, at y 1.
- **GetKeyNameTextA** with the extended bit names only the keys of the
  extended layout ("Ins", "Del", "Home", "Right Ctrl", "Num Enter",
  "Num /", "Num Lock" and the others) and the keys that type a
  character, and gives Esc's scan code with it as "Print Screen". 45h
  without it is "Pause".

The built-in Windows on main has only the placeholder: HKM_GETHOTKEY
gives 0, keys do nothing, nothing is drawn but the background, and
GetKeyNameTextA gives "Insert", "Delete" and "Num Lock" where Windows 98
SE gives "Ins", "Del" and "Pause", and names extended keys that have no
name there.

## The branch against Windows 98 SE

The branch's log gives every hot key, return value, notification, key
name, text and caret place that Windows 98 SE's gives, but for these:

- The number of text pixels differs by a few in most "look" lines: the
  built-in system fonts' glyphs differ a little from Windows 98's. The
  text found is the same, at the same place, and as wide.
- At the start the probe's window is the foreground window on rust-dos,
  so the first SetFocus gives the control the focus there.
- A "caret drawn" line is there in one log and not the other where the
  caret's blink was off as the screen was read.
- GetCaretPos after the caret was destroyed gives 0,0 on rust-dos and
  the last place on Windows 98 SE: USER32's caret, outside the control.
- WM_SETFONT returns 0 on rust-dos, and a value that changes from run to
  run on Windows 98 SE.
- With the bold Arial, rust-dos's text matches its own TextOutA, where
  Windows 98 SE's differed from its own in 2 pixels.
