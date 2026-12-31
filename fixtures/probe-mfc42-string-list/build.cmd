@echo off
cl /nologo /c /Od /GS- /arch:IA32 "%~dp0calls.c" || exit /b 1
link /nologo calls.obj /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib /OUT:calls.exe || exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" calls.exe || exit /b 1
