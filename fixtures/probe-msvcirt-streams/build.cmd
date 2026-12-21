@echo off
rem Builds IRTPRB.EXE, and IRTGUI.EXE from the same source, in this
rem folder, from an x86 developer command prompt of Visual Studio 2019
rem (cl, link, INCLUDE and LIB set), and sets their subsystem version to
rem 4.0, which Windows 98 needs, with the script of probe-dpnh-win98. No
rem C runtime. Python runs the script.
cl /nologo /Od /GS- irtprb.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:CONSOLE /SAFESEH:NO kernel32.lib version.lib /OUT:irtprb.exe || exit /b 1
python ..\probe-dpnh-win98\subsys.py irtprb.exe
cl /nologo /Od /GS- /DGUI irtprb.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /SAFESEH:NO kernel32.lib version.lib /OUT:irtgui.exe || exit /b 1
python ..\probe-dpnh-win98\subsys.py irtgui.exe
del /q *.obj
