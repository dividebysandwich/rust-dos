# WINMM's joystick calls with no joystick

Jane's F/A-18 Simulator sets its joystick up only when joyGetPos finds
one: it asks for each of joyGetNumDevs' ids and takes the first that
gives JOYERR_NOERROR. Without one, the state it keeps for the joystick
stays zero, and the game takes that for the hat pushed forward
(`janes-fa18-hat-without-joystick` in `src/game_fixes.rs`, #3672). This
probe asks what Windows 98 SE gives a program on a PC with no joystick.

`joynone.c` calls joyGetNumDevs, then for each id up to the count, and
one past it, joyGetDevCapsA, joyGetPos and joyGetPosEx with
JOY_RETURNALL, and logs their results and the JOYINFOEX that
joyGetPosEx was given, which it fills with 5Ah first (with dwSize and
dwFlags set). Then it calls joyGetThreshold, joySetThreshold,
joySetCapture and joyReleaseCapture for each id. The log is
`C:\PRB\JOYNONE.TXT`. `joyn16.c` asks MMSYSTEM the same of the first
four calls that a 16-bit program has, and writes `C:\PRB\JOYN16.TXT`.

`build.cmd` builds `JOYNONE.EXE` with Visual Studio 2019's compiler in
an x86 developer command prompt, without the C runtime, and sets its
subsystem version to 4.0 with `../probe-kernel32-win98/subsys.py`. The
build that ran had the XXH3-128 c5c886d01db0f6bea7203c30d70ece94.
OpenWatcom builds `JOYN16.EXE` with the command in its source.

## The runs

Windows 98 SE in 86Box on the standard machine, which has no joystick
(86Box's default), with `tools/guest_probe.py`:

```
python tools/guest_probe.py --kind windows --image w98se.img \
    --put joynone.exe='C:\PRB\JOYNONE.EXE' --run 'C:\PRB\JOYNONE.EXE' \
    --log 'C:\PRB\JOYNONE.TXT' --done done --settle 40 --timeout 400
```

`results-win98se-86box.txt`: joyGetNumDevs gives 16, and every id
from 0 to 15 gives JOYERR_PARMS (165) for joyGetDevCaps, joyGetPos and
joyGetPosEx. Id 16 gives MMSYSERR_NODRIVER (6) for joyGetDevCaps and
JOYERR_PARMS for the others. joyGetPosEx leaves the JOYINFOEX as it
was but for dwReserved1, where it writes A5h. The threshold calls and
joyReleaseCapture succeed for ids 0 to 15, joySetCapture gives
JOYERR_PARMS, and all four give MMSYSERR_INVALPARAM (11) for id 16.

`results-win98se-86box-win16.txt`: the 16-bit calls give the same,
but joyGetPos for id 16 gives MMSYSERR_NODRIVER.

The built-in Windows answers so with `joysticktype=auto` and no
controller. Another type is a joystick that is set up, plugged in or
not; what Windows 98 gives for one that is set up and not plugged in
wasn't measured, nor whether joySetThreshold's value is kept for an id
that has no joystick.

adidas Power Soccer asks joyGetDevCaps for joystick 1 when it starts, and
gives player 1 the joystick's buttons as the keys to play with if that
succeeds.

On a real PC without a joystick, F/A-18's setup finds none, as it does
on rust-dos. It tests joyGetPos only for JOYERR_NOERROR, and calls
joyGetDevCaps only for the joystick that joyGetPos found.
