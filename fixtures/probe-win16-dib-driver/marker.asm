.286
_TEXT segment word public 'CODE'
assume cs:_TEXT
public libentry
public wep
libentry proc far
    push ds
    push cs
    pop ds
    mov dx,offset init_marker
    xor cx,cx
    mov ah,3ch
    int 21h
    jc init_done
    mov bx,ax
    mov ah,3eh
    int 21h
init_done:
    pop ds
    xor ax,ax
    retf
libentry endp
wep proc far
    mov ax,1
    retf 2
wep endp
init_marker db 'C:\PRB\INIT.OK',0
_TEXT ends
end libentry
