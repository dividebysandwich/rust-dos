@echo off
rem Builds IMGSHAPE.EXE in this folder, from an x86 developer command
rem prompt of Visual Studio 2019, and sets its subsystem version to 4.0,
rem which Windows 95 and 98 need. Python runs the script that does.
cl /nologo /Od /GS- imgshape.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:imgshape.exe
python ..\probe-kernel32-win98\subsys.py imgshape.exe
