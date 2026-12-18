@echo off
cl /nologo /Od /GS- btnextra.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:btnextra.exe
python ..\probe-kernel32-win98\subsys.py btnextra.exe
