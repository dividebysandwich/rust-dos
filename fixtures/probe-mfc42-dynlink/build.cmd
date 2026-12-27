@echo off
cl /nologo /c /Od /GS- "%~dp0prb.c" || exit /b 1
link /nologo /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /SAFESEH:NO prb.obj kernel32.lib user32.lib /OUT:prb.exe || exit /b 1
link /nologo /NODEFAULTLIB /ENTRY:entry /DLL /SUBSYSTEM:WINDOWS /SAFESEH:NO prb.obj kernel32.lib user32.lib /OUT:empty.dll || exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" prb.exe || exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" empty.dll || exit /b 1
copy /y empty.dll middle.dll || exit /b 1
copy /y empty.dll class.dll
