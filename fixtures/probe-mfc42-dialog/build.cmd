@echo off
rc /nologo /d SECOND /fo other.res "%~dp0prb.rc" || exit /b 1
link /nologo /dll /noentry /machine:x86 /base:0x16000000 /out:other.dll other.res || exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" other.dll || exit /b 1
rc /nologo /fo prb.res "%~dp0prb.rc" || exit /b 1
cl /nologo /Od /GS- "%~dp0prb.c" prb.res /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:prb.exe || exit /b 1
python "%~dp0..\probe-kernel32-win98\subsys.py" prb.exe
