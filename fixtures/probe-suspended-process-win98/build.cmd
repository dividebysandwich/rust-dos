@echo off
rem Builds SUSPDLL.DLL and SUSPRB.EXE in this folder, from an x86
rem developer command prompt of Visual Studio 2019 (cl, link, INCLUDE and
rem LIB set), and sets their subsystem version to 4.0, which Windows 98
rem needs, with the script of probe-kernel32-win98. Python runs it.
cl /nologo /Od /GS- /LD suspdll.c /link /NODEFAULTLIB /ENTRY:entry /BASE:0x10000000 /FIXED /SAFESEH:NO kernel32.lib /OUT:suspdll.dll
cl /nologo /Od /GS- susprb.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib suspdll.lib /OUT:susprb.exe
python ..\probe-kernel32-win98\subsys.py suspdll.dll
python ..\probe-kernel32-win98\subsys.py susprb.exe
