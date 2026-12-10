; dac.com: mode 13h, DAC entry 10h = (00,3F,00) and entry C8h = (3F,00,00), then halt.
;   nasm -f bin -o dac.com dac.asm
        org 100h
        mov ax, 0013h
        int 10h
        mov dx, 3C8h
        mov al, 10h
        out dx, al
        inc dx
        mov al, 00h
        out dx, al
        mov al, 3Fh
        out dx, al
        mov al, 00h
        out dx, al
        dec dx
        mov al, 0C8h
        out dx, al
        inc dx
        mov al, 3Fh
        out dx, al
        mov al, 00h
        out dx, al
        out dx, al
.idle:  hlt
        jmp .idle
