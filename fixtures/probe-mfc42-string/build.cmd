@echo off
setlocal
if "%~1"=="" exit /b 1
rc /nologo /fo prb.res "%~dp0prb.rc" || exit /b 1
cl /nologo /Od /GS- "%~dp0prb.c" prb.res /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:prb.exe || exit /b 1
python "%~1/fixtures/probe-kernel32-win98/subsys.py" prb.exe
