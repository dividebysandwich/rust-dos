@echo off
CHC c4 0 0 /new /x C:\WS\TK.EXE c4t /o > C4.OUT
CHC c5 0 0 /det /x C:\WS\TK.EXE c5t /o > C5.OUT
CHC c6 4000 0 /sh /x C:\WS\HCS.BAT > C6.OUT
START /W C:\WS\TK.EXE c7t /o > C7.OUT
CHC c8 0 0 /ni /x C:\WS\TK.EXE c8t /o > C8.OUT
START /W C:\WS\CHC.EXE c9 0 5 > C9.OUT
echo %PATH%> CP.OUT
TK hc-end
