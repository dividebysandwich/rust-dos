@echo off
rem Builds ICDRV.EXE, PRBCODEC.DLL and PRBNONE.DLL in this folder, from an
rem x86 developer command prompt of Visual Studio 2022, and sets their
rem subsystem version to 4.0, which Windows 98 needs, with the script of
rem probe-kernel32-win98. Python runs it, and make_avi.py, which writes
rem T.AVI.
cl /nologo /O1 /Oi- /GS- icdrv.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib winmm.lib vfw32.lib /OUT:icdrv.exe || exit /b 1
cl /nologo /O1 /Oi- /GS- /LD iccodec.c /link /NODEFAULTLIB /ENTRY:entry /SUBSYSTEM:WINDOWS /SAFESEH:NO /EXPORT:DriverProc=_DriverProc@20 kernel32.lib user32.lib /OUT:prbcodec.dll || exit /b 1
cl /nologo /O1 /GS- /LD none.c /link /NODEFAULTLIB /ENTRY:entry /SUBSYSTEM:WINDOWS /SAFESEH:NO kernel32.lib /OUT:prbnone.dll || exit /b 1
for %%f in (icdrv.exe prbcodec.dll prbnone.dll) do python ..\probe-kernel32-win98\subsys.py %%f
python make_avi.py
