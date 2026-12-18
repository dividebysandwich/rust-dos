; DSTB.COM: the busy DOS child of DOSTURN.EXE. The first letter of its
; command tail names its files: it creates C:\DSP\<letter>1.TXT as it
; starts, spins for 55 timer ticks (about 3 s) reading the BIOS tick
; count at 0040:006C, with no call to DOS or the BIOS, creates
; C:\DSP\<letter>2.TXT and exits with code 0. Built with FASM.
        org     100h
        mov     si, 81h
skip:   lodsb
        cmp     al, ' '
        je      skip
        mov     [first + 7], al
        mov     [second + 7], al
        mov     dx, first
        call    make
        mov     ax, 40h
        mov     es, ax
        mov     bp, [es:6Ch]
spin:   mov     ax, [es:6Ch]
        sub     ax, bp
        cmp     ax, 55
        jb      spin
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
