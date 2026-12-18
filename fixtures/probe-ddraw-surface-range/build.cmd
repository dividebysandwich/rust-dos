@echo off
rem Builds DDRANGE.EXE in this folder, from an x86 developer command prompt
rem of Visual Studio 2019 (cl, link, INCLUDE and LIB set), and sets its
rem subsystem version to 4.0, which Windows 98 needs, with the script of
rem probe-kernel32-win98. Python runs it. DirectDrawCreate is found with
rem GetProcAddress, so no import library of DirectDraw is needed.
cl /nologo /Od /GS- ddrange.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib uuid.lib /OUT:ddrange.exe
python ..\probe-kernel32-win98\subsys.py ddrange.exe
