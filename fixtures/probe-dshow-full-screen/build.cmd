@echo off
rem Builds DSFULL.EXE in this folder, from an x86 developer command prompt
rem of Visual Studio (cl, link, INCLUDE and LIB set), sets its subsystem
rem version to 4.0, which Windows 98 needs, with the script of
rem probe-kernel32-win98, and writes its film, TEST.AVI.
cl /nologo /O1 /Oi- /GS- /arch:IA32 dsfull.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib ole32.lib oleaut32.lib strmiids.lib /OUT:dsfull.exe
if errorlevel 1 exit /b 1
python ..\probe-kernel32-win98\subsys.py dsfull.exe
python mkavi.py TEST.AVI
python mkavi.py WIDE.AVI 176
python mkavi.py TALL.AVI 200 120
python mkavi.py ODD.AVI 188 324
python mkavi.py BIG.AVI 480 800
