@echo off
cl /nologo /Od /GS- ecinfo.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:ecinfo.exe
python ..\probe-kernel32-win98\subsys.py ecinfo.exe
