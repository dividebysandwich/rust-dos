@echo off
setlocal
set ws=wsock32.lib
if "%SE4_WS2%"=="1" set ws=ws2_32.lib
cl /nologo /Od /GS- "%~dp0prb.c" /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib %ws% /OUT:prb.exe || exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" prb.exe
