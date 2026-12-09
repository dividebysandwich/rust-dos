@echo off
rem Run from an x86 Visual Studio developer command prompt.
rem Pass a separate output directory for the object and probe.
if "%~1"=="" exit /b 2
cl /nologo /W4 /wd4996 /O1 /GS- /Zl /c /Fo"%~1\show.obj" "%~dp0show.c"
if errorlevel 1 exit /b 1
link /nologo /nodefaultlib /entry:entry /subsystem:windows /fixed /safeseh:no ^
    /out:"%~1\SHOW.EXE" "%~1\show.obj" kernel32.lib user32.lib
if errorlevel 1 exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" "%~1\SHOW.EXE"
exit /b %errorlevel%
