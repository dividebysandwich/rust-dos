@echo off
CHC b6a 0 0x1234
call EL b6a
TK b6b-before /e9
CHC b6b 0 0x100
call EL b6b
CHC b6c 0 0xFFFFFFFF
call EL b6c
