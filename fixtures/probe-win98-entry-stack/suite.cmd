@echo off
call :build gui WINDOWS "1048576,4096" prb || exit /b 1
call :build small WINDOWS "65536,4096" prb || exit /b 1
call :build commit WINDOWS "1048576,16384" prb || exit /b 1
call :build cons CONSOLE "1048576,4096" prb || exit /b 1
call :build launch CONSOLE "1048576,4096" launch || exit /b 1
exit /b 0

:build
cl /nologo /Od /GS- "%~dp0%4.c" /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:%2 /STACK:%~3 /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:%1.exe || exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" %1.exe
exit /b %errorlevel%
