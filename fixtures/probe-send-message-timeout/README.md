# SendMessageTimeoutA's result on Windows 98 SE

Wine's msg.c (`test_SendMessageTimeout`) calls SendMessageTimeoutA from
a second thread to a window of the main thread, with NULL for the
result, and expects it to return 1. The built-in Windows returned the
window procedure's result instead, 0 for Wine's test window, so the
test took the send for one that timed out. This probe asks Windows 98
SE what SendMessageTimeoutA returns, what it leaves in its result and
in GetLastError, for each of its paths.

`smtprb.c` makes a window in its own thread and one in a second thread.
Their window procedures return 0 for one message and 42 for another,
and take 500 ms for a third. Before each call it sets the last error to
DEADBEEFh and the result to DEADBEEFh. The cases:

- To its own thread's window: each result, with and without a place for
  the result, and with a timeout of 0.
- To the other thread's window: each result, with and without a place
  for the result; with SMTO_BLOCK and SMTO_ABORTIFHUNG; with timeouts
  of 0, 7FFFFFFFh and 80000000h; and to the slow message with a timeout
  of 100 ms, then whether the window procedure ran after the wait.
- SendMessageA to the other thread's window, which takes the same path
  for the reply.
- To a window that was destroyed.
- To the window of a thread that takes no message and ends 500 ms
  later, with the message still queued: SendMessageTimeoutA with a
  3000 ms timeout, with and without a place for the result, and
  SendMessageA.

It logs what each call returns, the last error, the result, and
whether the window procedure ran. It writes `C:\SMTPRB\SMTPRB.TXT`.
`build.cmd` builds `SMTPRB.EXE` with Visual Studio 2019's compiler in
an x86 developer command prompt, without the C runtime.

## The run

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 through
`tools/guest_probe.py`, on its standard Windows machine, from a copy of
an installed disk image. Its log is `results-win98se-86box.txt`.

## Results

- **A send that got its reply returns 1**, to the caller's own thread
  or another, whatever the window procedure returned. Its result goes
  to the place for it if there is one, and with none (NULL) the result
  is lost. The last error stays as it was.
- **A send to another thread that times out returns 0**, writes 0 to
  the result, and leaves the last error as it was (DEADBEEFh). A timeout
  of 0 times out at once, and the other thread's window procedure never
  gets the message. With a 100 ms timeout and a window procedure that
  takes 500 ms, the call returns 0 after the wait, and the window
  procedure still finishes.
- A timeout of 0 to the caller's own thread's window doesn't time out:
  the window procedure is called.
- Timeouts of 7FFFFFFFh and 80000000h, and the flags SMTO_BLOCK and
  SMTO_ABORTIFHUNG, make no difference to a send that gets its reply.
- **To a destroyed window** it returns 0 and leaves the last error as it
  was. It writes a value to the result (1E188D9Ch in this run), which
  the built-in Windows doesn't copy, as no program could use it.
- SendMessageA to another thread's window returns the window
  procedure's result, 42.
- **When the receiving thread ends** with the message unanswered,
  SendMessageTimeoutA returns 1 before its timeout, with 0 in the result
  when there is a place for it, and SendMessageA returns 0. The last
  error stays as it was.

The built-in Windows of main (a2843f360), `results-rust-dos-main.txt`,
returned the window procedure's result, 0 or 42, for a send to another
thread with no place for the result. For a send that timed out it set
the last error to ERROR_TIMEOUT (5B4h) and left the result as it was,
and for a destroyed window it set ERROR_INVALID_WINDOW_HANDLE (578h).
When the receiving thread ended it returned 0 with no place for the
result. The branch's log is `results-rust-dos.txt`.
