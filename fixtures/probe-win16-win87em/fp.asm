; The calls of __fpMath for em.c, with the coprocessor's state.
.386p
.387
EM_TEXT segment word public use16 'CODE'
        assume  cs:EM_TEXT

; void call_fp(FARPROC f, struct regs far *r): load r->count of the
; values, set the registers, call f, and store the registers, the flags
; and the coprocessor's state.
        public  _call_fp
_call_fp proc far
        push    bp
        mov     bp, sp
        push    si
        push    di
        push    ds
        les     di, [bp+10]
        cmp     word ptr es:[di+14], 1
        jb      loaded
        fld     tbyte ptr es:[di+16]
        je      loaded
        fld     tbyte ptr es:[di+26]
loaded: mov     ax, es:[di]
        mov     bx, es:[di+2]
        mov     cx, es:[di+4]
        mov     dx, es:[di+6]
        mov     si, es:[di+8]
        mov     di, es:[di+10]
        clc
        call    dword ptr [bp+6]
        pushf
        push    es
        push    di
        les     di, [bp+10]
        mov     es:[di], ax
        mov     es:[di+2], bx
        mov     es:[di+4], cx
        mov     es:[di+6], dx
        mov     es:[di+8], si
        pop     word ptr es:[di+10]
        pop     ax
        pop     word ptr es:[di+12]
        fnsave  es:[di+36]
        frstor  es:[di+36]
        pop     ds
        pop     di
        pop     si
        pop     bp
        ret
_call_fp endp

; void set_cw(unsigned cw): FNINIT and FLDCW.
        public  _set_cw
_set_cw proc far
        push    bp
        mov     bp, sp
        fninit
        fldcw   word ptr [bp+6]
        pop     bp
        ret
_set_cw endp

; A handler for function 3 to take. No case calls it.
        public  _on_error
_on_error proc far
        ret
_on_error endp
EM_TEXT ends
        end
