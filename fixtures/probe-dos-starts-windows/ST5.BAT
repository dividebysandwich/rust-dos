@echo off
set PRBVAR=box
START /W C:\WS\TK st5a /v
START /W C:\WS\CHC st5b 0 0
START /W C:\WS\CHG st5c 0 0
COMMAND /C START /W C:\WS\TK st5d /v
TK st5-end
