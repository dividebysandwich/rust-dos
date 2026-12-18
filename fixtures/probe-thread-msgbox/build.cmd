@echo off
rem Builds MSGBOX.EXE in this folder from an x86 developer command prompt
rem of Visual Studio (cl, link, INCLUDE and LIB set), and sets its
rem subsystem version to 4.0, which Windows 98 needs.
cl /nologo /O1 /GS- /Zl msgbox.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:msgbox.exe
python ..\probe-kernel32-win98\subsys.py msgbox.exe
