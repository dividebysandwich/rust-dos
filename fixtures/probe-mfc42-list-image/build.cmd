@echo off
cl /nologo /c /Od /GS- /arch:IA32 "%~dp0prb.c" || exit /b 1
rc.exe /nologo /d APP /fo app.res "%~dp0..\probe-mfc42-modal\test.rc" || exit /b 1
link /nologo /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /SAFESEH:NO prb.obj app.res kernel32.lib user32.lib comctl32.lib /OUT:prb.exe || exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" prb.exe || exit /b 1
