@echo off
rem Run from an x86 Visual Studio 2019 developer command prompt.
cl /nologo /O1 /GS- /Zl "%~dp0shellerr.c" /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib advapi32.lib shell32.lib ole32.lib /OUT:shellerr.exe
if errorlevel 1 exit /b %errorlevel%
python "%~dp0..\probe-kernel32-win98\subsys.py" shellerr.exe
