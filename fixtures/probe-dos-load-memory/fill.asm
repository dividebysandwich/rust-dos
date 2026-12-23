; FILL.COM [PROGRAM]: writes 5Ah over all of the memory that DOS gives it
; above its own code, so that the next program finds no zeros there. With a
; program's name it gives that memory back and starts the program as its
; child. As it ends it also writes 5Ah over its PSP from 7Ch on, since the
; next program's PSP can be at the same place. Built with FASM.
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
        mov     ax, 5A5Ah
        mov     cx, 8
        rep     stosw
        pop     ax
        inc     ax
        cmp     ax, dx
        jb      .next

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
        push    cs
        pop     es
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

tail    db      2, ' c', 13     ; the child's command tail
block   dw      0, tail, 0, 5Ch, 0, 6Ch, 0 ; its FCBs are FILL's
        rb      100h
stack_end:
