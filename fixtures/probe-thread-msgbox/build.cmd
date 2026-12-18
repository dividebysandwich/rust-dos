@echo off
rem Builds MSGBOX.EXE, CREATED.EXE and FIRST.EXE in this folder from an
rem x86 developer command prompt of Visual Studio (cl, link, INCLUDE and
rem LIB set), and sets their subsystem version to 4.0, which Windows 98
rem needs.
cl /nologo /O1 /GS- /Zl msgbox.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:msgbox.exe
python ..\probe-kernel32-win98\subsys.py msgbox.exe
cl /nologo /O1 /GS- /Zl created.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:created.exe
python ..\probe-kernel32-win98\subsys.py created.exe
cl /nologo /O1 /GS- /Zl first.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:first.exe
python ..\probe-kernel32-win98\subsys.py first.exe
