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
0e26fdae5, which starts the DOS program when the caller first waits or
asks for its exit code: each file appears about 1977 ms after
`CreateProcessA` returns, the two at once), with CRLF turned into LF.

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
five times with `CreateProcessA` and looks at it as a program that
never blocks would:

| Case | Flags | What it does after `CreateProcessA` |
|------|-------|-------------------------------------|
| G | 20h | GetExitCodeProcess and a wait of 0 ms at once |
| H | 2Ch | the same |
| I | 20h | a loop of GetExitCodeProcess and Sleep(0) |
| J | 20h | a loop of WaitForSingleObject with a timeout of 0 |
| K | 20h | a loop of PeekMessage with PM_REMOVE |

Each loop runs until it sees the program end (I, J) or its second file
(K), for up to 10 s, and logs when each file appears and after how many
passes. The log is `C:\DSP\POLL.TXT`. It ran as `DOSSUSP.EXE` did,
with `--put` of `dospoll.exe` and `dspw.com`, `--run
'C:\DSP\DOSPOLL.EXE'` and `--log 'C:\DSP\POLL.TXT'`; the logs are
`results-poll-win98se-86box.txt`, `results-poll-rust-dos-main.txt`
(main at 0bc4c0cf2) and `results-poll-rust-dos-branch.txt` (this
branch).

On Windows 98 SE:

- Right after `CreateProcessA`, in cases G and H, the exit code is
  103h (STILL_ACTIVE), a wait of 0 ms times out (102h), and the first
  file isn't there.
- Each loop sees the program run beside it: the first file appears 113
  to 448 ms after the start and the second about 2 s after it, and the
  loops in I and J see the program end. None of them blocks.

On main, `CreateProcessA` returns once the program has ended, so every
loop finds both files and the end on its first pass.
