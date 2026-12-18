@echo off
rem Builds REGPROBE.EXE and REGDLL.DLL in this folder, from an x86
rem developer command prompt of Visual Studio (cl, rc, link, INCLUDE and
rem LIB set), and sets their subsystem version to 4.0, which Windows 98
rem needs, with the script of probe-kernel32-win98. Python runs it.
cl /nologo /Od /GS- regprobe.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib advapi32.lib /OUT:regprobe.exe
rc /nologo regdll.rc
cl /nologo /Od /GS- /LD regdll.c regdll.res /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /SAFESEH:NO /NOIMPLIB kernel32.lib /OUT:regdll.dll
python ..\probe-kernel32-win98\subsys.py regprobe.exe
python ..\probe-kernel32-win98\subsys.py regdll.dll
