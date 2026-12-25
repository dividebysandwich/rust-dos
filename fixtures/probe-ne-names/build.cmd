@echo off
rem Builds nres32.exe with Visual Studio 2019, for Windows 95 and later.
call "%ProgramFiles(x86)%\Microsoft Visual Studio\2019\BuildTools\VC\Auxiliary\Build\vcvars32.bat"
cd /d "%~dp0"
cl /nologo /Od /GS- nres32.c /link /NODEFAULTLIB /ENTRY:start32 /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib shell32.lib /OUT:nres32.exe
python ..\probe-kernel32-win98\subsys.py nres32.exe
