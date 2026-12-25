@echo off
start /w C:\PRFSAME\PRFSAME.EXE
type C:\PRFSAME\OUT.TXT > C:\SAME.TXT
echo ==== 16-bit calls >> C:\SAME.TXT
start /w C:\PRFSAME\PRFSAM16.EXE
type C:\PRFSAME\OUT16.TXT >> C:\SAME.TXT
echo all done>> C:\SAME.TXT
