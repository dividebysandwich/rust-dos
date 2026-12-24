@ECHO OFF
REM The lines of doscmd.c, for a prompt that starts no COMMAND.COM
C:
CD \PRB
ECHO CHILD>>C:\PRB\DOSCMD.TXT
CHILD
ECHO CHILD -a b>>C:\PRB\DOSCMD.TXT
CHILD -a b
ECHO child.exe   -a  b>>C:\PRB\DOSCMD.TXT
child.exe   -a  b
ECHO "CHILD" -a b>>C:\PRB\DOSCMD.TXT
"CHILD" -a b
ECHO "CHILD.EXE" -a b>>C:\PRB\DOSCMD.TXT
"CHILD.EXE" -a b
ECHO C:\PRB\CHILD.EXE -a b>>C:\PRB\DOSCMD.TXT
C:\PRB\CHILD.EXE -a b
ECHO "C:\PRB\CHILD.EXE" -a b>>C:\PRB\DOSCMD.TXT
"C:\PRB\CHILD.EXE" -a b
ECHO ..\PRB\CHILD -a b>>C:\PRB\DOSCMD.TXT
..\PRB\CHILD -a b
ECHO "My Tool (1).exe">>C:\PRB\DOSCMD.TXT
"My Tool (1).exe"
ECHO "My Tool (1).exe" /x>>C:\PRB\DOSCMD.TXT
"My Tool (1).exe" /x
ECHO "my tool (1)" /x>>C:\PRB\DOSCMD.TXT
"my tool (1)" /x
ECHO MYTOOL~1.EXE /x>>C:\PRB\DOSCMD.TXT
MYTOOL~1.EXE /x
ECHO "MYTOOL~1.EXE" /x>>C:\PRB\DOSCMD.TXT
"MYTOOL~1.EXE" /x
ECHO LongProgramName.exe /x>>C:\PRB\DOSCMD.TXT
LongProgramName.exe /x
ECHO "C:\PRB\A B\CHILD.EXE" -a "b c">>C:\PRB\DOSCMD.TXT
"C:\PRB\A B\CHILD.EXE" -a "b c"
ECHO "C:\PRB\A B"\CHILD.EXE -a b>>C:\PRB\DOSCMD.TXT
"C:\PRB\A B"\CHILD.EXE -a b
ECHO CD "A B">>C:\PRB\DOSCMD.TXT
CD "A B"
ECHO CHILD -a b>>C:\PRB\DOSCMD.TXT
CHILD -a b
ECHO "My Tool (1).exe" /x>>C:\PRB\DOSCMD.TXT
"My Tool (1).exe" /x
ECHO CD ..>>C:\PRB\DOSCMD.TXT
CD ..
ECHO PATH C:\PRB\A B;C:\WINDOWS;C:\WINDOWS\COMMAND>>C:\PRB\DOSCMD.TXT
PATH C:\PRB\A B;C:\WINDOWS;C:\WINDOWS\COMMAND
ECHO ONPATH -a b>>C:\PRB\DOSCMD.TXT
ONPATH -a b
