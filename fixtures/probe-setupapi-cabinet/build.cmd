@echo off
rem Builds SACAB.EXE in this folder, from an x86 developer command prompt
rem of Visual Studio 2019 (cl, link, INCLUDE and LIB set), and sets its
rem subsystem version to 4.0, which Windows 98 needs, with the script of
rem probe-kernel32-win98. Python runs it. mkcab.py made cabs.h.
cl /nologo /Od /GS- setupcab.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib setupapi.lib /OUT:sacab.exe
python ..\probe-kernel32-win98\subsys.py sacab.exe
