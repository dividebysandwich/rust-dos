@rem The 32-bit program, with the Visual Studio 2019 Build Tools.
call "%ProgramFiles(x86)%\Microsoft Visual Studio\2019\BuildTools\VC\Auxiliary\Build\vcvars32.bat"
python templates.py
rc /nologo menutp32.rc
cl /nologo /O1 /GS- menutpl.c menutp32.res /link /NODEFAULTLIB /ENTRY:start32 /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib /OUT:MENUTP32.EXE
python templates.py patch MENUTP32.EXE
python ..\probe-kernel32-win98\subsys.py MENUTP32.EXE
