@rem The 32-bit program, with the Visual Studio 2019 Build Tools.
call "%ProgramFiles(x86)%\Microsoft Visual Studio\2019\BuildTools\VC\Auxiliary\Build\vcvars32.bat"
cl /nologo /O1 /GS- menutext.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib /OUT:menutx32.exe
python ..\probe-kernel32-win98\subsys.py menutx32.exe
