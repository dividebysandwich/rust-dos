@echo off
rem Run in the probe folder with Open Watcom on PATH.
wcl386 -q -bt=nt -l=nt_win props.c
