@echo off
rem Builds APPNAME.EXE and LINES.EXE in this folder with OpenWatcom (WATCOM
rem set, its binnt64 and binnt on PATH).
set INCLUDE=%WATCOM%\h;%WATCOM%\h\nt
wcl386 -q -bt=nt -l=nt_win -fe=appname.exe appname.c
wcl386 -q -bt=nt -l=nt_win -fe=lines.exe lines.c advapi32.lib
