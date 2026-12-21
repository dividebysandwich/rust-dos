@echo off
rem Builds DPNHPRB.EXE (the probe) and DXINST.EXE (which installs DirectX
rem 9.0c for the second image, see README.md) in this folder, from an x86
rem developer command prompt of Visual Studio 2019 (cl, link, INCLUDE and
rem LIB set), and sets their subsystem version to 4.0, which Windows 98
rem needs. No C runtime. Python runs subsys.py.
cl /nologo /Od /GS- dpnhprb.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /SAFESEH:NO kernel32.lib advapi32.lib version.lib /OUT:dpnhprb.exe || exit /b 1
cl /nologo /Od /GS- dxinst.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /SAFESEH:NO kernel32.lib advapi32.lib user32.lib /OUT:dxinst.exe || exit /b 1
python subsys.py dpnhprb.exe
python subsys.py dxinst.exe
del /q *.obj
