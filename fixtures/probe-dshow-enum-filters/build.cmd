@echo off
rem Builds ENUMFLT.EXE in this folder, from an x86 developer command
rem prompt of Visual Studio (cl, link, INCLUDE and LIB set), sets its
rem subsystem version to 4.0, which Windows 98 needs, with the script of
rem probe-kernel32-win98, and writes its film, TEST.AVI.
cl /nologo /O1 /Oi- /GS- /arch:IA32 enumflt.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib ole32.lib oleaut32.lib strmiids.lib uuid.lib /OUT:enumflt.exe
if errorlevel 1 exit /b 1
python ..\probe-kernel32-win98\subsys.py enumflt.exe
python mkavi.py TEST.AVI
