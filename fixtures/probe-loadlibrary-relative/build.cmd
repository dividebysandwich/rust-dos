@echo off
rem Builds LLREL.EXE and LLDLL.DLL in this folder, from an x86 developer
rem command prompt of Visual Studio 2019 (cl, link, INCLUDE and LIB set),
rem and sets their subsystem version to 4.0, which Windows 98 needs.
rem Python runs ../probe-kernel32-win98/subsys.py.
cl /nologo /Od /GS- llrel.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:CONSOLE /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:llrel.exe
cl /nologo /Od /GS- /LD lldll.c /link /NODEFAULTLIB /ENTRY:DllMain /SAFESEH:NO kernel32.lib /OUT:lldll.dll
python ..\probe-kernel32-win98\subsys.py llrel.exe
python ..\probe-kernel32-win98\subsys.py lldll.dll
