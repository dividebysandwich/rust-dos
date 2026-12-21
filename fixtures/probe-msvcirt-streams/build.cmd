@echo off
rem Builds IRTPRB.EXE in this folder, from an x86 developer command
rem prompt of Visual Studio 2019 (cl, link, INCLUDE and LIB set), and
rem sets its subsystem version to 4.0, which Windows 98 needs, with the
rem script of probe-dpnh-win98. No C runtime. Python runs the script.
cl /nologo /Od /GS- irtprb.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:CONSOLE /SAFESEH:NO kernel32.lib version.lib /OUT:irtprb.exe || exit /b 1
python ..\probe-dpnh-win98\subsys.py irtprb.exe
del /q *.obj
