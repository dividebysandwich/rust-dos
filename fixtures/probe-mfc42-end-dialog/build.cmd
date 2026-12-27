@echo off
rc /nologo /fo test.res "%~dp0test.rc" || exit /b 1
cl /nologo /Od /GS- "%~dp0prb.c" test.res /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:prb.exe || exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" prb.exe
