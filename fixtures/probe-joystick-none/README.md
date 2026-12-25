# WINMM's joystick calls with no joystick

Jane's F/A-18 Simulator sets its joystick up only when joyGetPos finds
one: it asks for each of joyGetNumDevs' ids and takes the first that
gives JOYERR_NOERROR. Without one, the state it keeps for the joystick
stays zero, and the game takes that for the hat pushed forward
(`janes-fa18-hat-without-joystick` in `src/game_fixes.rs`, #3672). This
probe asks what Windows 98 SE gives a program on a PC with no joystick.

`joynone.c` calls joyGetNumDevs, and then for the ids 0 to 17, FFFFh and
-1 joyGetDevCapsA, joyGetPos and joyGetPosEx with JOY_RETURNALL. It fills
what they get with 5Ah first and logs what they left there. It calls
joyGetPosEx with other sizes and flags, and for the same ids
joyGetThreshold, joySetThreshold, joyGetThreshold again, joySetCapture and
joyReleaseCapture. Last come null pointers and a window that isn't there.
The log is `C:\PRB\JOYNONE.TXT`. `joyn16.c` asks MMSYSTEM the same of the
calls that a 16-bit program has, and writes `C:\PRB\JOYN16.TXT`.
MMSYSTEM's joySetCalibration isn't in it: the SDK doesn't have the
function, and rust-dos always gives JOYERR_UNPLUGGED for it.

`build.cmd` builds `JOYNONE.EXE` with Visual Studio 2019's compiler in
an x86 developer command prompt, without the C runtime, and sets its
subsystem version to 4.0 with `../probe-kernel32-win98/subsys.py`. The
build that ran had the XXH3-128 593aefd29c3990f0c954e9e6bc9c5c18.
OpenWatcom builds `JOYN16.EXE` with the command in its source, here with
d2964d4fb3fcec4e8d7931166a519757.

## The runs

Windows 98 SE in 86Box on the standard machine, which has no joystick
(86Box's default), with `tools/guest_probe.py`:

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put joynone.exe='C:\PRB\JOYNONE.EXE' --run 'C:\PRB\JOYNONE.EXE' \
    --log 'C:\PRB\JOYNONE.TXT' --done done --settle 40 --timeout 400
python tools/guest_probe.py --kind windows --image w98se.img \
    --put joyn16.exe='C:\PRB\ZEBRA.EXE' --run 'C:\PRB\ZEBRA.EXE' \
    --log 'C:\PRB\JOYN16.TXT' --done done --settle 40 --timeout 400
```

`results-win98se-86box.txt`: joyGetNumDevs gives 16.

- The ids 0 to 15 give JOYERR_PARMS (165) for joyGetDevCaps, joyGetPos,
  joyGetPosEx and joySetCapture. The threshold calls and joyReleaseCapture
  succeed, and each id keeps the threshold it was given.
- The ids past them give MMSYSERR_NODRIVER (6) for joyGetDevCaps,
  JOYERR_PARMS for joyGetPos and joyGetPosEx, and MMSYSERR_INVALPARAM (11)
  for the others. joyGetThreshold clears the upper half of the UINT there.
- -1 and FFFFh give the driver's own caps.
- A failed call leaves JOYCAPS and JOYINFO as they were, and JOYINFOEX but
  for dwReserved1, where joyGetPosEx writes A5h, whatever the flags are.
- A null pointer, a window that isn't there and a JOYINFOEX with another
  size than 52 give 11 for every id. joyGetDevCaps with the size 0
  succeeds.

`results-win98se-86box-win16.txt`: the 16-bit calls give the same but for
this:

- joyGetPos gives 6 for the ids past 15.
- joyGetThreshold leaves the UINT alone where it fails.
- For the ids 0 to 15 joyGetPos fails and still writes the 8 bytes of
  JOYINFO, with what happened to be in memory: every other pair of letters
  of the program's path. The program ran as ZEBRA.EXE here, and as
  JOYN16.EXE its other letters were there.
- JOYCAPS has the 54 bytes of Windows 3.1.

The driver's caps have chance values where a joystick's range and buttons
go.

## What rust-dos does

It answers so with `joysticktype=auto` and no controller since the first
program started it, with these differences:

- A failed 16-bit joyGetPos leaves JOYINFO as it was.
- The driver's caps have a standard joystick's range and buttons.
- It keeps a threshold only for the ids 0 and 1.

What Windows does where a joystick is set up wasn't measured, plugged in or
not. There the calls answer as before this probe: joyGetNumDevs gives 2,
other ids give JOYERR_PARMS, and a joystick that isn't plugged in gives
JOYERR_UNPLUGGED for its place. A controller unplugged while Windows runs
is one of those, and so is any other `joysticktype`.
