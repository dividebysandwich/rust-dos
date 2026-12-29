; The calls of __fpMath for em.c, with the coprocessor's state before
; and after.
.386p
.387
_DATA segment word public use16 'DATA'
        public  _handled
_handled dw     0, 0            ; the handlers' calls, and the last AX
_DATA ends
DGROUP group _DATA
EM_TEXT segment word public use16 'CODE'
        assume  cs:EM_TEXT

; em.c's struct regs
R_AX    equ     0
R_FLAGS equ     12
R_COUNT equ     14
R_RAISE equ     16
R_VALUE equ     18
R_BEFORE equ    98
R_AFTER equ     192

; void call_fp(FARPROC f, struct regs far *r): load r->count of the
; values, set the exception flags r->raise, and store the coprocessor's
; state. Set the registers, call f, and store them, the flags and the
; coprocessor's state again.
        public  _call_fp
_call_fp proc far
        push    bp
        mov     bp, sp
        sub     sp, 14
        push    si
        push    di
        push    ds
        les     di, [bp+10]
        mov     cx, es:[di+R_COUNT]
        jcxz    loaded
        lea     bx, [di+R_VALUE]
load:   fld     tbyte ptr es:[bx]
        add     bx, 10
        loop    load
loaded: mov     ax, es:[di+R_RAISE]
        test    ax, ax
        jz      clean
        fnstenv [bp-14]
        or      [bp-12], ax
        fldenv  [bp-14]
clean:  fnsave  es:[di+R_BEFORE]
        frstor  es:[di+R_BEFORE]
        mov     ax, es:[di]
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
        pop     word ptr es:[di+R_FLAGS]
        fnsave  es:[di+R_AFTER]
        frstor  es:[di+R_AFTER]
        pop     ds
        pop     di
        pop     si
        mov     sp, bp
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

; unsigned get_cw(void)
        public  _get_cw
_get_cw proc far
        push    ax
        push    bp
        mov     bp, sp
        fnstcw  [bp+2]
        pop     bp
        pop     ax
        ret
_get_cw endp

; unsigned plain(int op, void far *value): what the coprocessor itself
; does with exceptions masked: the status word after storing the value
; as a qword (0), and after 1/3 (1) and 1/0 (2).
        public  _plain
_plain  proc far
        push    bp
        mov     bp, sp
        sub     sp, 8
        les     bx, [bp+8]
        fninit
        cmp     word ptr [bp+6], 1
        jae     divide
        fld     tbyte ptr es:[bx]
        fistp   qword ptr [bp-8]
        jmp     stored
divide: fld1
        fldz
        ja      divided
        fld1
        faddp   st(1), st
        fld1
        fld1
        faddp   st(1), st
        faddp   st(1), st
divided: fdivp  st(1), st
stored: fnstsw  ax
        fninit
        mov     sp, bp
        pop     bp
        ret
_plain  endp

; Two handlers for function 3, which count their calls and return.
        public  _on_error
        public  _on_error2
_on_error2 proc far
        nop
_on_error2 endp
_on_error proc far
        push    ds
        push    ax
        mov     ax, DGROUP
        mov     ds, ax
        assume  ds:DGROUP
        pop     ax
        inc     word ptr _handled
        mov     word ptr _handled+2, ax
        pop     ds
        ret
_on_error endp
EM_TEXT ends
        end
