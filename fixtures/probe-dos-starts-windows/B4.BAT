@echo off
echo first> B4A.OUT
CHC b4a 0 0 >> B4A.OUT
echo last>> B4A.OUT
CHC b4b 0 0 /r < IN.TXT
CHC b4c 0 0 | MORE > B4C.OUT
CHG b4d 0 0 >> B4A.OUT
TK b4-end /sout-b4b
