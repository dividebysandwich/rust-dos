@echo off
setlocal
set "INCLUDE=%WATCOM%\h\win;%WATCOM%\h"
wcl -q -bt=windows -l=windows_dll -bd -ml -fe=child.dll dll.c
if errorlevel 1 exit /b 1
wlib -q -n child.lib +child.dll
if errorlevel 1 exit /b 1
wcl -q -bt=windows -l=windows_dll -bd -ml -dPARENT -fe=parent.dll dll.c child.lib
if errorlevel 1 exit /b 1
for %%m in (q4264 qp4264 qw4264 qs4264 qm4264) do (
    for %%d in (here beside rootdir cmddir inwin insys) do (
        wcl -q -bt=windows -l=windows_dll -bd -ml -dTAG=%%d -fe=%%m.dll dll.c
        if errorlevel 1 exit /b 1
        copy /y %%m.dll %%m-%%d.dll >nul
        if errorlevel 1 exit /b 1
    )
    wlib -q -n %%m.lib +%%m.dll
    if errorlevel 1 exit /b 1
    wcl -q -bt=windows -l=windows_dll -bd -ml -dPARENT -fe=n%%m.dll dll.c %%m.lib
    if errorlevel 1 exit /b 1
)
set "INCLUDE=%WATCOM%\h\nt;%WATCOM%\h"
wcc386 -q -bt=nt -fo=prb.obj prb.c
if errorlevel 1 exit /b 1
wlink @prb.lnk
