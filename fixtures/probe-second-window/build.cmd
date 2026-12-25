cl /nologo /O1 /GS- /Zl second.c /link /nodefaultlib /entry:start /subsystem:windows kernel32.lib user32.lib
python ..\probe-kernel32-win98\subsys.py second.exe
