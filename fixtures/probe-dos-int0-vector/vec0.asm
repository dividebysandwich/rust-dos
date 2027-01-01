; VEC0.COM x: where the interrupt vectors point, as a program finds them.
; It writes a few lines to standard output, each starting with the letter x:
;   INT 00h's vector, DOS's data segment (the List of Lists', AH=52h), the
;   first MCB's segment, and the sign of the dword at 0000:0000;
;   what the segments of INT 00h to 3Fh are, 16 to a line (see `class`).
; With x = h it then leaves INT 00h on a handler of its own and ends. With
; x = f it then calls INT 00h's handler with PUSHF and a far call, as a
; program that hooked the interrupt goes on to the handler from before.
; Built with FASM.
        org     100h
        mov     al, [82h]
        mov     [letter], al
        mov     ah, 52h
        int     21h
        mov     [dosseg], es
        mov     ax, [es:bx-2]
        mov     [mcb], ax
        xor     ax, ax
        mov     es, ax

        call    tag
        mov     dx, t_vec
        call    print
        mov     ax, [es:2]
        call    hex4
        mov     al, ':'
        call    putc
        mov     ax, [es:0]
        call    hex4
        mov     dx, t_dos
        call    print
        mov     ax, [dosseg]
        call    hex4
        mov     dx, t_mcb
        call    print
        mov     ax, [mcb]
        call    hex4
        mov     dx, t_pos
        test    byte [es:3], 80h
        jz      .sign
        mov     dx, t_neg
.sign:  call    print

        xor     si, si
.row:   call    tag
        mov     ax, si
        shr     ax, 1
        shr     ax, 1
        call    hex2
        mov     al, ':'
        call    putc
.one:   mov     al, ' '
        call    putc
        call    class
        call    putc
        add     si, 4
        test    si, 3Fh
        jnz     .one
        mov     dx, t_crlf
        call    print
        cmp     si, 100h
        jb      .row

        cmp     [letter], 'h'
        jne     .nohook
        mov     dx, ours
        mov     ax, 2500h
        int     21h
.nohook:
        cmp     [letter], 'f'
        jne     .end
        pushf
        call    far [es:0]
        call    tag
        mov     dx, t_back
        call    print
.end:   mov     ax, 4C00h
        int     21h

ours:   iret

; AL: what the segment of the vector at ES:SI is: "D" DOS's data segment,
; "7" 0070h, "0" a null vector, "R" C000h or more, "L" other low memory.
class:  mov     dx, [es:si+2]
        mov     al, 'D'
        cmp     dx, [dosseg]
        je      .got
        mov     al, '7'
        cmp     dx, 70h
        je      .got
        mov     al, 'R'
        cmp     dx, 0C000h
        jae     .got
        mov     al, 'L'
        or      dx, [es:si]
        jnz     .got
        mov     al, '0'
.got:   ret

tag:    mov     al, [letter]
        call    putc
        mov     al, ' '
putc:   push    ax
        push    dx
        mov     dl, al
        mov     ah, 2
        int     21h
        pop     dx
        pop     ax
        ret
print:  push    ax
        mov     ah, 9
        int     21h
        pop     ax
        ret
hex4:   push    ax
        mov     al, ah
        call    hex2
        pop     ax
hex2:   push    ax
        shr     al, 1
        shr     al, 1
        shr     al, 1
        shr     al, 1
        call    .dig
        pop     ax
        push    ax
        and     al, 0Fh
        call    .dig
        pop     ax
        ret
.dig:   add     al, '0'
        cmp     al, '9'
        jbe     putc
        add     al, 7
        jmp     putc

t_vec   db      'INT 00h at $'
t_dos   db      ', DOS data segment $'
t_mcb   db      ', first MCB $'
t_pos   db      ', dword at 0 positive', 13, 10, '$'
t_neg   db      ', dword at 0 negative', 13, 10, '$'
t_back  db      'the handler came back', 13, 10, '$'
t_crlf  db      13, 10, '$'
letter  db      ?
dosseg  dw      ?
mcb     dw      ?
