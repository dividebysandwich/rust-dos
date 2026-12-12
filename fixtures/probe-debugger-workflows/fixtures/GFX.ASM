        org 100h
        mov ax, 13h
        int 10h
        mov ax, 0A000h
        mov es, ax
        xor di, di
        mov cx, 64000
        xor al, al
draw:
        stosb
        inc al
        loop draw
        xor ah, ah
        int 16h
        mov ax, 3
        int 10h
        mov ax, 4C00h
        int 21h
