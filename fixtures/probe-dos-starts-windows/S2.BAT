@echo off
echo [%PRBVAR%] [%prblow%] > S2.OUT
set | FIND /I "prb" >> S2.OUT
CHC %1c 0 0
CHG %1g 0 0
