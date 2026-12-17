# A DOS program a Windows program starts, on Windows 98 SE

This probe was for #4154. Crimson Skies' setup starts a batch file that
deletes the setup's own program with `CreateProcessA` and the flags
2Ch (CREATE_SUSPENDED, DETACHED_PROCESS and NORMAL_PRIORITY_CLASS),
then ends. The batch file loops until its DEL succeeds, which it can
only once the setup has ended. The probe asks Windows 98 SE when a DOS
program that `CreateProcessA` started runs, whether CREATE_SUSPENDED
holds it, and whether the caller goes on while it runs.

`dossusp.c` starts `DSPW.COM` (`dspw.asm`) six times, with these flags
and command lines:

| Case | Flags | Command line |
|------|-------|--------------|
| A | 2Ch | `%COMSPEC% /C C:\DSP\DSPW.COM A`, as the setup does |
| B | 2Ch | `C:\DSP\DSPW.COM B` |
| C | 24h, CREATE_SUSPENDED | `C:\DSP\DSPW.COM C` |
| D | 28h, DETACHED_PROCESS | `C:\DSP\DSPW.COM D` |
| E | 20h | `C:\DSP\DSPW.COM E` |
| F | 30h, CREATE_NEW_CONSOLE | `C:\DSP\DSPW.COM F` |

`DSPW.COM` creates `C:\DSP\<case>1.TXT` as it starts, waits 36 timer
ticks (about 2 s) on INT 1Ah, creates `<case>2.TXT` and ends with 0.
For each case the probe logs how long `CreateProcessA` took, whether
the files are there as it returns, and when each appears, polling
every 50 ms. For a suspended start it polls for 3 s, logs the exit code
and a wait of 0 ms, calls `ResumeThread` on the thread handle and logs
what it gives, then polls again. Last, it waits up to 15 s for the
process and logs the wait's result and the exit code. The log is
`C:\DSP\DSP.TXT`.

`build.cmd` builds `DOSSUSP.EXE` with Visual Studio 2019's compiler
(14.29) in an x86 developer command prompt, without the C runtime, and
sets its subsystem version to 4.0 with
`fixtures/probe-kernel32-win98/subsys.py`. It builds `DSPW.COM` with
FASM 1.73.

## The runs

Windows 98 SE (GetVersion C0000A04) ran in 86Box 6.0 on the standard
machine of [guest-probes.md](../../docs/guest-probes.md), from a copy
of an installed disk image, and rust-dos ran the same program on its
built-in Windows 98 SE at the same time:

```
rust-dos-lock shared --name guest-probe-dossusp -- \
    python tools/guest_probe.py --kind windows --image w98se.img \
    --put fixtures/probe-dos-child-suspended/dossusp.exe='C:\DSP\DOSSUSP.EXE' \
    --put fixtures/probe-dos-child-suspended/dspw.com='C:\DSP\DSPW.COM' \
    --run 'C:\DSP\DOSSUSP.EXE' --log 'C:\DSP\DSP.TXT' --done done \
    --timeout 300 \
    --out fixtures/probe-dos-child-suspended/results-win98se-86box.txt \
    --rust-dos RUST_DOS_EXE \
    --rust-dos-out fixtures/probe-dos-child-suspended/results-rust-dos-main.txt
```

The logs are `results-win98se-86box.txt`, `results-rust-dos-main.txt`
(main at a4f78dcf0) and `results-rust-dos-branch.txt` (the branch at
526e649bf), with CRLF turned into LF. On the branch `CreateProcessA`
returns at once, and the DOS program starts when the caller first
sleeps. It runs to its end while the caller stands still, so both files
appear together, about 1977 ms after `CreateProcessA` returns.

## Results

- In every case `CreateProcessA` returns before the DOS program has
  run: neither file is there, and the caller's polling sees the first
  appear 93 to 425 ms later. In cases C to F the second appears about
  2 s after the first. The caller goes on running while the DOS
  program runs.
- CREATE_SUSPENDED doesn't hold a DOS program. In cases A, B and C the
  program starts at once all the same. In case A, which goes through
  COMMAND.COM, the exit code is 103h (STILL_ACTIVE) and a wait times
  out while it runs.
