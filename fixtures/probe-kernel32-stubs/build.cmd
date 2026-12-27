@echo off
rem Builds K32STB.EXE in this folder, from an x86 developer command prompt
rem of Visual Studio 2019 (cl, link, INCLUDE and LIB set), and sets its
rem subsystem version to 4.0, which Windows 95 and 98 need, with the
rem script of probe-kernel32-win98. Python runs it.
cl /nologo /Od /GS- k32stb.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:CONSOLE /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:k32stb.exe
python ..\probe-kernel32-win98\subsys.py k32stb.exe
