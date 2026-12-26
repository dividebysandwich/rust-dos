; FILL.COM [PROGRAM]: writes A5h over all of the memory that DOS gives it
; above its own code, so that the next program finds no zeros there, and as
; it ends 5Ah over its PSP from 7Ch on, where the next program's PSP can be.
; With a program's name it gives the memory back and starts the program as
; its child. 5Ah then marks what DOS could copy from FILL for the child:
; what is behind the command tail, which has no CR, and behind the second
; FCB, and the unused bytes of FILL's own PSP up to 5Bh. 7Ch to 7Fh of
; that PSP hold 3Ch. Built with FASM.
        org     100h
        cli
        mov     sp, stack_end
        sti
        mov     dx, [2]         ; the end of memory, from the PSP
        mov     ax, cs
        add     ax, (stack_end + 15) / 16
        cld
.next:  mov     es, ax
        push    ax
        xor     di, di
        mov     ax, 0A5A5h
        mov     cx, 8
        rep     stosw
        pop     ax
        inc     ax
        cmp     ax, dx
        jb      .next
        push    cs
        pop     es

        mov     si, 81h
.space: lodsb
        cmp     al, ' '
        je      .space
        cmp     al, 13
        je      .end
        lea     dx, [si - 1]    ; the name, to the end of the line
.name:  lodsb
        cmp     al, 13
        jne     .name
        mov     byte [si - 1], 0
        mov     al, 5Ah
        mov     di, 3Ch
        mov     cx, 40h - 3Ch
        rep     stosb
        mov     di, 42h
        mov     cx, 50h - 42h
        rep     stosb
        mov     di, 53h
        mov     cx, 5Ch - 53h
        rep     stosb
        mov     di, 7Ch
        mov     cx, 80h - 7Ch
        mov     al, 3Ch
        rep     stosb
        mov     bx, (stack_end + 15) / 16
        mov     ah, 4Ah
        int     21h
        mov     ax, cs
        mov     [block + 4], ax
        mov     [block + 8], ax
        mov     [block + 12], ax
        mov     bx, block
        mov     ax, 4B00h
        int     21h
.end:   push    cs
        pop     es
        mov     di, 7Ch
        mov     cx, 100h - 7Ch
        mov     al, 5Ah
        rep     stosb
        mov     ax, 4C00h
        int     21h

tail    db      2, ' c'         ; the child's command tail
        db      80h - 3 dup 5Ah
fcb1    db      10h dup 0
fcb2    db      10h dup 0
        db      10h dup 5Ah
block   dw      0, tail, 0, fcb1, 0, fcb2, 0
        rb      100h
stack_end:
