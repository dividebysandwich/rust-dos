# WaitCommEvent and COMMCONFIG on Windows 98 SE

This probe is for #3399. Need for Speed Underground 2 imports
`WaitCommEvent`, `GetCommConfig` and `SetCommConfig`, and doesn't start
without them. The probe asks Windows 98 SE what they do on COM1, so that
the built-in Windows does the same. It also asks for the overlapped
`ReadFile`, `WriteFile` and `GetOverlappedResult` that go with them, and
for the last error of a `SetCommState` that fails.

`waitcomm.c` writes `C:\PRB\PRB.TXT`, ending with `done`. The last error
is set to 12345 before each call, and the event mask, the counts and the
`OVERLAPPED`'s status to ABABABABh. A wait runs in a thread of its own. A
line says whether it returned within the time given, and then what it
returned after `SetCommMask(0)` ended it. Each section runs in a thread of
its own, given up after 90 seconds.

| Lines | What they ask |
| --- | --- |
| 1 | Handles that aren't a port's |
| 2 | What ends a wait for an event that doesn't come |
| 3 | EV_TXEMPTY |
| 4 | EV_RXCHAR and the others, from a modem's echo |
| 5 | An `OVERLAPPED` |
| 6 | Threads that end with a wait under way, a long write, and an `OVERLAPPED` on a port opened without the flag |
| 8 | `GetCommConfig`, `SetCommConfig`, and DCBs that aren't valid |

`build.cmd` builds `waitcomm.exe` with Open Watcom 2.

## The machine

Windows 98 SE (GetVersion C0000A04) in 86Box 6.0 on the standard machine
of [guest-probes.md](../../docs/guest-probes.md), with 86Box's modem on
COM1, which echoes what it gets. The run, under the run lock taken shared:

```
rust-dos-lock shared --name guest-probe-comm -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --set Network.net_01_card=modem --set Network.net_01_net_type=slirp \
    --set Network.net_01_link=0 \
    --put fixtures/probe-comm-events/waitcomm.exe='C:\PRB\WAITCOMM.EXE' \
    --run 'C:\PRB\WAITCOMM.EXE' --log 'C:\PRB\PRB.TXT' --done done \
    --timeout 900 --out fixtures/probe-comm-events/results-win98se-86box.txt
```

## What it shows

- `WaitCommEvent` sets the mask to 0 first, also for a bad handle. It
  waits under mask 0 too. `SetCommMask` ends it, with the same mask as
  well, and `PurgeComm` doesn't.
- An event counts only under a mask that has it, and then waits for the
  next `WaitCommEvent`, which gets all that came. Reading the characters
  or setting another mask doesn't take it away. A wait ends only for an
  event of the present mask.
- `TransmitCommChar` leads to EV_TXEMPTY, as `WriteFile` does.
- The OVERLAPPED of a `WaitCommEvent` keeps the status 0, and
  `GetOverlappedResult` goes by its event. The next `WaitCommEvent` takes
  an overlapped one's place, whose event is then never set.
- A thread's end ends its overlapped `WaitCommEvent`, also by
  `TerminateThread`. Its event isn't set.
- `ReadFile` is done in the call when the characters are there, and
  `WriteFile` isn't. Either of 0 characters is, and leaves its
  `OVERLAPPED` alone. The event of a write is set later. One of 200
  characters at 300 bauds ended after the port's timeout, with the count
  of those sent. The built-in Windows sets it in the call (#1136).
- On a port opened without FILE_FLAG_OVERLAPPED, `ReadFile` and
  `WriteFile` leave the `OVERLAPPED` alone. `GetOverlappedResult` still
  goes by its event, and waits for it for as long as nobody sets it.
- `GetCommConfig` succeeds with too little room, and writes only the size.
- `SetCommState` fails with error 6 for a DCB that the port can't do, and
  `SetCommConfig` with error 1. Both take 5 data bits with 2 stop bits,
  and the same character as XonChar and XoffChar.

86Box's modem keeps CTS, DSR and the carrier detect as they are and sends
no ring, so EV_CTS, EV_DSR, EV_RLSD and EV_RING never came. Neither did
EV_BREAK and EV_ERR. The built-in Windows gives those six as the
documentation of `SetCommMask` describes them. The probe doesn't call
`WaitCommEvent` with a null mask pointer or with an OVERLAPPED that has no
event, so how those end isn't shown.
