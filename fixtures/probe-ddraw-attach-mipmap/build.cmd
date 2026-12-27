@echo off
rem Builds the probes in this folder, from an x86 developer command prompt
rem of Visual Studio 2019 (cl, link, INCLUDE and LIB set), and sets its
rem subsystem version to 4.0, which Windows 98 needs, with the script of
rem probe-kernel32-win98. Python runs it. DirectDraw's functions are
rem found with GetProcAddress, so it needs no import library.
cl /nologo /Od /GS- ddmip.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib uuid.lib dxguid.lib /OUT:ddmip.exe
python ..\probe-kernel32-win98\subsys.py ddmip.exe
cl /nologo /Od /GS- ddmip2.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib uuid.lib dxguid.lib /OUT:ddmip2.exe
python ..\probe-kernel32-win98\subsys.py ddmip2.exe
cl /nologo /Od /GS- ddmip3.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib uuid.lib dxguid.lib /OUT:ddmip3.exe
python ..\probe-kernel32-win98\subsys.py ddmip3.exe
cl /nologo /Od /GS- ddmip4.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib uuid.lib dxguid.lib /OUT:ddmip4.exe
python ..\probe-kernel32-win98\subsys.py ddmip4.exe
cl /nologo /Od /arch:IA32 /GS- ddmip5.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib uuid.lib dxguid.lib /OUT:ddmip5.exe
python ..\probe-kernel32-win98\subsys.py ddmip5.exe
cl /nologo /Od /GS- ddmip6.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib uuid.lib dxguid.lib /OUT:ddmip6.exe
python ..\probe-kernel32-win98\subsys.py ddmip6.exe
cl /nologo /Od /arch:IA32 /GS- ddmip7.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib uuid.lib dxguid.lib /OUT:ddmip7.exe
python ..\probe-kernel32-win98\subsys.py ddmip7.exe
