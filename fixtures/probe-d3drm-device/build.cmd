@echo off
cl /nologo /Od /GS- "%~dp0device.c" /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib dxguid.lib uuid.lib /OUT:device.exe || exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" device.exe || exit /b 1
