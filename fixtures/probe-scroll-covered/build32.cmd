@echo off
rem Builds SCRCOV32.EXE and SCREDG32.EXE in this folder, from an x86
rem developer command prompt of Visual Studio 2019 (cl, link, INCLUDE and
rem LIB set), and sets their subsystem version to 4.0, which Windows 98 needs. Python runs
rem subsys.py.
cl /nologo /Od /GS- scrcover.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib /OUT:scrcov32.exe
cl /nologo /Od /GS- /DEDGE scrcover.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib /OUT:scredg32.exe
python ..\probe-kernel32-win98\subsys.py scrcov32.exe
python ..\probe-kernel32-win98\subsys.py scredg32.exe
del scrcover.obj
