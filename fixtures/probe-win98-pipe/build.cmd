@echo off
rem Run in an x86 Visual Studio developer prompt. Pass the output folder.
cd /d "%~dp0"
cl /nologo /Od /GS- /Fo"%~1\pipe.obj" pipe.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:"%~1\pipe.exe"
if errorlevel 1 exit /b 1
python ..\probe-kernel32-win98\subsys.py "%~1\pipe.exe"
if errorlevel 1 exit /b 1
cl /nologo /Od /GS- /Fo"%~1\pipe.obj" pipe.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:CONSOLE /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:"%~1\pipecon.exe"
if errorlevel 1 exit /b 1
python ..\probe-kernel32-win98\subsys.py "%~1\pipecon.exe"
