@echo off
cl /nologo /Od /GS- "%~dp0rm.c" /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:rm.exe || exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" rm.exe || exit /b 1
cl /nologo /Od /GS- "%~dp0surf.c" /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:surf.exe || exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" surf.exe || exit /b 1
