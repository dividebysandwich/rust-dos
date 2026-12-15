@echo off
rem Use the Visual Studio 2019 x86 developer prompt from the build directory.
python "%~dp0icons.py"
if errorlevel 1 exit /b 1
rc /nologo group.rc
if errorlevel 1 exit /b 1
cl /nologo /Od /GS- "%~dp0group.c" /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO group.res kernel32.lib user32.lib gdi32.lib comctl32.lib shell32.lib /OUT:group.exe
if errorlevel 1 exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" group.exe
if errorlevel 1 exit /b 1
link /nologo group.obj /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib comctl32.lib shell32.lib /OUT:bare.exe
if errorlevel 1 exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" bare.exe
if errorlevel 1 exit /b 1
cl /nologo /Od /GS- "%~dp0thin.c" /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:thin.exe
if errorlevel 1 exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" thin.exe
if errorlevel 1 exit /b 1
cl /nologo /Od /GS- "%~dp0order.c" /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib comctl32.lib shell32.lib /OUT:order.exe
if errorlevel 1 exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" order.exe
if errorlevel 1 exit /b 1
cl /nologo /Od /GS- /DFOCUS "%~dp0order.c" /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib comctl32.lib shell32.lib /OUT:focus.exe
if errorlevel 1 exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" focus.exe
if errorlevel 1 exit /b 1
cl /nologo /Od /GS- /DBATCH "%~dp0order.c" /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib comctl32.lib shell32.lib /OUT:batch.exe
if errorlevel 1 exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" batch.exe
if errorlevel 1 exit /b 1
cl /nologo /Od /GS- /DFOUR "%~dp0order.c" /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib comctl32.lib shell32.lib /OUT:four.exe
if errorlevel 1 exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" four.exe
