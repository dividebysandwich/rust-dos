; DSWT.COM: the waiting DOS child of DOSTURN.EXE. It looks for
; C:\DSP\GO.TXT with INT 21h AH=4Eh (find first) once a timer tick,
; waiting for the tick by reading the BIOS tick count at 0040:006C.
; When it finds the file it creates C:\DSP\DONE.TXT and exits with code
; 2Ah. After 273 ticks (about 15 s) without it, it exits with code 1.
; Built with FASM.
        org     100h
        mov     ax, 40h
        mov     es, ax
        mov     di, [es:6Ch]
again:  mov     ah, 4Eh
        xor     cx, cx
        mov     dx, go
        int     21h
        jnc     found
        mov     bp, [es:6Ch]
tick:   cmp     bp, [es:6Ch]
        je      tick
        mov     ax, [es:6Ch]
        sub     ax, di
        cmp     ax, 273
        jb      again
        mov     ax, 4C01h
        int     21h
found:  mov     ah, 3Ch
        xor     cx, cx
        mov     dx, done
        int     21h
        jc      quit
        mov     bx, ax
        mov     ah, 3Eh
        int     21h
quit:   mov     ax, 4C2Ah
        int     21h

go      db      'C:\DSP\GO.TXT', 0
done    db      'C:\DSP\DONE.TXT', 0
