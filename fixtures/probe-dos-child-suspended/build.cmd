@echo off
rem Builds DOSSUSP.EXE, DOSPOLL.EXE, DOSSELF.EXE, DOSMORE.EXE, DOSSCR.EXE,
rem DOSTURN.EXE, DOSEND.EXE, DSPW.COM, DSPX.COM, DSPE.EXE, DSTB.COM, DSWT.COM
rem and DSTO.COM here: the
rem .EXE files from an x86 developer command prompt of Visual
rem Studio 2019 (cl, link, INCLUDE and LIB set), with their subsystem
rem version set to 4.0, which Windows 98 needs, by the script of
rem probe-kernel32-win98 (Python runs it), and the DOS programs with FASM.
cl /nologo /Od /GS- dossusp.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:dossusp.exe
python ..\probe-kernel32-win98\subsys.py dossusp.exe
cl /nologo /Od /GS- dospoll.c /link /NODEFAULTLIB /ENTRY:start_ /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:dospoll.exe
python ..\probe-kernel32-win98\subsys.py dospoll.exe
cl /nologo /Od /GS- dosself.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:dosself.exe
python ..\probe-kernel32-win98\subsys.py dosself.exe
cl /nologo /Od /GS- dosmore.c /link /NODEFAULTLIB /ENTRY:start_ /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:dosmore.exe
python ..\probe-kernel32-win98\subsys.py dosmore.exe
cl /nologo /Od /GS- dosscr.c /link /NODEFAULTLIB /ENTRY:start /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib gdi32.lib /OUT:dosscr.exe
python ..\probe-kernel32-win98\subsys.py dosscr.exe
cl /nologo /Od /GS- dosturn.c /link /NODEFAULTLIB /ENTRY:start_ /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:dosturn.exe
python ..\probe-kernel32-win98\subsys.py dosturn.exe
cl /nologo /Od /GS- dosend.c /link /NODEFAULTLIB /ENTRY:start_ /SUBSYSTEM:WINDOWS /FIXED /SAFESEH:NO kernel32.lib user32.lib /OUT:dosend.exe
python ..\probe-kernel32-win98\subsys.py dosend.exe
fasm dspw.asm dspw.com
fasm dspx.asm dspx.com
fasm dspe.asm dspe.exe
fasm dstb.asm dstb.com
fasm dswt.asm dswt.com
fasm dsto.asm dsto.com
