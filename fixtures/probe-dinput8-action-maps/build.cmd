@echo off
rem Run in the probe folder with Open Watcom on PATH, and its h, h\nt and
rem h\nt\directx folders in INCLUDE.
wcl386 -q -bm -bt=nt -l=nt_win actmap.c user32.lib
