@echo off
rem Builds DOSSUSP.EXE and DSPW.COM in this folder: DOSSUSP.EXE from an
rem x86 developer command prompt of Visual Studio 2019 (cl, link, INCLUDE
rem and LIB set), with its subsystem version set to 4.0, which Windows 98
rem needs, by the script of probe-kernel32-win98 (Python runs it), and
rem DSPW.COM with FASM.
cl /nologo /Od /GS- dossusp.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:dossusp.exe
python ..\probe-kernel32-win98\subsys.py dossusp.exe
fasm dspw.asm dspw.com
