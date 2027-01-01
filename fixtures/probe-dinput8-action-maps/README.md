# DirectInput 8's action maps on Windows 98 SE

This probe is for #3399 and a part of #378. Need for Speed Underground 2
reads its keyboard through an action map: it lists its actions with the key
of each, and DirectInput gives back what happened to the actions. The
built-in DINPUT8 at main answers `EnumDevicesBySemantics`,
`BuildActionMap` and `SetActionMap` with DIERR_UNSUPPORTED, so the game
gets no keys.

`actmap.c` writes `C:\PRB\PRB.TXT`, ending with `done`:

| Lines | What they ask |
| --- | --- |
| 1 | `EnumDevicesBySemantics`: the devices, the flags the callback gets, wrong arguments |
| 2 | `BuildActionMap`: each action's device, object and how it came there, flags, wrong formats |
| 3 | `SetActionMap`, then the buffer, the user's name, `DIPROP_APPDATA`, and the data and state while keys are pressed |
| 4 | The devices that the enumeration gives, mapped in the callback |
| 5 | Whose a device is afterwards, maps that are kept for a user, absolute axes, genres |
| 6 | `DIA_APPNOMAP` set after the enumeration, as Need for Speed Underground 2 sets it |
| 7 | Each of an action's flags with each of `BuildActionMap`'s |
| 8 | Voice semantics, and `DIPROP_APPDATA` of a device without a data format |
| 9 | The format's time stamp, whose name a device has, a user's name in capitals, an action on the other device |
| 10 | When `SetActionMap` keeps a map that nobody changed, for whom the enumeration then knows it, and whose a device is once the object that was mapped is gone |

DirectInput on Windows 98 doesn't see the keys of `keybd_event`. The probe
has the 8042 keyboard controller send the scan codes (commands D2h and
D3h), which raises the keyboard's own interrupt.

`build.cmd` builds `actmap.exe` with Open Watcom 2.

## The machine

Windows 98 SE with DirectX 9.0c in 86Box 6.0, run with

```sh
python tools/guest_probe.py --kind windows --image <98 SE with DirectX 9.0c> \
    --put fixtures/probe-dinput8-action-maps/actmap.exe='C:\PRB\ACTMAP.EXE' \
    --run 'C:\PRB\ACTMAP.EXE' --log 'C:\PRB\PRB.TXT' --done done \
    --out results-win98se-86box.txt
```

It has a keyboard, a mouse and no joystick. The mouse is a serial one, so
the packets that the probe has the 8042 send for a mouse don't arrive, and
the log has no mouse data. What is in the saved files, which the log has
at the end of section 5, is left out of the results.

## What it shows

- The enumeration calls the callback for the keyboard, then for the mouse,
  also for a device that none of the actions is on. The flags have
  `DIEDBS_MAPPEDPRI1` (1) where one is, and `DIEDBS_NEWDEVICE` (20h), or
  `DIEDBS_RECENTDEVICE` (10h) once this map was kept for the user on the
  device. The device is a new one that goes after the callback unless the
  program keeps it. `DIEDBSFL_THISUSER` gives the user's devices,
  `DIEDBSFL_AVAILABLEDEVICES` those that are nobody's.
- `BuildActionMap` writes the device's GUID, the object's dwType and
  `DIAH_DEFAULT` (20h) into the actions that are on the device, and a zero
  GUID and 0 into the others, whose object it leaves. It gives
  DI_NOEFFECT where none is. A key that the keyboard lacks, the mouse's
  wheel here, absolute mouse axes and a genre's semantics stay unmapped.
- `DIDBAM_INITIALIZE` and `DIDBAM_HWDEFAULTS` set every action's flags to
  0, `DIA_APPNOMAP` and `DIA_APPMAPPED` included, and map them all. The
  game sets `DIA_APPNOMAP` on the action of the Up arrow before such a
  call, and so gets the key all the same. Without them, a
  `DIA_APPMAPPED` action keeps its object with `DIAH_APPREQUESTED` (2).
- Every semantic that starts with 83h (voice) is taken, and is on no
  object of the keyboard or the mouse.
- `DIPROP_APPDATA` can't be read or set without a data format
  (DIERR_NOTINITIALIZED by id, DIERR_NOTFOUND by offset), nor of an object
  that the format doesn't have (DIERR_NOTFOUND).
- `DIPROP_USERNAME` of any object of a device names the user that the
  device was given to. `DIEDBSFL_THISUSER` tells `Somebody` from
  `SOMEBODY`, and the maps of both are one.
- One semantic for two actions is wrong, as are an unknown semantic or
  flag, which the action is marked with (`DIAH_ERROR`), genres but 1 to 29h
  and a data size that isn't four bytes for each action.
- `SetActionMap` makes the map the data format: four bytes for each action
  in the list's order, 80h in them for a key that is down. An event's
  offset is the action's place times four, and its uAppData is the
  action's. The buffer gets the map's size. The device gets the user's
  name, that of who logged on for NULL.
- A map that isn't as `BuildActionMap` made it is kept for the user, in
  files under `Program Files\Common Files\DirectX\DirectInput\User Maps`,
  and the next `BuildActionMap` takes it, with `DIAH_USERCONFIG` (1). This
  holds for an empty one too. `DIDBAM_HWDEFAULTS` leaves it aside.
- A map that is as it was made wasn't kept in any call with NULL for the
  user. With a name it was in sections 5 and 9, and after some of the
  calls of section 10, with no rule that the log shows. The built-in
  DINPUT8 keeps it with a name. It has the same keys either way.
- The enumeration calls a device recent once a map was kept for the user,
  and new before that. There it takes NULL for an empty name, but
  `DIEDBSFL_THISUSER` with NULL gives the devices that are who logged on's,
  as `SetActionMap` with NULL makes them. That `BuildActionMap` takes NULL
  in the same way isn't shown.
- `EnumDevicesBySemantics` of the ANSI interface checks an action's name as
  though it were Unicode: it refuses a name whose memory ends before two
  zero bytes come. The probe keeps its name in a larger buffer. The
  built-in DINPUT8 takes such a name.
