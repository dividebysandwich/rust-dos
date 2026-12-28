@echo off
rem Builds CDREAD.EXE in this folder, from an x86 developer command prompt
rem of Visual Studio 2019, and sets its subsystem version to 4.0, which
rem Windows 98 needs, and CDREADD.EXE, the DOS program, with Open Watcom
rem (WATCOM and INCLUDE set, its binnt64 folder on PATH).
cl /nologo /Od /GS- cdread.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib winmm.lib /OUT:cdread.exe
python ..\probe-kernel32-win98\subsys.py cdread.exe
wcl -q -bt=dos -ms -3 -fe=cdreadd.exe cdreadd.c
