@echo off
python "%~dp0icons.py" || exit /b 1
rc /nologo test.rc || exit /b 1
cl %1 /nologo /Od /GS- "%~dp0caption.c" test.res /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib /OUT:caption.exe || exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" caption.exe || exit /b 1
