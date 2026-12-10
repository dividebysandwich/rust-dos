@echo off
rem Builds LOCKP.EXE and DOSDEL.COM in this folder, from an x86 developer
rem command prompt of Visual Studio 2019 (cl, link, INCLUDE and LIB set)
rem with fasm on PATH. LOCKP.EXE's subsystem version is set to 4.0, which
rem Windows 98 needs, with the script of probe-kernel32-win98 (Python
rem runs it). /arch:IA32 keeps SSE out of the code, as Windows 98 does
rem not turn SSE on.
cl /nologo /Od /GS- /arch:IA32 lockp.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:lockp.exe
python ..\probe-kernel32-win98\subsys.py lockp.exe
fasm dosdel.asm dosdel.com
