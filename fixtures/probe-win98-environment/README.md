# The environment Windows 98 SE gives a Win32 program

This probe was for #4189. FIFA 2001 Major League Soccer's setup helper
builds the path of regsvr32 from `getenv("WINDIR")`, and on the built-in
Windows, whose environment had no `windir`, it showed "regsvr32 Not
Found" with `(null)\system32\regsvr32.exe`.

`envprb.c` logs every string of the block that GetEnvironmentStrings
returns, then what GetEnvironmentVariableA returns for `windir`,
`WINDIR`, `winbootdir` and `WINBOOTDIR`. The log is
`C:\ENVPRB\ENVPRB.TXT`. `build.cmd` builds `ENVPRB.EXE` with Visual
Studio 2019's compiler in an x86 developer command prompt, without the C
runtime, and sets its subsystem version to 4.0 with
`fixtures/probe-kernel32-win98/subsys.py`.

It ran on a Windows 98 SE image with an empty `AUTOEXEC.BAT` and
`CONFIG.SYS`, in 86Box 6.0 on the script's standard machine, started
from `WIN.INI`, with this command (`W98SE.img` stands for the image):

```
python tools/guest_probe.py --kind windows --image W98SE.img --86box 86Box.exe --put fixtures/probe-win98-environment/envprb.exe='C:\ENVPRB\ENVPRB.EXE' --run 'C:\ENVPRB\ENVPRB.EXE' --log 'C:\ENVPRB\ENVPRB.TXT' --done done --out fixtures/probe-win98-environment/results-win98se-86box.txt
```

`results-win98se-86box.txt` is its log there. `results-rust-dos.txt` is
its log on the built-in Windows 98 SE of commit d7e1ae6da, which adds
the variables: the same command with `--no-86box`, `--rust-dos` and
`--rust-dos-out` in place of `--86box` and `--out`.

What it shows:

- With nothing in `AUTOEXEC.BAT`, Windows 98 SE's environment has
  `TMP` and `TEMP` (C:\WINDOWS\TEMP), `PROMPT=$p$g`,
  `winbootdir=C:\WINDOWS`, `PATH=C:\WINDOWS;C:\WINDOWS\COMMAND`,
  `COMSPEC=C:\WINDOWS\COMMAND.COM` and `windir=C:\WINDOWS`, in that
  order, and `BLASTER` last. It doesn't show which part of Windows sets
  them, or which of them a line in `AUTOEXEC.BAT` can change.
- `windir` and `winbootdir` are in lowercase in the block, and
  GetEnvironmentVariableA finds them whatever the case of the name it
  is given.
