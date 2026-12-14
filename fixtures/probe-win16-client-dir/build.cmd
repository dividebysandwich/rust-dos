@echo off
setlocal
set "INCLUDE=%WATCOM%\h\win;%WATCOM%\h"
wcl -q -bt=windows -l=windows_dll -bd -ml -fe=child.dll dll.c
if errorlevel 1 exit /b 1
wlib -q -n child.lib +child.dll
if errorlevel 1 exit /b 1
wcl -q -bt=windows -l=windows_dll -bd -ml -dPARENT -fe=parent.dll dll.c child.lib
if errorlevel 1 exit /b 1
for %%d in (here beside pathdir) do (
    wcl -q -bt=windows -l=windows_dll -bd -ml -dTAG=%%d -fe=q4264.dll dll.c
    if errorlevel 1 exit /b 1
    copy /y q4264.dll %%d.dll >nul
    if errorlevel 1 exit /b 1
)
wcl -q -bt=windows -l=windows_dll -bd -ml -dTAG=pathdir -fe=qp4264.dll dll.c
if errorlevel 1 exit /b 1
set "INCLUDE=%WATCOM%\h\nt;%WATCOM%\h"
wcc386 -q -bt=nt -fo=prb.obj prb.c
if errorlevel 1 exit /b 1
wlink @prb.lnk
