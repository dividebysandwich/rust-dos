@echo off
rem Builds D3DSTAGE.EXE in this folder, from an x86 developer command prompt
rem of Visual Studio 2019 (cl, link, INCLUDE and LIB set), and sets its
rem subsystem version to 4.0, which Windows 98 needs, with the script of
rem probe-kernel32-win98. Python runs it. DirectDraw's functions are
rem found with GetProcAddress, so it needs no import library.
cl /nologo /Od /arch:IA32 /GS- d3dstage.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib advapi32.lib uuid.lib dxguid.lib /OUT:d3dstage.exe
python ..\probe-kernel32-win98\subsys.py d3dstage.exe
