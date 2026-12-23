; FILL.COM: writes 5Ah over all of the memory that DOS gives it above its
; own code, so that the next program finds no zeros there. Built with FASM.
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
        mov     ax, 4C00h
        int     21h
        rb      100h
stack_end:
