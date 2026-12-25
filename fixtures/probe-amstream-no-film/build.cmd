@echo off
rem Builds AMNOFILM.EXE in this folder from an x86 Visual Studio developer
rem prompt, with subsystem version 4.0 for Windows 98 SE.
cl /nologo /O1 /GS- /arch:IA32 amnofilm.cpp /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib ole32.lib ddraw.lib /OUT:amnofilm.exe
python ..\probe-kernel32-win98\subsys.py amnofilm.exe
