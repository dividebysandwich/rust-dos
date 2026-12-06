# Small screens: the settings window at handheld sizes

`check.py` checks that the settings window stays readable on the
screens of handheld devices (#3034). Our own probe (VESA.COM, whose
bytes are in the script) sets the VESA mode 105h (1024x768 in 256
colours). The debug server's virtual gamepad holds Select and Start to
open the settings window. The script then sizes the emulator's window to
640x480, 720x720 and 1280x720 and saves the picture at each size.

    python fixtures/small-screens/check.py --exe RUST-DOS --work WORK

`--set ui_scale=2` (repeatable, any `[emulator]` line) runs it with a
setting. It runs on Windows only, since it sizes the window through
Win32. The run isn't deterministic, so compare the pictures by eye.
With `ui_scale=auto` and the desktop at 100% scaling, the panel is
drawn twice its size at 640x480 and 720x720, so it fills the 1024x768
picture, and at its own size at 1280x720. At 150% scaling, 1280x720
draws it twice its size too.
