@echo off
rem Builds RC.COM, KIDX.EXE and BIGX.EXE here with FASM.
fasm rc.asm RC.COM
fasm kidx.asm KIDX.EXE
fasm bigx.asm BIGX.EXE
