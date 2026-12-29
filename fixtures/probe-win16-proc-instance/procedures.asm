.286
.MODEL medium, pascal
.CODE
EXTRN CALLWINDOWPROC:FAR
PUBLIC PROBEVALUE, PROBEAX, PROBEWINDOW, RUNPROC, RUNWINDOWPROC

PROBEVALUE PROC FAR
    db 08Ch, 0D8h, 090h
    push ds
    mov ds, ax
    mov ax, ds
    pop ds
    retf
PROBEVALUE ENDP

PROBEAX PROC FAR
    retf 10
PROBEAX ENDP

PROBEWINDOW PROC FAR
    db 08Ch, 0D8h, 090h
    push ds
    mov ds, ax
    mov ax, ds
    mov dx, es
    pop ds
    retf 10
PROBEWINDOW ENDP

RUNPROC PROC FAR
    push bp
    mov bp, sp
    push ds
    mov ds, [bp+6]
    call dword ptr [bp+8]
    pop ds
    pop bp
    retf 6
RUNPROC ENDP

RUNWINDOWPROC PROC FAR
    push bp
    mov bp, sp
    push ds
    push es
    mov ds, [bp+10]
    mov es, [bp+10]
    push word ptr [bp+16]
    push word ptr [bp+14]
    push word ptr [bp+12]
    push 0400h
    push 0
    push 0
    push 0
    call CALLWINDOWPROC
    push ax
    mov cx, es
    les bx, [bp+6]
    mov ax, ds
    mov es:[bx], ax
    mov es:[bx+2], cx
    pop ax
    pop es
    pop ds
    pop bp
    retf 12
RUNWINDOWPROC ENDP
END
