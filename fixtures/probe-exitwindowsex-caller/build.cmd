@echo off
rem Builds EWXQ.EXE and EWXR.EXE in this folder, from an x86 developer
rem command prompt of Visual Studio (cl, link, INCLUDE and LIB set), and
rem sets their subsystem versions to 4.0, which Windows 98 needs, with the
rem script of probe-kernel32-win98. Python runs it.
cl /nologo /Od /GS- ewxq.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:ewxq.exe
python ..\probe-kernel32-win98\subsys.py ewxq.exe
cl /nologo /Od /GS- ewxr.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:ewxr.exe
python ..\probe-kernel32-win98\subsys.py ewxr.exe
