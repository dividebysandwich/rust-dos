@echo off
rem Builds GDTLET.EXE and GDTDEEP.EXE in this folder, from an x86
rem developer command prompt of Visual Studio 2019 (cl, link, INCLUDE and
rem LIB set). The script of probe-kernel32-win98 sets their subsystem
rem version to 4.0 for Windows 98.
cl /nologo /Od /GS- gdtlet.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:CONSOLE /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:gdtlet.exe
python ..\probe-kernel32-win98\subsys.py gdtlet.exe
cl /nologo /Od /GS- gdtdeep.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:CONSOLE /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:gdtdeep.exe
python ..\probe-kernel32-win98\subsys.py gdtdeep.exe
