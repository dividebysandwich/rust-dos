@echo off
rem Builds DPNHPRB.EXE and DPNHPRB2.EXE (the probes) and DXINST.EXE
rem (which installs DirectX 9.0c for the second image, see README.md) in
rem this folder, from an x86 developer command prompt of Visual Studio
rem 2019 (cl, link, INCLUDE and LIB set), and sets their subsystem
rem version to 4.0, which Windows 98 needs. No C runtime. Python runs subsys.py.
cl /nologo /Od /GS- dpnhprb.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /SAFESEH:NO kernel32.lib advapi32.lib version.lib /OUT:dpnhprb.exe || exit /b 1
cl /nologo /Od /GS- dxinst.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /SAFESEH:NO kernel32.lib advapi32.lib user32.lib /OUT:dxinst.exe || exit /b 1
cl /nologo /Od /GS- dpnhprb2.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /SAFESEH:NO kernel32.lib advapi32.lib /OUT:dpnhprb2.exe || exit /b 1
python subsys.py dpnhprb.exe
python subsys.py dpnhprb2.exe
python subsys.py dxinst.exe
del /q *.obj
