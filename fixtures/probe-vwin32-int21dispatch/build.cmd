@echo off
rem Builds I21PRB.EXE in this folder, from an x86 developer command prompt
rem of Visual Studio 2019 (cl, link, INCLUDE and LIB set), and sets its
rem subsystem version to 4.0, which Windows 98 needs. Python runs subsys.py.
cl /nologo /Od /GS- /D_WIN32_WINNT=0x0500 i21prb.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:CONSOLE /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:i21prb.exe
python subsys.py i21prb.exe
