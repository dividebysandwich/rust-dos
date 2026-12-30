# A windowless child after a launcher exits

On Windows 98 SE the observer in `wait.c` starts a launcher that makes a
child wait on an event for half an hour. The launcher waits for the
child to be ready and exits with status 37. The observer closes its own
handle to the stop event. Two seconds later it can still open that
event, which only the child kept open. The taskbar is visible and its
Start button is visible and enabled. The observer signals the event to
let the child exit.

The optional second check starts the QuickTime 5 helper from the
Kar2ouche In2Arts Opera installation (XXH3-128
`5c69f2cb9abfeec76a21302bc469f044`). It is still running five seconds
later and Start remains visible and enabled. This checks the helper on
its own, without the installer. It doesn't establish which wait the
helper uses on Windows. The registry notification export it looks for
is present there and missing on the built-in Windows (#5050).

## Repeating the Windows check

Build in this folder with Open Watcom and run from the project root
with the stock Windows 98 SE image for `tools/guest_probe.py`. Leave out
the second `--put` to skip the optional check. The results in
`results.txt` include it.

```
wcl386 -q -bt=nt -l=nt_win -fe=wait wait.c user32.lib

rust-dos-lock shared --name waiting-child -- python tools/guest_probe.py \
    --kind windows --image W98SE.img \
    --put 'fixtures/probe-waiting-child/wait.exe=C:\WAIT.EXE' \
    --put 'qttask.exe=C:\WINDOWS\SYSTEM\QTTASK.EXE' \
    --run 'C:\WAIT.EXE' --log 'C:\WAIT.TXT' --done done \
    --out fixtures/probe-waiting-child/results.txt
```

## Checking the built-in desktop

Put the probe at `C:\WAIT.EXE` on an empty guest drive. With the
built-in Windows 98 SE, run `WAIT.EXE launch` at the DOS prompt.
Once the desktop appears the child should stay alive until asked to
stop. Press Ctrl+Shift+Backspace and check that DOS gets the launcher's
status 37. The following command prints a line with just `PASS` only
for 37, since each ERRORLEVEL tests a lower bound.

```
IF ERRORLEVEL 37 IF NOT ERRORLEVEL 38 ECHO PASS
```

Repeat with `WAIT.EXE control`, which gives the child a hidden window.
There should be no hint and the same keys should leave the child running.
