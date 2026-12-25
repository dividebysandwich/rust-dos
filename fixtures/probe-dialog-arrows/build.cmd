@echo off
rem Builds ARROWS.EXE, RADIO.EXE, FOCUSR.EXE and NESTED.EXE in this folder from an x86 developer command prompt.
cl /nologo /O1 /GS- /Zl arrows.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:arrows.exe
python ..\probe-kernel32-win98\subsys.py arrows.exe
cl /nologo /O1 /GS- /Zl radio.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:radio.exe
python ..\probe-kernel32-win98\subsys.py radio.exe
cl /nologo /O1 /GS- /Zl focusr.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib /OUT:focusr.exe
python ..\probe-kernel32-win98\subsys.py focusr.exe
cl /nologo /O1 /GS- /Zl nested.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:nested.exe
python ..\probe-kernel32-win98\subsys.py nested.exe
