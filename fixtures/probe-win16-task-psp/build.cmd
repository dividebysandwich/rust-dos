@rem Build the probe's programs with Open Watcom on Windows.
@rem Set WATCOM to the Open Watcom root and put binnt64 (or binnt) on PATH.
@echo off
setlocal
set "INCLUDE=%WATCOM%\h\win;%WATCOM%\h"
wcl -q -bt=windows -l=windows -zW -ml -fe=tpspprb.exe tpspprb.c || exit /b 1
wcl -q -bt=windows -l=windows -zW -ml -fe=tpspchd.exe tpspchd.c || exit /b 1
for %%n in (tpsepar tpsechd tpsec40) do wcl -q -bt=windows -l=windows -zW -ml -fe=%%n.exe tpsepar.c || exit /b 1
python mark40.py tpsec40.exe || exit /b 1
