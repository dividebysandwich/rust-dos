@echo off
rem Builds K32PRB.EXE in this folder, from an x86 developer command prompt
rem of Visual Studio 2019 (cl, link, INCLUDE and LIB set), and sets its
rem subsystem version to 4.0, which Windows 98 needs. Python runs subsys.py.
cl /nologo /Od /GS- /D_WIN32_WINNT=0x0500 k32prb.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:CONSOLE /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:k32prb.exe
python subsys.py k32prb.exe
