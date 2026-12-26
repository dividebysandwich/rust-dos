@echo off
rem Run from an x86 Visual Studio developer command prompt.
rem Pass a separate output directory for the object and probe.
if "%~1"=="" exit /b 2
call :probe show "%~1"
if errorlevel 1 exit /b 1
call :probe owner "%~1"
exit /b %errorlevel%

:probe
cl /nologo /W4 /wd4996 /O1 /GS- /Zl /c /Fo"%~2\%~1.obj" "%~dp0%~1.c"
if errorlevel 1 exit /b 1
link /nologo /nodefaultlib /entry:entry /subsystem:windows /fixed /safeseh:no ^
    /out:"%~2\%~1.EXE" "%~2\%~1.obj" kernel32.lib user32.lib
if errorlevel 1 exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" "%~2\%~1.EXE"
exit /b %errorlevel%
