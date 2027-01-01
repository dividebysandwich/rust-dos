@echo off
rem Run in the probe folder with Open Watcom on PATH.
wcl386 -q -bm -bt=nt -l=nt_win wsaioctl.c ws2_32.lib
