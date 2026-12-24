@echo off
rem Builds DEFBTN.EXE and SHEET.EXE in this folder. WATCOM names OpenWatcom's folder, and its binnt64 and binnt are on PATH.
set INCLUDE=%WATCOM%\h;%WATCOM%\h\nt
wcl386 -q -bt=nt -l=nt_win -fe=defbtn.exe defbtn.c
wcl386 -q -bt=nt -l=nt_win -fe=sheet.exe sheet.c comctl32.lib
