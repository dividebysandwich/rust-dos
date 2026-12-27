.286
_TEXT segment word public 'CODE'
assume cs:_TEXT
public libentry
libentry proc far
    mov ax, 1
    retf
libentry endp
_TEXT ends
end libentry
