@echo off
rem Builds URLPRB.EXE and URLSAVE.EXE in this folder, from an x86
rem developer command prompt of Visual Studio 2019 (cl, link, INCLUDE and
rem LIB set). The script of probe-kernel32-win98 sets their subsystem
rem version to 4.0 for Windows 98.
cl /nologo /Od /GS- urlprb.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:CONSOLE /FIXED /SAFESEH:NO kernel32.lib user32.lib ole32.lib /OUT:urlprb.exe
python ..\probe-kernel32-win98\subsys.py urlprb.exe
cl /nologo /Od /GS- urlsave.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:CONSOLE /FIXED /SAFESEH:NO kernel32.lib user32.lib ole32.lib /OUT:urlsave.exe
python ..\probe-kernel32-win98\subsys.py urlsave.exe
