@rem With the Visual Studio 2019 Build Tools.
call "%ProgramFiles(x86)%\Microsoft Visual Studio\2019\BuildTools\VC\Auxiliary\Build\vcvars32.bat"
cl /nologo /O1 /GS- mapper.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib winmm.lib /OUT:mapper.exe
python ..\probe-kernel32-win98\subsys.py mapper.exe
