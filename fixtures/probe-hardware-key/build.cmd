@echo off
cl /nologo /Od /GS- "%~dp0hwkey.c" /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib advapi32.lib /OUT:hwkey.exe || exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" hwkey.exe
