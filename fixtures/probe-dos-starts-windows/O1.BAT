@echo off
COMMAND.COM /C TK o1a /e9
call EL o1a
TK o1b /e5
COMMAND.COM /C EXIT
call EL o1b
TK o1c /e5
COMMAND.COM /C NOSUCH
call EL o1c
TK o1d /e5
COMMAND.COM /C O1B.BAT
call EL o1d
TK o1e /e5
COMMAND.COM /C CHC o1e 0 9
call EL o1e
