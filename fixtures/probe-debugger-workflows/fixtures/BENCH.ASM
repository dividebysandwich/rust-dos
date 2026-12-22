%ifndef OUTER
%define OUTER 1000
%endif
%ifndef INNER
%define INNER 5000
%endif
        org 100h
        mov cx, OUTER
outer:
        mov dx, INNER
inner:
        xor ax, ax
        add ax, dx
        dec dx
        jnz inner
        loop outer
        mov ah, 3Ch
        xor cx, cx
        mov dx, fname
        int 21h
        jc fail
        mov bx, ax
        mov ah, 40h
        mov cx, msg_len
        mov dx, msg
        int 21h
        mov ah, 3Eh
        int 21h
        mov ax, 4C00h
        int 21h
fail:
        mov ax, 4C01h
        int 21h
fname:  db 'DONE.TXT', 0
msg:    db 'BENCH_DONE', 13, 10
msg_len equ $-msg
