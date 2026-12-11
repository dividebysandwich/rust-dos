@echo off
rem Builds PRB.COM in this folder with NASM (https://www.nasm.us/),
rem on PATH or given to the command below.
nasm -f bin mscdex.asm -o PRB.COM
