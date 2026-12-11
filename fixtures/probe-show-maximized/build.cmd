@echo off
rem Builds SMPRB.EXE and DSPRB.EXE in this folder, from an x86 developer
rem command prompt of Visual Studio (cl, link, INCLUDE and LIB set), sets
rem their subsystem version to 4.0, which Windows 98 needs, with the
rem script of probe-kernel32-win98, and writes DSPRB's film, TEST.AVI.
rem Python runs the scripts.
cl /nologo /Od /GS- smprb.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:smprb.exe
python ..\probe-kernel32-win98\subsys.py smprb.exe
cl /nologo /Od /GS- dsprb.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib ole32.lib strmiids.lib /OUT:dsprb.exe
python ..\probe-kernel32-win98\subsys.py dsprb.exe
python mkavi.py TEST.AVI
