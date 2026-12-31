@echo off
set PRBVAR=box
START /W C:\WS\Q.BAT ST2
call EL st2
START /W C:\WS\CHG st2b 0 0x1234
call EL st2b
TK st2-end
