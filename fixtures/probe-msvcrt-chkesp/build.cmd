@echo off
rem Builds CHKESP.EXE or CHKFRAME.EXE from an x86 developer command
rem prompt of Visual Studio 2019. Python sets the subsystem version
rem to 4.0, which Windows 98 needs.
setlocal
set "probe=%~1"
if "%probe%"=="" set "probe=chkesp"
cl /nologo /Od /GS- "%probe%.c" /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib version.lib /OUT:"%probe%.exe"
if errorlevel 1 exit /b 1
python ..\probe-kernel32-win98\subsys.py "%probe%.exe"
