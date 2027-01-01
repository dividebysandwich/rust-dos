@echo off
C:
CD \WS
echo start> WS.TXT
DEX o3a n COMSPEC /C TK o3a /e9
DEX o3b n COMSPEC /C EXIT
DEX o3c n COMSPEC /C NOSUCH
DEX o3d n COMSPEC /C O1B.BAT
TK o3e /e5
COMMAND.COM /C TK o3f /e9
call EL o3f
TK done
