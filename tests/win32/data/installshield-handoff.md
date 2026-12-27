# InstallShield 32-bit engine handoff

The Gungan Frontier v1.0 has a Win16 InstallShield launcher. The CD
launcher starts it from a directory whose name contains spaces. This
probe passes the same long setup path and working directory to
`CreateProcessA`, reads the temporary engine INI, and looks for the
setup window.

Build from an x86 Visual Studio developer prompt in this directory:

```cmd
cl /nologo /O1 /GS- /Zl installshield-handoff.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:handoff.exe
python ..\..\..\fixtures\probe-kernel32-win98\subsys.py handoff.exe
```

In 86Box 6.0, boot Windows 98 SE on an AX6BC with a Pentium II
350 MHz and 128 MB. Mount the game's Windows CD read-only as D:.
Run `C:\HANDOFF.EXE` once Windows starts. The reference run used the
`shell=` line of `SYSTEM.INI` on a private copy of the system disk.
The probe writes `C:\HANDOFF.TXT`.

`installshield-handoff-win98se.txt` is that file from the reference
run. Its second line is the engine INI's argument line: both `-f` and
`-x1` name the CD directory by its 8.3 names. The aliases' spelling can
differ between CD drivers. Windows 98's CDFS made `LUCASL~5` from the
Joliet name, where rust-dos uses the disc's ISO 9660 name, `LUCASLEA`.
The `launcher` module's tests check both a host folder's and a CD's.
