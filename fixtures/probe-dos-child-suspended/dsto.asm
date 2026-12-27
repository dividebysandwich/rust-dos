; DSTO.COM: the DOS child of DOSEND.EXE. The first letter of its command
; tail names its files. It asks INT 2Fh AX=1600h for the Windows version
; and writes what AX gives into C:\DSP\<letter>1.TXT, which it closes.
; It then creates C:\DSP\<letter>3.TXT, writes "OPEN" into it and keeps it
; open, waits 36 timer ticks (about 2 s) on INT 1Ah, creates
; C:\DSP\<letter>2.TXT, closes <letter>3.TXT and exits with code 3.
; Built with FASM.
        org     100h
        mov     si, 81h
skip:   lodsb
        cmp     al, ' '
        je      skip
        mov     [first + 7], al
        mov     [second + 7], al
        mov     [third + 7], al
        mov     ax, 1600h
        int     2Fh
        mov     [version], ax
        mov     dx, first
        mov     si, version
        mov     cx, 2
        call    make
        mov     ah, 3Ch
        xor     cx, cx
        mov     dx, third
        int     21h
        jc      wait0
        mov     [open], ax
        mov     bx, ax
        mov     ah, 40h
        mov     cx, 4
        mov     dx, word_
        int     21h
wait0:  xor     ah, ah
        int     1Ah
        mov     bp, dx
wait_:  xor     ah, ah
        int     1Ah
        mov     ax, dx
        sub     ax, bp
        cmp     ax, 36
        jb      wait_
        mov     dx, second
        xor     cx, cx
        call    make
        mov     bx, [open]
        mov     ah, 3Eh
        int     21h
        mov     ax, 4C03h
        int     21h

; Create the file DS:DX names, write CX bytes from DS:SI into it, and
; close it.
make:   push    cx
        mov     ah, 3Ch
        xor     cx, cx
        int     21h
        pop     cx
        jc      made
        mov     bx, ax
        mov     dx, si
        mov     ah, 40h
        int     21h
        mov     ah, 3Eh
        int     21h
made:   ret

first   db      'C:\DSP\?1.TXT', 0
second  db      'C:\DSP\?2.TXT', 0
third   db      'C:\DSP\?3.TXT', 0
word_   db      'OPEN'
version dw      0
open    dw      0
