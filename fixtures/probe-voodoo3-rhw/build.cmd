@echo off
rem Run from an x86 Visual Studio developer prompt in this directory.
rem The target is a Pentium II with Windows 98 SE.
cl /nologo /W3 /O1 /arch:IA32 /GS- /Zl rhw.c /link /NODEFAULTLIB /entry:entry /subsystem:windows user32.lib gdi32.lib kernel32.lib ddraw.lib
if errorlevel 1 exit /b 1
python ..\probe-kernel32-win98\subsys.py rhw.exe
