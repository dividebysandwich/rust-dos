@echo off
rem Builds URLPRB.EXE in this folder, from an x86 developer command prompt
rem of Visual Studio 2019 (cl, link, INCLUDE and LIB set). The script of
rem probe-kernel32-win98 sets its subsystem version to 4.0 for Windows 98.
cl /nologo /Od /GS- urlprb.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:CONSOLE /FIXED /SAFESEH:NO kernel32.lib user32.lib ole32.lib /OUT:urlprb.exe
python ..\probe-kernel32-win98\subsys.py urlprb.exe
