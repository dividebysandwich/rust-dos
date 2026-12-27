@echo off
rem Builds MCIPUT.EXE and MCICLI.EXE here, from an x86 developer prompt
rem of Visual Studio (cl, link, INCLUDE and LIB set), and sets its
rem subsystem version to 4.0, which Windows 98 needs, with the script of
rem probe-kernel32-win98, and writes T.AVI with make_avi.py. Python runs
rem both.
cl /nologo /Od /GS- mciput.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib winmm.lib /OUT:mciput.exe
python ..\probe-kernel32-win98\subsys.py mciput.exe
cl /nologo /Od /GS- mcicli.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib winmm.lib /OUT:mcicli.exe
python ..\probe-kernel32-win98\subsys.py mcicli.exe
python make_avi.py
