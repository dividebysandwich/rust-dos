@rem Build DPMOUSE.EXE and MOVER.EXE with OpenWatcom (WATCOM set, binnt64
@rem and binnt on PATH).
wasm -q -ms handler.asm
wcl -q -ms -3 -s -i=%WATCOM%\h -fe=dpmouse.exe dpmouse.c handler.obj
wcl386 -q -s -bt=nt -l=nt_win -i=%WATCOM%\h;%WATCOM%\h\nt -fe=mover.exe mover.c
