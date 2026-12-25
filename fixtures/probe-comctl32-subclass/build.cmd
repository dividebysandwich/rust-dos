@echo off
rem Builds TIPSUB.EXE in this folder from an x86 developer command prompt.
cl /nologo /O1 /Oi- /GS- /Zl tipsub.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib comctl32.lib /OUT:tipsub.exe
python ..\probe-kernel32-win98\subsys.py tipsub.exe
