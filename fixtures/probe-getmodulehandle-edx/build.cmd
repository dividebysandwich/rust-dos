@echo off
rem Builds GMHPRB.EXE in this folder, from an x86 developer command prompt
rem of Visual Studio 2019 (cl, link, INCLUDE and LIB set), and sets its
rem subsystem version to 4.0, which Windows 98 needs. Python runs subsys.py.
cl /nologo /Od /GS- gmhprb.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:CONSOLE /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:gmhprb.exe
python subsys.py gmhprb.exe
