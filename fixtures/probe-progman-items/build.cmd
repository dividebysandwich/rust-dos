@echo off
rem Use the Visual Studio 2019 x86 developer prompt from the build directory.
cl /nologo /Od /GS- "%~dp0group.c" /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:group.exe
if errorlevel 1 exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" group.exe
