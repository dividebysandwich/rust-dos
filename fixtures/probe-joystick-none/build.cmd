@echo off
rem Builds JOYNONE.EXE in this folder, from an x86 developer command
rem prompt of Visual Studio 2019 (cl, link, INCLUDE and LIB set), and
rem sets its subsystem version to 4.0, which Windows 98 needs, with the
rem script of probe-kernel32-win98. Python runs it. WINMM's functions
rem are found with GetProcAddress, so no import library of it is needed.
cl /nologo /Od /GS- joynone.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:joynone.exe
python ..\probe-kernel32-win98\subsys.py joynone.exe
