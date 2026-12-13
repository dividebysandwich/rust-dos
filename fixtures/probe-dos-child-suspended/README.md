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
- `ResumeThread` of the DOS program's thread gives FFFFFFFFh. The error
  code it leaves (2) is the one an earlier call left: the probe calls
  `DeleteFileA` on files that aren't there.
- The process's handle is signaled when the program ends, and its exit
  code is the program's, 0.
- In case B the second file appears 26 ms after the first. The timer
  ticks of a DOS machine that hasn't had the processor for a while
  come at once when it gets it. In case A it doesn't appear within the
  3 s the probe polls before `ResumeThread`, and it is there after. The
  probe doesn't depend on their pace.

On main, `CreateProcessA` returns only once the DOS program has ended,
after about 2 s, with both files there, and the exit code is 0 before
the wait. `ResumeThread` gives FFFFFFFFh there too.
