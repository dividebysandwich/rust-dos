@echo off
rem Builds WMFREC.EXE in this folder from an x86 developer command
rem prompt of Visual Studio (cl, link, INCLUDE and LIB set), and sets its
rem subsystem version to 4.0, which Windows 98 needs.
cl /nologo /O1 /arch:IA32 /GS- /Zl wmfrec.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib /OUT:wmfrec.exe
python ..\probe-kernel32-win98\subsys.py wmfrec.exe
