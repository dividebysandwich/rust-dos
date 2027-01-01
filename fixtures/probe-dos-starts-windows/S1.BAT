@echo off
echo [%prbsmall%] [%PRBSMALL%]> S1.OUT
set PRBSMALL=2
echo [%prbsmall%] [%PRBSMALL%]>> S1.OUT
set prbsmall=3
echo [%prbsmall%] [%PRBSMALL%]>> S1.OUT
set | FIND /I "prbsmall" >> S1.OUT
