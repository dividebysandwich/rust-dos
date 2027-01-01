@echo off
rem Run from an x86 MSVC developer command prompt.
setlocal
cd /d "%~dp0"
cl /nologo /c /GS- /Zl /Os /W4 /Fohost.obj host.c
if errorlevel 1 exit /b 1
lib /nologo /def:kernel16.def /machine:x86 /out:kernel16.lib
if errorlevel 1 exit /b 1
link /nologo /Brepro /entry:entry /subsystem:windows,5.01 /nodefaultlib ^
    /safeseh:no /out:host.exe host.obj kernel16.lib kernel32.lib ^
    user32.lib gdi32.lib
exit /b %errorlevel%
