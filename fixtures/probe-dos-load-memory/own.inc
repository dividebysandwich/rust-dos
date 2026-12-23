; OWN.COM and OWNX.EXE: after FILL.COM, what a program finds in its PSP
; and in the memory behind its image that it hasn't written. Appends to
; C:\PRB\OWN.TXT: the segments of its PSP and its parent's, the ranges of
; the PSP's bytes that hold FILL's A5h, 5Ah and 3Ch, and 00h, how much of
; the 64 KB from the PSP on, behind the image, holds A5h, 00h or something
; else, and the word at SS:SP. It says nothing about the other bytes of
; the PSP.

start:  mov     bp, sp
        mov     bp, [bp]        ; the word at SS:SP
        cld
        mov     ax, cs
        mov     ds, ax
        mov     [psp], es
        ; The PSP, before any DOS call.
        push    ds
        push    es
        pop     ds
        pop     es
        xor     si, si
        mov     di, copy
        mov     cx, 80h
        rep     movsw
        push    cs
        pop     ds
        ; The memory behind the image and the stack of the .EXE, which is
        ; next to it, up to PSP:FE00h: the stack of the .COM is above.
        mov     ax, cs
        sub     ax, [psp]
        mov     cl, 4
        shl     ax, cl
        add     ax, image_end + 20Fh
        and     al, 0F0h
        mov     si, ax
        mov     [behind], ax
        mov     es, [psp]
.count: mov     al, [es:si]
        cmp     al, 0A5h
        jne     .zero
        inc     word [filled]
        jmp     .next
.zero:  test    al, al
        jnz     .other
        inc     word [zeros]
        jmp     .next
.other: inc     word [others]
.next:  inc     si
        cmp     si, 0FE00h
        jne     .count

        push    cs
        pop     es
        mov     di, line
        mov     si, t_name
        call    text
        ; A child of FILL.COM has the tail " c".
        mov     al, [copy + 82h]
        cmp     al, 'c'
        mov     si, t_child
        je      .who
        mov     si, t_prompt
.who:   call    text
        mov     si, t_psp
        call    text
        mov     ax, [psp]
        call    hex4
        mov     si, t_parent
        call    text
        mov     ax, word [copy + 16h]
        call    hex4
        mov     si, t_free
        mov     ah, 0A5h
        call    ranges
        mov     si, t_five
        mov     ah, 5Ah
        call    ranges
        mov     si, t_own
        mov     ah, 3Ch
        call    ranges
        mov     si, t_null
        xor     ah, ah
        call    ranges
        mov     si, t_from
        call    text
        mov     ax, [behind]
        call    hex4
        mov     si, t_a5
        call    text
        mov     ax, [filled]
        call    hex4
        mov     si, t_00
        call    text
        mov     ax, [zeros]
        call    hex4
        mov     si, t_other
        call    text
        mov     ax, [others]
        call    hex4
        mov     si, t_stack
        call    text
        mov     ax, bp
        call    hex4
        mov     si, t_end
        call    text

        mov     dx, name_log
        mov     ax, 3D01h
        int     21h
        jnc     .open
        xor     cx, cx
        mov     ah, 3Ch
        int     21h
.open:  mov     bx, ax
        xor     cx, cx
        xor     dx, dx
        mov     ax, 4202h
        int     21h
        mov     dx, line
        mov     cx, di
        sub     cx, dx
        mov     ah, 40h
        int     21h
        mov     ah, 3Eh
        int     21h
        mov     ax, 4C00h
        int     21h

; The ranges of the PSP's copy that hold AH, after the text at SI.
ranges: call    text
        xor     bx, bx
.look:  cmp     [copy + bx], ah
        je      .first
        inc     bx
        cmp     bx, 100h
        jne     .look
        ret
.first: mov     al, bl
        call    hex2
        mov     al, '-'
        stosb
.more:  inc     bx
        cmp     bx, 100h
        je      .last
        cmp     [copy + bx], ah
        je      .more
.last:  mov     al, bl
        dec     al
        call    hex2
        mov     al, ' '
        stosb
        cmp     bx, 100h
        jne     .look
        ret

text:   lodsb
        test    al, al
        jz      .done
        stosb
        jmp     text
.done:  ret

hex4:   push    ax
        mov     al, ah
        call    hex2
        pop     ax
hex2:   push    ax
        push    cx
        mov     ch, al
        mov     cl, 4
        shr     al, cl
        call    .digit
        mov     al, ch
        and     al, 0Fh
        call    .digit
        pop     cx
        pop     ax
        ret
.digit: add     al, '0'
        cmp     al, '9'
        jbe     .out
        add     al, 7
.out:   stosb
        ret

name_log db     'C:\PRB\OWN.TXT', 0
t_child  db     ', a child', 0
t_prompt db     ', from the prompt', 0
t_psp    db     13, 10, '  PSP at ', 0
t_parent db     ', the parent''s at ', 0
t_own    db     13, 10, '  PSP bytes 3Ch: ', 0
t_free   db     13, 10, '  PSP bytes A5h: ', 0
t_five   db     13, 10, '  PSP bytes 5Ah: ', 0
t_null   db     13, 10, '  PSP bytes 00h: ', 0
t_from   db     13, 10, '  behind the image, from PSP:', 0
t_a5     db     ' to PSP:FDFF: A5h ', 0
t_00     db     ', 00h ', 0
t_other  db     ', other ', 0
t_stack  db     ' bytes', 13, 10, '  word at SS:SP: ', 0
t_end    db     13, 10, 0
filled   dw     0
zeros    dw     0
others   dw     0
behind   dw     0
psp      dw     0
copy     rb     100h
line     rb     400h
