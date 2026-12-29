@echo off
setlocal
rc /nologo /fo prb.res "%~dp0prb.rc" || exit /b 1
cl /nologo /Od /GS- /arch:IA32 "%~dp0prb.c" prb.res /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib /OUT:prb.exe || exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" prb.exe
rem Different bases: they have no relocations.
for %%x in (a b) do (
  rc /nologo /fo ext%%x.res "%~dp0ext%%x.rc" || exit /b 1
  link /nologo /DLL /NOENTRY /MACHINE:X86 /SAFESEH:NO /BASE:0x1%%x000000 ext%%x.res /OUT:ext%%x.dll || exit /b 1
  python "%~dp0..\probe-kernel32-win98\subsys.py" ext%%x.dll
)
