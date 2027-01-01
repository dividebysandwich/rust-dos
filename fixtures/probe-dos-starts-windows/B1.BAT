@echo off
set PRBVAR=set-in-batch
cd \WS\SUB
C:\WS\TK b1-before /e9
..\CHC b1 2000 5 "two words" tail
call C:\WS\EL b1
C:\WS\TK b1-end /sout-b1
