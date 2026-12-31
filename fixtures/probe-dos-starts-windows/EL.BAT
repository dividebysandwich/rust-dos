@echo off
set EL=none
for %%e in (0 1 2 5 9 52 119 255) do if errorlevel %%e set EL=%%e
C:\WS\TK %1:ERRORLEVEL=%EL%
