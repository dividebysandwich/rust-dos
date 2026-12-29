; DEXEC.COM: starts a program with INT 21h AX=4B00h, as a DOS program
; does. After `DEXEC ` come the name for EXEC, a "!" and the command tail,
; as they are, but for a CR in place of "~" and an LF in place of "@". Build: fasm dexec.asm DEXEC.COM
use16
org 100h
        mov sp, stack_top
        mov bx, (stack_top + 15) / 16
        mov ah, 4Ah
        int 21h
        mov si, 82h
        mov di, name
        cld
next:   lodsb
        cmp al, 13
        je done
        cmp al, '!'
        je named
        stosb
        jmp next
named:  xor al, al
        stosb
        mov cx, si              ; the tail's length: what is left
        sub cx, 81h
        neg cx
        add cl, [80h]
        mov di, tail
        mov al, cl
        stosb
        xor ch, ch
        jcxz ended
copy:   lodsb
        cmp al, '~'
        jne line
        mov al, 13
line:   cmp al, '@'
        jne plain
        mov al, 10
plain:  stosb
        loop copy
ended:  mov al, 13
        stosb
        mov [block + 4], cs
        mov [block + 8], cs
        mov [block + 12], cs
        mov dx, name
        mov bx, block
        mov ax, 4B00h
        int 21h
        push cs
        pop ds
        jnc done
        mov dx, fails
        mov ah, 9
        int 21h
done:   mov ax, 4C00h
        int 21h
block   dw 0, tail, 0, 5Ch, 0, 6Ch, 0
fails   db 'EXEC fails', 13, 10, '$'
name    rb 128
tail    rb 130
        rb 256
stack_top:
