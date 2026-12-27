@echo off
setlocal
if not defined WATCOM exit /b 1
set "PATH=%WATCOM%\binnt;%PATH%"
set "INCLUDE=%WATCOM%\h\nt;%WATCOM%\h"
wcc386 -q -bt=nt -fo=DISPPRB.OBJ dispprb.c
if errorlevel 1 exit /b 1
wlink @dispprb.lnk
