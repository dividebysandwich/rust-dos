; DSPE.EXE: DSPW.COM (dspw.asm) as an MZ program, for DOSMORE.EXE. The
; first letter of its command tail names its files: it creates
; C:\DSP\<letter>1.TXT as it starts, waits 36 timer ticks on INT 1Ah,
; creates <letter>2.TXT and exits with code 0. Built with FASM.
        format  MZ
        entry   main:start
        stack   200h
segment main
start:  mov     si, 81h
skip:   lodsb
        cmp     al, ' '
        je      skip
        push    cs
        pop     ds
        mov     [first + 7], al
        mov     [second + 7], al
        mov     dx, first
        call    make
        xor     ah, ah
        int     1Ah
        mov     bp, dx
wait_:  xor     ah, ah
        int     1Ah
        mov     ax, dx
        sub     ax, bp
        cmp     ax, 36
        jb      wait_
        mov     dx, second
        call    make
        mov     ax, 4C00h
        int     21h

; Create the file DS:DX names, empty, and close it.
make:   mov     ah, 3Ch
        xor     cx, cx
        int     21h
        jc      made
        mov     bx, ax
        mov     ah, 3Eh
        int     21h
made:   ret

first   db      'C:\DSP\?1.TXT', 0
second  db      'C:\DSP\?2.TXT', 0
