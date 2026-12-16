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

The wait probe adds an auto-reset event. With MWMO_WAITALL and
MWMO_INPUTAVAILABLE, Windows 98 SE returns the input index when the
event is unsignaled, and the object index when both are ready, consuming
the event. Without MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx
returns the input index and leaves the signaled event available. The
legacy MsgWaitForMultipleObjects call also returns ready input first and
leaves the signaled event available when both are ready on entry. The
probe also checks that ready input wins over an invalid handle with both
flags set.
With MWMO_ALERTABLE, a queued APC runs before a signaled event, including
on a zero-time wait. With MWMO_WAITALL and MWMO_INPUTAVAILABLE, ready
input wins before APCs and objects, whether an APC is queued or not; the
APC and event remain available after the wait.
For a ready mouse message, posted message, paint message, timer or sent
message, Windows 98 SE also returns the input index before running the
queued APC. The sent message is delivered first. The APC remains queued
until the next alertable wait after the message is handled.
If the same wait blocks before a worker supplies key input and signals the
event, it returns the object index and consumes the event. An invalid
handle with ready input still returns the input index, including with
MWMO_ALERTABLE.
If an alertable WAITALL | INPUTAVAILABLE wait blocks before a worker posts
a message, queues an APC and signals the event, it returns the object
index and consumes the event. The APC remains queued until the next
alertable wait. The same ordering holds when mouse, paint or sent input
is already ready when the APC arrives. If the worker delays its event
signal after posting a message and queuing an APC, Windows returns
WAIT_IO_COMPLETION before the signal, runs the APC and leaves the later
event available. If the worker starts a timer that is not yet due, the
APC also ends the wait first; the worker's later SetEvent remains
signaled for the probe's WaitForSingleObject to observe. When the timer
is already due and the event is signaled before the wait resumes, the
event wins and the APC waits for the next alertable call. With a posted
message, due timer or sent message ready but no event signal, the APC
ends the wait before timeout and the event stays unsignaled. The sent
message remains pending until PeekMessage delivers it.
WaitMessage then waits for a new timer message while the already read
key stays queued.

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
  cases require both. Entry cases cover ready input with and without
  a signaled event, both WAITALL flag combinations, both legacy wait
  modes, and an invalid handle.
  Alertable cases check APC precedence over ready events, ready input
  with and without a queued APC, and APCs arriving during blocked waits
  with an event alone and with posted, mouse, paint, timer or sent input,
  including the no-event APC case.
- For WaitMessage the worker's arrival precedes the fallback timer.
  Fresh keyboard and posted changes are still visible after return.
  The timer-only case checks that a timer due after entry wakes the
  call while the already-read key stays queued.
- The masks probe checks fresh and already-read posted, paint and
  timer status, a cross-thread sent message, and repeated WaitMessage
  calls with fresh input that has yet to be acknowledged.

## Repeat evidence pass

Build the Win32 sources with the same Open Watcom command as the
previous probes. Use `wcl -q -bt=windows -l=windows -fe=tim16.exe
tim16.c` for the Win16 program. Install one executable at
`C:\PROBE.EXE` and use the same run and log arguments as above.

- `timwake.c` compares a normal window timer with a cross-thread
  cancellation or replacement during WaitMessage. It reads the
  clock immediately around the wait and records whether the later
  post or a timer was available after the return. `tim16.c` checks
  an ordinary timer wake through Win16 USER.WaitMessage.
- `repeat.c` measures entry-time queue precedence and partial
  WAITALL timeouts, paint and timer freshness, and accepting keyboard
  and mouse hooks with another input class pending.
- `details.c` checks a second newly dirty window, a focus change after
  destroying the key's old target, and a peeked timer that remains a
  posted message after KillTimer. The ordinary abandoned-object wait
  and the live original key target are controls for inherited behavior.
- `systimer.c` uses hover tracking to exercise the same timer
  materialization through WM_SYSTIMER.
