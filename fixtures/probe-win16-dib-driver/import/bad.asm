.286
_TEXT segment word public 'CODE'
assume cs:_TEXT
public libentry
public wep
public unused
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
unused proc far
    xor ax,ax
    retf
unused endp
wep proc far
    push bp
    mov bp,sp
    push ds
    push cs
    pop ds
    mov dx,offset wep_marker
    xor cx,cx
    mov ah,3ch
    int 21h
    jc wep_done
    mov bx,ax
    push ss
    pop ds
    lea dx,[bp+6]
    mov cx,2
    mov ah,40h
    int 21h
    mov ah,3eh
    int 21h
wep_done:
    pop ds
    pop bp
    mov ax,1
    retf 2
wep endp
init_marker db 'C:\PRB\BADINIT.OK',0
wep_marker db 'C:\PRB\BADWEP.OK',0
_TEXT ends
end libentry
