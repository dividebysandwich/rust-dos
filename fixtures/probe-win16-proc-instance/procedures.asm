.MODEL medium, pascal
.386
.DATA
CATCH_WORDS DW 9 DUP (0)
.CODE
EXTRN CALLWINDOWPROC:FAR, DEFWINDOWPROC:FAR, CATCH:FAR, THROW:FAR
PUBLIC PROBEVALUE, PROBEAX, PROBEWINDOW, RUNPROC, RUNWINDOWPROC
PUBLIC RUNRETURN, PROBETHROWOUTER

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

CHANGE_REGISTERS_ALTERNATE PROC FAR
    xor ax, ax
    mov es, ax
    mov eax, 11111234h
    mov ebx, 22222222h
    mov ecx, 56789ABCh
    mov edx, 4444ABCDh
    stc
    retf 10
CHANGE_REGISTERS_ALTERNATE ENDP

RUNRETURN PROC FAR
    push bp
    mov bp, sp
    push es
    pushad
    push cs
    mov ax, OFFSET CHANGE_REGISTERS
    cmp word ptr [bp+6], 0
    je SHORT callback_selected
    mov ax, OFFSET CHANGE_REGISTERS_ALTERNATE
callback_selected:
    push ax
    push word ptr [bp+12]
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
    les bx, [bp+78]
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
    mov ax, cs
    mov es:[bx+32], ax
    mov ax, ss
    mov es:[bx+34], ax
    mov ax, ds
    mov es:[bx+36], ax
    mov ax, sp
    mov es:[bx+38], ax
    add sp, 36
    popad
    pop es
    pop bp
    retf 8
RUNRETURN ENDP

PROBETHROWINNER PROC FAR
    push ds
    push OFFSET CATCH_WORDS
    push 1
    call THROW
    mov ax, 9
    xor dx, dx
    retf 10
PROBETHROWINNER ENDP

PROBETHROWOUTER PROC FAR
    push bp
    mov bp, sp
    cmp word ptr [bp+12], 0400h
    je SHORT throw_message
    pop bp
    jmp DEFWINDOWPROC
throw_message:
    push ds
    push OFFSET CATCH_WORDS
    call CATCH
    or ax, ax
    jnz SHORT caught_inner
    push cs
    push OFFSET PROBETHROWINNER
    push word ptr [bp+14]
    push 0401h
    push 0
    push 0
    push 0
    call CALLWINDOWPROC
    mov ax, 7
    jmp SHORT outer_return
caught_inner:
    mov ax, 29h
outer_return:
    xor dx, dx
    pop bp
    retf 10
PROBETHROWOUTER ENDP
END
