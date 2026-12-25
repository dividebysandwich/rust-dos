@echo off
rem Builds PRFSAM16.EXE, a Windows 3.1 program, with Open Watcom (WATCOM and
rem INCLUDE set to its h and h\win folders, its binnt or binnt64 folder on
rem PATH).
wcl -q -bt=windows -l=windows -ml -3 -fe=PRFSAM16.EXE prfsam16.c
