@echo off
rem Builds MSGBOX.EXE, CREATED.EXE, FIRST.EXE, OWNED.EXE and GONE.EXE in this
rem folder from an x86 developer command prompt of Visual Studio (cl, link,
rem INCLUDE and LIB set), and sets their subsystem version to 4.0, which
rem Windows 98 needs.
cl /nologo /O1 /GS- /Zl msgbox.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:msgbox.exe
python ..\probe-kernel32-win98\subsys.py msgbox.exe
cl /nologo /O1 /GS- /Zl created.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:created.exe
python ..\probe-kernel32-win98\subsys.py created.exe
cl /nologo /O1 /GS- /Zl first.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:first.exe
python ..\probe-kernel32-win98\subsys.py first.exe
cl /nologo /O1 /GS- /Zl owned.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:owned.exe
python ..\probe-kernel32-win98\subsys.py owned.exe
cl /nologo /O1 /GS- /Zl gone.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:gone.exe
python ..\probe-kernel32-win98\subsys.py gone.exe
