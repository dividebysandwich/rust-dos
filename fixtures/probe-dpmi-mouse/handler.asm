; The event handlers that dpmouse.c gives the mouse driver: handler_ for
; a 16-bit client's far call, handler32_ for a 32-bit client's. Each keeps
; the registers of its first call in dpmouse.c's variables.
.386
_TEXT segment word public use16 'CODE'
_TEXT ends
_DATA segment word public use16 'DATA'
extrn _calls:word, _h_ax:word, _h_bx:word, _h_cx:word, _h_dx:word
extrn _h_si:word, _h_di:word, _h_ds:word, _h_es:word, _h_ss:word
extrn _h_cs:word, _h_fl:word
_DATA ends
DGROUP group _DATA

_TEXT segment word public use16 'CODE'
assume cs:_TEXT, ds:DGROUP
public handler_, handler32_, set_ds_

saved_ds dw 0

; set_ds(alias, ds): keep DS where the handlers find it, through a data
; alias of the code segment.
set_ds_ proc near
    push es
    mov es, ax
    mov es:saved_ds, dx
    pop es
    ret
set_ds_ endp

handler_ proc far
    push bp
    mov bp, sp
    push word ptr [bp+4]
    call keep
    pop bp
    pop bp
    db 0CBh
handler_ endp

handler32_ proc far
    push bp
    mov bp, sp
    push word ptr [bp+6]
    call keep
    pop bp
    pop bp
    db 66h, 0CBh
handler32_ endp

; [bp-2] is the caller's CS.
keep proc near
    push ds
    push ax
    mov ax, ds
    mov ds, cs:saved_ds
    inc _calls
    cmp _calls, 1
    jne seen
    mov _h_ds, ax
    pop ax
    mov _h_ax, ax
    mov _h_bx, bx
    mov _h_cx, cx
    mov _h_dx, dx
    mov _h_si, si
    mov _h_di, di
    mov _h_es, es
    mov _h_ss, ss
    mov ax, ss:[bp-2]
    mov _h_cs, ax
    pushf
    pop ax
    mov _h_fl, ax
    pop ds
    ret
seen:
    pop ax
    pop ds
    ret
keep endp
_TEXT ends
end
