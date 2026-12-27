@echo off
rem Builds UUIDPRB.EXE in this folder, from an x86 developer command
rem prompt of Visual Studio 2019 (cl, link, INCLUDE and LIB set), and sets
rem its subsystem version to 4.0, which Windows 98 needs. No C runtime.
cl /nologo /Od /GS- uuidprb.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /SAFESEH:NO kernel32.lib user32.lib /OUT:uuidprb.exe || exit /b 1
python subsys.py uuidprb.exe
del /q *.obj
