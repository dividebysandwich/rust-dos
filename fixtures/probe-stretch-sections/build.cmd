@rem With the Visual Studio 2019 Build Tools.
call "%ProgramFiles(x86)%\Microsoft Visual Studio\2019\BuildTools\VC\Auxiliary\Build\vcvars32.bat"
cl /nologo /O1 /GS- shrink.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib /OUT:shrink.exe
python ..\probe-kernel32-win98\subsys.py shrink.exe
cl /nologo /O1 /GS- /arch:IA32 reach.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib /OUT:reach.exe
python ..\probe-kernel32-win98\subsys.py reach.exe
