@echo off
rem Builds PHASE32.EXE, a Win32 program, with MSVC 2019. Then set its
rem system version to 4.0: python ..\probe-kernel32-win98\subsys.py PHASE32.EXE
call "C:\Program Files (x86)\Microsoft Visual Studio\2019\BuildTools\VC\Auxiliary\Build\vcvars32.bat" >nul
cl /nologo /Od /GS- /W3 phase.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib winmm.lib /OUT:PHASE32.EXE
del phase.obj
