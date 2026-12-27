@echo off
rem Builds CDTOC.EXE, a DOS program, with Open Watcom (WATCOM and INCLUDE
rem set, its binnt or binnt64 folder on PATH), and CDW.EXE, a Windows
rem program, from an x86 developer command prompt of Visual Studio (cl,
rem link, INCLUDE and LIB set). subsys.py sets CDW.EXE's subsystem version
rem to 4.0, which Windows 98 needs.
wcl -q -bt=dos -ms -0 -fe=CDTOC.EXE cdtoc.c
cl /nologo /O1 /GS- cdw.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib winmm.lib /OUT:CDW.EXE
python ..\probe-kernel32-win98\subsys.py CDW.EXE
