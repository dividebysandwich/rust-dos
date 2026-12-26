@echo off
setlocal
pushd "%~dp0"
if errorlevel 1 exit /b %errorlevel%
lib /nologo /def:legacy-crt.def /machine:x86 /out:legacy-crt.lib
if errorlevel 1 goto done
cl /nologo /W4 /WX /GS- /Zl /O2 /arch:IA32 /TC %1 caps.c /link /nodefaultlib /entry:start /subsystem:windows /out:caps.exe kernel32.lib user32.lib advapi32.lib version.lib legacy-crt.lib
if errorlevel 1 goto done
python ..\..\..\..\fixtures\probe-kernel32-win98\subsys.py caps.exe
:done
set "result=%errorlevel%"
popd
exit /b %result%
