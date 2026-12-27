@echo off
rem Builds ERAINV.EXE in this folder, from an x86 developer command prompt
rem of Visual Studio (cl, link, INCLUDE and LIB set), and sets its
rem subsystem version to 4.0, which Windows 98 needs, with the script of
rem probe-kernel32-win98. Python runs it.
cl /nologo /Od /GS- erainv.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib /OUT:erainv.exe
python ..\probe-kernel32-win98\subsys.py erainv.exe
