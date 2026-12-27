@echo off
cl /nologo /Od /GS- "%~dp0shades.c" /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:shades.exe || exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" shades.exe || exit /b 1