- `ResumeThread` of the DOS program's thread gives FFFFFFFFh. It logs
  error 2, which may be left by the probe's earlier `DeleteFileA` calls
  on files that aren't there; the probe doesn't settle which (#4218).
- The process's handle is signaled when the program ends, and its exit
  code is 0, which is also DSPW's own (#4218).
- In case B the second file appears 26 ms after the first. In case A it
  doesn't appear within the 3 s the probe polls before `ResumeThread`,
  and it is there after. The probe doesn't show whether the program was
  held until then or only slow (#4218).

On main, `CreateProcessA` returns only once the DOS program has ended,
after about 2 s, with both files there, and the exit code is 0 before
the wait. `ResumeThread` gives FFFFFFFFh there too.

## Polling: `dospoll.c`

`dospoll.c` (DOSPOLL.EXE, built by `build.cmd` too) starts `DSPW.COM`
seven times with `CreateProcessA` and looks at it as a program that
never blocks would:

| Case | Flags | What it does after `CreateProcessA` |
|------|-------|-------------------------------------|
| G | 20h | GetExitCodeProcess and a wait of 0 ms at once |
| H | 2Ch | the same |
| I | 20h | a loop of GetExitCodeProcess and Sleep(0) |
| J | 20h | a loop of WaitForSingleObject with a timeout of 0 |
| K | 20h | a loop of PeekMessage with PM_REMOVE |
| L | 20h | a loop that looks for the files and calls nothing else |
| M | 20h | the same, while a second thread never blocks |

Each loop runs until it sees the program end (I, J) or its second file
(K, L, M), for up to 10 s, and logs when each file appears and after how
many passes. The log is `C:\DSP\POLL.TXT`. It ran as `DOSSUSP.EXE` did,
with `--put` of `dospoll.exe` and `dspw.com`, `--run
'C:\DSP\DOSPOLL.EXE'` and `--log 'C:\DSP\POLL.TXT'`; the logs are
`results-poll-win98se-86box.txt` and `results-poll-rust-dos-main.txt`
(main at 8a1fed406).

On Windows 98 SE:

- Right after `CreateProcessA`, in cases G and H, the exit code is
  103h (STILL_ACTIVE), a wait of 0 ms times out (102h), and the first
  file isn't there.
- Each loop sees the program run beside it: the first file appears 64
  to 236 ms after the start and the second about 2 s after the start,
  on a later pass, and the loops in I and J see the program end. None
  of them blocks.

On main, `CreateProcessA` returns once the program has ended, so every
loop finds both files and the end on its first pass.

On the branch (`results-poll-rust-dos-branch.txt`, at 526e649bf),
`CreateProcessA` returns at once, and G and H give what Windows 98 SE
gives. In I to M nothing waits, so the program starts a second after
`CreateProcessA` (`START_DELAY` in `src/win32/dosvm.rs`) and runs to
its end. Each loop then finds the files and the end after 2966 ms. K and
M find only file 2, since the whole program ran between two of their
looks.

## A batch file that deletes its creator: `dosself.c`

`dosself.c` (DOSSELF.EXE, built by `build.cmd` too) ends as the setups of
#4154 do. It runs a copy of itself that starts a batch file through
COMMAND.COM with the flags 2Ch, stays busy for a time and ends. The
batch file deletes the copy in a loop until it is gone, and then makes a
file. It ran as the others did, with `--put` of `dosself.exe`, `--run
'C:\DSP\DOSSELF.EXE'` and `--log 'C:\DSP\SELF.TXT'`, and the log is
`results-self-win98se-86box.txt`.

On Windows 98 SE the batch file ends soon after the copy, however long
the copy goes on. Times are from `CreateProcessA`'s return:

| The copy is busy for | It ends after | The batch file ends after |
|----------------------|---------------|---------------------------|
| 0 ms | 1 ms | 432 ms |
| 200 ms | 244 ms | 312 ms |
| 500 ms | 549 ms | 788 ms |
| 1000 ms | 1013 ms | 1028 ms |
| 3000 ms | 3002 ms | 3016 ms |

On main the batch file runs inside `CreateProcessA`, so the copy never
ends and the batch file loops for ever.

On the branch (`results-self-rust-dos-branch.txt`, at 526e649bf) the
copies that are busy for up to 1000 ms end, and each batch file ends
20 ms later. The copy that is busy for 3000 ms never ends: the batch
file starts a second after `CreateProcessA` and loops, as on main. The
log stops there.
