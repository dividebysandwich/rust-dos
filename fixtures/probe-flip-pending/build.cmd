@echo off
cl /nologo /Od /GS- /arch:IA32 "%~dp0flippend.c" /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib ddraw.lib /OUT:flippend.exe || exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" flippend.exe
