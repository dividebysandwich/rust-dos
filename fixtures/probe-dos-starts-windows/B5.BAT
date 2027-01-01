@echo off
TK b5a-before /e9
START C:\WS\CHC b5a 2000 5
call EL b5a
TK b5b-before /e9
START /W C:\WS\CHC b5b 4000 5
call EL b5b
TK b5c-before /e9
START C:\WS\CHG b5c 2000 5
call EL b5c
TK b5d-before /e9
START /W C:\WS\CHG b5d 4000 5
call EL b5d
TK b5-end
