@echo off
START C:\WS\TK st1a /e5
call EL st1a
START /W C:\WS\TK st1b /e5
call EL st1b
START /MIN CHG st1c 1000 5
call EL st1c
START /MAX /W C:\WS\CHG st1d 500 5
call EL st1d
START /MIN /WAIT CHC st1e 500 5
call EL st1e
TK st1-end
