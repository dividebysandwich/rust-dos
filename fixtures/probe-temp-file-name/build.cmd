@echo off
rem Builds TMPNAM.EXE and D.DLL here, from an x86 developer command prompt
rem of Visual Studio 2019 (cl, link, INCLUDE and LIB set), and sets their
rem subsystem version to 4.0, which Windows 98 needs, with the script of
rem probe-kernel32-win98. Python runs it.
cl /nologo /Od /GS- /Oi- tmpnam.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:tmpnam.exe
python ..\probe-kernel32-win98\subsys.py tmpnam.exe
cl /nologo /Od /GS- d.c /link /DLL /NODEFAULTLIB /ENTRY:start /SAFESEH:NO /OUT:d.dll
python ..\probe-kernel32-win98\subsys.py d.dll
