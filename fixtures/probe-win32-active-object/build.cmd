@echo off
rem Run in the Visual Studio 2019 x86 developer command prompt.
cl /nologo /Od /GS- active.c /link /NODEFAULTLIB /ENTRY:start ^
    /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib ^
    ole32.lib oleaut32.lib uuid.lib /OUT:active.exe
if errorlevel 1 exit /b %errorlevel%
python ..\probe-kernel32-win98\subsys.py active.exe
