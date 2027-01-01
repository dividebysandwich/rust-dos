@echo off
set PRBVAR=set-in-batch
cd \WS\SUB
C:\WS\TK b2-before /e9
..\CHG b2 2000 5 "two words" tail
call C:\WS\EL b2
C:\WS\TK b2-end /sout-b2
