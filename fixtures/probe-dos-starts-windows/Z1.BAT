@echo off
CHC z1 0 0 > NUL
CHG z2 1000 0 > NUL
CHC z3 0 0 /r < NUL
CHG z4 1000 0 < NUL
TK z1-end
