# Four KERNEL32 functions on Windows 98 SE

This probe was for #2829, The Sims 2, whose program imports
IsProcessorFeaturePresent, SetThreadExecutionState, QueueUserAPC and
PeekNamedPipe. It asks Windows 98 SE's KERNEL32 what each does.

`k32prb.c` logs, one line a call, with the return value and the last
error, which it sets to 1234h (4660) before each call:

- IsProcessorFeaturePresent for features 0 to 31, 64 and FFFFFFFFh,
  after CPUID's leaf 1 (and 80000001h where there is one) and
  GetSystemInfo's processor;
- SetThreadExecutionState for 18 sets of flags in a row;
- PeekNamedPipe on both ends of an anonymous pipe (CreatePipe), empty,
  with data, after a read and after the write end is closed, with NULL
  counts and a NULL buffer, and on handles that aren't pipes: a file,
  the console's input, an event, a mutex, a semaphore, a file mapping,
  the pseudo-handles of GetCurrentThread and GetCurrentProcess, 1234h,
  NULL and INVALID_HANDLE_VALUE. The counts are filled with CCCCCCCCh
  and the buffer with dots first, so the log shows what it writes;
- QueueUserAPC to its own thread (GetCurrentThread) and the waits that
  run the APC or not, to a second thread that waits in SleepEx(5000,
  TRUE), to that thread once it ended, and to a third thread that is
  busy when the APC is queued and then waits, first not alertably,
  then alertably. The second thread's first SetThreadExecutionState call
  and one of the first thread's after it show whether the flags are each
  thread's.

QueueUserAPC with a handle that isn't a thread's faults in KERNEL32, so
those calls run one in each start of the program, with an argument: 1
for NULL, 2 for 1234h, 3 for an event's handle. Each run logs before the
call, so its log ends there when the call faults. The log is
`K32PRB0.TXT`, or `K32PRB1.TXT` to `K32PRB3.TXT` with an argument, next
to the program. No test reads the results; the tests in
`tests/win32/win32_win98_tests.rs` check the same behaviour of the
built-in Windows.

`build.cmd` builds `K32PRB.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime and
without optimizations, so it has no CMOV, which a K6-2 hasn't got.
`subsys.py` sets the program's subsystem version to 4.0. The comment at
the top of `k32prb.c` was rewrapped after the runs.

## The runs

Windows 98 SE ran in rust-dos, built from main at 32519d46, with
`machine=svga_s3`, `memsize=128` and `cycles=max`, from an installed
image with an overlay, in two boots: one with `cpu=pentium_iii`, one
with `cpu=k6_2`. In each, the program ran four times from Start > Run:
with no argument, then with 3, 1 and 2. The results are
`results-win98se-pentium-iii.txt` and `results-win98se-k6-2.txt`, the
four logs of each boot one after another, with CRLF turned into LF.
GetVersion gave C0000A04 in both.

The two boots' results are the same apart from the CPU's lines, the
thread ids and QueueUserAPC's return values, which are addresses in the
system's memory.

## Results

- **IsProcessorFeaturePresent** returns 0 and sets
  ERROR_CALL_NOT_IMPLEMENTED (120) for every feature, on the Pentium III
  with SSE (CPUID 1 EDX 03848939h) as on the K6-2 with 3DNow!. Windows
  98 SE has it as a stub. Windows 95 OSR2.5's KERNEL32 doesn't export
  it, or SetThreadExecutionState.
- **SetThreadExecutionState** never fails and never sets the last
  error. It returns the flags the thread had, with ES_CONTINUOUS
  (80000000h) set: a thread starts with 80000000h. A call with
  ES_CONTINUOUS keeps its ES_SYSTEM_REQUIRED and ES_DISPLAY_REQUIRED
  (80000004h keeps nothing, FFFFFFFFh keeps 3); one without it changes
  nothing. Each thread has its own: the second thread's first call
  returned 80000000h while the first thread's flags were 80000003h, and
  the first thread's next call returned 80000003h.
- **QueueUserAPC** to a thread that runs returns a value that isn't 0
  (C14C41C4h, for example) and leaves the last error. The APC runs on
  that thread at its next alertable wait, which returns
  WAIT_IO_COMPLETION (C0h): SleepEx, WaitForSingleObjectEx and
  WaitForMultipleObjectsEx with their alertable flag, SleepEx(0, TRUE)
  and SleepEx(INFINITE, TRUE) too. SleepEx(50, FALSE) and
  WaitForSingleObject leave it queued, and so does a busy thread's
  SleepEx(100, FALSE). Two queued APCs run in one wait. With an APC
  queued and the event signaled, WaitForSingleObjectEx returns C0h. A
  thread that waits in SleepEx(5000, TRUE) runs the APC and returns C0h.
  An alertable wait with no APC queued waits as it would. To a thread
  that ended, it returns 0 and leaves the last error. With NULL, 1234h
  or an event's handle, it faults: "invalid page fault in module
  KERNEL32.DLL", with EAX 0 at an instruction that reads at EAX+54h.
- **PeekNamedPipe** on an anonymous pipe's read end returns TRUE and
  writes the bytes it has without taking them, as many as fit, with the
  count read, the count there and 0 left in the message. NULL counts are
  skipped. An empty pipe gives 0 and 0, also once the write end is
  closed. The write end fails with ERROR_ACCESS_DENIED (5). On handles
  that aren't pipes it fails and writes nothing: ERROR_INVALID_HANDLE
  (6) for a file, the console's input, the two pseudo-handles, 1234h,
  NULL and INVALID_HANDLE_VALUE; ERROR_ACCESS_DENIED for an event, a
  mutex, a semaphore and a file mapping. GetFileType gives 3
  (FILE_TYPE_PIPE) for the pipe.

For how the built-in Windows passes pipe handles between processes, see
[the anonymous pipe probe](../probe-win98-pipe/). The built-in Windows
returns 1 for QueueUserAPC instead of the system address.
