@echo off
rem Builds APPNAME.EXE in this folder with OpenWatcom (WATCOM set, its
rem binnt64 and binnt on PATH).
set INCLUDE=%WATCOM%\h;%WATCOM%\h\nt
wcl386 -q -bt=nt -l=nt_win -fe=appname.exe appname.c
