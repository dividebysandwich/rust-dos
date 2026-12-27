@echo off
setlocal
rc /nologo /fo prb.res "%~dp0prb.rc" || exit /b 1
cl /nologo /Od /GS- /arch:IA32 "%~dp0prb.c" prb.res /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib /OUT:prb.exe || exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" prb.exe
