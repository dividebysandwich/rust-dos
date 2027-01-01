@echo off
CHC nc1 0 0 /con
CHC nc2 0 0 /con > NUL
CHC nc3 0 0 /con < NUL
CHC nc4 0 0 /con > NC4.OUT
CHC nc5 0 0 /con > PRN
TK nc-end
