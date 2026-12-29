.MODEL medium, pascal
.386
.CODE
EXTRN CALLWINDOWPROC:FAR
PUBLIC PROBEVALUE, PROBEAX, PROBEWINDOW, RUNPROC, RUNWINDOWPROC
PUBLIC RUNRETURN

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
CHANGE_REGISTERS PROC FAR
    xor ax, ax
    mov es, ax
    mov eax, 11111234h
    mov ebx, 22222222h
    mov ecx, 33333333h
    mov edx, 4444ABCDh
    stc
    retf 10
CHANGE_REGISTERS ENDP

RUNRETURN PROC FAR
    push bp
    mov bp, sp
    push es
    pushad
    push cs
    push OFFSET CHANGE_REGISTERS
    push word ptr [bp+10]
    push 0400h
    push 0
    push 0
    push 0
    mov eax, 88888888h
    mov ebx, 99999999h
    mov ecx, 0AAAAAAAh
    mov edx, 0BBBBBBBBh
    mov esi, 0CCCCCCCCh
    mov edi, 0DDDDDDDDh
    clc
    call CALLWINDOWPROC
    pushf
    push es
    pushad
    mov bp, sp
    les bx, [bp+76]
    mov eax, [bp+28]
    mov es:[bx], eax
    mov eax, [bp+20]
    mov es:[bx+4], eax
    mov eax, [bp+16]
    mov es:[bx+8], eax
    mov eax, [bp+24]
    mov es:[bx+12], eax
    mov eax, [bp+4]
    mov es:[bx+16], eax
    mov eax, [bp]
    mov es:[bx+20], eax
    mov eax, [bp+8]
    mov es:[bx+24], eax
    mov eax, [bp+32]
    mov es:[bx+28], eax
    add sp, 36
    popad
    pop es
    pop bp
    retf 6
RUNRETURN ENDP
END