- `routes2.c` enters filtered scans with unread buttons, measures
  reverse client-area conversion on peeks and removals, and logs
  both callbacks when the first custom replacement passes the hit.

The native captures are paired with the sources. The ordinary
abandoned-mutex result, key targeting while the old window stays
alive, and direct system timer export availability in the control
probes describe differences already present on base. The timer
materialization comparison for WM_SYSTIMER uses the hover probe.

## A peek and the next MsgWaitForMultipleObjects

`peekwait.c` queues a key, a pending paint or a mouse move, posts a
message behind it and peeks with PM_NOREMOVE, which returns the posted
message first. It then calls MsgWaitForMultipleObjects for any input
on an event that a second thread signals 300 ms later, and records
whether the wait returned the input index at once or the event.

```
wcl386 -q -bt=nt -l=nt_win -fe=peekwait.exe peekwait.c
```

```
python tools/guest_probe.py --kind windows --image W98SE.img \
  --put 'fixtures/probe-input-state/peekwait.exe=C:\PRB\PRB.EXE' \
  --run 'C:\PRB\PRB.EXE' --log 'C:\PROBE.TXT' --done done
```

Compare with peekwait-win98se-86box.txt. An unfiltered peek makes the
key, the paint and the move behind the posted message old: the wait
returns the event, and GetInputState called right after the peek
returns FALSE. A peek filtered to the posted message's range leaves the
key new for both. A peek of the key range returns the key and makes it
old. Rage Rally's setup waits for INSTMSIA.EXE in this pattern, with an
unfiltered PM_NOREMOVE peek after each wait.

The last cases call GetInputState with nothing peeked. It makes a key,
a posted message and a pending paint old for the wait, whatever it
returns, and leaves a due timer new.

## A peek for another window and the next MsgWaitForMultipleObjects

`hwndpeek.c` has two popups of one thread, A under the cursor and B
beside it. It gives A a pending paint, a mouse move or a right button
click, peeks with PM_REMOVE filtered to B, and then waits as
`peekwait.c` does. Wine's user32 win.c peeks for one window in this
way, and drains the queue only when a wait for new input wakes.

```
wcl386 -q -bt=nt -l=nt_win -fe=hwndpeek.exe hwndpeek.c
```

```
python tools/guest_probe.py --kind windows --image W98SE.img \
  --put 'fixtures/probe-input-state/hwndpeek.exe=C:\PRB\PRB.EXE' \
  --run 'C:\PRB\PRB.EXE' --log 'C:\PROBE.TXT' --done done
```

Compare with hwndpeek-win98se-86box.txt. The peek for B makes A's
paint and A's button old, whether it finds a message of B's or not, and
painting more of A afterwards doesn't make the paint new. It makes A's
mouse move new, even a move that GetQueueStatus made old: the wait
returns the input index at once, and the low word of GetQueueStatus
shows the move. A peek for A filtered to WM_APP leaves the paint new and
the move old. In the "seen" cases GetQueueStatus reads the status
before the peek, and `before` is what it returned.

## One look, then the wait

`fresh.c` queues work, makes one PeekMessage or GetMessage call and then
calls MsgWaitForMultipleObjects with a zero timeout once for each class.
`new` holds the classes whose wait returned the input index and
`status` is GetQueueStatus after the waits. Window A is under the
cursor and has the focus, B is beside it. `routes3.c` reads queued keys
and clicks: where a key goes as the focus moves, is destroyed or is
none, and while another thread of the process has the foreground; the
key state after input a hook or a scan threw away; the buttons of
clicks queued before the first read, in turn and out of order; clicks
that no window of the thread can take, peeked and read; and children
that answer WM_NCHITTEST with HTTRANSPARENT; the key state after a key
up that came with no window to take it; and what WH_JOURNALRECORD
records. A GetKeyState value's low bit is the key's toggle, which
depends on the earlier cases. In fresh.c, whether the timer that "kbd
hook posts, peek keys" sets is new depends on timing: one run gave
0038, another 0028.

