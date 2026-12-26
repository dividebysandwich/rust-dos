@echo off
rem Builds FMTMOD.EXE in this folder, from an x86 developer command prompt
rem of Visual Studio 2019 (cl, rc, link, INCLUDE and LIB set): the message
rem tables with msgtable.py, then the program, whose subsystem version
rem the script of probe-kernel32-win98 sets to 4.0 for Windows 98.
python msgtable.py
rc /nologo fmtmod.rc
cl /nologo /Od /GS- fmtmod.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:CONSOLE /FIXED /SAFESEH:NO kernel32.lib user32.lib fmtmod.res /OUT:fmtmod.exe
python ..\probe-kernel32-win98\subsys.py fmtmod.exe
