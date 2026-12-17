@echo off
rem Builds AMPRB.EXE in this folder from an x86 Visual Studio developer prompt,
rem and sets its subsystem version to 4.0 for Windows 98 SE.
cl /nologo /Od /GS- amprb.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib ole32.lib ddraw.lib /OUT:amprb.exe
python ..\probe-kernel32-win98\subsys.py amprb.exe
