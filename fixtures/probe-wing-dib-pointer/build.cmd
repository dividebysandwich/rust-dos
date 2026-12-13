@echo off
rem Builds WING32P.EXE in this folder from an x86 developer command
rem prompt of Visual Studio 2019 (cl, link, INCLUDE and LIB set), with
rem its subsystem version set to 4.0, which Windows 98 needs, by the
rem script of probe-kernel32-win98 (Python runs it). build.sh builds
rem WINGDIB.EXE.
cl /nologo /Od /GS- wing32p.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib /OUT:wing32p.exe
python ..\probe-kernel32-win98\subsys.py wing32p.exe
