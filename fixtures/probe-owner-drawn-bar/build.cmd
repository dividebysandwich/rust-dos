@rem The 32-bit program, with the Visual Studio 2019 Build Tools.
call "%ProgramFiles(x86)%\Microsoft Visual Studio\2019\BuildTools\VC\Auxiliary\Build\vcvars32.bat"
cl /nologo /O1 /GS- odbar.c /link /NODEFAULTLIB /ENTRY:start32 /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:ODBAR32.EXE
python ..\probe-kernel32-win98\subsys.py ODBAR32.EXE
