@echo off
rem Builds modepnt.exe with the Visual Studio 2019 Build Tools (x86).
call "C:\Program Files (x86)\Microsoft Visual Studio\2019\BuildTools\VC\Auxiliary\Build\vcvars32.bat" >nul
cd /d "%~dp0"
cl /nologo /Od /GS- modepnt.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib /OUT:modepnt.exe
python ..\probe-kernel32-win98\subsys.py modepnt.exe
