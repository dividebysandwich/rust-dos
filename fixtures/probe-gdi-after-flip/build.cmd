@echo off
cl /nologo /Od /GS- "%~dp0flipdib.c" /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib ddraw.lib vfw32.lib /OUT:flipdib.exe || exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" flipdib.exe
