@echo off
rem Builds MCIKEY.EXE in this folder, from an x86 developer command prompt
rem of Visual Studio (cl, link, INCLUDE and LIB set), and sets its
rem subsystem version to 4.0, which Windows 98 needs, with the script of
rem probe-kernel32-win98, and writes T.AVI with make_avi.py. Python runs
rem both.
cl /nologo /Od /GS- mcikey.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib winmm.lib /OUT:mcikey.exe
python ..\probe-kernel32-win98\subsys.py mcikey.exe
python make_avi.py
