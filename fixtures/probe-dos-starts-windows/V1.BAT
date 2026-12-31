@echo off
echo [%windir%] [%WINDIR%] > V1.OUT
set windir=C:\X
echo [%windir%] >> V1.OUT
set | FIND /I "windir" >> V1.OUT
