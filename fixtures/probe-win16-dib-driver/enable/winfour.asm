.286
_TEXT segment word public 'CODE'
assume cs:_TEXT
public libentry
public wep
public unused
public dllentry
public enable
public disable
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
    mov ax,1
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
enable proc far
    push bp
    mov bp,sp
    push ds
    push cs
    pop ds
    mov dx,offset enable_marker
    xor cx,cx
    mov ah,3ch
    int 21h
    jc enable_done
    mov bx,ax
    push ss
    pop ds
    lea dx,[bp+6]
    mov cx,18
    mov ah,40h
    int 21h
    mov ah,3eh
    int 21h
enable_done:
    pop ds
    pop bp
    xor ax,ax
    retf 18
enable endp
disable proc far
    mov ax,1
    retf 4
disable endp
enable_marker db 'C:\PRB\ENABLE.OK',0
dllentry proc far
    push ds
    push cs
    pop ds
    mov dx,offset dll_marker
    xor cx,cx
    mov ah,3ch
    int 21h
    jc dll_done
    mov bx,ax
    mov ah,3eh
    int 21h
dll_done:
    pop ds
ifdef REJECT_WIN4
    xor ax,ax
else
    mov ax,1
endif
    retf 16
dllentry endp
dll_marker db 'C:\PRB\DLL.OK',0
init_marker db 'C:\PRB\INIT.OK',0
wep_marker db 'C:\PRB\WEP.OK',0
_TEXT ends
end libentry
