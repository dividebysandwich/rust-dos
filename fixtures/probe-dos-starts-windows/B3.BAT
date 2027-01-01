@echo off
set PRBVAR=set-in-batch
cd \WS\SUB
C:\WS\TK b3-before /e9
..\CHW b3 2000 5 "two words" tail
call C:\WS\EL b3
C:\WS\TK b3-end
