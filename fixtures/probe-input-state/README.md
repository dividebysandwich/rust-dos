# GetInputState on Windows 98 SE

The program captures the mouse, moves it, then adds a key and a button.
It asks twice before reading the queue status and once after. The high
word shows the queued categories. The low word shows changes that the
two calls left unread.

Build with Open Watcom from this directory and run from the repo root
with the Windows 98 SE machine in docs/guest-probes.md.

```
wcl386 -q -bt=nt -l=nt_win -fe=input.exe input.c
```

```
python tools/guest_probe.py --kind windows --image W98SE.img \
  --put 'fixtures/probe-input-state/input.exe=C:\INPUT.EXE' \
  --run 'C:\INPUT.EXE' --log 'C:\INPUT.TXT' --done done
```

Leave the mouse and keyboard alone during both runs. Build and run the
second probe as follows and compare with edge-win98se-86box.txt.

```
wcl386 -q -bt=nt -l=nt_win -fe=edge.exe edge.c
```

```
python tools/guest_probe.py --kind windows --image W98SE.img \
  --put 'fixtures/probe-input-state/edge.exe=C:\EDGE.EXE' \
  --run 'C:\EDGE.EXE' --log 'C:\EDGE.TXT' --done done
```

The second probe reads GetInputState once per sample. Taking a posted
message or missing the filter leaves a key fresh. Peeking at the key
counts as seeing it even if a hook rejects it or the key stays queued.
Reading a key leaves a new mouse button press fresh. The queue column
also records Windows' status bits independently of the GetInputState
return value. With capture, a removed input class can still appear in
the high word while other input remains queued. Without capture, the
probe shows when a search discards a click on the transparent static
control. With the click queued first, removing a key can leave the
button change fresh even though the scan discarded the click. A search
clears the status bits left after destruction of the target window.
MsgWaitForMultipleObjectsEx with MWMO_INPUTAVAILABLE sees an already
read key, including its retained status after the window is destroyed.
A click through a transparent popup reaches the window behind it on the
same thread.

The wait probe adds an auto-reset event. Windows 98 SE reports the
input index with MWMO_INPUTAVAILABLE and MWMO_WAITALL both set,
including when the event is unsignaled. When the event is signaled it
stays signaled until the subsequent WaitForSingleObject. WaitMessage
then waits for a new timer message while the already read key stays
queued.

```
wcl386 -q -bt=nt -l=nt_win -fe=wait.exe wait.c
```

```
python tools/guest_probe.py --kind windows --image W98SE.img \
  --put 'fixtures/probe-input-state/wait.exe=C:\CHECK.EXE' \
  --run 'C:\CHECK.EXE' --log 'C:\CHECK.TXT' --done done
```

Compare with wait-win98se-86box.txt.

## Win16 USER and follow-up cases

Build these probes with Open Watcom from this directory. The injector
runs without a window and supplies real queued input for the Win16
program. The Win16 program calls USER's GetInputState, GetQueueStatus
and PeekMessage directly.

```
wcl -q -bt=windows -l=windows -fe=user16.exe user16.c
wcl386 -q -bt=nt -l=nt_win -fe=inject.exe inject.c
wcl386 -q -bt=nt -l=nt_win -fe=queues.exe queues.c
wcl386 -q -bt=nt -l=nt_win -fe=waits.exe waits.c
wcl386 -q -bt=nt -l=nt_win -fe=masks.exe masks.c
wcl386 -q -bt=nt -l=nt_win -fe=getwait.exe getwait.c
```

From the repo root, use the standard Windows 98 SE machine.

```
python tools/guest_probe.py --kind windows --image W98SE.img \
  --put 'fixtures/probe-input-state/user16.exe=C:\PROBE.EXE' \
  --put 'fixtures/probe-input-state/inject.exe=C:\INJECT.EXE' \
  --run 'C:\PROBE.EXE' --log 'C:\PROBE.TXT' --done done
```

For queues, waits, masks and getwait, replace `user16.exe` with that
probe's executable and omit INJECT.EXE. Each output is in the
corresponding `*-win98se-86box.txt`.

- In both USER and USER32, two keys or a key and a button share one
  TRUE from GetInputState. Each message can still be retrieved.
- The queue probe reads both status words before consuming input. It
  covers a fresh move, filtered PeekMessage and GetMessage, removing
  and non-removing keyboard and mouse hook rejections, and window
  destruction with another focused window. It records mouse routing
  through a transparent popup to a window or child in the same thread.
  The custom hit test can turn a client right-button message into a
  non-client one. It also checks disabled and other-thread targets.
  The getwait probe starts a filtered GetMessage before the click
  arrives. A later posted message identifies a missed input wake.
- The waits probe compares the return index and auto-reset event
  state at entry and when a worker supplies key input and a signal
  after the wait starts. The legacy and extended blocked WAITALL
  cases require both. The entry check returns the input index when
  the key is already ready.
- For WaitMessage the worker's arrival precedes the fallback timer.
  Fresh keyboard and posted changes are still visible after return.
  The timer-only case checks that a timer due after entry wakes the
  call while the already-read key stays queued.
- The masks probe checks fresh and already-read posted, paint and
  timer status, a cross-thread sent message, and repeated WaitMessage
  calls with fresh input that has yet to be acknowledged.
