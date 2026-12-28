@echo off
rem Run in the Visual Studio 2019 x86 developer command prompt.
cd /d "%~dp0"
cl /nologo /Od /GS- /DPROBE_WIN32 lzeof.c /link /NODEFAULTLIB /ENTRY:start ^
    /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib ^
    /OUT:LZEOF32.EXE
if errorlevel 1 exit /b %errorlevel%
python ..\probe-kernel32-win98\subsys.py LZEOF32.EXE
