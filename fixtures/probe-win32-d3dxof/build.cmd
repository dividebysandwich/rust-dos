@echo off
rem Run from an x86 Visual Studio developer command prompt.
cl /nologo /O1 /GS- /W4 /c "%~dp0xprobe.c"
if errorlevel 1 exit /b 1
link /nologo /nodefaultlib /entry:start /subsystem:windows /safeseh:no /dynamicbase:no /nxcompat:no /out:XPROBE.EXE xprobe.obj kernel32.lib user32.lib
if errorlevel 1 exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" XPROBE.EXE
if errorlevel 1 exit /b 1
python "%~dp0make-xfiles.py" .
