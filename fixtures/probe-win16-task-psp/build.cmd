@rem Build TPSPPRB.EXE and TPSPCHD.EXE with Open Watcom on Windows.
@rem Set WATCOM to the Open Watcom root and put binnt64 (or binnt) on PATH.
@echo off
setlocal
set "INCLUDE=%WATCOM%\h\win;%WATCOM%\h"
wcl -q -bt=windows -l=windows -zW -ml -fe=tpspprb.exe tpspprb.c || exit /b 1
wcl -q -bt=windows -l=windows -zW -ml -fe=tpspchd.exe tpspchd.c || exit /b 1
