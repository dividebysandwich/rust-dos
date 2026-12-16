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

The implementation reads menu tracking on the calling thread and
modal dialog creation in the shared Win16 process. A modeless
creation does not qualify as a modal dialog. Explicit Win16
system-modal windows remain unsupported and are tracked in #4360.
Task queue absence is unmeasured, and the task-lock control above
does not establish any nonzero task-lock return.
