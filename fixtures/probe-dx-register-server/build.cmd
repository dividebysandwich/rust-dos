@echo off
rem Builds REGDX.EXE in this folder, from an x86 developer command prompt
rem of Visual Studio 2019 (cl, link, INCLUDE and LIB set), and sets its
rem subsystem version to 4.0, which Windows 98 needs, with the script of
rem probe-dpnh-win98. No C runtime. Python runs the script.
cl /nologo /Od /GS- regdx.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /SAFESEH:NO kernel32.lib advapi32.lib user32.lib /OUT:regdx.exe || exit /b 1
python ..\probe-dpnh-win98\subsys.py regdx.exe
del /q *.obj
