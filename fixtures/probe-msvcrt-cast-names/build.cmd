@echo off
rem Builds CASTPRB.EXE in this folder, from an x86 developer command
rem prompt of Visual Studio 2019 (cl, link, INCLUDE and LIB set, as
rem vcvars32.bat sets them), and sets its subsystem version to 4.0, which
rem Windows 98 needs, with the script of probe-kernel32-win98. Python
rem runs it.
cl /nologo /Od /GS- castprb.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib version.lib /OUT:castprb.exe
python ..\probe-kernel32-win98\subsys.py castprb.exe
