@echo off
rem Builds BGPAL.EXE, BGPAL2.EXE and BGPAL3.EXE with the Visual Studio 2019
rem Build Tools (x86).
call "C:\Program Files (x86)\Microsoft Visual Studio\2019\BuildTools\VC\Auxiliary\Build\vcvars32.bat" >nul
cd /d "%~dp0"
for %%p in (bgpal bgpal2 bgpal3) do (
  cl /nologo /Od /GS- %%p.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib /OUT:%%p.EXE
  del %%p.obj
  python ..\probe-kernel32-win98\subsys.py %%p.EXE
)
