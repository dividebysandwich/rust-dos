rem Builds FONTDLG.EXE (Win32) with the Visual Studio 2019 Build Tools.
call "C:\Program Files (x86)\Microsoft Visual Studio\2019\BuildTools\VC\Auxiliary\Build\vcvars32.bat"
cd /d "%~dp0"
cl /nologo /O1 /GS- /W3 fontdlg.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib comdlg32.lib /OUT:FONTDLG.EXE
del fontdlg.obj
python ..\probe-kernel32-win98\subsys.py FONTDLG.EXE
