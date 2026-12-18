# Win16 GetSystemDebugState on Windows 98 SE

Air Commanders (1995) calls USER ordinal 231 while starting its Win16
player. The probe resolves the ordinal and the name
`GETSYSTEMDEBUGSTATE` in stock Windows 98 SE. It calls the entry as
`LONG WINAPI GetSystemDebugState(void)` and records only which SDK
state bits are set and whether the rest of the return is zero.

```sh
sh build.sh
rust-dos-lock shared --name probe-win16-system-debug-state -- \
    python ../../tools/guest_probe.py \
    --kind windows --image w98se.img \
    --put 'dbg231.exe=C:\PRB\DBG231.EXE' \
    --run 'C:\PRB\DBG231.EXE' --log 'C:\PRB\DBG231.TXT' --done done \
    --out results-win98se-86box.txt
```

The ordinal and name resolve to the same entry. The stock Windows 98 SE
run on the standard 86Box machine returns zero on entry, after
`SetMessageQueue(16)`, around the `LockCurrentTask` control, and in
an ordinary visible window. The probe observes these nonzero states.

- `0x01` (`SDS_MENU`) during popup initialization and the menu loop.
- `0x02` (`SDS_SYSMODAL`) after setting its own window with
  `SetSysModalWindow`, with the same window returned by
  `GetSysModalWindow`.
- `0x08` (`SDS_DIALOG`) while its authored modal message box runs.

Each condition returns to zero after its matching cleanup. The probe
does not exercise a task without a queue or the distinct behavior of
an `MB_SYSTEMMODAL` message box.

## Scope across Win16 tasks

The second probe starts a windowless Win16 helper during the owner's
modal dialog and menu loop. The helper sees `0x08` in the other task's
dialog, but sees zero in the other task's menu loop. The owner still
sees its original bit after the helper returns.

```sh
rust-dos-lock shared --name probe-win16-debug-state-scope -- \
    python ../../tools/guest_probe.py \
    --kind windows --image w98se.img \
    --put 'dbgcrs.exe=C:\PRB\DBGCRS.EXE' \
    --put 'dbghelp.exe=C:\PRB\DBGHELP.EXE' \
    --run 'C:\PRB\DBGCRS.EXE' --log 'C:\PRB\DBGCRS.TXT' --done done \
    --out results-cross-win98se-86box.txt
```

## Menu exit, active dialogs, and explicit system modality

A third probe checks the state during popup exit, the initialization
and destruction of modal and modeless dialogs, and explicit
system-modal window assignment.

```sh
rust-dos-lock shared --name probe-win16-debug-state-boundaries -- \
    python ../../tools/guest_probe.py \
    --kind windows --image w98se.img \
    --put 'dbgmore.exe=C:\PRB\DBGMORE.EXE' \
    --run 'C:\PRB\DBGMORE.EXE' --log 'C:\PRB\DBGMORE.TXT' --done done \
    --out results-boundary-win98se-86box.txt
```

The menu flag is set during initialization and idle and clear by
`WM_EXITMENULOOP`. Both dialogs have a clear flag during
`WM_INITDIALOG` and `WM_DESTROY`. An active modeless dialog and the
modal dialog's `WM_CLOSE` handler report `SDS_DIALOG`. The built-in
implementation uses the caller's menu tracking state and the active
dialog in the shared Win16 input queue.

Explicit system-modal assignment returns the prior window, activates
and focuses the selected window, and clears on its destruction.
A same-task sibling still receives direct and posted messages but
loses pointer delivery in the probe. A second task can observe the
modal assignment. Supporting this UI state is tracked in #4360.
Task queue absence, a nonzero task-lock state, and
`MB_SYSTEMMODAL` message-box behavior remain unmeasured. These and
the other cases the probes don't separate (menu-bar tracking, focus
against activation for `SDS_DIALOG`, hidden or private-class dialogs,
a dialog opened inside a menu loop) are listed in #4473.

## Visible modeless dialog and active window

The last probe activates a modeless dialog, activates its ordinary
sibling, and reactivates the dialog. The dialog stays live and visible
through all three transitions. Stock Windows 98 SE reports `0x08`,
`0x00`, then `0x08`. The probe verifies the active window at each
transition.

```sh
rust-dos-lock shared --name probe-win16-debug-state-active -- \
    python ../../tools/guest_probe.py \
    --kind windows --image w98se.img \
    --put 'dbgact.exe=C:\PRB\DBGACT.EXE' \
    --run 'C:\PRB\DBGACT.EXE' --log 'C:\PRB\DBGACT.TXT' --done done \
    --out results-active-win98se-86box.txt
```

The same command with `--no-86box --rust-dos RUST_DOS` and
`--rust-dos-out FILE` records built-in Windows; that run of this probe
isn't committed. The other three probes record the built-in results in
`results-rust-dos.txt`. Built-in
Windows runs the timer fallback to sample popup tracking. It reports
the native menu-exit and active-dialog values, including the other
Win16 task's view. The explicit system-modal results differ as
tracked in #4360.