```
wcl386 -q -bt=nt -l=nt_win -fe=fresh.exe fresh.c
wcl386 -q -bt=nt -l=nt_win -fe=routes3.exe routes3.c
```

Run each as `peekwait.exe` above, as `C:\PRB\PRB.EXE` with the log in
`C:\PROBE.TXT`, and compare with fresh-win98se-86box.txt and
routes3-win98se-86box.txt.

- Every look makes a posted message old, one filtered to keys too. One
  whose range covers WM_PAINT makes the paint old, and one whose range
  covers WM_TIMER the due timers, each on its own, found or not and
  whatever window it is for, also -1. A filter of -1 gets no WM_PAINT.
- What a keyboard or mouse hook, a WM_NCHITTEST handler or a message
  another thread sent posts, invalidates or sets during the look is new
  afterwards, also when the hook throws the key away.
- A look that finds B's posted message or key after A's move makes the
  move old. A move the look returns, client or non-client, removed or
  not, by PeekMessage or GetMessage, stays new while no input is queued
  behind it, from an opaque window or through a transparent popup; a
  click or a key behind it makes it old. An empty look for all messages
  then makes it old, and one for keys leaves it new.
- GetMessage makes the same classes old as PeekMessage.
- Paint's change bit goes when nothing is left to paint: UpdateWindow
  leaves nothing to report, and invalidating after a validation makes
  paint new again, while invalidating more of a window waiting to be
  painted doesn't.
- A queued key goes to the focus the thread has when it reads it, also
  with another thread in the foreground; with no focus, to the active
  window as WM_SYSKEYDOWN and WM_SYSKEYUP. A PM_NOREMOVE peek with no
  focus sees WM_SYSKEYDOWN, and the read after SetFocus gets WM_KEYDOWN
  for the new focus. A key for the thread's last window, gone before the
  read, isn't returned, and GetKeyState has the key down after the read
  but not right after DestroyWindow. A down and an up queued before the
  window went leave the key up. So is a key for a window that lives but
  was hidden, leaving the thread with no active window. An up that
  comes with no window of the thread leaves the key down, also once a
  new window takes the foreground. No key reached WH_JOURNALRECORD's
  hook; the reads that followed got WM_KEYDOWN with the focus on the
  window and WM_SYSKEYDOWN with none.
- Keys and clicks a hook throws away move the key state, and so do
  clicks through a transparent popup with no window of the thread below
  it, which a PM_NOREMOVE peek throws away too. A click for a disabled
  window behind a transparent popup, or behind the thread's own window
  that answers HTTRANSPARENT, leaves it: a PM_REMOVE peek throws the
  click away and keeps its class in the high word of GetQueueStatus,
  and a PM_NOREMOVE peek leaves it queued, so it is read once the
  window is enabled.
- "timer check" in fresh.c finds QS_TIMER in the high word of
  GetQueueStatus after the earlier cases, with no WM_TIMER to read and
  none of the probe's timers alive.
- A click's wParam has the buttons of the thread's key state as the
  thread reads it: a PM_NOREMOVE peek gives none, and a left down read
  ahead of a right down queued before it gives MK_LBUTTON. So on an
  opaque window, through a transparent popup and on a caption the
  program says is client area.
- A child that answers HTTRANSPARENT passes the click on to its sibling
  below, and with none there to its parent.

The user16 probe adds four cases, with INJECT.EXE's `a` (a key) and
`b` (a button): with a move queued, a PM_NOREMOVE peek filtered to keys
or buttons that finds the key or button makes GetInputState return
FALSE, and one that finds nothing leaves the key or button new. A fifth,
"key, focus moved", queues a key and moves the focus to a second window
before the read, which gets the key for the second window, as a Win32
thread does.
