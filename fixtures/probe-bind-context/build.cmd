@echo off
rem Builds BINDCTX.EXE in this folder from an x86 developer command
rem prompt of Visual Studio (cl, link, INCLUDE and LIB set), and sets its
rem subsystem version to 4.0, which Windows 98 needs.
cl /nologo /O1 /GS- /Zl bindctx.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib ole32.lib /OUT:bindctx.exe
python ..\probe-kernel32-win98\subsys.py bindctx.exe
