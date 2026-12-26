@echo off
rem Builds DDTEXT.EXE and DDGIVE.EXE in this folder, from an x86
rem developer command prompt of Visual Studio 2019 (cl, link, INCLUDE and
rem LIB set), and sets their subsystem version to 4.0, which Windows 98
rem needs, with the script of probe-kernel32-win98. Python runs it.
rem DirectDrawCreate is found with GetProcAddress, so no import library of
rem DirectDraw is needed.
cl /nologo /Od /GS- ddtext.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib advapi32.lib uuid.lib /OUT:ddtext.exe
python ..\probe-kernel32-win98\subsys.py ddtext.exe
cl /nologo /Od /GS- ddgive.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib advapi32.lib uuid.lib /OUT:ddgive.exe
python ..\probe-kernel32-win98\subsys.py ddgive.exe
