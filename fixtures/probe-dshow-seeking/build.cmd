@echo off
rem Build DSSEEK.EXE for Windows 98 SE (x86 MSVC, no CRT, PE subsystem 4.0).
cl /nologo /O1 /GS- /arch:IA32 /W3 /c "%~dp0probe.c"
if errorlevel 1 exit /b 1
link /nologo /nodefaultlib /entry:start /subsystem:windows /safeseh:no /dynamicbase:no /nxcompat:no /out:DSSEEK.EXE probe.obj kernel32.lib user32.lib ole32.lib
if errorlevel 1 exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" DSSEEK.EXE
