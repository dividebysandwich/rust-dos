@echo off
rem Builds D3DVFOG.EXE in this folder, from an x86 developer command prompt
rem of Visual Studio 2019 (cl, link, INCLUDE and LIB set), and sets its
rem subsystem version to 4.0, which Windows 98 needs, with the script of
rem probe-kernel32-win98. Python runs it. DirectDraw's functions are
rem found with GetProcAddress, so it needs no import library. MORE makes
rem D3DVFOG2.EXE, the third round alone, and LAST D3DVFOG3.EXE, the
rem fourth.
cl /nologo /Od /arch:IA32 /GS- d3dvfog.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib advapi32.lib version.lib uuid.lib dxguid.lib /OUT:d3dvfog.exe
python ..\probe-kernel32-win98\subsys.py d3dvfog.exe
cl /nologo /Od /arch:IA32 /GS- /DMORE /Fod3dvfog2.obj d3dvfog.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib advapi32.lib version.lib uuid.lib dxguid.lib /OUT:d3dvfog2.exe
python ..\probe-kernel32-win98\subsys.py d3dvfog2.exe
cl /nologo /Od /arch:IA32 /GS- /DLAST /Fod3dvfog3.obj d3dvfog.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib advapi32.lib version.lib uuid.lib dxguid.lib /OUT:d3dvfog3.exe
python ..\probe-kernel32-win98\subsys.py d3dvfog3.exe
