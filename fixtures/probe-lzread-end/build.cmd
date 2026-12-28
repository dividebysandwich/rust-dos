@echo off
rem Run in the Visual Studio 2019 x86 developer command prompt.
setlocal
cd /d "%~dp0"
set "LZ_SOURCE=lzeof.c"
set "LZ_PROGRAM=LZEOF32.EXE"
if /I "%~1"=="window" (
    set "LZ_SOURCE=lzwindow.c"
    set "LZ_PROGRAM=LZWIN32.EXE"
)
if /I "%~1"=="edge" (
    set "LZ_SOURCE=lzedge.c"
    set "LZ_PROGRAM=LZEDGE32.EXE"
)
cl /nologo /Od /GS- /DPROBE_WIN32 "%LZ_SOURCE%" /link /NODEFAULTLIB /ENTRY:start ^
    /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib ^
    /OUT:"%LZ_PROGRAM%"
if errorlevel 1 exit /b %errorlevel%
python ..\probe-kernel32-win98\subsys.py "%LZ_PROGRAM%"
