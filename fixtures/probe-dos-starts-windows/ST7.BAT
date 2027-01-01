@echo off
START /W CHW st7a 1000 5
call EL st7a
START /W CHC st7b 0 0
TK st7b /sout-st7b
START CHW st7c 1000 5
call EL st7c
