@echo off
rem Builds MSGBOX.EXE and CREATED.EXE in this folder from an x86
rem developer command prompt of Visual Studio (cl, link, INCLUDE and LIB
rem set), and sets their
rem subsystem version to 4.0, which Windows 98 needs.
cl /nologo /O1 /GS- /Zl msgbox.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:msgbox.exe
python ..\probe-kernel32-win98\subsys.py msgbox.exe
cl /nologo /O1 /GS- /Zl created.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:created.exe
python ..\probe-kernel32-win98\subsys.py created.exe
