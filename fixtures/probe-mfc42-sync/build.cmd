@echo off
cl /nologo /Od /GS- "%~dp0prb.c" /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO gdi32.lib advapi32.lib kernel32.lib user32.lib /OUT:prb.exe || exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" prb.exe
