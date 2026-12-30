@echo off
rem Builds MCIPAL32.EXE in this folder, from an x86 developer command prompt
rem of Visual Studio 2019 (cl, link, INCLUDE and LIB set), and sets its
rem subsystem version to 4.0, which Windows 98 needs. Python runs subsys.py.
cl /nologo /Od /GS- mcipal.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib winmm.lib /OUT:mcipal32.exe
python ..\probe-kernel32-win98\subsys.py mcipal32.exe
del mcipal.obj
