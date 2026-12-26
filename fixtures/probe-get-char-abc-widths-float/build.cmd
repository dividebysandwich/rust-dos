@echo off
rem Builds ABCF.EXE in this folder, from an x86 developer command prompt
rem of Visual Studio 2019 (cl, link, INCLUDE and LIB set), and sets its
rem subsystem version to 4.0, which Windows 98 needs, with the script of
rem probe-kernel32-win98. Python runs it. /arch:IA32 keeps SSE out of
rem the code, as Windows 98 does not turn SSE on.
cl /nologo /Od /GS- /arch:IA32 abcf.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib /OUT:abcf.exe
python ..\probe-kernel32-win98\subsys.py abcf.exe
