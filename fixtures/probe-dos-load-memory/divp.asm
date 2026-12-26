; DIVP.COM: starts DIV.COM as its child, and appends what INT 21h AH=4Dh
; gives for it to C:\PRB\PRB.TXT. Without that line, the overflow ended
; the parent too. Built with FASM.
        org     100h
        mov     sp, stack_end
        mov     bx, (stack_end + 15) / 16
        mov     ah, 4Ah
        int     21h
        mov     ax, cs
        mov     [block + 4], ax
        mov     [block + 8], ax
        mov     [block + 12], ax
        mov     dx, child
        mov     bx, block
        mov     ax, 4B00h
        int     21h
        push    cs
        pop     ds
        push    cs
        pop     es
        mov     di, failed
        jc      .hex
        mov     ah, 4Dh
        int     21h
        mov     di, ended
.hex:   cld
        mov     bx, ax
        mov     cx, 4
.digit: rol     bx, 1
        rol     bx, 1
        rol     bx, 1
        rol     bx, 1
        mov     al, bl
        and     al, 0Fh
        cmp     al, 10
        jb      .low
        add     al, 'A' - '0' - 10
.low:   add     al, '0'
        stosb
        loop    .digit
        mov     dx, name_log
        mov     ax, 3D01h
        int     21h
        mov     bx, ax
        xor     cx, cx
        xor     dx, dx
        mov     ax, 4202h
        int     21h
        mov     dx, line
        mov     cx, line_end - line
        mov     ah, 40h
        int     21h
        mov     ah, 3Eh
        int     21h
        mov     ax, 4C00h
        int     21h

child   db      'C:\PRB\DIV.COM', 0
name_log db     'C:\PRB\PRB.TXT', 0
line    db      'DIVP.COM goes on, AH=4Dh gives '
ended   db      '----, or EXEC error '
failed  db      '----', 13, 10
line_end:
tail    db      0, 13
fcb     db      10h dup 0
block   dw      0, tail, 0, fcb, 0, fcb, 0
        rb      200h
stack_end:
