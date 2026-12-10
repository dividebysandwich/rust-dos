# What a DirectInput device reads as once its window loses the foreground

This probe is for Formula 1 (Psygnosis, 1997), whose screen stayed
black after its title screen on the built-in Windows. After its intro
film, the film's window was the foreground one for a moment, so the
keyboard the game had acquired non-exclusively in the foreground lost
its acquisition. The game reacquires its keyboard only when
GetDeviceState returns DIERR_INPUTLOST (8007001E); the built-in
DirectInput returned DIERR_NOTACQUIRED (8007000C), and only once
DIERR_INPUTLOST for an exclusive device.

`dilost.c` makes two popup windows of one thread and DirectInput 5's
object. For a mouse and a keyboard, non-exclusive and exclusive in the
foreground, it makes a device with a buffer of 16 events, makes its
own window the foreground one, acquires the device, and makes the
other window the foreground one. Then it logs what GetDeviceState
returns twice, what GetDeviceData returns, what Acquire returns (in
the last round, Unacquire), and GetDeviceState after it; then, with
its own window the foreground one again, GetDeviceState, Acquire and
GetDeviceState. It writes `C:\DILOST.TXT` and quits.

`DILOST.EXE` was built with Open Watcom 2.0 beta (the build of
2026-10-01). With the compiler's folder in `WATCOM`, `build.sh` builds
it in the current folder.

## The run

`tools/guest_probe.py --kind windows` ran it on Windows 98 SE
(GetVersion C0000A04, DirectX 6.1) in 86Box, on the script's standard
machine. Its log is `results-win98se-86box.txt`, with CRLF turned into
LF.

Two of the first round's foreground lines say "another": the first
one, as Windows had not yet given the program the foreground when it
started, and the one after Acquire, where the foreground went to
neither of the program's windows. The device read as lost there too.
The last round but one makes the first round again, and in it the
other window takes the foreground.

## Results

- A device acquired in the foreground, exclusive or not, mouse or
  keyboard, loses its acquisition when another window of the same
  thread becomes the foreground one. GetDeviceState and GetDeviceData
  then return DIERR_INPUTLOST, every time they are called.
- An Acquire while the other window is in front fails with
  DIERR_OTHERAPPHASPRIO (80070005), and an Unacquire returns
  DI_NOEFFECT (1). After either, reads return DIERR_NOTACQUIRED, also
  once the device's window is the foreground one again, until an
  Acquire succeeds.
- SetCooperativeLevel with DISCL_EXCLUSIVE | DISCL_FOREGROUND fails for
  the keyboard with DIERR_UNSUPPORTED (80004001). The device then keeps
  its default level and is read in the background: its reads succeed
  while the other window is in front, and Acquire returns DI_NOEFFECT.
